//! Bonshommes, décors, vue Salon et créateur.
//!
//! Tout est prérendu : les calques de `assets/bonhommes/` sont fusionnés une
//! fois par bonhomme, gardés en cache, puis posés sur un décor. Les images
//! sont intégrées au binaire.
//!
//! L'application doit enregistrer la police « OndCord Figtree »
//! (`interface::charger_polices`) pour les étiquettes de nom.

mod bouche;
mod cache;
mod debout;
mod images;
mod lueurs;
mod places;
mod vue;

pub use bouche::Voix;
pub use debout::{buste, debout, profil, vignette};
pub use images::Avatars;
pub use vue::{Personne, VueSalon};

include!(concat!(env!("OUT_DIR"), "/fichiers.rs"));
