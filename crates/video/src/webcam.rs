//! La caméra : publiée dans le salon, ou seulement montrée hors appel.

use crate::boite::{Boite, Fin};
use crate::images::{Images, Reveil};
use crate::partage::{date, metadonnees, tampon};
use crate::{Commun, GenreVideo, SignalVideo, maintenant_us, systeme, verrou};
use livekit::options::{TrackPublishOptions, VideoCodec, VideoEncoderBackend, VideoEncoding};
use livekit::prelude::*;
use livekit::webrtc::{
    video_frame::{VideoFrame, VideoRotation},
    video_source::{RtcVideoSource, VideoResolution, native::NativeVideoSource},
};
use media_api::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use tokio::runtime::Handle;

const DEBIT: u64 = 1_700_000;
const IMAGES_PAR_SECONDE: f64 = 30.0;

/// Une seule caméra ouverte à la fois : la suivante attend que la précédente soit éteinte, sa piste
/// retirée et son arrêt annoncé. Pris par ceux qui appellent [`tenir`].
static CAMERA: Mutex<()> = Mutex::new(());

/// Ouvre la caméra jusqu'à la fin de `boite`. `ouverte` est appelé une fois la caméra allumée.
fn tenir(
    camera: Option<String>,
    boite: &Arc<Boite>,
    mut image: impl FnMut(ImageVideo) + Send + 'static,
    ouverte: impl FnOnce() -> Result<(), String>,
) -> Fin {
    if let Some(fin) = boite.fin() {
        return fin;
    }
    let mut capture = systeme::webcam();
    let recepteur = {
        let boite = boite.clone();
        Box::new(move |evenement| match evenement {
            EvenementCapture::Image(mut neuve) => {
                boite.capturees.fetch_add(1, Relaxed);
                neuve.horodatage_us = maintenant_us();
                image(neuve);
            }
            EvenementCapture::Terminee => boite.finir(Some("La caméra a été débranchée.".into())),
        })
    };
    if let Err(erreur) = capture.demarrer(camera, recepteur) {
        return Some(match erreur {
            ErreurMedia::Annule => return None,
            ErreurMedia::Refuse => "Le système a refusé l'accès à la caméra.".into(),
            ErreurMedia::Introuvable => "Aucune caméra trouvée.".into(),
            erreur => format!("La caméra ne démarre pas : {erreur}."),
        });
    }
    if let Err(raison) = ouverte() {
        boite.finir(Some(raison));
    }
    let fin = boite.attendre_fin();
    capture.arreter();
    fin
}

pub fn publier(commun: &Arc<Commun>, runtime: &Handle, camera: Option<String>, boite: &Arc<Boite>) {
    let _seule = verrou(&CAMERA);
    let _contexte = runtime.enter();
    let taille = VideoResolution { width: 1280, height: 720 };
    let source = NativeVideoSource::new(taille, false);
    let vers_salon = {
        let (commun, source) = (commun.clone(), source.clone());
        move |image: ImageVideo| {
            let ContenuImage::Nv12(nv12) = &image.contenu else { return };
            source.capture_frame(&VideoFrame {
                rotation: VideoRotation::VideoRotation0,
                timestamp_us: image.horodatage_us,
                frame_metadata: Some(date(image.horodatage_us)),
                buffer: tampon(&image, nv12),
            });
            if let Some(moi) = commun.moi {
                commun.images.deposer((moi, GenreVideo::Webcam), image);
            }
        }
    };
    let fin = tenir(camera, boite, vers_salon, || {
        let source = RtcVideoSource::Native(source);
        let piste = LocalVideoTrack::create_video_track("webcam", source);
        let options = TrackPublishOptions {
            // Deux fois moins de calcul que VP8, qui se décode sans la carte graphique.
            video_codec: VideoCodec::H264,
            video_encoder: VideoEncoderBackend::Software,
            video_encoding: Some(VideoEncoding {
                max_bitrate: DEBIT,
                max_framerate: IMAGES_PAR_SECONDE,
            }),
            simulcast: false,
            source: TrackSource::Camera,
            stream: "webcam".into(),
            frame_metadata_features: metadonnees(),
            ..Default::default()
        };
        commun
            .publier(runtime, LocalTrack::Video(piste), options)
            .map_err(|()| "Le serveur vocal a refusé la webcam.".to_owned())?;
        commun.signaler(SignalVideo::WebcamDemarree);
        Ok(())
    });
    commun.retirer(runtime, &[TrackSource::Camera]);
    commun.signaler(SignalVideo::WebcamArretee(fin));
}

/// Ce que partagent [`crate::EssaiWebcam`] et son fil.
pub struct Essai {
    pub images: Images,
    pub boite: Arc<Boite>,
    pub erreur: Mutex<Option<String>>,
}

pub const ESSAI: (i64, GenreVideo) = (0, GenreVideo::Webcam);

impl Essai {
    pub fn lancer(camera: Option<String>, reveil: Reveil) -> Arc<Self> {
        let essai = Arc::new(Self {
            images: Images::default(),
            boite: Arc::default(),
            erreur: Mutex::default(),
        });
        essai.images.sur_image(reveil);
        essai.images.regarder(ESSAI, true);
        let suivi = essai.clone();
        let fil = std::thread::Builder::new().name("ondcord-webcam".into()).spawn(move || {
            let vers_ecran = {
                let essai = suivi.clone();
                move |image| essai.images.deposer(ESSAI, image)
            };
            let _seule = verrou(&CAMERA);
            let fin = tenir(camera, &suivi.boite, vers_ecran, || Ok(()));
            suivi.dire(fin);
        });
        if fil.is_err() {
            essai.dire(Some("La caméra ne démarre pas.".into()));
        }
        essai
    }

    fn dire(&self, fin: Fin) {
        if fin.is_some() {
            *verrou(&self.erreur) = fin;
            self.images.reveiller();
        }
    }
}
