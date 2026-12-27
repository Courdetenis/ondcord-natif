use serde::{Deserialize, Serialize};

macro_rules! identifiant {
    ($($(#[$doc:meta])* $nom:ident),* $(,)?) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $nom(pub i64);
    )*};
}

identifiant!(
    IdUtilisateur,
    IdServeur,
    /// Un salon texte, un salon vocal ou une conversation privée.
    IdSalon,
    /// Croissant : trier par identifiant revient à trier par date.
    IdMessage,
    IdSon,
    IdAutocollant,
    IdCategorie,
);

/// Empreinte SHA-256 du contenu, en hexadécimal. Sert aussi de nom de fichier sur le serveur.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IdFichier(pub String);

/// Millisecondes depuis le 1er janvier 1970, UTC.
pub type Horodatage = i64;
