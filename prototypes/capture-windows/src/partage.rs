//! De la capture à l'envoi : un fil convertit, encode et distribue les images.

use crate::{
    calcul::{Cadence, LimiteCles, nouveau_debit},
    conversion::Convertisseur,
    encodeur::{Encodeur, ImageH264, Reglages},
    gpu::Gpu,
    journal::{Mesures, ajouter, horloge},
    note,
    source::Image,
};
use anyhow::{Context, Result, anyhow, bail};
use std::{
    fs::File,
    io::Write,
    sync::{
        Arc, PoisonError,
        atomic::Ordering::Relaxed,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub enum Message {
    Image(Image),
    /// Fenêtre fermée ou écran débranché.
    FinSource,
    /// Demande du programme.
    Arret,
    /// L'encodeur accepte une image de plus.
    Besoin,
    /// L'encodeur a une image à rendre.
    Sortie,
    /// L'encodeur a tout rendu.
    Vide,
    Panne(windows::core::Error),
}

/// Destination des images encodées.
pub trait Sortie: Send {
    fn recevoir(&mut self, image: &ImageH264) -> Result<()>;
    /// Une image clé est nécessaire.
    fn cle_demandee(&mut self) -> bool {
        false
    }
    /// Débit souhaité, en bits par seconde.
    fn debit_demande(&mut self) -> Option<u64> {
        None
    }
}

pub struct Fichier(pub File);

impl Sortie for Fichier {
    fn recevoir(&mut self, image: &ImageH264) -> Result<()> {
        self.0.write_all(&image.donnees).context("écriture du fichier H.264")
    }
}

/// Sans mouvement, Windows n'envoie plus d'image. La dernière repart 4 fois par seconde : le SDK ne
/// transmet les demandes d'images clés que quand une image passe, et un nouvel arrivant resterait
/// devant un écran vide.
const REPETITION: i64 = 2_500_000;

pub struct Chaine {
    envoi: Sender<Message>,
    fil: Option<JoinHandle<Result<()>>>,
}

impl Chaine {
    /// Rend la main une fois l'encodeur prêt.
    pub fn lancer(
        gpu: &Gpu,
        reglages: Reglages,
        sorties: Vec<Box<dyn Sortie>>,
        mesures: Arc<Mesures>,
    ) -> Result<Self> {
        let (envoi, reception) = mpsc::channel();
        let (pret, attente) = mpsc::channel();
        let (gpu, envoi_encodeur) = (gpu.clone(), envoi.clone());
        // Les objets de Media Foundation naissent et meurent sur ce fil.
        let fil = thread::spawn(move || {
            let depart = (|| {
                let gestionnaire = gpu.gestionnaire()?;
                let encodeur =
                    Encodeur::nouveau(gpu.luid, &gestionnaire, reglages, &envoi_encodeur)?;
                let convertisseur = Convertisseur::nouveau(
                    &gpu,
                    &gestionnaire,
                    &encodeur.format,
                    (reglages.largeur, reglages.hauteur),
                    reglages.images_par_seconde,
                )?;
                anyhow::Ok((encodeur, convertisseur))
            })();
            match depart {
                Ok((encodeur, convertisseur)) => {
                    let _ = pret.send(Ok(encodeur.nom.clone()));
                    let mut boucle = Boucle {
                        encodeur,
                        convertisseur,
                        sorties,
                        mesures,
                        credits: 0,
                        derniere: None,
                        neuve: false,
                        cadence: Cadence::new(reglages.images_par_seconde),
                        debit_max: reglages.debit,
                        cle: true,
                        limite: LimiteCles::new(),
                        dernier_envoi: 0,
                        dernier_instant: 0,
                    };
                    let fin = boucle.tourner(&reception);
                    if fin.is_err() {
                        note!("Carte graphique après l'erreur : {}", gpu.etat());
                    }
                    fin
                }
                Err(e) => {
                    let _ = pret.send(Err(e));
                    Ok(())
                }
            }
        });
        let nom = attente.recv().context("le fil d'encodage s'est arrêté")??;
        note!("Encodeur : {nom}");
        note!(
            "Sortie : {} x {} à {} images par seconde, {:.1} Mb/s",
            reglages.largeur,
            reglages.hauteur,
            reglages.images_par_seconde,
            f64::from(reglages.debit) / 1e6
        );
        Ok(Self { envoi, fil: Some(fil) })
    }

    /// Pour les sources.
    pub fn envoi(&self) -> Sender<Message> {
        self.envoi.clone()
    }

    /// La source est partie, ou une erreur est survenue : voir [`Self::terminer`].
    pub fn finie(&self) -> bool {
        self.fil.as_ref().is_none_or(JoinHandle::is_finished)
    }

    pub fn terminer(mut self) -> Result<()> {
        self.arreter()
    }

    fn arreter(&mut self) -> Result<()> {
        let _ = self.envoi.send(Message::Arret);
        let Some(fil) = self.fil.take() else { return Ok(()) };
        fil.join().map_err(|_| anyhow!("le fil d'encodage a paniqué"))?
    }
}

impl Drop for Chaine {
    /// Libère l'encodeur même quand la source n'a pas démarré.
    fn drop(&mut self) {
        let _ = self.arreter();
    }
}

struct Boucle {
    encodeur: Encodeur,
    convertisseur: Convertisseur,
    sorties: Vec<Box<dyn Sortie>>,
    mesures: Arc<Mesures>,
    /// Images que l'encodeur accepte tout de suite.
    credits: u32,
    /// Gardée après l'encodage, pour pouvoir la renvoyer.
    derniere: Option<Image>,
    neuve: bool,
    cadence: Cadence,
    debit_max: u32,
    cle: bool,
    limite: LimiteCles,
    dernier_envoi: i64,
    dernier_instant: i64,
}

impl Boucle {
    fn tourner(&mut self, reception: &Receiver<Message>) -> Result<()> {
        loop {
            let attente = (self.echeance() - horloge()).clamp(0, 1_000_000) as u64;
            let mut message = match reception.recv_timeout(Duration::from_nanos(attente * 100)) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            while let Some(m) = message {
                match m {
                    Message::Image(image) => self.arrivee(image),
                    Message::Besoin => self.credits += 1,
                    Message::Sortie => self.distribuer()?,
                    Message::Vide => {}
                    Message::FinSource => {
                        note!("La source a disparu");
                        return self.vider(reception);
                    }
                    Message::Arret => return self.vider(reception),
                    Message::Panne(e) => return Err(e).context("événement de l'encodeur"),
                }
                message = reception.try_recv().ok();
            }
            if self.credits > 0 && self.derniere.is_some() && horloge() >= self.echeance() {
                self.encoder()?;
            }
        }
        Ok(())
    }

    /// Prochain moment où il peut y avoir une image à encoder.
    fn echeance(&self) -> i64 {
        if self.credits == 0 || self.derniere.is_none() {
            i64::MAX
        } else if self.neuve {
            self.cadence.echeance()
        } else {
            self.dernier_envoi + REPETITION
        }
    }

    fn arrivee(&mut self, image: Image) {
        if self.neuve {
            // L'image remplacée n'est jamais partie : à cause de l'encodeur, ou de la cadence.
            let en_retard = horloge() >= self.cadence.echeance();
            ajouter(if en_retard { &self.mesures.perdues } else { &self.mesures.ecartees }, 1);
        }
        self.derniere = Some(image);
        self.neuve = true;
    }

    fn encoder(&mut self) -> Result<()> {
        for sortie in &mut self.sorties {
            if sortie.cle_demandee() && self.limite.accorder(horloge()) {
                ajouter(&self.mesures.cles_demandees, 1);
                self.cle = true;
            }
            if let Some(debit) = sortie.debit_demande()
                && let Some(debit) = nouveau_debit(debit, self.encodeur.debit(), self.debit_max)
                && let Err(e) = self.encodeur.changer_debit(debit)
            {
                note!("Changement de débit refusé : {e}");
            }
        }
        self.mesures.debit_vise.store(self.encodeur.debit().into(), Relaxed);

        let Some(image) = &self.derniere else { return Ok(()) };
        let maintenant = horloge();
        let instant = if self.neuve { image.instant } else { maintenant };
        // L'encodeur et le SDK veulent des temps strictement croissants.
        let instant = instant.max(self.dernier_instant + 1);
        let Some(echantillon) = self.convertisseur.convertir(image)? else {
            ajouter(&self.mesures.perdues, 1);
            self.neuve = false;
            self.dernier_envoi = maintenant;
            return Ok(());
        };
        self.encodeur.soumettre(&echantillon, instant, std::mem::take(&mut self.cle))?;
        self.credits -= 1;
        if self.neuve {
            self.cadence.emise(maintenant);
        } else {
            ajouter(&self.mesures.repetees, 1);
        }
        self.neuve = false;
        self.dernier_envoi = maintenant;
        self.dernier_instant = instant;
        Ok(())
    }

    fn distribuer(&mut self) -> Result<()> {
        let Some(image) = self.encodeur.recuperer()? else { return Ok(()) };
        let m = &self.mesures;
        ajouter(&m.encodees, 1);
        ajouter(&m.octets, image.donnees.len() as u64);
        ajouter(&m.cles, image.analyse.cle.into());
        m.temps
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(image.duree_encodage.as_micros() as u32);
        self.sorties.iter_mut().try_for_each(|s| s.recevoir(&image))
    }

    /// Récupère les dernières images avant l'arrêt.
    fn vider(&mut self, reception: &Receiver<Message>) -> Result<()> {
        self.derniere = None;
        self.encodeur.vider()?;
        let limite = Instant::now() + Duration::from_secs(2);
        loop {
            match reception.recv_timeout(limite.saturating_duration_since(Instant::now())) {
                Ok(Message::Sortie) => self.distribuer()?,
                Ok(Message::Vide) => return Ok(()),
                Ok(Message::Panne(e)) => return Err(e).context("événement de l'encodeur"),
                Ok(_) => {}
                Err(_) => bail!("l'encodeur ne rend pas ses dernières images en 2 s"),
            }
        }
    }
}
