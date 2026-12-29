//! Bonshommes, décors, vue Salon et créateur.
//!
//! Le salon utilise le moteur Astra. Les calques intégrés restent disponibles
//! pour le créateur, les portraits et le repli sans adaptateur compatible.
//!
//! L'application doit enregistrer la police « OndCord Figtree »
//! (`interface::charger_polices`) pour les étiquettes de nom.

mod bouche;
mod cache;
mod debout;
mod images;
mod lueurs;
mod moteur;
mod places;
mod vue;

pub use bouche::Voix;
pub use debout::{buste, debout, profil, vignette};
pub use images::Avatars;
pub use vue::{Personne, VueSalon};

include!(concat!(env!("OUT_DIR"), "/fichiers.rs"));
