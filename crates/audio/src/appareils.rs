//! Ouvre le micro, la sortie et sa référence, puis les suit : appareil débranché, rebranché, choisi
//! dans les réglages, ou nouveau périphérique par défaut.

use crate::Commun;
use crate::apm::ReglagesApm;
use crate::chaine::{Entree, maintenant};
use crate::mixage::Mixage;
use crate::natif::{self, Flux, Role};
use anyhow::{Context, Result};
use media_api::ReglagesAudio;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::Thread;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

/// Périphériques demandés. `None` : celui par défaut.
pub struct Cibles {
    micro: Option<String>,
    sortie: Option<String>,
    /// Écouter tout ce que joue la sortie : inutile au casque.
    systeme_entier: bool,
}

impl From<&ReglagesAudio> for Cibles {
    fn from(r: &ReglagesAudio) -> Self {
        Self {
            micro: r.micro.clone(),
            sortie: r.sortie.clone(),
            systeme_entier: ReglagesApm::from(r).systeme_entier(),
        }
    }
}

/// Ce que transporte un rappel du système. Fermer le flux le rend à la [`Prise`], pour le rouvrir.
struct Prete<T> {
    etat: Option<T>,
    retour: Sender<T>,
}

impl<T> Drop for Prete<T> {
    fn drop(&mut self) {
        if let Some(etat) = self.etat.take() {
            let _ = self.retour.send(etat);
        }
    }
}

/// Un appareil ouvert, ou à rouvrir.
struct Prise<T> {
    role: fn(Prete<T>) -> Role,
    flux: Option<Flux>,
    cible: Option<String>,
    retour: Sender<T>,
    etats: Receiver<T>,
}

impl<T> Prise<T> {
    fn new(etat: T, role: fn(Prete<T>) -> Role) -> Self {
        let (retour, etats) = channel();
        let _ = retour.send(etat);
        Self { role, flux: None, cible: None, retour, etats }
    }

    /// Ouvre ou rouvre si besoin. Rend vrai si quelque chose a changé.
    fn suivre(&mut self, cible: Option<String>) -> Result<bool> {
        if self.cible == cible && self.flux.as_ref().is_some_and(Flux::vivant) {
            return Ok(false);
        }
        self.flux = None;
        let etat = self.etats.try_recv().context("le flux précédent n'a rien rendu")?;
        let prete = Prete { etat: Some(etat), retour: self.retour.clone() };
        self.flux = Some(natif::ouvrir((self.role)(prete), cible.clone())?);
        self.cible = cible;
        Ok(true)
    }
}

/// Tourne jusqu'à la fin de l'appel. `traitement` : le fil à réveiller quand le micro livre.
/// `absence` reçoit la raison quand le micro manque, `None` quand il revient.
pub fn tourner(
    mut cibles: Cibles,
    ordres: &Receiver<Cibles>,
    mixage: Mixage,
    entrees: [Entree; 2],
    traitement: Thread,
    commun: &Arc<Commun>,
    absence: &UnboundedSender<Option<String>>,
) {
    let [micro, reference] = entrees;
    let mut sortie = Prise::new(mixage, |mut prete: Prete<Mixage>| {
        Role::Sortie(Box::new(move |trames, ns| {
            if let Some(mixage) = &mut prete.etat {
                mixage.remplir(trames, ns);
            }
        }))
    });
    let mut reference = Prise::new(reference, |mut prete: Prete<Entree>| {
        Role::Reference(Box::new(move |trames, ns| {
            if let Some(entree) = &mut prete.etat {
                entree.deposer(trames, ns);
            }
        }))
    });
    let mut micro = Prise::new((micro, commun.clone(), traitement), |mut prete| {
        Role::Micro(Box::new(move |trames, ns| {
            if let Some((entree, commun, traitement)) = &mut prete.etat
                && !trames.is_empty()
            {
                entree.deposer(trames, ns);
                commun.dernier_micro.store(ns, Relaxed);
                traitement.unpark();
            }
        }))
    });

    let mut ouverture = Instant::now();
    let mut absent = None;
    while !commun.termine.load(Relaxed) {
        // Un échec se retente au tour suivant.
        let cible = natif::resoudre(true, &cibles.sortie);
        let _ = sortie.suivre(cible.clone());
        if cibles.systeme_entier {
            let _ = reference.suivre(cible);
        } else {
            reference.flux = None;
        }
        let etat = match micro.suivre(natif::resoudre(false, &cibles.micro)) {
            Err(erreur) if natif::refus(&erreur) => Some(MICRO_REFUSE),
            Err(_) => Some(AUCUN_MICRO),
            Ok(ouvert) => {
                if ouvert {
                    ouverture = Instant::now();
                }
                if maintenant() - commun.dernier_micro.load(Relaxed) < 1_500_000_000 {
                    None
                } else if ouverture.elapsed() < Duration::from_secs(2) {
                    absent
                } else {
                    Some(AUCUN_MICRO)
                }
            }
        };
        if etat != absent {
            absent = etat;
            let _ = absence.send(etat.map(str::to_owned));
        }
        match ordres.recv_timeout(Duration::from_secs(1)) {
            Ok(nouvelles) => cibles = nouvelles,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

const MICRO_REFUSE: &str = if cfg!(target_os = "macos") {
    "macOS n'a pas donné l'accès au micro. L'autoriser dans Réglages Système, Confidentialité et \
     sécurité, Microphone."
} else {
    "Windows refuse l'accès au micro. L'autoriser dans Paramètres, Confidentialité et sécurité, \
     Microphone."
};
const AUCUN_MICRO: &str = "Aucun micro trouvé.";
