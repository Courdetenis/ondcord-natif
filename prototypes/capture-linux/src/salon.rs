//! Côté LiveKit : jeton de test, publication et réception.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use futures_util::StreamExt;
use livekit::{
    options::{
        AudioEncoding, FrameMetadataFeatures, TrackPublishOptions, VideoCodec, VideoEncoding,
    },
    prelude::*,
    webrtc::{
        audio_frame::AudioFrame,
        audio_source::{AudioSourceOptions, RtcAudioSource, native::NativeAudioSource},
        audio_stream::native::NativeAudioStream,
        rtp_sender::VideoEncoderBackend,
        stats::RtcStats,
        video_source::{RtcVideoSource, VideoResolution, native::NativeVideoSource},
        video_stream::native::NativeVideoStream,
    },
};
use livekit_api::access_token::{AccessToken, VideoGrants};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::{
    mesures::Processus,
    son::{CADENCE, niveau},
};

#[derive(clap::Args, Clone)]
pub struct Acces {
    /// Serveur LiveKit, par exemple ws://127.0.0.1:27880.
    #[arg(long, env = "LIVEKIT_URL")]
    pub url: Option<String>,
    /// Jeton d'accès. Sans lui, un jeton est fait avec la clé et le secret.
    #[arg(long, env = "LIVEKIT_JETON", hide_env_values = true)]
    jeton: Option<String>,
    /// Valeurs publiques du mode --dev de LiveKit par défaut.
    #[arg(long, env = "LIVEKIT_API_KEY", default_value = "devkey", hide_env_values = true)]
    cle: String,
    #[arg(long, env = "LIVEKIT_API_SECRET", default_value = "secret", hide_env_values = true)]
    secret: String,
    #[arg(long, default_value = "ondcord-essai")]
    salon: String,
}

impl Acces {
    async fn entrer(
        &self,
        nom: &str,
        pistes: Vec<(LocalTrack, TrackPublishOptions)>,
    ) -> Result<(Room, UnboundedReceiver<RoomEvent>)> {
        let url = self.url.as_deref().context("--url manque")?;
        let jeton = match &self.jeton {
            Some(jeton) => jeton.clone(),
            None => AccessToken::with_api_key(&self.cle, &self.secret)
                .with_identity(&format!("{nom}-{}", std::process::id()))
                .with_grants(VideoGrants {
                    room_join: true,
                    room: self.salon.clone(),
                    ..Default::default()
                })
                .to_jwt()?,
        };
        let mut options = RoomOptions::default();
        // Deux connexions en émission évitent les collisions SDP observées avec H.264.
        // En réception, seule la connexion unique négocie ici la stéréo Opus.
        options.single_peer_connection = pistes.is_empty();
        options.publish_tracks = pistes;
        Room::connect(url, &jeton, options).await.context("connexion à LiveKit")
    }
}

pub struct Emission {
    _salon: Room,
    pub video: Option<LocalVideoTrack>,
    pub son: Option<NativeAudioSource>,
}

pub async fn publier(
    acces: &Acces,
    video: Option<(&NativeVideoSource, u32, u32)>,
    son: bool,
) -> Result<Emission> {
    // Confier les deux publications au SDK pour fermer la salle si une piste échoue.
    let mut pistes = Vec::new();
    let son = if son {
        // Tout à faux : aucun traitement de voix sur un son de jeu.
        let source = NativeAudioSource::new(AudioSourceOptions::default(), CADENCE, 2, 0);
        let piste = LocalAudioTrack::create_audio_track(
            "ecran-son",
            RtcAudioSource::Native(source.clone()),
        );
        let options = TrackPublishOptions {
            audio_encoding: Some(AudioEncoding { max_bitrate: 128_000 }),
            dtx: false,
            red: false,
            source: TrackSource::ScreenshareAudio,
            ..Default::default()
        };
        pistes.push((LocalTrack::Audio(piste), options));
        Some(source)
    } else {
        None
    };

    let video = if let Some((source, ips, debit)) = video {
        let source = RtcVideoSource::Native(source.clone());
        let piste = LocalVideoTrack::create_video_track("ecran", source);
        let mut metadonnees = FrameMetadataFeatures::default();
        metadonnees.user_timestamp = true; // Pour mesurer la latence de bout en bout.
        let options = TrackPublishOptions {
            video_codec: VideoCodec::H264,
            video_encoder: VideoEncoderBackend::PreEncoded,
            video_encoding: Some(VideoEncoding {
                max_bitrate: debit.into(),
                max_framerate: ips.into(),
            }),
            simulcast: false,
            source: TrackSource::Screenshare,
            frame_metadata_features: metadonnees,
            ..Default::default()
        };
        pistes.push((LocalTrack::Video(piste.clone()), options));
        Some(piste)
    } else {
        None
    };

    let (salon, mut evenements) = acces.entrer("emetteur", pistes).await?;
    tokio::spawn(async move { while evenements.recv().await.is_some() {} });
    eprintln!("salon : publié");
    Ok(Emission { _salon: salon, video, son })
}

pub fn nouvelle_source(largeur: u32, hauteur: u32) -> NativeVideoSource {
    NativeVideoSource::new_encoded(VideoResolution { width: largeur, height: hauteur })
}

/// Vide l'anneau du fil temps réel par blocs de 10 ms.
/// shortcut: se réveille toutes les 5 ms, à remplacer par un signal du fil audio dans la crate.
pub async fn envoyer_son(
    mut anneau: rtrb::Consumer<f32>,
    destination: Option<NativeAudioSource>,
    mut garder: impl FnMut(&[f32]),
) -> Result<()> {
    const BLOC: usize = CADENCE as usize / 100 * 2;
    let mut minuterie = tokio::time::interval(Duration::from_millis(5));
    let mut bloc = vec![0.0f32; BLOC];
    loop {
        minuterie.tick().await;
        while let Ok(lu) = anneau.read_chunk(BLOC) {
            for (place, valeur) in bloc.iter_mut().zip(lu) {
                *place = valeur;
            }
            garder(&bloc);
            if let Some(source) = &destination {
                let data: Vec<i16> =
                    bloc.iter().map(|v| (v * 32767.0).clamp(-32768.0, 32767.0) as i16).collect();
                source
                    .capture_frame(&AudioFrame {
                        data: data.into(),
                        sample_rate: CADENCE,
                        num_channels: 2,
                        samples_per_channel: CADENCE / 100,
                    })
                    .await?;
            }
        }
    }
}

/// Niveau de chaque fréquence, gauche et droite, sur un bloc stéréo entrelacé.
pub fn niveaux(bloc: &[f32], frequences: &[f32]) -> String {
    let voie = |decalage| bloc.iter().skip(decalage).step_by(2).copied();
    frequences
        .iter()
        .map(|&f| format!("{f} Hz {:.0}/{:.0} dB", niveau(voie(0), f), niveau(voie(1), f)))
        .collect::<Vec<_>>()
        .join("  ")
}

/// Second client : compte ce qui arrive vraiment, décodé.
pub async fn recevoir(
    acces: &Acces,
    duree: Duration,
    frequences: Vec<f32>,
    mut garder: impl FnMut(&[f32]),
) -> Result<()> {
    let entree = Instant::now();
    let (_salon, mut evenements) = acces.entrer("recepteur", Vec::new()).await?;
    println!("connecté en {} ms", entree.elapsed().as_millis());
    let (images_tx, mut images) = tokio::sync::mpsc::unbounded_channel::<(u32, u32, Option<u64>)>();
    let (son_tx, mut sons) = tokio::sync::mpsc::unbounded_channel::<Vec<i16>>();
    let mut video: Option<(RemoteVideoTrack, Instant)> = None;
    let mut premiere = false;
    let (mut nombre, mut taille, mut latences) = (0u32, (0, 0), Vec::<f64>::new());
    let mut son = Vec::<f32>::new();
    let mut processus = Processus::nouveau();
    let mut avant = BTreeMap::<&str, f64>::new();
    let mut seconde = tokio::time::interval(Duration::from_secs(1));
    seconde.tick().await;
    let fin = tokio::time::sleep(duree);
    tokio::pin!(fin);
    loop {
        tokio::select! {
            Some(e) = evenements.recv() => match e {
                RoomEvent::TrackSubscribed { track: RemoteTrack::Video(piste), .. } => {
                    let mut flux = NativeVideoStream::new(piste.rtc_track());
                    let tx = images_tx.clone();
                    tokio::spawn(async move {
                        while let Some(i) = flux.next().await {
                            let date = i.frame_metadata.and_then(|m| m.user_timestamp);
                            let _ = tx.send((i.buffer.width(), i.buffer.height(), date));
                        }
                    });
                    video = Some((piste, Instant::now()));
                    premiere = true;
                }
                RoomEvent::TrackSubscribed { track: RemoteTrack::Audio(piste), .. } => {
                    let mut flux = NativeAudioStream::new(piste.rtc_track(), CADENCE as i32, 2);
                    let tx = son_tx.clone();
                    tokio::spawn(async move {
                        while let Some(bloc) = flux.next().await {
                            let _ = tx.send(bloc.data.into_owned());
                        }
                    });
                }
                RoomEvent::Disconnected { reason } => {
                    println!("déconnecté : {reason:?}");
                    return Ok(());
                }
                _ => {}
            },
            Some((l, h, date)) = images.recv() => {
                if let (true, Some((_, abonnement))) = (premiere, &video) {
                    println!("première image {} ms après l'abonnement, {} ms après l'entrée",
                        abonnement.elapsed().as_millis(), entree.elapsed().as_millis());
                    premiere = false;
                }
                nombre += 1;
                taille = (l, h);
                if let Some(date) = date {
                    let ici = SystemTime::now().duration_since(UNIX_EPOCH)?.as_micros() as f64;
                    latences.push((ici - date as f64) / 1000.0);
                }
            }
            Some(bloc) = sons.recv() => {
                let debut = son.len();
                son.extend(bloc.iter().map(|v| f32::from(*v) / 32768.0));
                garder(&son[debut..]);
            }
            _ = seconde.tick() => {
                let (cpu, ram) = processus.relever();
                latences.sort_by(f64::total_cmp);
                let rang = |p: f64| {
                    let n = (latences.len().max(1) - 1) as f64;
                    latences.get((n * p) as usize).copied().unwrap_or(0.0)
                };
                let mut ligne = format!(
                    "{:>4} s | affichables {nombre:>3} en {}x{} | latence médiane {:.1} ms, 95 % {:.1}, max {:.1}",
                    entree.elapsed().as_secs(), taille.0, taille.1, rang(0.5), rang(0.95), rang(1.0),
                );
                if let Some((piste, _)) = &video {
                    for s in piste.get_stats().await? {
                        let RtcStats::InboundRtp(s) = s else { continue };
                        let mut delta = |nom, valeur: f64| {
                            valeur - avant.insert(nom, valeur).unwrap_or(0.0)
                        };
                        let decodees = delta("decodees", s.inbound.frames_decoded.into());
                        ligne += &format!(
                            " | décodées {decodees:.0} en {:.2} ms, clés {:.0}, {:.2} Mb/s, paquets perdus {:.0}, gels {} | {}",
                            delta("temps", s.inbound.total_decode_time) * 1000.0 / decodees.max(1.0),
                            delta("cles", s.inbound.key_frames_decoded.into()),
                            delta("octets", s.inbound.bytes_received as f64) * 8.0 / 1e6,
                            delta("perdus", s.received.packets_lost as f64),
                            s.inbound.freeze_count,
                            s.inbound.decoder_implementation,
                        );
                    }
                }
                if !frequences.is_empty() {
                    ligne += &format!(" | son {}", niveaux(&son, &frequences));
                }
                println!("{ligne} | CPU {cpu:.1} % RAM {ram:.0} Mio");
                (nombre, latences) = (0, Vec::new());
                son.clear();
            }
            () = &mut fin => return Ok(()),
            r = tokio::signal::ctrl_c() => return Ok(r?),
        }
    }
}

/// Ce que WebRTC pense de l'envoi.
pub async fn etat_envoi(piste: &LocalVideoTrack) -> Result<String> {
    for s in piste.get_stats().await? {
        if let RtcStats::OutboundRtp(s) = s {
            let o = s.outbound;
            return Ok(format!(
                "WebRTC : envoyées {} (clés {}), PLI {}, NACK {}, limite {:?}, {}",
                o.frames_sent,
                o.key_frames_encoded,
                o.pli_count,
                o.nack_count,
                o.quality_limitation_reason,
                o.encoder_implementation
            ));
        }
    }
    Ok(String::new())
}
