//! Types partagés entre le client et le serveur.
//!
//! HTTP et JSON pour les actions, WebSocket pour les événements. La table des
//! routes est dans [`routes`].

mod bonhomme;
mod compte;
mod erreur;
mod evenement;
mod identifiants;
pub mod limites;
mod message;
pub mod routes;
mod serveur;
mod vocal;

pub use bonhomme::*;
pub use compte::*;
pub use erreur::*;
pub use evenement::*;
pub use identifiants::*;
pub use message::*;
pub use serveur::*;
pub use vocal::*;

/// À augmenter à chaque changement incompatible. Le serveur refuse un client d'une autre version.
pub const VERSION: u32 = 1;
