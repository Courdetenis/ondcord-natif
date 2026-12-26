//! Prototype de la phase 1 : partager un écran ou un jeu sous Windows 11 en 1080p60, encodé par la
//! carte graphique, avec le son du PC. Voir LISEZ-MOI.md.
#![allow(unsafe_code)]
// Hors Windows, il ne reste que les calculs et leurs tests.
#![cfg_attr(not(windows), allow(dead_code))]

mod calcul;
mod h264;

#[cfg(windows)]
mod commandes;
#[cfg(windows)]
mod conversion;
#[cfg(windows)]
mod diagnostic;
#[cfg(windows)]
mod encodeur;
#[cfg(windows)]
mod gpu;
#[cfg(windows)]
mod journal;
#[cfg(windows)]
mod partage;
#[cfg(windows)]
mod publication;
#[cfg(windows)]
mod son;
#[cfg(windows)]
mod source;
#[cfg(windows)]
mod touches;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    commandes::lancer()
}

#[cfg(not(windows))]
fn main() {
    println!("Ce prototype ne fonctionne que sous Windows.");
}
