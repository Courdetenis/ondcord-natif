//! Écrans, composants, thèmes et navigation.
//!
//! Au démarrage : [`initialiser`], avec [`Ressources`] comme source d'actifs de l'application,
//! puis [`theme::suivre_systeme`] sur la fenêtre ouverte par `gpui_kit::open_window`.

mod appel;
pub mod application;
mod branchement;
mod bureau;
#[cfg(test)]
mod clavier;
pub mod composants;
mod dates;
pub mod ecrans;
mod essai_micro;
#[cfg(test)]
mod essai_reel;
pub mod etat;
mod exemple;
#[cfg(test)]
mod faux_serveur;
mod images;
pub mod jetons;
mod jeu;
pub mod markdown;
mod photos;
mod preferences;
mod ressources;
mod sons;
mod surcouche;
pub mod theme;

pub use ressources::{Ressources, charger_polices};

use gpui_kit::App;

/// Prépare `gpui-base`, les polices et le thème. À appeler une fois, avant la première fenêtre.
pub fn initialiser(cx: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    gpui_kit::base::init(cx);
    charger_polices(cx)?;
    theme::initialiser(cx);
    composants::initialiser(cx);
    Ok(())
}
