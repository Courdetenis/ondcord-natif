//! Ce que les écrans changent dans l'état commun, et la lecture des fichiers choisis.

use std::{
    fs,
    hash::{BuildHasher, Hasher, RandomState},
    path::Path,
    sync::Arc,
};

use client_reseau::{Client, Echec};
use gpui_kit::{ImageSource, RenderImage};
use protocole::{
    Ambiance, CreationSalon, Decor, GenreSalon, IdSalon, IdServeur, ImageServeur, Membre, Role,
    Salon, Serveur,
    limites::{AUTOCOLLANT_MAX_OCTETS, PIECE_JOINTE_MAX_OCTETS},
};

use crate::{
    etat::{Ecran, Etat},
    photos,
};

/// Longueur la plus longue d'un nom de serveur ou de salon.
pub(super) const NOM_MAX: usize = 40;

/// Nom débarrassé de ses espaces, ou ce qu'il faut corriger.
pub(super) fn nom_valide(nom: &str) -> Result<String, &'static str> {
    let nom = nom.trim();
    match nom.chars().count() {
        0 => Err("Donne-lui un nom."),
        n if n > NOM_MAX => Err("40 caractères au plus."),
        _ => Ok(nom.to_string()),
    }
}

/// Ajoute le salon à la fin du serveur.
pub(super) fn ajouter_salon(etat: &mut Etat, serveur: IdServeur, salon: CreationSalon) -> IdSalon {
    let id = IdSalon(etat.salons.iter().map(|s| s.id.0).max().unwrap_or(0) + 1);
    let position = etat.salons.iter().filter(|s| s.serveur == serveur).count() as u32;
    let CreationSalon { nom, genre, categorie, reserve_a, places } = salon;
    etat.salons.push(Salon { id, serveur, nom, genre, position, categorie, reserve_a, places });
    id
}

/// Un salon ouvert à tous, hors catégorie.
pub(super) fn simple(nom: String, genre: GenreSalon) -> CreationSalon {
    CreationSalon { nom, genre, categorie: None, reserve_a: None, places: None }
}

/// Ajoute le serveur avec un salon texte et un vocal ; rend le salon texte.
pub(super) fn ajouter_serveur(
    etat: &mut Etat,
    nom: String,
    image: ImageServeur,
    ambiance: Ambiance,
    role: Role,
) -> (IdServeur, IdSalon) {
    let id = IdServeur(etat.serveurs.iter().map(|s| s.id.0).max().unwrap_or(0) + 1);
    etat.serveurs.push(Serveur { id, nom, image, ambiance });
    etat.membres.push(Membre { serveur: id, utilisateur: etat.moi, role, arrive_le: 0 });
    let texte = ajouter_salon(etat, id, simple("général".into(), GenreSalon::Texte));
    ajouter_salon(etat, id, simple("Le salon".into(), GenreSalon::Vocal { decor: Decor::Salon }));
    (id, texte)
}

/// Le dernier salon texte reste : le serveur s'ouvre dessus.
pub(super) fn supprimer_salon(etat: &mut Etat, id: IdSalon) -> Result<(), &'static str> {
    let Some(salon) = etat.salon(id) else { return Ok(()) };
    let (serveur, texte) = (salon.serveur, salon.genre == GenreSalon::Texte);
    if texte && etat.salons_de(serveur, false).count() == 1 {
        return Err("Garde au moins un salon de discussion.");
    }
    oublier_salons(etat, |s| s.id == id);
    Ok(())
}

pub(super) fn supprimer_serveur(etat: &mut Etat, id: IdServeur) {
    oublier_salons(etat, |s| s.serveur == id);
    etat.serveurs.retain(|s| s.id != id);
    etat.membres.retain(|m| m.serveur != id);
    if etat.serveur == id
        && let Some(autre) = etat.serveurs.first()
    {
        etat.serveur = autre.id;
    }
}

/// Retire les salons et tout ce qui pointait dessus.
fn oublier_salons(etat: &mut Etat, retirer: impl Fn(&Salon) -> bool) {
    let morts: Vec<IdSalon> = etat.salons.iter().filter(|s| retirer(s)).map(|s| s.id).collect();
    etat.salons.retain(|s| !morts.contains(&s.id));
    etat.non_lus.retain(|(s, _)| !morts.contains(s));
    etat.presents.retain(|p| !morts.contains(&p.salon));
    if etat.vocal.is_some_and(|v| morts.contains(&v)) {
        etat.vocal = None;
        etat.quitter_ligne();
    }
    if let Some(Ecran::Texte(s) | Ecran::Vocal(s) | Ecran::Partage(s, _)) = etat.precedent
        && morts.contains(&s)
    {
        etat.precedent = None;
    }
}

/// Place le salon `id` là où est `cible`, s'ils sont du même serveur et du même genre.
pub(super) fn deplacer_salon(salons: &mut Vec<Salon>, id: IdSalon, cible: IdSalon) {
    let place = |id| salons.iter().position(|s| s.id == id);
    let (Some(de), Some(vers)) = (place(id), place(cible)) else { return };
    let cle = |s: &Salon| (s.serveur, s.genre == GenreSalon::Texte);
    if de == vers || cle(&salons[de]) != cle(&salons[vers]) {
        return;
    }
    let salon = salons.remove(de);
    let serveur = salon.serveur;
    salons.insert(vers, salon);
    for (position, s) in salons.iter_mut().filter(|s| s.serveur == serveur).enumerate() {
        s.position = position as u32;
    }
}

/// Code d'essai, sans caractères qu'on confond. Avec un serveur, c'est lui qui le tire.
pub(super) fn nouveau_code() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut alea = RandomState::new().build_hasher().finish();
    let mut code = String::new();
    for i in 0..8 {
        if i == 4 {
            code.push('-');
        }
        code.push(char::from(ALPHABET[(alea % 32) as usize]));
        alea /= 32;
    }
    code
}

fn est_un_son(octets: &[u8]) -> bool {
    matches!(
        octets,
        [b'O', b'g', b'g', b'S', ..]
            | [b'I', b'D', b'3', ..]
            | [0xFF, 0xE0..=0xFF, ..]
            | [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'A', b'V', b'E', ..]
    )
}

/// Lit un fichier choisi, sans dépasser la taille d'une pièce jointe. Hors du fil d'affichage.
/// Le nom du fichier, qui devient celui de l'autocollant.
pub(crate) fn nom_autocollant(chemin: &Path) -> String {
    let nom = chemin.file_stem().unwrap_or_default().to_string_lossy();
    let nom: String = nom.trim().chars().filter(|c| !c.is_control()).take(NOM_MAX).collect();
    if nom.is_empty() { "Autocollant".into() } else { nom }
}

/// Le serveur vérifie l'image ; ceci évite d'envoyer 25 Mo pour rien.
pub(crate) fn lire_autocollant(chemin: &Path) -> Result<Vec<u8>, &'static str> {
    let octets = lire(chemin)?;
    if octets.len() as u64 > AUTOCOLLANT_MAX_OCTETS {
        return Err("Un autocollant pèse 1 Mo au plus. Choisis une image plus petite.");
    }
    Ok(octets)
}

fn lire(chemin: &Path) -> Result<Vec<u8>, &'static str> {
    let illisible = "Impossible de lire ce fichier. Choisis-en un autre.";
    let infos = fs::metadata(chemin).map_err(|_| illisible)?;
    if !infos.is_file() {
        return Err(illisible);
    }
    if infos.len() > PIECE_JOINTE_MAX_OCTETS {
        return Err("Fichier trop gros : 25 Mo au plus.");
    }
    fs::read(chemin).map_err(|_| illisible)
}

/// Une image choisie sur ce PC : le fichier à envoyer, et de quoi le montrer.
pub(super) struct ImageLue {
    octets: Vec<u8>,
    apercu: Arc<RenderImage>,
}

impl ImageLue {
    pub fn source(&self) -> ImageSource {
        ImageSource::Render(self.apercu.clone())
    }
}

pub(super) fn lire_image(chemin: &Path) -> Result<Arc<ImageLue>, &'static str> {
    let octets = lire(chemin)?;
    let apercu = photos::serveur(&octets)
        .ok_or("Image abîmée ou trop grande. Choisis un PNG, un JPEG, un GIF ou un WebP.")?;
    Ok(Arc::new(ImageLue { octets, apercu }))
}

/// Envoie l'image choisie s'il le faut, et rend celle à enregistrer.
pub(super) async fn envoyer_image(
    client: &Client,
    image: ImageServeur,
    envoyee: Option<Arc<ImageLue>>,
) -> Result<ImageServeur, Echec> {
    match (&image, envoyee) {
        (ImageServeur::Envoyee(nom), Some(lue)) => {
            let piece = client.envoyer_fichier(&nom.0, lue.octets.clone()).await?;
            Ok(ImageServeur::Envoyee(piece.fichier))
        }
        _ => Ok(image),
    }
}

pub(super) fn lire_son(chemin: &Path) -> Result<(), &'static str> {
    if est_un_son(&lire(chemin)?) { Ok(()) } else { Err("Choisis un son MP3, OGG ou WAV.") }
}

#[cfg(test)]
mod tests {
    use protocole::IdUtilisateur;

    use super::*;

    #[test]
    fn creer_ranger_et_supprimer() {
        let mut etat = Etat::new(IdUtilisateur(1), IdServeur(1));
        let (serveur, general) = ajouter_serveur(
            &mut etat,
            "Essai".into(),
            ImageServeur::Feu,
            Ambiance::Cassis,
            Role::Proprietaire,
        );
        let clips = ajouter_salon(&mut etat, serveur, simple("clips".into(), GenreSalon::Texte));
        deplacer_salon(&mut etat.salons, clips, general);
        let textes: Vec<_> = etat.salons_de(serveur, false).map(|s| s.id).collect();
        assert_eq!(textes, [clips, general]);
        let vocal = etat.salons_de(serveur, true).map(|s| s.id).next();
        deplacer_salon(&mut etat.salons, clips, vocal.unwrap_or(general));
        assert_eq!(etat.salons_de(serveur, false).count(), 2);
        etat.vocal = vocal;
        assert!(supprimer_salon(&mut etat, clips).is_ok());
        assert!(supprimer_salon(&mut etat, general).is_err());
        supprimer_serveur(&mut etat, serveur);
        assert!(etat.salons.is_empty() && etat.serveurs.is_empty() && etat.vocal.is_none());
    }

    #[test]
    fn entrees_refusees() {
        assert!(nom_valide("  ").is_err());
        assert!(nom_valide(&"é".repeat(41)).is_err());
        assert_eq!(nom_valide(" Raclette ").as_deref(), Ok("Raclette"));
        assert!(photos::serveur(b"<svg/>").is_none());
        assert!(!est_un_son(b"MZ\x90\0"));
        let code = nouveau_code();
        assert_eq!(code.len(), 9);
        assert!(!code.contains(['0', 'O', '1', 'I']));
    }
}
