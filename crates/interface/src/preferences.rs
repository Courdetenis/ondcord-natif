//! Réglages de cet ordinateur, gardés d'une ouverture à l'autre. Jamais de secret ici.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use gpui_kit::{
    App, Global,
    base::{ReduceMotionPreference, set_reduce_motion_preference},
};
use media_api::{OuvertureMicro, ProfilEcoute, ReductionBruit, ReglagesAudio};
use protocole::{Ambiance, Gif};
use serde::{Deserialize, Deserializer, Serialize};

use crate::{
    bureau::ACTIONS,
    ecrans::InscriptionEnCours,
    jeu::JeuVu,
    theme::{self, Mode},
};

/// Un champ ajouté plus tard prend sa valeur par défaut dans un ancien fichier.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    pub adresse: String,
    /// Tant que le parcours d'arrivée n'est pas fini.
    pub inscription: Option<InscriptionEnCours>,
    /// Nom changé avec les maquettes V6 : tout le monde repart de Réglisse une fois.
    #[serde(rename = "couleur")]
    pub ambiance: Ambiance,
    pub mode: Mode,
    /// Taille du texte et contraste : voir [`theme::LECTURE`].
    pub lecture: [f32; 2],
    /// Identifiant du périphérique ; absent : celui du système.
    pub micro: Option<String>,
    pub sortie: Option<String>,
    pub enceintes: bool,
    /// Aucune, douce, forte.
    pub bruit: usize,
    pub gain_automatique: bool,
    /// En pourcentage, comme les volumes.
    pub niveau_micro: f32,
    /// Voix, soundboard, partages.
    pub volumes: [f32; 3],
    /// Volume choisi pour une personne, par identifiant.
    pub personnes: BTreeMap<i64, f32>,
    /// Volume choisi pour le partage d'une personne. S'ajoute au volume des partages.
    pub partages: BTreeMap<i64, f32>,
    /// Absent : le choix du système.
    pub animations_reduites: Option<bool>,
    /// Le feu, la guirlande et les étoiles bougent.
    pub decors_animes: bool,
    /// Ils se figent quand une autre fenêtre est devant.
    pub decors_en_pause: bool,
    /// La pièce du salon vocal suit mon thème, jour ou nuit ; sinon elle reste de nuit.
    pub piece_suit_theme: bool,
    /// Bulles, braises, pétales et effets autour des persos.
    pub particules: bool,
    /// Train, robot, poissons.
    pub objets_animes: bool,
    /// Personnes coupées pour moi seul.
    pub muets: BTreeSet<i64>,
    /// Leur soundboard ne sonne pas chez moi.
    pub sons_coupes: BTreeSet<i64>,
    /// Identifiant de la caméra ; absent : la première.
    pub camera: Option<String>,
    pub camera_coupee: bool,
    /// Derniers choix de la fenêtre de partage : 1080p, 60 images par seconde, son du jeu.
    pub partage_haut: bool,
    pub partage_fluide: bool,
    pub partage_son: bool,
    /// Quand le partage ne peut prendre que tout le son du PC : éteint tant qu'on ne le veut pas.
    pub partage_son_pc: bool,
    pub gifs_recents: Vec<Gif>,
    /// Les derniers émojis choisis, le plus récent d'abord.
    pub emojis_recents: Vec<String>,
    /// Le micro s'ouvre avec une touche plutôt qu'à la voix.
    pub touche_parler: bool,
    /// Dans l'ordre de [`crate::bureau::ACTIONS`], avec l'écriture de GPUI : `alt-1`.
    #[serde(deserialize_with = "raccourcis_gardes")]
    pub raccourcis: [Option<String>; ACTIONS.len()],
    pub notifier_messages: bool,
    pub notifier_mentions: bool,
    pub notifier_arrivees: bool,
    /// Catégories repliées, par identifiant.
    pub replies: BTreeSet<i64>,
    /// Les salons en silence quittent la colonne.
    pub masquer_muets: bool,
    /// Les sons de l'application, puis chaque famille de [`crate::sons::FAMILLES`].
    pub sons: bool,
    pub sons_familles: [bool; 6],
    /// En pourcentage.
    pub volume_application: f32,
    /// Mes amis voient le jeu en cours.
    pub montrer_jeux: bool,
    /// Les jeux déjà vus sur ce PC. Rien de cette liste n'est envoyé, sauf le nom du jeu en cours.
    pub jeux: Vec<JeuVu>,
    /// Qui parle, par-dessus le jeu.
    pub surcouche: crate::surcouche::Reglages,
}

/// Une action ajoutée plus tard garde sa touche de départ dans un ancien fichier. Un tableau de taille
/// fixe refuserait le fichier entier.
fn raccourcis_gardes<'de, D: Deserializer<'de>>(
    lecteur: D,
) -> Result<[Option<String>; ACTIONS.len()], D::Error> {
    let gardes = Vec::<Option<String>>::deserialize(lecteur)?;
    let mut raccourcis = Preferences::default().raccourcis;
    for (place, garde) in raccourcis.iter_mut().zip(gardes) {
        *place = garde;
    }
    Ok(raccourcis)
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            adresse: String::new(),
            inscription: None,
            ambiance: Ambiance::default(),
            mode: Mode::default(),
            lecture: theme::LECTURE,
            micro: None,
            sortie: None,
            enceintes: false,
            bruit: 1,
            gain_automatique: false,
            niveau_micro: 100.,
            volumes: [100.; 3],
            personnes: BTreeMap::new(),
            partages: BTreeMap::new(),
            animations_reduites: None,
            decors_animes: true,
            // Sur un second écran, tout continue (décision d'Alexis).
            decors_en_pause: false,
            piece_suit_theme: true,
            particules: true,
            objets_animes: true,
            muets: BTreeSet::new(),
            sons_coupes: BTreeSet::new(),
            camera: None,
            camera_coupee: true,
            partage_haut: true,
            partage_fluide: true,
            partage_son: true,
            partage_son_pc: false,
            gifs_recents: Vec::new(),
            emojis_recents: Vec::new(),
            touche_parler: false,
            notifier_messages: true,
            notifier_mentions: true,
            notifier_arrivees: false,
            replies: BTreeSet::new(),
            masquer_muets: false,
            sons: true,
            sons_familles: [true; 6],
            volume_application: 70.,
            montrer_jeux: true,
            jeux: Vec::new(),
            surcouche: Default::default(),
            // Verr. maj, comme sur la maquette, n'existe pas dans les raccourcis de Windows et
            // changerait la casse à chaque phrase.
            raccourcis: [
                Some("ctrl-shift-m"),
                Some("ctrl-shift-d"),
                Some("f8"),
                Some("alt-1"),
                None,
                // La surcouche : aucune touche, pour ne gêner aucun jeu.
                None,
            ]
            .map(|t| t.map(str::to_owned)),
        }
    }
}

impl Preferences {
    pub fn audio(&self) -> ReglagesAudio {
        ReglagesAudio {
            micro: self.micro.clone(),
            sortie: self.sortie.clone(),
            profil: if self.enceintes { ProfilEcoute::Enceintes } else { ProfilEcoute::Casque },
            bruit: match self.bruit {
                0 => ReductionBruit::Aucune,
                1 => ReductionBruit::Douce,
                _ => ReductionBruit::Forte,
            },
            // Même sans touche choisie : le micro ne s'ouvre jamais à la voix sans accord.
            ouverture: if self.touche_parler {
                OuvertureMicro::Touche
            } else {
                OuvertureMicro::Voix
            },
            gain_automatique: self.gain_automatique,
            niveau_micro: self.niveau_micro / 100.,
        }
    }

    /// Volume de 0 à 2 d'une personne, coupure comprise.
    pub fn volume_de(&self, qui: i64) -> f32 {
        if self.muets.contains(&qui) {
            0.
        } else {
            self.personnes.get(&qui).copied().unwrap_or(100.) / 100.
        }
    }

    /// En pourcentage.
    pub fn volume_du_partage(&self, qui: i64) -> f32 {
        self.partages.get(&qui).copied().unwrap_or(100.)
    }
}

/// Sans chemin (photos, essais) : rien n'est écrit.
#[derive(Default)]
struct Gardees(Preferences, Option<PathBuf>);

impl Global for Gardees {}

fn lire(chemin: &Path) -> Preferences {
    // Fichier absent au premier lancement, ou abîmé : on repart des valeurs par défaut.
    fs::read(chemin).ok().and_then(|o| serde_json::from_slice(&o).ok()).unwrap_or_default()
}

/// Passe par un fichier voisin : une coupure en pleine écriture n'abîme pas l'ancien.
fn ecrire(chemin: &Path, preferences: &Preferences) -> io::Result<()> {
    if let Some(dossier) = chemin.parent() {
        fs::create_dir_all(dossier)?;
    }
    let brouillon = chemin.with_extension("tmp");
    fs::write(&brouillon, serde_json::to_vec_pretty(preferences)?)?;
    fs::rename(brouillon, chemin)
}

/// Lit le fichier et applique le thème gardé.
pub(crate) fn charger(chemin: PathBuf, cx: &mut App) {
    let preferences = lire(&chemin);
    theme::choisir(preferences.ambiance, preferences.mode, cx);
    theme::choisir_lecture(preferences.lecture, cx);
    if let Some(reduites) = preferences.animations_reduites {
        reduire_animations(reduites, cx);
    }
    cx.set_global(Gardees(preferences, Some(chemin)));
}

pub(crate) fn reduire_animations(reduites: bool, cx: &mut App) {
    let choix = match reduites {
        true => ReduceMotionPreference::Reduce,
        false => ReduceMotionPreference::Allow,
    };
    set_reduce_motion_preference(choix, cx);
}

pub(crate) fn preferences(cx: &App) -> Preferences {
    cx.try_global::<Gardees>().map(|g| g.0.clone()).unwrap_or_default()
}

/// Lus trente fois par seconde : sans copier le reste.
pub(crate) fn surcouche(cx: &App) -> crate::surcouche::Reglages {
    cx.try_global::<Gardees>().map(|g| g.0.surcouche).unwrap_or_default()
}

pub(crate) fn modifier(cx: &mut App, changer: impl FnOnce(&mut Preferences)) {
    let gardees = cx.default_global::<Gardees>();
    let avant = gardees.0.clone();
    changer(&mut gardees.0);
    if gardees.0 != avant
        && let Some(chemin) = &gardees.1
        // Quelques centaines d'octets : l'écrire ici garde l'ordre des changements.
        && let Err(erreur) = ecrire(chemin, &gardees.0)
    {
        eprintln!("réglages non enregistrés : {erreur}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un fichier de l'Alpha 0.6.1, avec ses cinq raccourcis.
    #[test]
    fn cinq_raccourcis_se_relisent_sans_rien_perdre() {
        let mut ancien = serde_json::to_value(Preferences {
            adresse: "nas.exemple.fr".into(),
            volumes: [40., 50., 60.],
            touche_parler: true,
            ..Default::default()
        })
        .unwrap();
        ancien["raccourcis"] = serde_json::json!(["f1", null, "f3", "alt-4", "f5"]);
        ancien.as_object_mut().unwrap().remove("surcouche");
        let lues: Preferences = serde_json::from_value(ancien).unwrap();
        let touches = lues.raccourcis.each_ref().map(Option::as_deref);
        assert_eq!(touches, [Some("f1"), None, Some("f3"), Some("alt-4"), Some("f5"), None]);
        assert_eq!((lues.adresse.as_str(), lues.volumes), ("nas.exemple.fr", [40., 50., 60.]));
        assert!(lues.touche_parler && lues.surcouche.active);
        // Et les six d'aujourd'hui.
        let mut six = lues.clone();
        six.raccourcis[5] = Some("f6".into());
        let texte = serde_json::to_string(&six).unwrap();
        assert_eq!(serde_json::from_str::<Preferences>(&texte).unwrap(), six);
    }

    #[test]
    fn se_garde_et_survit_a_un_fichier_abime() {
        let dossier = std::env::temp_dir().join(format!("ondcord-essai-{}", std::process::id()));
        let chemin = dossier.join("reglages.json");
        assert_eq!(lire(&chemin), Preferences::default());
        let mut p = Preferences { adresse: "nas.exemple.fr".into(), ..Default::default() };
        p.personnes.insert(3, 40.);
        p.muets.insert(4);
        ecrire(&chemin, &p).unwrap();
        assert_eq!(lire(&chemin), p);
        assert_eq!((p.volume_de(3), p.volume_de(4), p.volume_de(5)), (0.4, 0., 1.));
        fs::write(&chemin, r#"{"adresse":"ancien.fr"}"#).unwrap();
        assert_eq!(lire(&chemin).adresse, "ancien.fr");
        // Une mise à jour montre les jeux sans rien demander.
        assert!(lire(&chemin).montrer_jeux);
        assert!(lire(&chemin).surcouche.active);
        fs::write(&chemin, "{").unwrap();
        assert_eq!(lire(&chemin), Preferences::default());
        fs::remove_dir_all(dossier).unwrap();
    }
}
