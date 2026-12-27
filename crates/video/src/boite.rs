//! Entre un fil de capture, qui ne doit pas attendre, et le fil qui en dépend.

use crate::{maintenant_us, verrou};
use media_api::{EvenementCapture, ImageVideo};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// La raison en français, ou `None` si la personne l'a demandé.
pub type Fin = Option<String>;

/// Une seule image attend : la plus récente. Les tampons de la capture ne s'accumulent pas.
#[derive(Default)]
pub struct Boite {
    etat: Mutex<Etat>,
    reveil: Condvar,
    pub capturees: AtomicU64,
    /// Restées plus d'un intervalle sans être prises, puis remplacées.
    pub perdues: AtomicU64,
}

#[derive(Default)]
struct Etat {
    image: Option<(ImageVideo, Instant)>,
    fin: Option<Fin>,
}

impl Boite {
    /// À appeler depuis la capture. `horodatage_us` devient celui de l'arrivée, sur notre horloge.
    pub fn recevoir(&self, evenement: EvenementCapture, intervalle: Duration, fin: &str) {
        match evenement {
            EvenementCapture::Image(mut image) => {
                self.capturees.fetch_add(1, Relaxed);
                image.horodatage_us = maintenant_us();
                let ancienne = verrou(&self.etat).image.replace((image, Instant::now()));
                self.reveil.notify_one();
                if ancienne.is_some_and(|(_, arrivee)| arrivee.elapsed() > intervalle * 3 / 2) {
                    self.perdues.fetch_add(1, Relaxed);
                }
            }
            EvenementCapture::Terminee => self.finir(Some(fin.into())),
        }
    }

    /// La première raison gagne.
    pub fn finir(&self, fin: Fin) {
        verrou(&self.etat).fin.get_or_insert(fin);
        self.reveil.notify_one();
    }

    pub fn fin(&self) -> Option<Fin> {
        verrou(&self.etat).fin.clone()
    }

    /// Une image à partir de `des`, ou rien à `au_plus_tard`.
    pub fn attendre(&self, des: Instant, au_plus_tard: Instant) -> Result<Option<ImageVideo>, Fin> {
        let mut etat = verrou(&self.etat);
        loop {
            if let Some(fin) = &etat.fin {
                return Err(fin.clone());
            }
            let maintenant = Instant::now();
            if maintenant >= des && etat.image.is_some() {
                return Ok(etat.image.take().map(|(image, _)| image));
            }
            if maintenant >= au_plus_tard {
                return Ok(None);
            }
            let limite = if etat.image.is_some() { des } else { au_plus_tard };
            let attente = self.reveil.wait_timeout(etat, limite - maintenant);
            etat = attente.unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    pub fn attendre_fin(&self) -> Fin {
        let etat = self.reveil.wait_while(verrou(&self.etat), |etat| etat.fin.is_none());
        etat.unwrap_or_else(PoisonError::into_inner).fin.clone().flatten()
    }
}
