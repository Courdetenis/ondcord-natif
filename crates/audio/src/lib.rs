//! Le vocal : micro, anti-écho, réduction de bruit, mixage et soundboard locale.

use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use media_api::*;
use protocole::AccesVocal;
use std::sync::Arc;

/// Un appel en cours. Le lâcher raccroche et rend les appareils.
pub struct Appel {
    _signaux: UnboundedSender<Signal>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signal {
    Connecte,
    Reconnexion,
    /// Avec la raison en français.
    Coupe(String),
    /// Aucun micro ou micro refusé : on reste dans le salon en écoute.
    SansMicro(String),
}

impl Appel {
    /// Rend la main tout de suite ; la suite arrive par les signaux.
    pub fn rejoindre(
        _acces: AccesVocal,
        _reglages: ReglagesAudio,
    ) -> (Appel, UnboundedReceiver<Signal>) {
        let (signaux, recus) = unbounded();
        let _ = signaux.unbounded_send(Signal::Coupe("Le vocal n'est pas encore branché.".into()));
        (Appel { _signaux: signaux }, recus)
    }
}

impl MoteurAudio for Appel {
    fn peripheriques(&self) -> Resultat<Peripheriques> {
        peripheriques()
    }

    fn regler(&mut self, _reglages: ReglagesAudio) -> Resultat<()> {
        Ok(())
    }

    fn couper_micro(&mut self, _coupe: bool) {}

    fn sourdine(&mut self, _active: bool) {}

    fn touche_parler(&mut self, _appuyee: bool) {}

    fn volume(&mut self, _canal: Canal, _volume: f32) {}

    fn niveaux_micro(&self) -> NiveauxMicro {
        NiveauxMicro::default()
    }

    fn niveau_personne(&self, _utilisateur: i64) -> f32 {
        0.0
    }

    fn jouer_son(&mut self, _echantillons: Arc<[f32]>) {}
}

pub fn peripheriques() -> Resultat<Peripheriques> {
    Ok(Peripheriques::default())
}
