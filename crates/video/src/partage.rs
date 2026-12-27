//! Le partage d'écran émis : capture, encodage et envoi, sur le fil `ondcord-partage`.

use crate::boite::{Boite, Fin};
use crate::calcul::{Cadence, nouveau_debit, taille_sortie};
use crate::son::{self, Son};
use crate::{Commun, DemandePartage, GenreVideo, SignalVideo, maintenant_us, systeme, verrou};
use livekit::options::{AudioEncoding, FrameMetadataFeatures, TrackPublishOptions, VideoCodec};
use livekit::options::{VideoEncoderBackend, VideoEncoding};
use livekit::prelude::*;
use livekit::webrtc::{
    audio_source::RtcAudioSource,
    video_frame::{
        EncodedFrameType, EncodedVideoCodec, EncodedVideoFrame, FrameMetadata, NV12Buffer,
        VideoFrame, VideoRotation,
    },
    video_source::{RtcVideoSource, VideoResolution, native::NativeVideoSource},
};
use media_api::*;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::runtime::Handle;

/// Écran immobile : la dernière image repart à cette cadence. WebRTC ne transmet une demande
/// d'image clé que quand une image lui arrive ; sans cela, un nouveau spectateur ne verrait rien.
const REPETITION: Duration = Duration::from_millis(200);
/// Entre deux regards sur les demandes d'image clé quand l'écran est immobile.
const REGARD: Duration = Duration::from_millis(50);
/// Au plus une image clé demandée par intervalle : sur un réseau encombré, WebRTC en redemande une à
/// chaque image, et répondre à toutes entretiendrait l'encombrement.
const ECART_CLES: Duration = Duration::from_millis(500);
/// Une fenêtre en cours de redimensionnement garde l'ancienne taille d'encodage jusque-là.
const TAILLE_STABLE: Duration = Duration::from_millis(250);
/// Aperçu de son propre partage quand les images restent dans la carte graphique.
const APERCU: Duration = Duration::from_millis(500);
/// Deux délimiteurs H.264, ajoutés à la fin de chaque image envoyée. Le décodeur NVIDIA du SDK
/// n'indique pas à NVDEC où finit une image : sans eux, il attend la suivante, soit une image de
/// retard, et 200 ms quand l'écran est immobile. Un seul ne suffit pas : NVDEC ne lit une unité que
/// quand la suivante commence. Les autres décodeurs les ignorent.
const FIN_IMAGE: [u8; 12] = [0, 0, 0, 1, 0x09, 0xF0, 0, 0, 0, 1, 0x09, 0xF0];

/// Au-delà, l'encodeur matériel est déclaré en panne.
const MUETTES_MAX: u32 = 30;

const SOURCE_FINIE: &str = "La fenêtre ou l'écran partagé a disparu, ou le système a arrêté le \
                            partage.";

/// Lu par les mesures.
#[derive(Default)]
pub struct Compteurs {
    pub encodees: AtomicU64,
    pub encodage_us: AtomicU64,
    pub largeur: AtomicU32,
    pub hauteur: AtomicU32,
    pub encodeur: Mutex<Option<InfosEncodeur>>,
}

/// Un seul partage à la fois : le suivant attend que le précédent ait rendu la capture.
static ECRAN: Mutex<()> = Mutex::new(());

pub fn tourner(
    commun: &Commun,
    runtime: &Handle,
    demande: DemandePartage,
    boite: &Arc<Boite>,
    compteurs: &Compteurs,
) {
    let _seul = verrou(&ECRAN);
    // Le SDK lance des tâches tokio dans des fonctions ordinaires.
    let _contexte = runtime.enter();
    let fin = match boite.fin() {
        Some(fin) => fin,
        None => tenir(commun, runtime, demande, boite, compteurs),
    };
    commun.signaler(SignalVideo::PartageArrete(fin));
}

enum Arret {
    Fin(Fin),
    /// L'encodeur matériel ne suit plus : l'encodage logiciel prend la suite.
    Panne,
}

impl From<Fin> for Arret {
    fn from(fin: Fin) -> Self {
        Self::Fin(fin)
    }
}

fn tenir(
    commun: &Commun,
    runtime: &Handle,
    mut demande: DemandePartage,
    boite: &Arc<Boite>,
    compteurs: &Compteurs,
) -> Fin {
    let mut capture = systeme::capture_ecran();
    let mut encodeur = systeme::encodeur().ok();
    let max = ((demande.hauteur * 16 / 9) & !1, demande.hauteur & !1);
    let intervalle = Duration::from_secs(1) / demande.images_par_seconde.max(1);
    loop {
        let materiel = encodeur.is_some();
        let reglages = ReglagesCapture {
            source: demande.source.clone(),
            largeur_max: max.0,
            hauteur_max: max.1,
            images_par_seconde: demande.images_par_seconde,
            curseur: demande.curseur,
            en_memoire: !materiel,
        };
        let recepteur = {
            let boite = boite.clone();
            Box::new(move |evenement| boite.recevoir(evenement, intervalle, SOURCE_FINIE))
        };
        let choisie = match capture.demarrer(reglages, recepteur) {
            Ok(choisie) => choisie,
            Err(
                erreur @ (ErreurMedia::Annule | ErreurMedia::Refuse | ErreurMedia::Introuvable),
            ) => return expliquer(erreur),
            // La capture sans carte graphique marche peut-être.
            Err(_) if materiel => {
                encodeur = None;
                continue;
            }
            Err(erreur) => return expliquer(erreur),
        };
        // Le repli reprend la même source, sans la redemander à la personne.
        demande.source = Some(choisie.id.clone());
        let mut envoi = Envoi {
            commun,
            runtime,
            demande: &demande,
            boite,
            compteurs,
            capture: capture.as_ref(),
            choisie,
            max,
            encodeur: encodeur.take(),
            source: None,
            taille: (0, 0),
            taille_vue: ((0, 0), Instant::now()),
            debit: demande.debit_bits_s,
            cle: false,
            derniere_cle: None,
            apercu: Some(Instant::now()),
            muettes: 0,
            dernier_us: 0,
            son: None,
        };
        let arret = envoi.tourner();
        if envoi.encodeur.is_none()
            && let Some(source) = &envoi.source
        {
            alleger(source);
        }
        drop(envoi);
        capture.arreter();
        commun.retirer(runtime, &[TrackSource::Screenshare, TrackSource::ScreenshareAudio]);
        match arret {
            Arret::Fin(fin) => return fin,
            Arret::Panne => {}
        }
    }
}

fn expliquer(erreur: ErreurMedia) -> Fin {
    Some(match erreur {
        ErreurMedia::Annule => return None,
        ErreurMedia::Refuse => "Le système a refusé l'accès à l'écran.".into(),
        ErreurMedia::Introuvable => "Cette fenêtre ou cet écran n'existe plus.".into(),
        erreur => format!("Le partage ne démarre pas : {erreur}."),
    })
}

/// Une capture ouverte et ce qu'elle publie.
struct Envoi<'a> {
    commun: &'a Commun,
    runtime: &'a Handle,
    demande: &'a DemandePartage,
    boite: &'a Boite,
    compteurs: &'a Compteurs,
    capture: &'a dyn CaptureEcran,
    choisie: SourceEcran,
    max: (u32, u32),
    /// `None` : encodage logiciel du SDK.
    encodeur: Option<Box<dyn Encodeur>>,
    /// Présente une fois la piste publiée.
    source: Option<NativeVideoSource>,
    /// Taille d'encodage, puis dernière taille voulue et son début.
    taille: (u32, u32),
    taille_vue: ((u32, u32), Instant),
    debit: u32,
    cle: bool,
    derniere_cle: Option<Instant>,
    /// Prochain aperçu, `None` si la capture ne sait pas en donner.
    apercu: Option<Instant>,
    /// Images de suite sans rien en sortie de l'encodeur.
    muettes: u32,
    dernier_us: i64,
    son: Option<Son>,
}

impl Envoi<'_> {
    fn tourner(&mut self) -> Arret {
        match self.boucle() {
            Ok(jamais) => match jamais {},
            Err(arret) => arret,
        }
    }

    fn boucle(&mut self) -> Result<std::convert::Infallible, Arret> {
        let mut cadence = Cadence::new(self.demande.images_par_seconde);
        let mut courante: Option<ImageVideo> = None;
        let mut dernier_envoi = Instant::now();
        loop {
            let neuve = self.boite.attendre(cadence.echeance(), Instant::now() + REGARD)?;
            let maintenant = Instant::now();
            if let Some(neuve) = neuve {
                cadence.emise(maintenant);
                courante = Some(neuve);
            } else {
                self.regarder_demandes();
                let Some(image) = &mut courante else { continue };
                if !self.cle_permise() && dernier_envoi.elapsed() < REPETITION {
                    continue;
                }
                image.horodatage_us = maintenant_us();
            }
            let Some(image) = &mut courante else { continue };
            // L'encodeur et le SDK veulent des temps strictement croissants.
            image.horodatage_us = image.horodatage_us.max(self.dernier_us + 1);
            self.dernier_us = image.horodatage_us;
            dernier_envoi = maintenant;
            self.montrer(image);
            self.envoyer(image)?;
        }
    }

    fn regarder_demandes(&mut self) {
        let Some(source) = &self.source else { return };
        self.cle |= source.take_keyframe_request();
        if let (Some(demande), Some(encodeur)) =
            (source.take_rate_control_request(), &mut self.encodeur)
            && let Some(debit) =
                nouveau_debit(demande.target_bitrate_bps, self.debit, self.demande.debit_bits_s)
            && encodeur.changer_debit(debit).is_ok()
        {
            self.debit = debit;
        }
    }

    fn cle_permise(&self) -> bool {
        self.cle && self.derniere_cle.is_none_or(|t| t.elapsed() >= ECART_CLES)
    }

    /// L'aperçu de son propre partage, seulement si l'interface le regarde.
    fn montrer(&mut self, image: &ImageVideo) {
        let Some(moi) = self.commun.moi else { return };
        let cle = (moi, GenreVideo::Partage);
        if !self.commun.images.regardee(cle) {
            return;
        }
        if let ContenuImage::Nv12(_) = image.contenu {
            self.commun.images.deposer(cle, image.clone());
        } else if self.apercu.is_some_and(|quand| quand <= Instant::now()) {
            self.apercu = match self.capture.apercu(&self.choisie.id) {
                Ok(apercu) => {
                    self.commun.images.deposer(cle, apercu);
                    Some(Instant::now() + APERCU)
                }
                Err(_) => None,
            };
        }
    }

    fn envoyer(&mut self, image: &ImageVideo) -> Result<(), Arret> {
        self.regarder_demandes();
        self.ajuster_taille(image)?;
        if self.encodeur.is_none() {
            return self.envoyer_brute(image);
        }
        if self.source.is_none() {
            // Rien n'est publié avant que l'encodeur ait prouvé qu'il marche. Cette image ne part
            // pas : la négociation prend plus longtemps que l'intervalle entre deux images.
            self.encoder(image)?;
            self.publier()?;
            self.cle = true;
        }
        if self.cle_permise() {
            self.cle = false;
            self.derniere_cle = Some(Instant::now());
            if let Some(encodeur) = &mut self.encodeur {
                encodeur.demander_image_cle();
            }
        }
        let Some(mut encodee) = self.encoder(image)? else { return Ok(()) };
        encodee.donnees.extend(FIN_IMAGE);
        if let Some(source) = &self.source {
            source.capture_encoded_frame(&EncodedVideoFrame {
                codec: EncodedVideoCodec::H264,
                payload: &encodee.donnees,
                timestamp_us: encodee.horodatage_us,
                frame_type: if encodee.cle {
                    EncodedFrameType::Key
                } else {
                    EncodedFrameType::Delta
                },
                resolution: VideoResolution { width: self.taille.0, height: self.taille.1 },
                frame_metadata: Some(date(encodee.horodatage_us)),
            });
        }
        Ok(())
    }

    fn encoder(&mut self, image: &ImageVideo) -> Result<Option<ImageEncodee>, Arret> {
        let Some(encodeur) = &mut self.encodeur else { return Err(Arret::Panne) };
        let debut = Instant::now();
        let encodee = encodeur.encoder(image).map_err(|_| Arret::Panne)?;
        self.muettes = if encodee.is_some() { 0 } else { self.muettes + 1 };
        // Un pilote peut accepter les images sans jamais rien rendre.
        if self.muettes > MUETTES_MAX {
            return Err(Arret::Panne);
        }
        self.compteurs.encodage_us.fetch_add(debut.elapsed().as_micros() as u64, Relaxed);
        self.compteurs.encodees.fetch_add(1, Relaxed);
        Ok(encodee)
    }

    /// Suit une fenêtre redimensionnée, une fois sa taille stable.
    fn ajuster_taille(&mut self, image: &ImageVideo) -> Result<(), Arret> {
        let voulue = taille_sortie((image.largeur, image.hauteur), self.max);
        if voulue != self.taille_vue.0 {
            self.taille_vue = (voulue, Instant::now());
        }
        let premiere = self.taille == (0, 0);
        if voulue == self.taille || !premiere && self.taille_vue.1.elapsed() < TAILLE_STABLE {
            return Ok(());
        }
        if let Some(encodeur) = &mut self.encodeur {
            let reglages = ReglagesEncodage {
                largeur: voulue.0,
                hauteur: voulue.1,
                images_par_seconde: self.demande.images_par_seconde,
                debit_bits_s: self.debit,
            };
            encodeur.configurer(reglages).map_err(|_| Arret::Panne)?;
            self.cle = true;
            self.derniere_cle = None;
        }
        self.taille = voulue;
        self.compteurs.largeur.store(voulue.0, Relaxed);
        self.compteurs.hauteur.store(voulue.1, Relaxed);
        Ok(())
    }

    /// Encodage logiciel : le SDK encode, suit le débit et répond aux demandes d'image clé.
    fn envoyer_brute(&mut self, image: &ImageVideo) -> Result<(), Arret> {
        let ContenuImage::Nv12(nv12) = &image.contenu else {
            let raison = "Le partage ne démarre pas : image illisible sans carte graphique.";
            return Err(Arret::Fin(Some(raison.into())));
        };
        if self.source.is_none() {
            self.publier()?;
        }
        if let Some(source) = &self.source {
            let mut tampon = tampon(image, nv12);
            if (image.largeur, image.hauteur) != self.taille {
                tampon = tampon.scale(self.taille.0 as i32, self.taille.1 as i32);
            }
            source.capture_frame(&VideoFrame {
                rotation: VideoRotation::VideoRotation0,
                timestamp_us: image.horodatage_us,
                frame_metadata: Some(date(image.horodatage_us)),
                buffer: tampon,
            });
        }
        Ok(())
    }

    fn publier(&mut self) -> Result<(), Arret> {
        let taille = VideoResolution { width: self.taille.0, height: self.taille.1 };
        let (source, moteur, infos) = match &self.encodeur {
            Some(encodeur) => (
                NativeVideoSource::new_encoded(taille),
                VideoEncoderBackend::PreEncoded,
                encodeur.infos(),
            ),
            None => (
                NativeVideoSource::new(taille, true),
                VideoEncoderBackend::Software,
                InfosEncodeur { nom: "Logiciel".into(), materiel: false },
            ),
        };
        let piste =
            LocalVideoTrack::create_video_track("partage", RtcVideoSource::Native(source.clone()));
        let options = TrackPublishOptions {
            video_codec: VideoCodec::H264,
            video_encoder: moteur,
            video_encoding: Some(VideoEncoding {
                max_bitrate: self.demande.debit_bits_s.into(),
                max_framerate: self.demande.images_par_seconde.into(),
            }),
            simulcast: false,
            source: TrackSource::Screenshare,
            stream: "partage".into(),
            frame_metadata_features: metadonnees(),
            ..Default::default()
        };
        self.commun
            .publier(self.runtime, LocalTrack::Video(piste), options)
            .map_err(|()| Arret::Fin(Some("Le serveur vocal a refusé le partage.".into())))?;
        self.source = Some(source);
        *verrou(&self.compteurs.encodeur) = Some(infos.clone());
        let source = self.choisie.clone();
        self.commun.signaler(SignalVideo::PartageDemarre { source, encodeur: infos });
        if let Some(mode) = self.demande.son {
            match self.publier_son(mode) {
                Ok(son) => self.son = Some(son),
                Err(raison) => self.commun.signaler(SignalVideo::PartageSansSon(raison)),
            }
        }
        Ok(())
    }

    fn publier_son(&self, mode: ModeSon) -> Result<Son, String> {
        // Sous Wayland, la personne choisit dans la fenêtre du système, qui ne dit pas quel
        // programme possède la source.
        let mode = match self.choisie.genre {
            GenreSource::Fenetre { processus: Some(_) } => mode,
            _ => ModeSon::ToutSaufOndCord,
        };
        let source = son::source();
        let son = Son::demarrer(systeme::capture_son(), mode, source.clone())
            .map_err(|erreur| format!("Le son du partage ne démarre pas : {erreur}."))?;
        let piste =
            LocalAudioTrack::create_audio_track("son-partage", RtcAudioSource::Native(source));
        let options = TrackPublishOptions {
            audio_encoding: Some(AudioEncoding { max_bitrate: 128_000 }),
            dtx: false,
            red: false,
            source: TrackSource::ScreenshareAudio,
            stream: "partage".into(),
            ..Default::default()
        };
        self.commun
            .publier(self.runtime, LocalTrack::Audio(piste), options)
            .map_err(|()| "Le serveur vocal a refusé le son du partage.".to_owned())?;
        Ok(son)
    }
}

/// Pour mesurer la latence de bout en bout.
pub fn metadonnees() -> FrameMetadataFeatures {
    let mut metadonnees = FrameMetadataFeatures::default();
    metadonnees.user_timestamp = true;
    metadonnees
}

/// L'heure de la machine au moment de l'arrivée de cette image.
pub fn date(horodatage_us: i64) -> FrameMetadata {
    let age = (maintenant_us() - horodatage_us).max(0) as u64;
    FrameMetadata {
        user_timestamp: Some(heure_us().saturating_sub(age)),
        frame_id: None,
        user_data: None,
    }
}

pub fn heure_us() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_micros() as u64)
}

/// À appeler avant de retirer une piste encodée par le SDK. Il garde l'encodeur d'une piste retirée
/// jusqu'à la fin de l'appel : une dernière image minuscule le fait passer de 45 à 11 Mo en 1080p.
fn alleger(source: &NativeVideoSource) {
    let mut buffer = NV12Buffer::new(64, 64);
    let (y, uv) = buffer.data_mut();
    y.fill(16);
    uv.fill(128);
    let timestamp_us = maintenant_us();
    let rotation = VideoRotation::VideoRotation0;
    source.capture_frame(&VideoFrame { rotation, timestamp_us, frame_metadata: None, buffer });
    // Le temps de l'encoder.
    std::thread::sleep(Duration::from_millis(50));
}

/// Recopie l'image pour WebRTC.
pub fn tampon(image: &ImageVideo, nv12: &Nv12) -> NV12Buffer {
    let mut tampon = NV12Buffer::new(image.largeur, image.hauteur);
    let (pas_y, pas_uv) = tampon.strides();
    let (y, uv) = tampon.data_mut();
    for (vers, pas_vers, depuis, pas) in
        [(y, pas_y, &nv12.y, nv12.pas_y), (uv, pas_uv, &nv12.uv, nv12.pas_uv)]
    {
        let utile = image.largeur.next_multiple_of(2).min(pas_vers).min(pas) as usize;
        let lignes = depuis.chunks(pas.max(1) as usize);
        for (vers, depuis) in vers.chunks_mut(pas_vers as usize).zip(lignes) {
            let utile = utile.min(vers.len()).min(depuis.len());
            vers[..utile].copy_from_slice(&depuis[..utile]);
        }
    }
    tampon
}
