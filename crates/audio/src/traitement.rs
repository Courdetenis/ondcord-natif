//! Le fil de traitement : hors du fil audio, il peut attendre une référence en retard.

use crate::apm::{Apm, Gain, ReglagesApm, Vad};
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
/// Bruit de fond le plus bas que l'on distingue du silence : -80 dBFS.
const FOND_MIN: f32 = 1e-8;
/// La voix dépasse le bruit de fond d'au moins 9 dB. Le détecteur de WebRTC prend un souffle pour de
/// la voix quand la réduction de bruit le fait varier.
const RELIEF: f32 = 8.0;
/// Chance de parole à partir de laquelle le réseau de neurones ouvre le micro. Un clavier, un choc ou
/// le frottement d'un casque restent loin dessous.
const CERTITUDE: f32 = 0.5;
/// Blocs de 10 ms pendant lesquels le micro reste ouvert après la voix.
const MAINTIEN: u32 = 40;
/// Ce que chaque bloc de parole y ajoute : un choc pris un instant pour de la voix se referme vite.
const ELAN: u32 = 8;

/// Blocs d'avant l'appui sur la touche que l'on peut encore envoyer : on parle souvent avant d'avoir
/// fini d'appuyer.
const AVANCE: usize = 15;
/// Blocs pendant lesquels la touche relâchée laisse finir le mot.
const RELACHE: u32 = 20;

/// Un bloc du micro, gardé le temps de savoir si la touche le voulait.
#[derive(Clone, Copy)]
struct Garde {
    bloc: [i16; BLOC],
    /// Proche du bruit de fond, ou déjà envoyé : le sauter ne s'entend pas.
    calme: bool,
    voulu: bool,
}

/// Laisse passer la voix ou la touche, et rien d'autre.
///
/// La sortie suit le micro sans retard, sauf si la parole a commencé avant l'appui. Elle part alors
/// en retard, puis se rattrape en raccourcissant les silences.
pub struct Porte {
    vad: Vad,
    maintien: u32,
    gain: f32,
    limiteur: Limiteur,
    /// Blocs que la touche laisse encore passer.
    touche: u32,
    ouverte: bool,
    /// Puissance du bruit de fond : suit les creux tout de suite, remonte de 9 dB par seconde.
    fond: f32,
    /// Puissance lissée sur 100 ms, et ses creux : le niveau moyen d'un souffle, pas son minimum.
    lissee: f32,
    souffle: f32,
    gardes: [Garde; AVANCE + 1],
    tete: usize,
    /// Blocs de retard de la sortie sur le micro.
    retard: usize,
}

impl Porte {
    pub fn new() -> Option<Self> {
        Some(Self {
            vad: Vad::new()?,
            maintien: 0,
            gain: 0.0,
            limiteur: Limiteur::default(),
            touche: 0,
            ouverte: false,
            fond: FOND_MIN,
            lissee: 0.0,
            souffle: FOND_MIN,
            gardes: [Garde { bloc: [0; BLOC], calme: true, voulu: false }; AVANCE + 1],
            tete: 0,
            retard: 0,
        })
    }

    /// Le bloc capté il y a `age` blocs.
    fn garde(&mut self, age: usize) -> &mut Garde {
        &mut self.gardes[(self.tete + AVANCE + 1 - age) % (AVANCE + 1)]
    }

    /// Fermée, elle ne laisse que des zéros, qu'Opus n'envoie pas. Rend vrai si la personne parle et
    /// qu'on l'entend. `parole` : l'avis du réseau de neurones, sinon le détecteur de WebRTC décide.
    /// `echo` : le micro n'entend que les enceintes.
    pub fn passer(
        &mut self,
        bloc: &mut [i16; BLOC],
        parole: Option<f32>,
        echo: bool,
        commun: &Commun,
    ) -> bool {
        let puissance =
            bloc.iter().map(|x| (*x as f32 / 32768.0).powi(2)).sum::<f32>() / BLOC as f32;
        let parole = parole.map_or_else(|| self.vad.parole(bloc), |p| p > CERTITUDE)
            && puissance > PLANCHER.max(RELIEF * self.souffle)
            && !echo;
        self.maintien = if parole {
            (self.maintien + ELAN).min(MAINTIEN)
        } else {
            self.maintien.saturating_sub(1)
        };
        let parle = self.maintien > 0;
        self.fond = puissance.min(self.fond * 1.02).max(FOND_MIN);
        self.lissee += 0.1 * (puissance - self.lissee);
        self.souffle = self.lissee.min(self.souffle * 1.01).max(FOND_MIN);

        let appuyee = commun.touche_appuyee.load(Relaxed);
        self.touche = if appuyee { RELACHE } else { self.touche.saturating_sub(1) };
        let par_touche = commun.par_touche.load(Relaxed);
        let coupe = commun.micro_coupe.load(Relaxed);
        let ouverte = !coupe && if par_touche { self.touche > 0 } else { parle };
        let appui = par_touche && ouverte && !self.ouverte;
        self.ouverte = ouverte;

        self.tete = (self.tete + 1) % (AVANCE + 1);
        let calme = puissance < 4.0 * self.fond;
        *self.garde(0) = Garde { bloc: *bloc, calme, voulu: ouverte };
        if appui {
            self.retard = AVANCE;
            while self.retard > 0 && self.garde(self.retard).calme {
                self.retard -= 1;
            }
            // Un bloc de plus, pour monter le son avant le premier mot et non dessus.
            self.retard = (self.retard + 1).min(AVANCE);
            (0..=self.retard).for_each(|age| self.garde(age).voulu = true);
        }
        if coupe {
            self.retard = 0;
        }

        let mut sortie = *self.garde(self.retard);
        // Envoyé une fois, un bloc ne part plus avec un appui suivant.
        self.garde(self.retard).calme |= sortie.voulu;
        if self.retard > 0 && sortie.calme && self.garde(self.retard - 1).calme {
            // Deux blocs calmes fondus en un : 10 ms de retard en moins.
            self.retard -= 1;
            let suivant = self.garde(self.retard).bloc;
            for (n, (x, y)) in sortie.bloc.iter_mut().zip(suivant).enumerate() {
                let part = n as f32 / BLOC as f32;
                *x = (*x as f32 * (1.0 - part) + y as f32 * part) as i16;
            }
        }
        if !sortie.voulu {
            self.retard = 0;
        }
        if coupe {
            // Ce qui est dit micro coupé ne partira pas avec le prochain appui.
            self.garde(0).bloc.fill(0);
        }

        let cible = if sortie.voulu { commun.niveau_micro.lire() } else { 0.0 };
        let rampe = Rampe::vers(&mut self.gain, cible, BLOC);
        for ((x, garde), g) in bloc.iter_mut().zip(sortie.bloc).zip(rampe) {
            let mut y = [g * garde as f32 / 32768.0];
            self.limiteur.passer(&mut y);
            *x = vers_i16(y[0]);
        }
        parle && sortie.voulu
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
    mut mixage: Mixage,
    commun: &Arc<Commun>,
    absence: UnboundedSender<Option<String>>,
    envoyer: impl FnMut(&[i16; BLOC]) + Send + 'static,
) -> Result<[JoinHandle<()>; 2], String> {
    let panne = |_: std::io::Error| "Le vocal ne démarre pas.".to_owned();
    let (entree_micro, micro) = file(1, CADENCE);
    let (entree_reference, systeme) = file(2, CADENCE);
    let (copie, ondcord) = file(2, CADENCE);
    mixage.copie = Some(copie);
    let (apm, cibles) = ordres.depart;
    let (Some(apm), Some(porte)) = (Apm::new(apm), Porte::new()) else {
        return Err("Le traitement de la voix ne démarre pas.".into());
    };
    let chaine = Chaine::new(apm, micro, References { systeme, ondcord });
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
    let mut gain = chaine.reglages().gain().then(Gain::new).flatten();
    while !commun.termine.load(Relaxed) {
        match reglages.try_recv() {
            Ok(reglages) => {
                chaine.regler(reglages);
                if reglages.gain() != gain.is_some() {
                    gain = reglages.gain().then(Gain::new).flatten();
                }
            }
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
                let (parole, echo) = (chaine.parole(), chaine.echo_seul());
                let parle = porte.passer(&mut chaine.bloc_traite, parole, echo, commun);
                if let Some(gain) = &mut gain {
                    gain.passer(&mut chaine.bloc_traite);
                }
                commun.parle.store(parle, Relaxed);
                let traite = chaine.bloc_traite.iter().map(|x| *x as f32 / 32768.0);
                commun.envoye.monter(crete(traite));
                envoyer(&chaine.bloc_traite);
            }
        }
    }
}
