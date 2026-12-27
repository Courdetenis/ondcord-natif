//! La vidéo d'un appel : partage d'écran avec son, webcam, réception et mesures.
//!
//! Fils : l'interface envoie des ordres, `ondcord-video` tient le salon et les réceptions,
//! `ondcord-partage` capture et encode, `ondcord-webcam` ouvre la caméra. Le salon LiveKit
//! appartient à la crate `audio` : cette crate y publie et s'y abonne, sans jamais le fermer.

mod systeme;

use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use livekit::Room;
use media_api::*;
use std::sync::Arc;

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
pub struct Videos {}

impl Videos {
    /// Le canal se ferme quand tout est arrêté.
    pub fn new(_salon: Arc<Room>) -> (Videos, UnboundedReceiver<SignalVideo>) {
        let (_signaux, recus) = unbounded();
        (Videos {}, recus)
    }

    /// Remplace le partage en cours. La suite arrive par les signaux.
    pub fn partager(&self, _demande: DemandePartage) {}

    pub fn arreter_partage(&self) {}

    /// `Some(None)` : la première caméra. `None` : l'éteint.
    pub fn webcam(&self, _camera: Option<Option<String>>) {}

    /// Abonnement et décodage seulement tant que c'est vrai. À appeler aussi quand la fenêtre est
    /// masquée ou revient.
    pub fn regarder(&self, _utilisateur: i64, _genre: GenreVideo, _visible: bool) {}

    /// `reveil` est appelé, depuis n'importe quel fil, quand une image neuve attend. Une seule fois
    /// jusqu'à la lecture suivante.
    pub fn sur_image(&self, _reveil: Box<dyn Fn() + Send + Sync>) {}

    /// Dernière image non lue, toujours en mémoire centrale. Son propre utilisateur rend l'aperçu
    /// local, à demander aussi avec [`Videos::regarder`].
    pub fn image(&self, _utilisateur: i64, _genre: GenreVideo) -> Option<ImageVideo> {
        None
    }

    pub fn mesures(&self) -> MesuresVideo {
        MesuresVideo::default()
    }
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
pub struct EssaiWebcam {}

impl EssaiWebcam {
    /// Rend la main tout de suite. `None` : la première caméra. `reveil` est appelé, depuis
    /// n'importe quel fil, quand une image neuve ou une erreur attend.
    pub fn demarrer(_camera: Option<String>, _reveil: Box<dyn Fn() + Send + Sync>) -> Self {
        Self {}
    }

    /// Dernière image non lue.
    pub fn image(&self) -> Option<ImageVideo> {
        None
    }

    /// Raison en français : caméra absente, refusée ou débranchée. Rien ne suit.
    pub fn erreur(&self) -> Option<String> {
        None
    }
}
