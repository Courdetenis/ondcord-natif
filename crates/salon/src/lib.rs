//! Vue Salon, portraits et avatars, dessinés par le moteur 3D de `scene3d`.
//!
//! # Ce qu'une interface appelle
//!
//! Les tailles sont en pixels logiques : le rendu suit l'échelle de l'écran. Les images fixes se
//! préparent en tâche de fond ; la vue qui les demande est redessinée à leur arrivée. Elles sont
//! partagées par recette et par taille, sous un plafond de mémoire. Tout élément rendu ici
//! accepte les arrondis de `div` (`.rounded_full()`, `.rounded(px(12.))`).
//!
//! - [`avatar`]`(id, recette, parle, cote)` : avatar rond, sur le fond de sa famille. `parle`
//!   vrai : la bouche bouge, 15 images par seconde au plus. `parle` vient de [`Voix`], qui prend
//!   les niveaux de 0 à 1. Personne ne parle : rien n'est redessiné.
//! - [`perso`]`(Portrait, taille)` : une image fixe. [`Portrait::tete`] (avatar, profil),
//!   [`Portrait::entier`] (carte de choix du créateur), ou les champs à la main.
//! - [`fond`]`(famille, taille)` : le fond peint d'une famille, sans perso, à mettre derrière
//!   [`VuePerso`].
//! - [`geste`]`(recette, geste, cote)` : case du menu des gestes, fond transparent.
//! - [`vignette_piece`]`(decor, nuit, taille)` : carte du choix de la pièce.
//! - [`image`]`(&Portrait, [l, h], vue, cx)` : l'image brute, en pixels réels.
//! - [`VuePerso`] : l'aperçu vivant du créateur, à créer avec `cx.new`. `set_recette`,
//!   `set_cadrage`, `niveau` (voix, 0 à 1), `joue` (un geste), `animer`. Glisser à la souris la
//!   fait tourner. 60 images par seconde fenêtre active, 30 sans le focus, aucune cachée. Fond
//!   transparent : poser [`fond`] dessous.
//! - [`VueSalon`] : la pièce en appel, voir plus bas.
//!
//! Exemple : `salon::avatar(("membre", id), recette, voix.parle, px(36.))`.
//!
//! # La pièce en appel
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
mod createur;
mod moteur;
mod persos;
mod qualite;
#[doc(hidden)]
pub mod secours;
mod vue;

pub use bouche::Voix;
pub use createur::VuePerso;
pub use persos::{
    Cadrage, Fond, Portrait, avatar, fond, geste, image, perso, tete, vignette_piece,
};
pub use scene3d::{
    vie::{Etat, Geste as GesteAnime},
    vivante::Reglages,
};
pub use vue::{Personne, VueSalon};

include!(concat!(env!("OUT_DIR"), "/fichiers.rs"));
