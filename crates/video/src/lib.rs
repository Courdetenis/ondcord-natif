//! La vidéo d'un appel : partage d'écran avec son, webcam, réception et mesures.
//!
//! Fils : l'interface envoie des ordres, `ondcord-video` tient le salon et les réceptions,
//! `ondcord-partage` capture et encode, `ondcord-webcam` ouvre la caméra. Le salon LiveKit
//! appartient à la crate `audio` : cette crate y publie et s'y abonne, sans jamais le fermer.

mod boite;
mod calcul;
#[cfg(test)]
mod essai_voix;
#[cfg(test)]
mod essais;
#[cfg(test)]
mod factices;
mod images;
mod partage;
mod reception;
mod salon;
mod son;
mod systeme;
mod webcam;

use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use images::Images;
use livekit::options::TrackPublishOptions;
use livekit::prelude::*;
use media_api::*;
use salon::Ordre;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::Instant;
use tokio::runtime::{Handle, Runtime};
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GenreVideo {
    Partage,
    Webcam,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemandePartage {
    /// `None` quand le système montre lui-même le choix.
    pub source: Option<String>,
    /// 720, 1080 ou 1440. La largeur suit la source, au plus en 16/9.
    pub hauteur: u32,
    /// 30 ou 60.
    pub images_par_seconde: u32,
    pub debit_bits_s: u32,
    pub son: Option<ModeSon>,
    pub curseur: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignalVideo {
    /// Une autre personne montre quelque chose. Envoyé aussi pour ce qui l'était déjà à l'arrivée.
    Publiee {
        utilisateur: i64,
        genre: GenreVideo,
    },
    Retiree {
        utilisateur: i64,
        genre: GenreVideo,
    },
    /// Envoyé de nouveau si l'encodeur matériel tombe en panne et que le logiciel prend la suite.
    PartageDemarre {
        source: SourceEcran,
        encodeur: InfosEncodeur,
    },
    /// `None` : arrêt demandé ou choix annulé. Sinon la raison en français.
    PartageArrete(Option<String>),
    /// Le partage continue sans son.
    PartageSansSon(String),
    WebcamDemarree,
    WebcamArretee(Option<String>),
}

/// Ce que la page Performances affiche, sur la dernière seconde.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MesuresVideo {
    pub partage: Option<MesuresEnvoi>,
    pub webcam: Option<MesuresEnvoi>,
    /// Une ligne par vidéo regardée.
    pub receptions: Vec<MesuresReception>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MesuresEnvoi {
    pub encodeur: InfosEncodeur,
    pub largeur: u32,
    pub hauteur: u32,
    pub capturees_s: f32,
    pub envoyees_s: f32,
    /// Images que l'encodeur n'a pas eu le temps de prendre.
    pub perdues_s: f32,
    /// Durée moyenne de l'encodage d'une image.
    pub encodage_ms: f32,
    pub debit_bits_s: u64,
    /// Ce que le réseau accepte, au plus le débit demandé.
    pub debit_vise_bits_s: u64,
    /// Paquets perdus vers le serveur, de 0 à 1.
    pub pertes: f32,
    pub aller_retour_ms: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MesuresReception {
    pub utilisateur: i64,
    pub genre: GenreVideo,
    pub decodeur: String,
    pub largeur: u32,
    pub hauteur: u32,
    pub decodees_s: f32,
    /// Lues par l'interface avec [`Videos::image`].
    pub lues_s: f32,
    pub decodage_ms: f32,
    pub debit_bits_s: u64,
    /// De 0 à 1.
    pub pertes: f32,
    pub gigue_ms: f32,
    /// De la capture chez l'autre à l'image prête ici. Compare les horloges des deux machines :
    /// fausse si l'une n'est pas à l'heure, absente si l'écart est impossible.
    pub latence_ms: Option<f32>,
}

/// La vidéo d'un appel. La lâcher arrête tout, éteint la caméra et retire les pistes.
pub struct Videos {
    commun: Arc<Commun>,
    /// La lâcher termine le fil.
    ordres: mpsc::UnboundedSender<Ordre>,
}

impl Videos {
    /// Le canal se ferme quand tout est arrêté.
    pub fn new(salon: Arc<Room>) -> (Videos, UnboundedReceiver<SignalVideo>) {
        let (signaux, recus) = unbounded();
        let (ordres, suite) = mpsc::unbounded_channel();
        // Avant de lire l'état du salon : rien ne se perd entre les deux.
        let evenements = salon.subscribe();
        let commun = Arc::new(Commun {
            moi: salon.local_participant().identity().as_str().parse().ok(),
            salon,
            images: Images::default(),
            mesures: Mutex::default(),
            signaux,
        });
        // Sans moteur, le canal se ferme aussitôt.
        if let Some(moteur) = &*MOTEUR {
            moteur.spawn(salon::tenir(commun.clone(), suite, evenements));
        }
        (Videos { commun, ordres }, recus)
    }

    fn ordonner(&self, ordre: Ordre) {
        // Salon perdu : l'interface l'a appris par les signaux.
        let _ = self.ordres.send(ordre);
    }

    /// Remplace le partage en cours. La suite arrive par les signaux.
    pub fn partager(&self, demande: DemandePartage) {
        self.ordonner(Ordre::Partager(demande));
    }

    pub fn arreter_partage(&self) {
        self.ordonner(Ordre::ArreterPartage);
    }

    /// `Some(None)` : la première caméra. `None` : l'éteint.
    pub fn webcam(&self, camera: Option<Option<String>>) {
        self.ordonner(Ordre::Webcam(camera));
    }

    /// Abonnement et décodage seulement tant que c'est vrai. À appeler aussi quand la fenêtre est
    /// masquée ou revient.
    pub fn regarder(&self, utilisateur: i64, genre: GenreVideo, visible: bool) {
        self.commun.images.regarder((utilisateur, genre), visible);
        self.ordonner(Ordre::Regarder);
    }

    /// `reveil` est appelé, depuis n'importe quel fil, quand une image neuve attend. Une seule fois
    /// jusqu'à la lecture suivante.
    pub fn sur_image(&self, reveil: Box<dyn Fn() + Send + Sync>) {
        self.commun.images.sur_image(reveil.into());
    }

    /// Dernière image non lue, toujours en mémoire centrale. Son propre utilisateur rend l'aperçu
    /// local, à demander aussi avec [`Videos::regarder`].
    pub fn image(&self, utilisateur: i64, genre: GenreVideo) -> Option<ImageVideo> {
        self.commun.images.prendre((utilisateur, genre))
    }

    /// Relevées une fois par seconde tant qu'une vidéo est envoyée ou regardée.
    pub fn mesures(&self) -> MesuresVideo {
        verrou(&self.commun.mesures).clone()
    }
}

/// Gardé jusqu'à la fin du programme : le SDK y termine ses négociations après un retrait de piste.
/// Les perdre bloquerait tous les partages suivants du même appel.
static MOTEUR: LazyLock<Option<Runtime>> = LazyLock::new(|| {
    let mut moteur = tokio::runtime::Builder::new_multi_thread();
    moteur.worker_threads(1).thread_name("ondcord-video").enable_all().build().ok()
});

/// Ce que partagent les fils d'un appel.
struct Commun {
    salon: Arc<Room>,
    /// Absent si le salon n'a pas été ouvert avec un jeton d'OndCord.
    moi: Option<i64>,
    images: Images,
    mesures: Mutex<MesuresVideo>,
    signaux: UnboundedSender<SignalVideo>,
}

impl Commun {
    fn signaler(&self, signal: SignalVideo) {
        let _ = self.signaux.unbounded_send(signal);
    }

    /// Depuis un fil ordinaire. L'erreur du SDK peut citer l'adresse : elle ne sort pas d'ici.
    fn publier(
        &self,
        runtime: &Handle,
        piste: LocalTrack,
        options: TrackPublishOptions,
    ) -> Result<(), ()> {
        let participant = self.salon.local_participant();
        // Le SDK attendrait dix secondes la réponse d'un salon qu'on vient de quitter.
        let mut evenements = self.salon.subscribe();
        let quitte = async {
            while self.salon.connection_state() != ConnectionState::Disconnected {
                if evenements.recv().await.is_none() {
                    break;
                }
            }
        };
        runtime.block_on(async {
            tokio::select! {
                publiee = participant.publish_track(piste, options) => {
                    publiee.map(drop).map_err(drop)
                }
                () = quitte => Err(()),
            }
        })
    }

    /// Cherche les pistes par leur source : une reconnexion change leurs identifiants.
    fn retirer(&self, runtime: &Handle, sources: &[TrackSource]) {
        #[cfg(test)]
        factices::ralentir();
        let participant = self.salon.local_participant();
        for (sid, publication) in participant.track_publications() {
            if sources.contains(&publication.source()) {
                let _ = runtime.block_on(participant.unpublish_track(&sid));
            }
        }
    }
}

fn verrou<T>(verrou: &Mutex<T>) -> MutexGuard<'_, T> {
    verrou.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Horloge monotone de cette crate, en microsecondes, jamais nulle.
fn maintenant_us() -> i64 {
    static DEPART: LazyLock<Instant> = LazyLock::new(Instant::now);
    DEPART.elapsed().as_micros() as i64 + 1
}

pub fn choix_source() -> ChoixSource {
    systeme::capture_ecran().choix_source()
}

/// Vide quand le système montre lui-même le choix. À appeler hors du fil de l'interface.
pub fn sources() -> Resultat<Vec<SourceEcran>> {
    systeme::capture_ecran().lister()
}

/// À appeler hors du fil de l'interface.
pub fn apercu(source: &str) -> Resultat<ImageVideo> {
    systeme::capture_ecran().apercu(source)
}

/// À appeler hors du fil de l'interface.
pub fn webcams() -> Resultat<Vec<Webcam>> {
    systeme::webcam().lister()
}

/// Aperçu de la caméra hors appel. Le lâcher l'éteint.
pub struct EssaiWebcam(Arc<webcam::Essai>);

impl EssaiWebcam {
    /// Rend la main tout de suite. `None` : la première caméra. `reveil` est appelé, depuis
    /// n'importe quel fil, quand une image neuve ou une erreur attend.
    pub fn demarrer(camera: Option<String>, reveil: Box<dyn Fn() + Send + Sync>) -> Self {
        Self(webcam::Essai::lancer(camera, reveil.into()))
    }

    /// Dernière image non lue.
    pub fn image(&self) -> Option<ImageVideo> {
        self.0.images.prendre(webcam::ESSAI)
    }

    /// Raison en français : caméra absente, refusée ou débranchée. Rien ne suit.
    pub fn erreur(&self) -> Option<String> {
        verrou(&self.0.erreur).clone()
    }
}

impl Drop for EssaiWebcam {
    fn drop(&mut self) {
        self.0.boite.finir(None);
    }
}
