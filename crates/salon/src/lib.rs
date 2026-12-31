//! Vue Salon, portraits et avatars, dessinés par le moteur 3D de `scene3d`.
//!
//! `VueSalon`, à appeler librement à chaque rendu : rien ne se passe si rien ne change.
//! - `set_decor(decor, nuit, cx)` : la pièce, de jour ou de nuit. Dans une autre pièce, tout le
//!   monde arrive ; du jour à la nuit, personne ne bouge.
//! - `set_personnes(liste, cx)` : qui est là. Les nouveaux tombent du plafond, les partants
//!   disparaissent dans un nuage.
//! - `niveau(id, 0..1, cx)` et `geste(Some(id) ou None pour tous, geste, cx)`.
//! - `regler(Reglages { particules, objets, reduites }, cx)` : « Particules » et « Objets animés »
//!   de la maquette 53, et les animations réduites. Tout s'applique en direct.
//! - `animer(oui, cx)` : la boucle elle-même, à couper seulement quand la vue ne se voit pas.
//!
//! L'application doit enregistrer la police « OndCord Figtree »
//! (`interface::charger_polices`) pour les étiquettes de nom.

mod bouche;
mod moteur;
mod persos;
mod vue;

pub use bouche::Voix;
pub use persos::{Cadrage, Fond, Portrait, image, perso};
pub use scene3d::{
    vie::{Etat, Geste as GesteAnime},
    vivante::Reglages,
};
pub use vue::{Personne, VueSalon};

include!(concat!(env!("OUT_DIR"), "/fichiers.rs"));
