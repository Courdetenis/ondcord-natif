//! Contrats entre l'interface et le code propre à chaque système.
//!
//! Aucune dépendance à GPUI, à LiveKit ni à un système. [`factice`] contient une implémentation
//! de chaque contrat, pour avancer sans le vrai média.

mod audio;
mod bureau;
pub mod factice;
mod image;
mod surcouche;
mod video;

pub use audio::*;
pub use bureau::*;
pub use image::*;
pub use surcouche::*;
pub use video::*;

pub type Resultat<T> = Result<T, ErreurMedia>;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErreurMedia {
    /// La personne a fermé la fenêtre de choix du système. Ce n'est pas une panne.
    #[error("annulé")]
    Annule,
    #[error("accès refusé par le système")]
    Refuse,
    #[error("périphérique ou source introuvable")]
    Introuvable,
    /// Le système ou le matériel ne sait pas le faire. Proposer le repli.
    #[error("non pris en charge : {0}")]
    NonPrisEnCharge(String),
    #[error("{0}")]
    Systeme(String),
}
