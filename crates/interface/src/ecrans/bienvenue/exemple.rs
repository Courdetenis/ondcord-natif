//! Données d'exemple du groupe et situations à photographier.

use gpui_kit::Context;
use protocole::Recette;

use crate::etat::{Ecran, Etape, Etat};

pub(super) const SERVEUR: &str = "ondcord.exemple.fr";
pub(super) const PSEUDO: &str = "Alexis";
pub(super) const EMAIL: &str = "alexis@exemple.fr";
/// Mot de passe d'exemple, sans valeur ailleurs que dans la démonstration.
pub(super) const MOT_DE_PASSE: &str = "exemple-demo";
pub(super) const INVITATION: (&str, &str) =
    ("Zélie t'invite dans Les Canapés", "8 membres, 4 en vocal en ce moment");

pub(super) const MICROS: [&str; 3] =
    ["Interface USB, entrée 1", "Micro de la webcam", "Micro du casque"];
pub(super) const SORTIES: [&str; 2] = ["Casque USB", "Enceintes de bureau"];
pub(super) const CAMERAS: [&str; 2] = ["Webcam HD USB, 1080p", "Caméra intégrée, 720p"];
pub(super) const CAMERA_DETECTEE: &str = "Webcam HD USB, détectée";

/// Barres jaunes de la prise d'exemple (maquette 15).
pub(super) const BARRES_LUES: usize = 78;
/// Niveaux de la prise d'exemple, de 0 à 1, relevés sur la maquette 15.
#[rustfmt::skip]
pub(super) const NIVEAUX: [f32; 112] = [
    0.04, 0.061, 0.067, 0.099, 0.147, 0.257, 0.286, 0.258, 0.229, 0.321, 0.628, 0.343,
    0.597, 0.324, 0.616, 0.54, 0.879, 0.624, 0.459, 0.56, 0.641, 0.903, 0.488, 0.517,
    0.326, 0.667, 0.374, 0.587, 0.305, 0.235, 0.292, 0.284, 0.254, 0.133, 0.083, 0.067,
    0.061, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04,
    0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04,
    0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04, 0.04,
    0.04, 0.04, 0.04, 0.058, 0.065, 0.126, 0.176, 0.244, 0.264, 0.194, 0.347, 0.32,
    0.656, 0.286, 0.417, 0.367, 0.763, 0.632, 0.762, 0.525, 0.458, 0.757, 0.614, 0.873,
    0.396, 0.38, 0.35, 0.748, 0.423, 0.469, 0.241, 0.317, 0.352, 0.259, 0.228, 0.108,
    0.108, 0.063, 0.059, 0.04,
];

/// Ce que la démonstration simule : états vides, chargements et erreurs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Situation {
    #[default]
    Normale,
    Vide,
    PseudoPris,
    InvitationExpiree,
    /// Le serveur envoie du courriel : adresse demandée, code facultatif.
    SansInvitation,
    Injoignable,
    /// Accès au micro ou à la caméra refusé, ou mot de passe faux.
    Refuse,
    /// Aucun appareil branché.
    Aucun,
    Recherche,
    Envoi,
}

/// Prépare une photo : remet les choix à zéro et montre l'écran dans la situation voulue.
pub(super) fn preparer(
    etat: &mut Etat,
    ecran: Ecran,
    situation: Situation,
    cx: &mut Context<Etat>,
) {
    cx.set_global(super::Choix { situation, ..Default::default() });
    if situation == Situation::Vide {
        let moi = etat.moi;
        etat.presents.retain(|p| p.id == moi);
    }
    // Les maquettes 15 et 16 le montrent avec le nœud de sa famille.
    let moi = etat.moi;
    if matches!(ecran, Ecran::Bienvenue(Etape::Micro | Etape::Webcam))
        && let Some(u) = etat.utilisateurs.iter_mut().find(|u| u.id == moi)
    {
        u.bonhomme.tenue = Recette::de(u.bonhomme.style).tenue;
    }
    etat.aller(ecran, cx);
}
