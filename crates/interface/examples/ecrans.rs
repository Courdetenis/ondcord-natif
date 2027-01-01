//! Photographie les écrans hors écran, sans ouvrir de fenêtre.
//!
//! ```bash
//! ./outils/compiler.sh run -p interface --example ecrans -- <dossier> [début du nom]…
//! ```

use std::{path::PathBuf, time::Duration};

use gpui_kit::{
    HeadlessAppContext, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PlatformInput,
    base::Root, point, prelude::*, px, size,
};
use interface::{Ressources, application::Application, ecrans, theme};
use protocole::Ambiance;

/// GPUI n'a pas de rendu hors écran sous Windows : celui de wgpu le remplace.
#[cfg(windows)]
fn rendu() -> gpui_kit::Result<Option<Box<dyn gpui_kit::PlatformHeadlessRenderer>>> {
    Ok(Some(Box::new(gpui_renderer_wgpu::WgpuHeadlessRenderer::new()?)))
}
#[cfg(windows)]
fn textes() -> std::sync::Arc<dyn gpui_kit::PlatformTextSystem> {
    std::sync::Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("Figtree"))
}
#[cfg(not(windows))]
use gpui_kit::platform::current_headless_renderer as rendu;
#[cfg(not(windows))]
fn textes() -> std::sync::Arc<dyn gpui_kit::PlatformTextSystem> {
    gpui_kit::platform::current_platform(true).text_system()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut mots = std::env::args().skip(1);
    let dossier = PathBuf::from(mots.next().ok_or("usage : ecrans <dossier> [début du nom]…")?);
    let filtres: Vec<String> = mots.collect();
    std::fs::create_dir_all(&dossier)?;
    let mut cx =
        HeadlessAppContext::with_platform(textes(), std::sync::Arc::new(Ressources), rendu);
    cx.update(|cx| {
        if let Err(erreur) = interface::initialiser(cx) {
            eprintln!("initialisation : {erreur}");
        }
    });
    // `LECTURE=18,60` : taille du texte en pixels et contraste, de 0 à 100.
    if let Some((texte, contraste)) =
        std::env::var("LECTURE").ok().as_deref().and_then(|l| l.split_once(','))
    {
        let lecture = [texte.parse()?, contraste.parse()?];
        cx.update(|cx| theme::choisir_lecture(lecture, cx));
    }
    // `FILM=1` garde aussi le mouvement qui suit le dernier clic.
    let film = std::env::var_os("FILM").is_some();
    // `TAILLE=960x600` photographie une autre fenêtre ; les clics visent toujours 1440 × 900.
    let taille = std::env::var("TAILLE").ok();
    let taille = taille.as_deref().and_then(|t| t.split_once('x'));
    let (l, h) = taille.unwrap_or(("1440", "900"));
    let taille = size(px(l.parse()?), px(h.parse()?));
    for scene in ecrans::scenes() {
        if !filtres.is_empty() && !filtres.iter().any(|f| scene.nom.starts_with(f.as_str())) {
            continue;
        }
        let mode = if scene.clair { theme::Mode::Clair } else { theme::Mode::Sombre };
        cx.update(|cx| theme::choisir(Ambiance::Reglisse, mode, cx));
        let fenetre = cx.open_window(taille, |window, cx| {
            let vue = cx.new(Application::exemple);
            vue.read(cx).etat.clone().update(cx, scene.preparer);
            cx.new(|cx| Root::new(vue, window, cx))
        })?;
        let fenetre = fenetre.into();
        // Les images et les décors se préparent en tâche de fond.
        let dessiner =
            |cx: &mut HeadlessAppContext, tours| -> Result<(), Box<dyn std::error::Error>> {
                for _ in 0..tours {
                    cx.run_until_parked();
                    cx.advance_clock(Duration::from_millis(100));
                    cx.update_window(fenetre, |_, window, cx| {
                        window.refresh();
                        window.draw(cx).clear(cx);
                    })?;
                }
                Ok(())
            };
        dessiner(&mut cx, 5)?;
        let mut reste = scene.clics.len();
        for (x, y) in scene.clics {
            // `x` négatif : clic droit. `y` négatif : survol sans clic.
            let position = point(px(x.abs()), px(y.abs()));
            let button = if *x < 0. { MouseButton::Right } else { MouseButton::Left };
            let survol = *y < 0.;
            cx.update_window(fenetre, |_, window, cx| {
                let evenements = [
                    PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }),
                    PlatformInput::MouseDown(MouseDownEvent {
                        button,
                        position,
                        click_count: 1,
                        ..Default::default()
                    }),
                    PlatformInput::MouseUp(MouseUpEvent {
                        button,
                        position,
                        click_count: 1,
                        ..Default::default()
                    }),
                ];
                for evenement in evenements.into_iter().take(if survol { 1 } else { 3 }) {
                    window.dispatch_event(evenement, cx);
                }
            })?;
            reste -= 1;
            // Le mouvement ouvert par le dernier clic, image par image.
            if film && reste == 0 {
                for i in 0..7 {
                    cx.run_until_parked();
                    cx.update_window(fenetre, |_, window, cx| {
                        window.refresh();
                        window.draw(cx).clear(cx);
                    })?;
                    let chemin = dossier.join(format!("{}-film-{i}.png", scene.nom));
                    cx.capture_screenshot(fenetre)?.save(&chemin)?;
                    cx.advance_clock(Duration::from_millis(40));
                }
            }
            dessiner(&mut cx, 4)?;
        }
        let chemin = dossier.join(format!("{}.png", scene.nom));
        cx.capture_screenshot(fenetre)?.save(&chemin)?;
        println!("{}", chemin.display());
        // Une carte graphique ne garde pas cent fenêtres de cette taille.
        cx.update_window(fenetre, |_, window, _| window.remove_window())?;
        cx.run_until_parked();
    }
    Ok(())
}
