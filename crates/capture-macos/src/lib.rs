//! Capture d'écran, son du système, webcam, raccourcis globaux et notifications sous macOS 14 et
//! suivants.
//!
//! Les objets rendus ne s'arrêtent pas depuis leur propre `recepteur` : l'arrêt attend la fin de
//! l'appel en cours.
#![cfg(target_os = "macos")]
#![allow(unsafe_code)]

mod ecran;
mod encodeur;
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

pub use son::Reference;
pub use systeme::micro_autorise;

/// Écrans et fenêtres, par ScreenCaptureKit.
pub fn capture_ecran() -> Box<dyn CaptureEcran> {
    Box::<ecran::Capture>::default()
}

/// Son du Mac sans celui d'OndCord, ou d'une seule application, par ScreenCaptureKit.
pub fn capture_son() -> Box<dyn CaptureSonSysteme> {
    Box::<son::CaptureSon>::default()
}

/// Encodeur H.264 du Mac, par VideoToolbox. Lit seulement les images que [`capture_ecran`] laisse
/// dans la carte graphique.
pub fn encodeur() -> Resultat<Box<dyn Encodeur>> {
    Ok(Box::<encodeur::EncodeurMac>::default())
}

/// Webcam en NV12, par AVFoundation.
pub fn webcam() -> Box<dyn CaptureWebcam> {
    Box::<webcam::Capture>::default()
}

/// Appui et relâchement, même quand OndCord n'est pas devant. Demande l'accord « Surveillance de
/// l'entrée ».
pub fn raccourcis() -> Box<dyn RaccourcisGlobaux> {
    Box::<touches::Raccourcis>::default()
}

/// Notifications de macOS. Demande l'application complète : le programme seul n'y a pas droit.
pub fn notifications() -> Box<dyn Notifications> {
    Box::<notifications::Notifications>::default()
}

pub fn programmes() -> Box<dyn ListeProgrammes> {
    Box::<programmes::Programmes>::default()
}

/// Suit l'application de devant et pose la surcouche par-dessus. À appeler du fil principal.
pub fn surcouche() -> Box<dyn Surcouche> {
    Box::<surcouche::SurcoucheMac>::default()
}
