//! Le fil de traitement : hors du fil audio, il peut attendre une référence en retard.

use crate::apm::{ReglagesApm, Vad};
use crate::chaine::*;
use crate::mixage::{Limiteur, Rampe};
use crate::{Commun, natif};
use futures_util::FutureExt;
use livekit::webrtc::{audio_frame::AudioFrame, audio_source::native::NativeAudioSource};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// Puissance sous laquelle un son n'est pas de la parole : -60 dBFS.
const PLANCHER: f32 = 1e-6;
/// Blocs de 10 ms pendant lesquels le micro reste ouvert après la voix.
const MAINTIEN: u32 = 40;

/// Laisse passer la voix ou la touche, et rien d'autre.
pub struct Porte {
    vad: Vad,
    maintien: u32,
    gain: f32,
    limiteur: Limiteur,
}

impl Porte {
    pub fn new() -> Option<Self> {
        Some(Self { vad: Vad::new()?, maintien: 0, gain: 0.0, limiteur: Limiteur::default() })
    }

    /// Fermée, elle ne laisse que des zéros, qu'Opus n'envoie pas. Rend vrai si la personne parle et
    /// qu'on l'entend.
    pub fn passer(&mut self, bloc: &mut [i16; BLOC], commun: &Commun) -> bool {
        let puissance =
            bloc.iter().map(|x| (*x as f32 / 32768.0).powi(2)).sum::<f32>() / BLOC as f32;
        let parole = self.vad.parole(bloc) && puissance > PLANCHER;
        self.maintien = if parole { MAINTIEN } else { self.maintien.saturating_sub(1) };
        let parle = self.maintien > 0;
        let demandee = if commun.par_touche.load(Relaxed) {
            commun.touche_appuyee.load(Relaxed)
        } else {
            parle
        };
        let ouverte = demandee && !commun.micro_coupe.load(Relaxed);
        let cible = if ouverte { commun.niveau_micro.lire() } else { 0.0 };
        for (x, g) in bloc.iter_mut().zip(Rampe::vers(&mut self.gain, cible, BLOC)) {
            let mut y = [g * *x as f32 / 32768.0];
            self.limiteur.passer(&mut y);
            *x = vers_i16(y[0]);
        }
        parle && ouverte
    }
}

fn crete(bloc: impl Iterator<Item = f32>) -> f32 {
    bloc.fold(0.0, |crete, x| crete.max(x.abs()))
}

/// Tourne jusqu'à la fin de l'appel.
pub fn tourner(
    mut chaine: Chaine,
    mut porte: Porte,
    source: NativeAudioSource,
    commun: &Commun,
    reglages: &Receiver<ReglagesApm>,
) {
    natif::prioriser();
    let mut attente: Option<Instant> = None;
    while !commun.termine.load(Relaxed) {
        match reglages.try_recv() {
            Ok(reglages) => chaine.regler(reglages),
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => return,
        }
        let trop = attente.is_some_and(|a| a.elapsed() > Duration::from_millis(8));
        // Référence déjà perdue : inutile de l'attendre à chaque bloc.
        let forcer = trop || !chaine.reference_presente();
        match chaine.bloc(maintenant(), forcer) {
            // Le rappel du micro réveille ce fil.
            Etat::PasDeMicro => std::thread::park_timeout(Duration::from_millis(50)),
            Etat::AttendReference => {
                attente.get_or_insert_with(Instant::now);
                std::thread::park_timeout(Duration::from_millis(1));
            }
            Etat::Fait => {
                attente = None;
                commun.capte.monter(crete(chaine.bloc_micro.iter().copied()));
                let parle = porte.passer(&mut chaine.bloc_traite, commun);
                commun.parle.store(parle, Relaxed);
                let traite = chaine.bloc_traite.iter().map(|x| *x as f32 / 32768.0);
                commun.envoye.monter(crete(traite));
                let trame = AudioFrame {
                    data: chaine.bloc_traite.as_slice().into(),
                    sample_rate: CADENCE as u32,
                    num_channels: 1,
                    samples_per_channel: BLOC as u32,
                };
                // File de taille nulle : la trame part tout de suite, il n'y a rien à attendre.
                let _ = source.capture_frame(&trame).now_or_never();
            }
        }
    }
}
