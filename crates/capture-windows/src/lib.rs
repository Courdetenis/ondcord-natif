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
mod son;
mod systeme;
mod touches;

use media_api::{CaptureEcran, CaptureSonSysteme, Encodeur, RaccourcisGlobaux, Resultat};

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

/// Appui et relâchement, même quand OndCord n'est pas devant, par Raw Input.
pub fn raccourcis() -> Box<dyn RaccourcisGlobaux> {
    Box::<touches::Raccourcis>::default()
}
