//! Le fil de traitement : hors du fil audio, il peut attendre une référence en retard.

use crate::apm::{Apm, ReglagesApm, Vad};
use crate::appareils::{self, Cibles};
use crate::chaine::*;
use crate::mixage::Mixage;
use crate::mixage::{Limiteur, Rampe};
use crate::{Commun, natif};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

use media_api::ReglagesAudio;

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

/// De quoi changer les réglages pendant que le son tourne. Lâché, il arrête les deux fils.
pub struct Commandes {
    apm: Sender<ReglagesApm>,
    cibles: Sender<Cibles>,
}

/// L'autre bout, avec les réglages de départ.
pub struct Ordres {
    depart: (ReglagesApm, Cibles),
    apm: Receiver<ReglagesApm>,
    cibles: Receiver<Cibles>,
}

pub fn commandes(reglages: &ReglagesAudio) -> (Commandes, Ordres) {
    let ((apm, ordres_apm), (cibles, ordres_cibles)) = (channel(), channel());
    let depart = (reglages.into(), reglages.into());
    (Commandes { apm, cibles }, Ordres { depart, apm: ordres_apm, cibles: ordres_cibles })
}

impl Commandes {
    pub fn regler(&self, reglages: &ReglagesAudio) {
        // Fils déjà arrêtés : plus rien à régler.
        let _ = self.apm.send(reglages.into());
        let _ = self.cibles.send(reglages.into());
    }
}

/// Lance le fil du traitement et celui des appareils. Ils s'arrêtent quand `commun.termine` devient
/// vrai. `envoyer` reçoit la voix nettoyée ; `absence`, la raison quand le micro manque.
pub fn lancer(
    ordres: Ordres,
    mixage: Mixage,
    commun: &Arc<Commun>,
    absence: UnboundedSender<Option<String>>,
    envoyer: impl FnMut(&[i16; BLOC]) + Send + 'static,
) -> Result<[JoinHandle<()>; 2], String> {
    let panne = |_: std::io::Error| "Le vocal ne démarre pas.".to_owned();
    let (entree_micro, micro) = file(1, CADENCE);
    let (entree_reference, reference) = file(2, CADENCE);
    let (apm, cibles) = ordres.depart;
    let (Some(apm), Some(porte)) = (Apm::new(apm), Porte::new()) else {
        return Err("Le traitement de la voix ne démarre pas.".into());
    };
    let chaine = Chaine::new(apm, micro, reference);
    let nommer = |nom: &str| std::thread::Builder::new().name(nom.into());
    let traitement = nommer("ondcord-traitement")
        .spawn({
            let commun = commun.clone();
            move || tourner(chaine, porte, envoyer, &commun, &ordres.apm)
        })
        .map_err(panne)?;
    let appareils = nommer("ondcord-appareils").spawn({
        let (commun, reveil) = (commun.clone(), traitement.thread().clone());
        let entrees = [entree_micro, entree_reference];
        move || {
            appareils::tourner(cibles, &ordres.cibles, mixage, entrees, reveil, &commun, &absence)
        }
    });
    let appareils = appareils.map_err(|erreur| {
        commun.termine.store(true, Relaxed);
        panne(erreur)
    })?;
    Ok([appareils, traitement])
}

/// Tourne jusqu'à la fin de l'appel.
fn tourner(
    mut chaine: Chaine,
    mut porte: Porte,
    mut envoyer: impl FnMut(&[i16; BLOC]),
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
                envoyer(&chaine.bloc_traite);
            }
        }
    }
}
