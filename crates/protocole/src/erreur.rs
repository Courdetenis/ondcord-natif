use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CodeErreur {
    /// Une donnée envoyée est refusée.
    Invalide,
    /// Pseudo ou mot de passe faux.
    IdentifiantsRefuses,
    /// Jeton absent, expiré ou révoqué.
    NonConnecte,
    Interdit,
    /// Aussi renvoyé quand la personne n'a pas le droit de savoir que la chose existe.
    Introuvable,
    PseudoPris,
    EmailPris,
    /// Code de confirmation faux ou périmé.
    ConfirmationRefusee,
    InvitationInvalide,
    TropGros,
    FormatRefuse,
    SoundboardPleine,
    SalonPlein,
    TropRapide,
    /// Fonction que ce serveur ne propose pas, par exemple les GIF sans clé.
    PasDisponible,
    VersionIncompatible,
    /// Un code ajouté par un serveur plus récent se lit comme une erreur interne.
    #[serde(other)]
    Interne,
}

impl CodeErreur {
    pub const fn statut_http(self) -> u16 {
        match self {
            Self::Invalide | Self::ConfirmationRefusee => 422,
            Self::IdentifiantsRefuses | Self::NonConnecte => 401,
            Self::Interdit => 403,
            Self::Introuvable | Self::InvitationInvalide => 404,
            Self::PseudoPris | Self::EmailPris | Self::SoundboardPleine | Self::SalonPlein => 409,
            Self::TropGros => 413,
            Self::FormatRefuse => 415,
            Self::VersionIncompatible => 426,
            Self::TropRapide => 429,
            Self::Interne => 500,
            Self::PasDisponible => 503,
        }
    }
}

/// Corps de toute réponse en échec.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[error("{message}")]
pub struct Erreur {
    pub code: CodeErreur,
    /// Phrase en français, montrable telle quelle : ce qui s'est passé et quoi faire.
    pub message: String,
}
