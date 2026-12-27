//! Partage ou filme en personne 1, avec les vraies captures, pour `essai-video.sh mesurer`.
//! Seulement dans le bac à sable de `capture-linux/essai.sh` : ailleurs, ce serait le vrai bureau.
#![allow(clippy::expect_used)]

use livekit::prelude::*;
use livekit_token::{AccessToken, VideoGrants};
use media_api::ModeSon;
use std::sync::Arc;
use std::time::{Duration, Instant};
use video::{DemandePartage, SignalVideo, Videos};

fn main() {
    let dossier = std::env::var("XDG_RUNTIME_DIR").unwrap_or_default();
    assert!(dossier.contains("ondcord-bac"), "à lancer avec essai-video.sh mesurer");
    let mut mots = std::env::args().skip(1);
    let duree = mots.next().and_then(|s| s.parse().ok()).expect("durée en secondes");
    let filmer = mots.next().as_deref() == Some("webcam");
    let moteur = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("moteur");
    let droits = VideoGrants { room_join: true, room: "essai".into(), ..Default::default() };
    let jeton = AccessToken::with_api_key("essai", "secret-d-essai-sans-valeur-0123456789")
        .with_identity("1")
        .with_grants(droits)
        .to_jwt()
        .expect("jeton");
    let salon = moteur.block_on(async {
        let mut options = RoomOptions::default();
        options.auto_subscribe = false;
        let (salon, mut evenements) =
            Room::connect("ws://127.0.0.1:27880", &jeton, options).await.expect("salon");
        tokio::spawn(async move { while evenements.recv().await.is_some() {} });
        Arc::new(salon)
    });
    let (videos, mut signaux) = Videos::new(salon.clone());
    let lancer = || {
        if filmer {
            videos.webcam(Some(None));
        } else {
            videos.partager(DemandePartage {
                source: None,
                hauteur: 1080,
                images_par_seconde: 60,
                debit_bits_s: 8_000_000,
                // Le portail ne dit pas quel programme possède la source : tout le son est pris.
                son: Some(ModeSon::Application { processus: 1 }),
                curseur: true,
            });
        }
    };
    lancer();
    let (depart, mut releve) = (Instant::now(), Instant::now());
    while depart.elapsed() < Duration::from_secs(duree) {
        std::thread::sleep(Duration::from_millis(100));
        while let Ok(signal) = signaux.try_recv() {
            println!("signal : {signal:?}");
            // Le faux bureau se ferme chaque minute : le partage reprend avec le suivant.
            if matches!(signal, SignalVideo::PartageArrete(_) | SignalVideo::WebcamArretee(_)) {
                std::thread::sleep(Duration::from_secs(2));
                lancer();
            }
        }
        if releve.elapsed() >= Duration::from_secs(10) {
            releve = Instant::now();
            let mesures = videos.mesures();
            for m in mesures.partage.into_iter().chain(mesures.webcam) {
                println!(
                    "envoie {}x{} {:.0} capturées/s, {:.0} envoyées/s, {:.0} perdues/s, \
                     encodage {:.1} ms, {:.1} Mb/s par « {} »",
                    m.largeur,
                    m.hauteur,
                    m.capturees_s,
                    m.envoyees_s,
                    m.perdues_s,
                    m.encodage_ms,
                    m.debit_bits_s as f64 / 1e6,
                    m.encodeur.nom
                );
            }
        }
    }
    drop(videos);
    let _ = moteur.block_on(salon.close());
}
