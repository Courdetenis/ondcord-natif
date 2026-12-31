//! Types partagés entre le client et le serveur.
//!
//! HTTP et JSON pour les actions, WebSocket pour les événements. La table des
//! routes est dans [`routes`].

pub mod ancien;
mod compte;
mod erreur;
mod evenement;
mod geste;
mod identifiants;
pub mod limites;
mod message;
mod recette;
pub mod routes;
mod serveur;
mod vocal;

pub use compte::*;
pub use erreur::*;
pub use evenement::*;
pub use geste::*;
pub use identifiants::*;
pub use message::*;
pub use recette::*;
pub use serveur::*;
pub use vocal::*;

/// À augmenter à chaque changement incompatible. Le serveur refuse un client d'une autre version.
pub const VERSION: u32 = 3;

/// En-tête HTTP qui porte [`VERSION`]. L'Alpha 0.5 ne l'envoie pas : le serveur la refuse.
pub const ENTETE_VERSION: &str = "ondcord-protocole";

/// Pas `releases/latest` : une Alpha n'y figure pas.
pub const PAGE_TELECHARGEMENT: &str = "https://github.com/Courdetenis/ondcord-natif/releases";

/// Distingue un champ absent d'un champ `null` : `None` ne change rien, `Some(None)` vide.
mod double_option {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<T: Serialize, S: Serializer>(
        valeur: &Option<Option<T>>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        valeur.as_ref().and_then(Option::as_ref).serialize(s)
    }

    pub fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Option<T>>, D::Error> {
        Option::deserialize(d).map(Some)
    }
}
