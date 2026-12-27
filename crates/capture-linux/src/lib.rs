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
mod nvenc;
mod nvenc_sys;
mod portail;
mod pw;

use media_api::{CaptureEcran, Encodeur, ErreurMedia, Resultat};

pub fn capture_ecran() -> Box<dyn CaptureEcran> {
    Box::new(ecran::Ecran::default())
}

/// Matériel seulement. À créer et à utiliser sur un seul fil.
pub fn encodeur() -> Resultat<Box<dyn Encodeur>> {
    match nvenc::Nvenc::nouveau() {
        Ok(e) => Ok(Box::new(e)),
        Err(e) => Err(ErreurMedia::NonPrisEnCharge(format!("NVENC : {e:#}"))),
    }
}

/// Une [`ErreurMedia`] glissée dans la chaîne d'erreurs garde son sens.
fn erreur(e: anyhow::Error) -> ErreurMedia {
    e.downcast().unwrap_or_else(|e| ErreurMedia::Systeme(format!("{e:#}")))
}
