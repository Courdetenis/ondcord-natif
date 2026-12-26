//! Le contenu des salons et ce qu'on en fait, sans rien dessiner.

use std::{collections::HashMap, path::PathBuf, rc::Rc};

use gpui_kit::{App, AppContext as _, Entity, EntityId, Global, ImageSource, SharedString};
use protocole::{IdSalon, IdUtilisateur, limites::PIECE_JOINTE_MAX_OCTETS};

pub use crate::composants::Envoi;
use crate::{
    etat::Etat,
    markdown::{Bloc, analyser},
};

/// Identifiants des messages écrits ici, au-delà de ceux des exemples.
const PREMIER_ENVOI: u32 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Genre {
    /// GIF compris.
    Image,
    Video,
    Autocollant,
    Fichier,
}

#[derive(Clone)]
pub struct Piece {
    pub nom: SharedString,
    pub genre: Genre,
    pub source: Option<ImageSource>,
    /// Fichier choisi sur ce PC.
    pub chemin: Option<PathBuf>,
    pub octets: u64,
    /// 0 si inconnues.
    pub largeur: u32,
    pub hauteur: u32,
    pub duree_ms: u32,
}

/// D'après l'extension, pour l'aperçu. Le serveur constatera le vrai type.
pub fn genre(nom: &str) -> Genre {
    let extension = nom.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => Genre::Image,
        "mp4" | "webm" | "mkv" | "mov" | "avi" => Genre::Video,
        _ => Genre::Fichier,
    }
}

impl Piece {
    /// Lit la taille du fichier. L'erreur dit ce qui s'est passé.
    pub fn depuis(chemin: PathBuf) -> Result<Self, SharedString> {
        let nom: String =
            chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let donnees = std::fs::metadata(&chemin)
            .ok()
            .filter(std::fs::Metadata::is_file)
            .ok_or_else(|| format!("Impossible de lire « {nom} ». Choisis un autre fichier."))?;
        if donnees.len() > PIECE_JOINTE_MAX_OCTETS {
            return Err(format!("« {nom} » dépasse 25 Mo. Choisis un fichier plus petit.").into());
        }
        let genre = genre(&nom);
        Ok(Self {
            source: matches!(genre, Genre::Image | Genre::Video)
                .then(|| ImageSource::from(chemin.clone())),
            nom: nom.into(),
            genre,
            chemin: Some(chemin),
            octets: donnees.len(),
            largeur: 0,
            hauteur: 0,
            duree_ms: 0,
        })
    }
}

/// « 18 Ko », « 2,3 Mo ».
pub fn taille(octets: u64) -> String {
    match octets {
        0..1024 => format!("{octets} o"),
        1024..1_048_576 => format!("{} Ko", octets / 1024),
        _ => format!("{:.1} Mo", octets as f64 / 1_048_576.).replace('.', ","),
    }
}

/// Réduit à la largeur disponible, sans agrandir ni déformer.
pub fn ajuster(largeur: u32, hauteur: u32, place: f32) -> (u32, u32) {
    let (l, h) =
        if largeur == 0 || hauteur == 0 { (576., 324.) } else { (largeur as f32, hauteur as f32) };
    let echelle = (place.min(576.) / l).min(324. / h).min(1.);
    ((l * echelle).round() as u32, (h * echelle).round() as u32)
}

#[derive(Clone)]
pub struct Message {
    pub id: u32,
    pub auteur: IdUtilisateur,
    pub jour: SharedString,
    pub heure: SharedString,
    pub texte: String,
    /// Analysé une fois, au premier affichage et après chaque modification.
    pub blocs: Option<Rc<[Bloc]>>,
    pub reponse_a: Option<u32>,
    pub pieces: Vec<Piece>,
    /// Icône, nombre, la mienne.
    pub reactions: Vec<(&'static str, u32, bool)>,
    pub envoi: Envoi,
    pub modifie: bool,
    pub epingle: bool,
}

impl Message {
    pub fn new(
        id: u32,
        auteur: IdUtilisateur,
        jour: impl Into<SharedString>,
        heure: impl Into<SharedString>,
        texte: &str,
    ) -> Self {
        Self {
            id,
            auteur,
            jour: jour.into(),
            heure: heure.into(),
            texte: texte.into(),
            blocs: None,
            reponse_a: None,
            pieces: Vec::new(),
            reactions: Vec::new(),
            envoi: Envoi::Recu,
            modifie: false,
            epingle: false,
        }
    }

    /// Ajoute ou retire ma réaction.
    pub fn reagir(&mut self, icone: &'static str) {
        match self.reactions.iter().position(|r| r.0 == icone) {
            None => self.reactions.push((icone, 1, true)),
            Some(i) => {
                let (_, nombre, mienne) = &mut self.reactions[i];
                *nombre = if *mienne { *nombre - 1 } else { *nombre + 1 };
                *mienne = !*mienne;
                if *nombre == 0 {
                    self.reactions.remove(i);
                }
            }
        }
    }

    /// Une ligne pour une citation, un résultat de recherche ou un message épinglé.
    pub fn extrait(&self, nom: impl Fn(IdUtilisateur) -> Option<String>) -> String {
        match (self.texte.is_empty(), self.pieces.first()) {
            // Sans les signes du Markdown, et les mentions avec leur pseudo.
            (false, _) => analyser(&self.texte, nom)
                .iter()
                .map(|bloc| match bloc {
                    Bloc::Paragraphe(t) | Bloc::Citation(t) | Bloc::Element { texte: t, .. } => {
                        t.contenu.as_str()
                    }
                    Bloc::Code(code) => code,
                })
                .collect::<Vec<_>>()
                .join(" ")
                .replace('\n', " "),
            (true, Some(p)) if p.genre == Genre::Autocollant => format!("Autocollant {}", p.nom),
            (true, Some(p)) => p.nom.to_string(),
            (true, None) => String::new(),
        }
    }

    /// Recherche sans tenir compte de la casse, dans le texte et les noms de fichiers.
    pub fn contient(&self, mot: &str) -> bool {
        let mot = mot.to_lowercase();
        self.texte.to_lowercase().contains(&mot)
            || self.pieces.iter().any(|p| p.nom.to_lowercase().contains(&mot))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Charge {
    #[default]
    Pret,
    EnCours,
    Echec,
}

/// Un salon : ses messages et ce que j'y préparais.
#[derive(Default)]
pub struct Fil {
    pub messages: Vec<Message>,
    pub charge: Charge,
    pub brouillon: String,
    /// Pièces pas encore envoyées.
    pub pieces: Vec<Piece>,
}

/// Survit au changement de salon, qui recrée la vue.
pub struct Depot {
    pub fils: HashMap<IdSalon, Fil>,
    pub gifs: Vec<Piece>,
    pub autocollants: Vec<Piece>,
    suivant: u32,
}

struct Courant(EntityId, Entity<Depot>);

impl Global for Courant {}

impl Depot {
    /// Le dépôt de cet état commun, créé avec les exemples la première fois.
    pub fn de(etat: &Entity<Etat>, cx: &mut App) -> Entity<Self> {
        if let Some(courant) = cx.try_global::<Courant>()
            && courant.0 == etat.entity_id()
        {
            return courant.1.clone();
        }
        let depot = cx.new(|_| Self {
            fils: super::exemple::fils(),
            gifs: super::exemple::gifs(),
            autocollants: super::exemple::autocollants(),
            suivant: PREMIER_ENVOI,
        });
        cx.set_global(Courant(etat.entity_id(), depot.clone()));
        depot
    }

    pub fn fil(&mut self, salon: IdSalon) -> &mut Fil {
        self.fils.entry(salon).or_default()
    }

    pub fn message(&mut self, salon: IdSalon, id: u32) -> Option<&mut Message> {
        self.fil(salon).messages.iter_mut().find(|m| m.id == id)
    }

    /// Ajoute mon message, en cours d'envoi.
    pub fn envoyer(
        &mut self,
        salon: IdSalon,
        moi: IdUtilisateur,
        texte: &str,
        reponse_a: Option<u32>,
        pieces: Vec<Piece>,
    ) -> u32 {
        self.suivant += 1;
        // Un GIF envoyé rejoint mes GIF récents.
        for piece in pieces.iter().filter(|p| p.nom.to_lowercase().ends_with(".gif")) {
            self.gifs.retain(|g| g.nom != piece.nom);
            self.gifs.insert(0, piece.clone());
        }
        let id = self.suivant;
        // shortcut: heure fixe d'exemple ; l'horodatage du serveur la remplacera.
        let mut message = Message::new(id, moi, "Aujourd'hui", "21:03", texte);
        (message.reponse_a, message.pieces, message.envoi) = (reponse_a, pieces, Envoi::EnCours);
        self.fil(salon).messages.push(message);
        id
    }

    pub fn analyser(message: &mut Message, nom: impl Fn(IdUtilisateur) -> Option<String>) {
        if message.blocs.is_none() {
            message.blocs = Some(analyser(&message.texte, nom).into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genres_tailles_et_cadres() {
        assert_eq!(genre("Photo.JPG"), Genre::Image);
        assert_eq!(genre("clip.mp4"), Genre::Video);
        assert_eq!(genre("sansextension"), Genre::Fichier);
        assert_eq!(taille(900), "900 o");
        assert_eq!(taille(18_432), "18 Ko");
        assert_eq!(taille(2_400_000), "2,3 Mo");
        assert_eq!(ajuster(1612, 907, 900.), (576, 324));
        assert_eq!(ajuster(1600, 900, 320.), (320, 180));
        assert_eq!(ajuster(160, 160, 900.), (160, 160));
        assert!(Piece::depuis("/n'existe/pas".into()).is_err());
    }

    #[test]
    fn reagir_deux_fois_ne_change_rien() {
        let mut m = Message::new(1, IdUtilisateur(1), "", "", "**Salut**\nÀ <@2>");
        m.reagir("fire");
        assert_eq!(m.reactions, [("fire", 1, true)]);
        m.reagir("fire");
        assert!(m.reactions.is_empty());
        m.reactions = vec![("fire", 4, false)];
        m.reagir("fire");
        assert_eq!(m.reactions, [("fire", 5, true)]);
        assert_eq!(m.extrait(|_| Some("Nono".into())), "Salut À \u{2009}@Nono\u{2009}");
        assert!(m.contient("à <@") && !m.contient("bonsoir"));
    }
}
