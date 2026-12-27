//! Le micro et la sortie sans appel.

use media_api::{ErreurMedia, NiveauxMicro, ReglagesAudio, Resultat};
use std::sync::Arc;

/// Essai du micro et de la sortie sans appel. Le lâcher rend les appareils.
pub struct EssaiMicro;

impl EssaiMicro {
    pub fn demarrer(_reglages: ReglagesAudio) -> Resultat<EssaiMicro> {
        Err(ErreurMedia::NonPrisEnCharge("essai du micro".into()))
    }

    pub fn niveaux(&self) -> NiveauxMicro {
        NiveauxMicro::default()
    }

    /// Rejoue les cinq dernières secondes captées.
    pub fn reecouter(&self) {}
}

/// Joue un son dans la sortie choisie, hors appel.
pub fn jouer_hors_appel(
    _sortie: Option<String>,
    _echantillons: Arc<[f32]>,
    _volume: f32,
) -> Resultat<()> {
    Err(ErreurMedia::NonPrisEnCharge("lecture hors appel".into()))
}
