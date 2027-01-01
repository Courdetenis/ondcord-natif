//! Les écrans. Un dossier par groupe, chacun avec un seul propriétaire.
//!
//! Chaque dossier expose ses vues et ses `scenes()`, photographiées par l'exemple `ecrans`.

use gpui_kit::{AnyView, Context, Entity, Window, prelude::*};

use crate::{
    application::Application,
    etat::{Ecran, Etape, Etat, Superposition},
};

pub mod accueil;
pub mod amis;
pub mod bienvenue;
pub mod createur;
pub mod discussion;
pub mod partage;
pub mod reglages;
pub mod serveurs;
pub mod soundboard;
pub mod vocal;

pub(crate) use bienvenue::{
    InscriptionEnCours, brancher_inscription, ecran_version, ranger_inscription, suite_inscription,
};

/// Un état à photographier. Les données d'exemple sont remises à neuf avant chacun.
pub struct Scene {
    /// Nom du fichier. Commence par le numéro de la maquette quand il y en a une.
    pub nom: &'static str,
    pub clair: bool,
    /// Choisit l'écran et prépare l'état commun.
    pub preparer: fn(&mut Etat, &mut Context<Etat>),
    /// Clics successifs, en points dans une fenêtre de 1440 × 900. Un x négatif : clic droit.
    pub clics: &'static [(f32, f32)],
}

pub fn scenes() -> Vec<Scene> {
    [
        accueil::scenes(),
        amis::scenes(),
        bienvenue::scenes(),
        createur::scenes(),
        discussion::scenes(),
        partage::scenes(),
        reglages::scenes(),
        serveurs::scenes(),
        soundboard::scenes(),
        vocal::scenes(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

pub(crate) fn avec_rail(ecran: Ecran) -> bool {
    !matches!(ecran, Ecran::Connexion | Ecran::Ouverture | Ecran::Bienvenue(_) | Ecran::Reglages(_))
}

/// Les amis et les réglages dessinent leur propre colonne ; un partage prend toute la place.
pub(crate) fn avec_colonne(etat: &Etat) -> bool {
    match etat.ecran {
        Ecran::Texte(_) | Ecran::Vocal(_) => true,
        Ecran::Accueil => etat.serveur(etat.serveur).is_some(),
        _ => false,
    }
}

fn createur(etape: Etape) -> bool {
    matches!(etape, Etape::Couleur | Etape::Visage | Etape::Accessoires)
}

/// Vrai si la vue de `a` sait montrer `b` sans être recréée.
pub(crate) fn meme_vue(a: Ecran, b: Ecran) -> bool {
    match (a, b) {
        (Ecran::Bienvenue(a), Ecran::Bienvenue(b)) => createur(a) == createur(b),
        (Ecran::Reglages(_), Ecran::Reglages(_)) => true,
        _ => a == b,
    }
}

pub(crate) fn vue(
    ecran: Ecran,
    etat: &Entity<Etat>,
    window: &mut Window,
    cx: &mut Context<Application>,
) -> AnyView {
    let etat = etat.clone();
    match ecran {
        Ecran::Connexion => cx.new(|cx| bienvenue::Connexion::new(etat, window, cx)).into(),
        Ecran::Ouverture | Ecran::Accueil => {
            cx.new(|cx| accueil::Accueil::new(etat, window, cx)).into()
        }
        Ecran::Bienvenue(etape) if createur(etape) => {
            cx.new(|cx| createur::Createur::new(etat, window, cx)).into()
        }
        Ecran::Bienvenue(_) => cx.new(|cx| bienvenue::Bienvenue::new(etat, window, cx)).into(),
        Ecran::Texte(salon) => {
            cx.new(|cx| discussion::Discussion::new(etat, salon, window, cx)).into()
        }
        Ecran::Vocal(salon) => cx.new(|cx| vocal::Vocal::new(etat, salon, window, cx)).into(),
        Ecran::Partage(salon, qui) => {
            cx.new(|cx| partage::Spectateur::new(etat, salon, qui, window, cx)).into()
        }
        Ecran::Amis => cx.new(|cx| amis::Amis::new(etat, window, cx)).into(),
        Ecran::Prive(avec) => cx.new(|cx| amis::Prive::new(etat, avec, window, cx)).into(),
        Ecran::Reglages(_) => cx.new(|cx| reglages::Reglages::new(etat, window, cx)).into(),
        Ecran::ReglagesServeur(serveur) => {
            cx.new(|cx| serveurs::ReglagesServeur::new(etat, serveur, window, cx)).into()
        }
    }
}

pub(crate) fn superposition(
    superposition: Superposition,
    etat: &Entity<Etat>,
    window: &mut Window,
    cx: &mut Context<Application>,
) -> AnyView {
    let etat = etat.clone();
    match superposition {
        Superposition::AllerA => cx.new(|cx| amis::AllerA::new(etat, window, cx)).into(),
        Superposition::Reception => cx.new(|cx| amis::Reception::new(etat, window, cx)).into(),
        Superposition::AjoutSon => cx.new(|cx| soundboard::AjoutSon::new(etat, window, cx)).into(),
        Superposition::AjouterJeu => {
            cx.new(|cx| reglages::AjouterJeu::new(etat, window, cx)).into()
        }
        Superposition::RenommerJeu(rang) => {
            cx.new(|cx| reglages::RenommerJeu::new(etat, rang, window, cx)).into()
        }
        Superposition::LancerPartage => {
            cx.new(|cx| partage::LancerPartage::new(etat, window, cx)).into()
        }
        Superposition::CreerServeur | Superposition::Rejoindre => {
            let rejoindre = superposition == Superposition::Rejoindre;
            cx.new(|cx| serveurs::CreerServeur::new(etat, rejoindre, window, cx)).into()
        }
        Superposition::CreerSalon
        | Superposition::CreerSalonDans(..)
        | Superposition::ModifierSalon(_) => {
            cx.new(|cx| serveurs::CreerSalon::new(etat, superposition, window, cx)).into()
        }
        Superposition::NomCategorie(id) => {
            cx.new(|cx| serveurs::NomCategorie::new(etat, id, window, cx)).into()
        }
        Superposition::Confirmer(quoi) => {
            cx.new(|cx| serveurs::Confirmation::new(etat, quoi, window, cx)).into()
        }
        Superposition::Inviter => cx.new(|cx| serveurs::Inviter::new(etat, window, cx)).into(),
        Superposition::Profil(qui) => {
            cx.new(|cx| amis::CarteProfil::new(etat, qui, window, cx)).into()
        }
        Superposition::MonStatut => cx.new(|cx| amis::MonStatut::new(etat, window, cx)).into(),
        Superposition::RefaireBonhomme => {
            cx.new(|cx| bienvenue::Refaire::new(etat, window, cx)).into()
        }
        Superposition::Connexion => cx.new(|cx| vocal::Connexion::new(etat, window, cx)).into(),
        Superposition::ChoisirPiece(salon) => {
            cx.new(|cx| vocal::ChoixPiece::new(etat, salon, window, cx)).into()
        }
    }
}
