//! Capture d'écran, son du système, webcam et raccourcis globaux sous Linux.
//!
//! Rien ne s'ouvre avant l'appel d'une méthode. Le reste de l'application ne voit que les contrats
//! de `media-api`.
#![cfg(target_os = "linux")]
#![allow(unsafe_code)]

mod ecran;
#[cfg(test)]
mod essais;
mod gpu;
mod identite;
mod portail;
mod pw;

use media_api::{CaptureEcran, ErreurMedia};

pub fn capture_ecran() -> Box<dyn CaptureEcran> {
    Box::new(ecran::Ecran::default())
}

/// Une [`ErreurMedia`] glissée dans la chaîne d'erreurs garde son sens.
fn erreur(e: anyhow::Error) -> ErreurMedia {
    e.downcast().unwrap_or_else(|e| ErreurMedia::Systeme(format!("{e:#}")))
}
