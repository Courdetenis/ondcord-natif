//! Le vocal : micro, anti-écho, réduction de bruit, mixage et soundboard locale.
//!
//! Chaîne maison et non `PlatformAudio` : le SDK LiveKit 0.15.0 n'y donne ni volume par personne, ni
//! niveaux, ni moyen d'ajouter la soundboard à ce qu'il joue.
//!
//! Fils : l'interface écrit dans [`Commun`], `ondcord-appel` tient le salon LiveKit,
//! `ondcord-appareils` ouvre et surveille les périphériques, `ondcord-traitement` nettoie le micro.
//! Les rappels du système ne font que remplir ou vider des files sans verrou.

#![allow(unsafe_code, reason = "liaisons avec WebRTC, PipeWire et WASAPI")]

mod apm;
mod appareils;
mod chaine;
mod decodage;
#[cfg(test)]
mod essai_appel;
mod essai_micro;
#[cfg(test)]
mod essais;
mod mixage;
mod natif;
mod salon;
mod sons_application;
mod traitement;

pub use decodage::{lire_fichier, lire_opus};
pub use essai_micro::{EssaiMicro, jouer_hors_appel};
use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use media_api::*;
use mixage::Sons;
use protocole::AccesVocal;
pub use sons_application::SonApplication;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;
use traitement::Commandes;

/// Un appel en cours. Le lâcher raccroche et rend les appareils.
pub struct Appel {
    commun: Arc<Commun>,
    commandes: Commandes,
    sons: Sons,
    partages: UnboundedSender<(i64, bool)>,
    /// Le lâcher raccroche.
    _fin: oneshot::Sender<()>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signal {
    /// Envoyé aussi au retour du réseau ou d'un micro.
    Connecte,
    Reconnexion,
    /// Avec la raison en français. Rien ne suit : les appareils sont rendus.
    Coupe(String),
    /// Aucun micro ou micro refusé : on reste dans le salon en écoute. Toujours après `Connecte`.
    SansMicro(String),
}

impl Appel {
    /// Rend la main tout de suite ; la suite arrive par les signaux.
    ///
    /// Le canal se ferme quand le salon est quitté et les appareils rendus. Fermer l'application
    /// avant laisse la personne affichée dans le salon jusqu'à ce que le serveur s'en aperçoive.
    pub fn rejoindre(
        acces: AccesVocal,
        reglages: ReglagesAudio,
    ) -> (Appel, UnboundedReceiver<Signal>) {
        let (signaux, recus) = unbounded();
        let commun = Arc::new(Commun::default());
        commun.regler(&reglages);
        let (commandes, ordres) = traitement::commandes(&reglages);
        let (sons, lecture) = mixage::sons();
        let (partages, ordres_partages) = tokio::sync::mpsc::unbounded_channel();
        let (fin, fini) = oneshot::channel();
        let depart = salon::Depart {
            acces,
            ordres,
            ordres_partages,
            lecture,
            commun: commun.clone(),
            signaux: signaux.clone(),
            fini,
        };
        let fil = std::thread::Builder::new().name("ondcord-appel".into());
        if fil.spawn(move || salon::tenir(depart)).is_err() {
            let _ = signaux.unbounded_send(Signal::Coupe("Le vocal ne démarre pas.".into()));
        }
        (Appel { commun, commandes, sons, partages, _fin: fin }, recus)
    }

    /// Présent une fois connecté, jusqu'à la fin de l'appel. `video` y publie et s'y abonne, avec
    /// `Room::subscribe`.
    ///
    /// Le salon n'abonne à rien tout seul : `set_subscribed(true)` est à demander par piste.
    /// `set_subscribed` et `publish_track` paniquent hors d'un contexte tokio. Garder cette valeur
    /// ne prolonge pas l'appel.
    pub fn salon(&self) -> Option<Arc<livekit::Room>> {
        self.commun.salon().clone()
    }

    /// Par le même mixage que les voix, donc connu de l'anti-écho. S'entend même en sourdine.
    /// `volume` : de 0 à 2.
    pub fn jouer_application(&mut self, son: SonApplication, volume: f32) {
        self.sons.jouer_application(son.echantillons(), volume);
    }

    /// Écoute ou non le son du partage de cette personne, au volume de `Canal::Partages`. Vaut
    /// aussi pour ses partages suivants, et se demande même avant la connexion.
    pub fn ecouter_partage(&self, utilisateur: i64, actif: bool) {
        // Appel déjà coupé : plus rien à écouter.
        let _ = self.partages.send((utilisateur, actif));
    }
}

impl MoteurAudio for Appel {
    fn peripheriques(&self) -> Resultat<Peripheriques> {
        peripheriques()
    }

    /// Un appareil débranché est remplacé par celui par défaut, sans erreur.
    fn regler(&mut self, reglages: ReglagesAudio) -> Resultat<()> {
        self.commun.regler(&reglages);
        self.commandes.regler(&reglages);
        Ok(())
    }

    fn couper_micro(&mut self, coupe: bool) {
        self.commun.micro_coupe.store(coupe, Relaxed);
    }

    /// N'agit que sur ce qu'on entend, soundboard comprise : le micro reste ouvert.
    fn sourdine(&mut self, active: bool) {
        self.commun.sourdine.store(active, Relaxed);
    }

    /// Ce qui est dit jusqu'à 150 ms avant l'appui part aussi ; le relâchement laisse 200 ms pour
    /// finir le mot.
    fn touche_parler(&mut self, appuyee: bool) {
        self.commun.touche_appuyee.store(appuyee, Relaxed);
    }

    fn volume(&mut self, canal: Canal, volume: f32) {
        let volume = volume.clamp(0.0, 2.0);
        match canal {
            Canal::Voix => self.commun.volume_voix.ecrire(volume),
            Canal::Soundboard => self.commun.volume_sons.ecrire(volume),
            Canal::Personne(id) => self.commun.personne(id).volume.ecrire(volume),
            Canal::Partage(id) => self.commun.personne(id).volume_partage.ecrire(volume),
            Canal::Partages => self.commun.volume_partages.ecrire(volume),
        }
    }

    fn niveaux_micro(&self) -> NiveauxMicro {
        self.commun.niveaux()
    }

    fn niveau_personne(&self, utilisateur: i64) -> f32 {
        self.commun.personnes().get(&utilisateur).map_or(0.0, |p| p.niveau.lire())
    }

    fn jouer_son(&mut self, echantillons: Arc<[f32]>) {
        self.sons.jouer(echantillons);
    }
    fn jouer_son_stereo(&mut self, echantillons: Arc<[f32]>) {
        self.sons.jouer_stereo(echantillons);
    }
}

/// Peut prendre quelques dizaines de millisecondes.
pub fn peripheriques() -> Resultat<Peripheriques> {
    natif::lister().map_err(panne)
}

fn panne(erreur: anyhow::Error) -> ErreurMedia {
    ErreurMedia::Systeme(format!("{erreur:#}"))
}

/// Un `f32` partagé sans verrou.
struct Reel(AtomicU32);

impl Reel {
    fn new(x: f32) -> Self {
        Self(AtomicU32::new(x.to_bits()))
    }
    fn lire(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    fn ecrire(&self, x: f32) {
        self.0.store(x.to_bits(), Relaxed);
    }
    /// Garde la plus grande valeur. Un seul fil écrit ; l'interface remet à zéro.
    fn monter(&self, x: f32) {
        if x > self.lire() {
            self.ecrire(x);
        }
    }
    fn vider(&self) -> f32 {
        f32::from_bits(self.0.swap(0, Relaxed))
    }
}

struct Personne {
    volume: Reel,
    volume_partage: Reel,
    niveau: Reel,
}

/// Ce que l'interface règle et lit pendant que le son tourne.
struct Commun {
    micro_coupe: AtomicBool,
    sourdine: AtomicBool,
    par_touche: AtomicBool,
    touche_appuyee: AtomicBool,
    niveau_micro: Reel,
    volume_voix: Reel,
    volume_sons: Reel,
    volume_partages: Reel,
    capte: Reel,
    envoye: Reel,
    parle: AtomicBool,
    /// Dernier instant où le micro a livré du son.
    dernier_micro: AtomicI64,
    /// L'appel s'est terminé tout seul : les autres fils s'arrêtent.
    termine: AtomicBool,
    /// Jamais pris par le fil audio.
    personnes: Mutex<HashMap<i64, Arc<Personne>>>,
    /// Jamais pris par le fil audio.
    salon: Mutex<Option<Arc<livekit::Room>>>,
}

impl Default for Commun {
    fn default() -> Self {
        Self {
            micro_coupe: AtomicBool::new(false),
            sourdine: AtomicBool::new(false),
            par_touche: AtomicBool::new(false),
            touche_appuyee: AtomicBool::new(false),
            niveau_micro: Reel::new(1.0),
            volume_voix: Reel::new(1.0),
            volume_sons: Reel::new(1.0),
            volume_partages: Reel::new(1.0),
            capte: Reel::new(0.0),
            envoye: Reel::new(0.0),
            parle: AtomicBool::new(false),
            dernier_micro: AtomicI64::new(i64::MIN / 2),
            termine: AtomicBool::new(false),
            personnes: Mutex::default(),
            salon: Mutex::default(),
        }
    }
}

impl Commun {
    fn regler(&self, reglages: &ReglagesAudio) {
        self.niveau_micro.ecrire(reglages.niveau_micro.clamp(0.0, 2.0));
        self.par_touche.store(reglages.ouverture == OuvertureMicro::Touche, Relaxed);
    }

    fn niveaux(&self) -> NiveauxMicro {
        NiveauxMicro {
            capte: self.capte.vider(),
            envoye: self.envoye.vider(),
            parle: self.parle.load(Relaxed),
        }
    }

    fn personnes(&self) -> MutexGuard<'_, HashMap<i64, Arc<Personne>>> {
        self.personnes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn salon(&self) -> MutexGuard<'_, Option<Arc<livekit::Room>>> {
        self.salon.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn personne(&self, id: i64) -> Arc<Personne> {
        let neuve = || {
            Arc::new(Personne {
                volume: Reel::new(1.0),
                volume_partage: Reel::new(1.0),
                niveau: Reel::new(0.0),
            })
        };
        self.personnes().entry(id).or_insert_with(neuve).clone()
    }
}
