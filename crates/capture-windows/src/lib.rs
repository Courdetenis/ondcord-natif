//! Capture d'écran, son du système, webcam et raccourcis globaux sous Windows 11.
//!
//! Les objets rendus ne s'arrêtent pas depuis leur propre `recepteur` : l'arrêt attend la fin de
//! l'appel en cours.
#![cfg(windows)]
#![allow(unsafe_code)]

mod calcul;
mod conversion;
mod ecran;
mod gpu;
mod systeme;

use media_api::CaptureEcran;

/// Écrans et fenêtres, par Windows Graphics Capture.
pub fn capture_ecran() -> Box<dyn CaptureEcran> {
    Box::<ecran::Capture>::default()
}
