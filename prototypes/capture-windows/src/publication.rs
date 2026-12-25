//! Envoi dans un salon LiveKit : H.264 déjà encodé et son en Opus stéréo.

use crate::{
    encodeur::{ImageH264, Reglages},
    note,
    partage::Sortie,
};
use anyhow::{Context, Result};
use livekit::{
    Room, RoomEvent, RoomOptions,
    options::{AudioEncoding, TrackPublishOptions, VideoCodec, VideoEncoderBackend, VideoEncoding},
    track::{LocalAudioTrack, LocalTrack, LocalVideoTrack, TrackSource},
    webrtc::{
        audio_frame::AudioFrame,
        audio_source::{AudioSourceOptions, RtcAudioSource, native::NativeAudioSource},
        stats::RtcStats,
        video_frame::{EncodedFrameType, EncodedVideoCodec, EncodedVideoFrame},
        video_source::{RtcVideoSource, VideoResolution, native::NativeVideoSource},
    },
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
};

pub const DEBIT_SON: u64 = 128_000;

pub struct Publication {
    salon: Room,
    piste: LocalVideoTrack,
    source: NativeVideoSource,
    taille: VideoResolution,
    son: Option<NativeAudioSource>,
    coupee: Arc<AtomicBool>,
}

impl Publication {
    pub async fn ouvrir(
        url: &str,
        jeton: &str,
        reglages: Reglages,
        avec_son: bool,
    ) -> Result<Self> {
        let mut options = RoomOptions::default();
        options.auto_subscribe = false;
        let (salon, mut evenements) =
            Room::connect(url, jeton, options).await.context("connexion au salon")?;
        note!("Connecté au salon");
        let coupee = Arc::new(AtomicBool::new(false));
        let coupure = coupee.clone();
        tokio::spawn(async move {
            while let Some(evenement) = evenements.recv().await {
                match evenement {
                    RoomEvent::ConnectionStateChanged(etat) => note!("Connexion : {etat:?}"),
                    RoomEvent::Disconnected { reason } => {
                        note!("Déconnecté du salon : {reason:?}");
                        coupure.store(true, Relaxed);
                    }
                    _ => {}
                }
            }
        });

        let taille = VideoResolution { width: reglages.largeur, height: reglages.hauteur };
        let source = NativeVideoSource::new_encoded(taille.clone());
        let piste =
            LocalVideoTrack::create_video_track("partage", RtcVideoSource::Native(source.clone()));
        let options = TrackPublishOptions {
            video_encoding: Some(VideoEncoding {
                max_bitrate: reglages.debit.into(),
                max_framerate: reglages.images_par_seconde.into(),
            }),
            video_codec: VideoCodec::H264,
            video_encoder: VideoEncoderBackend::PreEncoded,
            simulcast: false,
            source: TrackSource::Screenshare,
            stream: "partage".into(),
            ..Default::default()
        };
        salon
            .local_participant()
            .publish_track(LocalTrack::Video(piste.clone()), options)
            .await
            .context("publication de la vidéo")?;
        note!("Vidéo publiée");

        let mut son = None;
        if avec_son {
            // shortcut: reçu en mono, car le SDK 0.15.0 n'annonce pas la stéréo au serveur. Avec
            // TF_STEREO dans AddTrackRequest.audio_features, les deux voies arrivent séparées.
            // Tout à faux : aucun traitement de voix. File nulle : la capture donne le rythme.
            let source = NativeAudioSource::new(AudioSourceOptions::default(), 48_000, 2, 0);
            let piste = LocalAudioTrack::create_audio_track(
                "son-partage",
                RtcAudioSource::Native(source.clone()),
            );
            let options = TrackPublishOptions {
                audio_encoding: Some(AudioEncoding { max_bitrate: DEBIT_SON }),
                dtx: false,
                red: false,
                source: TrackSource::ScreenshareAudio,
                stream: "partage".into(),
                ..Default::default()
            };
            salon
                .local_participant()
                .publish_track(LocalTrack::Audio(piste), options)
                .await
                .context("publication du son")?;
            note!("Son publié");
            son = Some(source);
        }
        Ok(Self { salon, piste, source, taille, son, coupee })
    }

    pub fn sortie(&self) -> SortieLiveKit {
        SortieLiveKit { source: self.source.clone(), taille: self.taille.clone() }
    }

    pub fn son(&self) -> Option<NativeAudioSource> {
        self.son.clone()
    }

    pub fn coupee(&self) -> bool {
        self.coupee.load(Relaxed)
    }

    pub async fn fermer(self) {
        for stat in self.piste.get_stats().await.unwrap_or_default() {
            match stat {
                RtcStats::OutboundRtp(s) => note!(
                    "WebRTC : {} images envoyées dont {} clés, {} paquets redemandés, {} demandes \
                     d'image clé, encodeur « {} »",
                    s.outbound.frames_sent,
                    s.outbound.key_frames_encoded,
                    s.outbound.nack_count,
                    s.outbound.pli_count,
                    s.outbound.encoder_implementation
                ),
                RtcStats::RemoteInboundRtp(s) => note!(
                    "Réseau : aller-retour {:.0} ms, pertes {:.1} %",
                    s.remote_inbound.round_trip_time * 1000.0,
                    s.remote_inbound.fraction_lost * 100.0
                ),
                _ => {}
            }
        }
        if let Err(e) = self.salon.close().await {
            note!("Fermeture du salon : {e}");
        }
    }
}

/// Envoie un bloc de 10 ms.
pub async fn envoyer_son(source: &NativeAudioSource, bloc: &[i16]) -> Result<()> {
    let trame = AudioFrame {
        data: bloc.into(),
        sample_rate: 48_000,
        num_channels: 2,
        samples_per_channel: 480,
    };
    source.capture_frame(&trame).await.context("envoi du son")
}

pub struct SortieLiveKit {
    source: NativeVideoSource,
    taille: VideoResolution,
}

impl SortieLiveKit {
    /// `instant` en centaines de ns. Le SDK accepte toujours une image déjà encodée.
    pub fn envoyer(&self, donnees: &[u8], instant: i64, cle: bool) {
        self.source.capture_encoded_frame(&EncodedVideoFrame {
            codec: EncodedVideoCodec::H264,
            payload: donnees,
            timestamp_us: instant / 10,
            frame_type: if cle { EncodedFrameType::Key } else { EncodedFrameType::Delta },
            resolution: self.taille.clone(),
            frame_metadata: None,
        });
    }
}

impl Sortie for SortieLiveKit {
    fn recevoir(&mut self, image: &ImageH264) -> Result<()> {
        self.envoyer(&image.donnees, image.instant, image.analyse.cle);
        Ok(())
    }

    fn cle_demandee(&mut self) -> bool {
        self.source.take_keyframe_request()
    }

    fn debit_demande(&mut self) -> Option<u64> {
        self.source.take_rate_control_request().map(|r| r.target_bitrate_bps)
    }
}
