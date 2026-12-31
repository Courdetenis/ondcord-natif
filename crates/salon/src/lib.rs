//! Vue Salon, portraits et avatars, dessinés par le moteur 3D de `scene3d`.
//!
//! L'application doit enregistrer la police « OndCord Figtree »
//! (`interface::charger_polices`) pour les étiquettes de nom.

mod bouche;
mod moteur;
mod persos;
mod qualite;
mod vue;

pub use bouche::Voix;
pub use persos::{Cadrage, Fond, Portrait, image, perso};
pub use scene3d::vie::{Etat, Geste as GesteAnime};
pub use vue::{Personne, VueSalon};

include!(concat!(env!("OUT_DIR"), "/fichiers.rs"));
