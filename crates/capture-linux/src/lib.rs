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
mod h264;
mod identite;
mod notifications;
mod nvenc;
mod nvenc_sys;
mod portail;
mod programmes;
mod pw;
mod raccourcis;
mod son;
mod surcouche;
mod va_sys;
mod vaapi;
mod webcam;

use media_api::{
    CaptureEcran, CaptureSonSysteme, CaptureWebcam, Encodeur, ErreurMedia, ListeProgrammes,
    Notifications, RaccourcisGlobaux, Resultat, Surcouche,
};

/// À appeler au démarrage, avant tout autre fil. Chaque fil garde sinon sa propre réserve de mémoire :
/// regarder un partage montait de 146 à 241 Mo en dix minutes, contre 131 Mo avec deux réserves.
#[cfg(target_env = "gnu")]
pub fn limiter_memoire() {
    // SAFETY: `mallopt` n'a pas de condition d'emploi ; un refus laisse le réglage d'origine.
    unsafe { libc::mallopt(libc::M_ARENA_MAX, 2) };
}

pub fn capture_ecran() -> Box<dyn CaptureEcran> {
    Box::new(ecran::Ecran::default())
}

pub fn capture_son() -> Box<dyn CaptureSonSysteme> {
    Box::new(son::Son::default())
}

/// Matériel seulement. À créer et à utiliser sur un seul fil.
pub fn encodeur() -> Resultat<Box<dyn Encodeur>> {
    let nvidia = match nvenc::Nvenc::nouveau() {
        Ok(e) => return Ok(Box::new(e)),
        Err(e) => e,
    };
    match vaapi::Vaapi::nouveau() {
        Ok(e) => Ok(Box::new(e)),
        Err(e) => Err(ErreurMedia::NonPrisEnCharge(format!("NVENC : {nvidia:#} ; VAAPI : {e:#}"))),
    }
}

pub fn webcam() -> Box<dyn CaptureWebcam> {
    Box::new(webcam::Cameras::default())
}

pub fn raccourcis() -> Box<dyn RaccourcisGlobaux> {
    Box::new(raccourcis::Raccourcis::default())
}

pub fn notifications() -> Box<dyn Notifications> {
    Box::new(notifications::Bulles::default())
}

pub fn programmes() -> Box<dyn ListeProgrammes> {
    Box::new(programmes::Programmes::default())
}

/// Suit la fenêtre de devant et pose la surcouche par-dessus, sans rien charger dans le jeu.
pub fn surcouche() -> Box<dyn Surcouche> {
    Box::new(surcouche::SurcoucheLinux::default())
}

/// Une [`ErreurMedia`] glissée dans la chaîne d'erreurs garde son sens.
fn erreur(e: anyhow::Error) -> ErreurMedia {
    e.downcast().unwrap_or_else(|e| ErreurMedia::Systeme(format!("{e:#}")))
}
