//! Capture d'écran, son du système, webcam et raccourcis globaux sous Windows 11.
//!
//! Les objets rendus ne s'arrêtent pas depuis leur propre `recepteur` : l'arrêt attend la fin de
//! l'appel en cours.
#![cfg(windows)]
#![allow(unsafe_code)]

mod calcul;
mod conversion;
mod ecran;
mod encodeur;
mod gpu;
mod h264;
mod notifications;
mod programmes;
mod son;
mod surcouche;
mod systeme;
mod touches;
mod webcam;

use media_api::{
    CaptureEcran, CaptureSonSysteme, CaptureWebcam, Encodeur, ListeProgrammes, Notifications,
    RaccourcisGlobaux, Resultat, Surcouche,
};

/// Écrans et fenêtres, par Windows Graphics Capture.
pub fn capture_ecran() -> Box<dyn CaptureEcran> {
    Box::<ecran::Capture>::default()
}

/// Son du PC sans celui d'OndCord, ou d'une seule application, par WASAPI.
pub fn capture_son() -> Box<dyn CaptureSonSysteme> {
    Box::<son::CaptureSon>::default()
}

/// Encodeur H.264 de la carte graphique, par Media Foundation. À créer et utiliser sur un seul fil.
///
/// Lit seulement les images que [`capture_ecran`] laisse dans la carte graphique, et les met à la
/// taille demandée.
pub fn encodeur() -> Resultat<Box<dyn Encodeur>> {
    Ok(Box::new(encodeur::Encodeur::nouveau().map_err(systeme::erreur)?))
}

/// Webcam en NV12, par Media Foundation.
pub fn webcam() -> Box<dyn CaptureWebcam> {
    Box::<webcam::Capture>::default()
}

/// Appui et relâchement, même quand OndCord n'est pas devant, par Raw Input.
pub fn raccourcis() -> Box<dyn RaccourcisGlobaux> {
    Box::<touches::Raccourcis>::default()
}

/// Notifications de Windows. La première pose l'identifiant `fr.ondcord.OndCord` et le raccourci du
/// menu Démarrer s'il manque.
pub fn notifications() -> Box<dyn Notifications> {
    Box::<notifications::Notifications>::default()
}

/// Programmes ouverts, sans jamais demander le droit de lire leur mémoire.
pub fn programmes() -> Box<dyn ListeProgrammes> {
    Box::<programmes::Programmes>::default()
}

/// Suit la fenêtre de devant et pose la surcouche par-dessus, sans rien charger dans le jeu.
pub fn surcouche() -> Box<dyn Surcouche> {
    Box::<surcouche::SurcoucheWindows>::default()
}
