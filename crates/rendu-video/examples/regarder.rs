//! Regarde le partage ou la webcam de la personne 1 dans une fenêtre, pour `essai-video.sh mesurer`.
#![allow(clippy::expect_used)]

use gpui_kit::{prelude::*, *};
use livekit::prelude::*;
use livekit_token::{AccessToken, VideoGrants};
use rendu_video::Ecran;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use video::{GenreVideo, Videos};

struct Vue(Ecran);

impl Render for Vue {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(black()).child(self.0.element(px(8.)))
    }
}

/// Depuis l'image prête jusqu'à la trame qui suit sa peinture.
#[derive(Default)]
struct Attentes(Vec<Duration>);

impl Attentes {
    fn bilan(&mut self) -> String {
        self.0.sort();
        let part = |p: usize| self.0.get(self.0.len() * p / 100).copied().unwrap_or_default();
        let texte = format!(
            "{} peintes, attente médiane {:?}, 99 % {:?}",
            self.0.len(),
            part(50),
            part(99)
        );
        self.0.clear();
        texte
    }
}

fn main() {
    let mut mots = std::env::args().skip(1);
    let duree = mots.next().and_then(|s| s.parse().ok()).expect("durée en secondes");
    let genre = match mots.next().as_deref() {
        Some("webcam") => GenreVideo::Webcam,
        _ => GenreVideo::Partage,
    };
    let moteur = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .expect("moteur");
    let droits = VideoGrants { room_join: true, room: "essai".into(), ..Default::default() };
    let jeton = AccessToken::with_api_key("essai", "secret-d-essai-sans-valeur-0123456789")
        .with_identity("2")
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
    let (videos, _signaux) = Videos::new(salon);
    videos.regarder(1, genre, true);
    let (reveil, prete) = (Arc::new(Notify::new()), Arc::new(Mutex::new(Instant::now())));
    videos.sur_image(Box::new({
        let (reveil, prete) = (reveil.clone(), prete.clone());
        move || {
            *prete.lock().expect("verrou") = Instant::now();
            reveil.notify_one();
        }
    }));

    gpui_kit::application().run(move |cx| {
        let taille = size(px(1920.), px(1080.));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, taille, cx))),
            focus: false,
            // Par défaut, GPUI limite une fenêtre inactive à 30 images par seconde.
            inactive_frame_interval: None,
            app_id: Some("ondcord-essai-video".into()),
            ..Default::default()
        };
        let ouverture = cx.open_window(options, |_, cx| cx.new(|_| Vue(Ecran::default())));
        cx.spawn(async move |cx| {
            let fenetre = ouverture.await.expect("fenêtre");
            let (depart, mut releve) = (Instant::now(), Instant::now());
            let attentes = Arc::new(Mutex::new(Attentes::default()));
            while depart.elapsed() < Duration::from_secs(duree) {
                reveil.notified().await;
                let prete = *prete.lock().expect("verrou");
                let _ = fenetre.update(cx, |vue: &mut Vue, window, cx| {
                    let Some(image) = videos.image(1, genre) else { return };
                    vue.0.presenter(image, window, cx);
                    cx.notify();
                    let attentes = attentes.clone();
                    window.on_next_frame(move |_, _| {
                        attentes.lock().expect("verrou").0.push(prete.elapsed());
                    });
                });
                if releve.elapsed() >= Duration::from_secs(10) {
                    releve = Instant::now();
                    let attentes = attentes.lock().expect("verrou").bilan();
                    for r in videos.mesures().receptions {
                        println!(
                            "regarde {}x{} {:.0} décodées/s, {:.0} lues/s, décodage {:.1} ms, \
                             latence {:?} ms, {:.1} Mb/s, pertes {:.3} ; en 10 s {attentes}",
                            r.largeur,
                            r.hauteur,
                            r.decodees_s,
                            r.lues_s,
                            r.decodage_ms,
                            r.latence_ms,
                            r.debit_bits_s as f64 / 1e6,
                            r.pertes
                        );
                    }
                }
            }
            drop(videos);
            // Après chaque image rendue, un fil de GPUI garde la carte graphique un instant. Quitter
            // avant sa fin fait parfois planter le pilote NVIDIA (« double free »).
            cx.background_executor().timer(Duration::from_millis(500)).await;
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
