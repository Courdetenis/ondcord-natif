//! Regarder un vrai partage : reçoit la vidéo du salon, la décode et la dépose pour l'affichage.

use std::{
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Duration,
};

use anyhow::{Context as _, Result};
use futures_util::StreamExt as _;
use livekit::{
    prelude::*,
    webrtc::{
        native::yuv_helper::i420_to_nv12, prelude::BoxVideoFrame,
        video_stream::native::NativeVideoStream,
    },
};
use media_api::{ContenuImage, ImageVideo, Nv12};

use crate::{
    mesures::maintenant_us,
    source::{Image, Partage},
};

const ATTENTE: &str = "En attente d'un partage dans le salon";

pub fn lancer(partage: Arc<Partage>) -> Result<()> {
    let lire = |nom: &str| std::env::var(nom).with_context(|| format!("{nom} manque"));
    let (url, jeton) = (lire("LIVEKIT_URL")?, lire("LIVEKIT_JETON")?);
    // Le logiciel des essais tient l'autre bout : s'il s'arrête, même brutalement, on ferme.
    std::thread::spawn({
        let partage = partage.clone();
        move || {
            let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
            partage.quitter()
        }
    });
    let execution = tokio::runtime::Runtime::new()?;
    std::thread::Builder::new().name("reception".into()).spawn(move || {
        if let Err(erreur) = execution.block_on(recevoir(&url, &jeton, &partage)) {
            eprintln!("réception arrêtée : {erreur:#}");
            partage.dire(format!("Réception arrêtée : {erreur:#}"));
        }
    })?;
    Ok(())
}

async fn recevoir(url: &str, jeton: &str, partage: &Arc<Partage>) -> Result<()> {
    let mut options = RoomOptions::default();
    // Les voix et le son du partage passent par le programme audio.
    options.auto_subscribe = false;
    options.single_peer_connection = true;
    let (salon, mut evenements) = Room::connect(url, jeton, options).await.context("connexion")?;
    println!("connecté au salon");
    partage.dire(ATTENTE);
    let mut courante: Option<RemoteTrackPublication> = None;
    let mut horloge = tokio::time::interval(Duration::from_millis(500));
    loop {
        tokio::select! {
            evenement = evenements.recv() => match evenement {
                None => anyhow::bail!("salon fermé"),
                Some(RoomEvent::Disconnected { reason }) => anyhow::bail!("déconnecté : {reason:?}"),
                Some(RoomEvent::TrackSubscribed { track: RemoteTrack::Video(piste), publication, .. }) => {
                    println!("partage reçu");
                    courante = Some(publication);
                    tokio::spawn(deposer(NativeVideoStream::new(piste.rtc_track()), partage.clone()));
                }
                Some(RoomEvent::TrackUnsubscribed { track: RemoteTrack::Video(_), .. }) => {
                    println!("partage terminé");
                    courante = None;
                    partage.compteurs.generees.store(0, Relaxed);
                    partage.dire(ATTENTE);
                }
                _ => {}
            },
            _ = horloge.tick() => {
                // Fenêtre réduite : le serveur n'envoie plus la vidéo, rien n'est décodé.
                if let Some(piste) = &courante && piste.is_enabled() != partage.visible() {
                    piste.set_enabled(partage.visible());
                }
                if courante.is_none() {
                    for distant in salon.remote_participants().values() {
                        for piste in distant.track_publications().values() {
                            if piste.source() == TrackSource::Screenshare && !piste.is_desired() {
                                piste.set_subscribed(true);
                            }
                        }
                    }
                }
            }
        }
    }
}

async fn deposer(mut flux: NativeVideoStream, partage: Arc<Partage>) {
    let mut tampons: [Arc<Nv12>; 4] = std::array::from_fn(|_| {
        Arc::new(Nv12 { y: Vec::new(), pas_y: 0, uv: Vec::new(), pas_uv: 0 })
    });
    while let Some(image) = flux.next().await {
        if !partage.visible() {
            continue;
        }
        let Some(tampon) = tampons.iter_mut().find(|t| Arc::strong_count(t) == 1) else {
            partage.compteurs.sautees.fetch_add(1, Relaxed);
            continue;
        };
        let Some(nv12) = Arc::get_mut(tampon) else { continue };
        let (largeur, hauteur) = copier(&image, nv12);
        partage.compteurs.generees.fetch_add(1, Relaxed);
        partage.deposer(Image::Video(ImageVideo {
            largeur,
            hauteur,
            horodatage_us: maintenant_us(),
            contenu: ContenuImage::Nv12(tampon.clone()),
            garde: None,
        }));
    }
}

/// Une copie en mémoire centrale par image : le SDK rend ses images décodées là.
/// shortcut: copie de 3 Mo par image en 1080p, à éviter en phase 2 si le CPU mesuré le demande.
fn copier(image: &BoxVideoFrame, nv12: &mut Nv12) -> (u32, u32) {
    // Le format NV12 veut des dimensions paires.
    let (largeur, hauteur) = (image.buffer.width() & !1, image.buffer.height() & !1);
    if let Some(source) = image.buffer.as_nv12() {
        let (y, uv) = source.data();
        (nv12.pas_y, nv12.pas_uv) = source.strides();
        nv12.y.clear();
        nv12.y.extend_from_slice(y);
        nv12.uv.clear();
        nv12.uv.extend_from_slice(uv);
    } else {
        let source = image.buffer.to_i420();
        let (y, u, v) = source.data();
        let (pas_y, pas_u, pas_v) = source.strides();
        (nv12.pas_y, nv12.pas_uv) = (largeur, largeur);
        nv12.y.resize((largeur * hauteur) as usize, 0);
        nv12.uv.resize((largeur * hauteur / 2) as usize, 0);
        i420_to_nv12(
            y,
            pas_y,
            u,
            pas_u,
            v,
            pas_v,
            &mut nv12.y,
            largeur,
            &mut nv12.uv,
            largeur,
            largeur as i32,
            hauteur as i32,
        );
    }
    (largeur, hauteur)
}
