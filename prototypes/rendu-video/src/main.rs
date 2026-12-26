//! Prototype jetable de la phase 1 : afficher une vidéo 1080p60 dans GPUI. Voir LISEZ-MOI.md.
//! Sans option, c'est le logiciel des essais de la porte 1.
#![allow(unsafe_code)]
// Pas de console noire à côté de la fenêtre. Les textes passent par les tuyaux du parent.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod essais;
mod fenetre;
#[cfg(target_os = "linux")]
mod linux;
mod mesures;
mod mire;
mod reception;
mod source;
#[cfg(windows)]
mod windows;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, bail};
use gpui_kit::{prelude::*, *};

use fenetre::{Affichage, Fenetre};
use mesures::{Releve, rapport};
use source::{Fabrique, Image, Partage, Sortie};

const AIDE: &str = "\
regarder                      affiche le partage du salon (LIVEKIT_URL et LIVEKIT_JETON)
banc                          la mire, avec ces options :
--piste native|texture|image  façon d'afficher (texture par défaut)
--format nv12|bgra|cpu        images de la source : sur le GPU, ou NV12 en mémoire centrale (cpu)
                              avec --piste image : toujours en mémoire centrale, bgra évite la
                              conversion
--duree <s>                   ferme et donne le bilan après ce temps
--releve <s>                  temps entre deux relevés (10 par défaut)
--masquer <s>                 réduit la fenêtre après ce temps
--redimensionner              change la taille de la fenêtre en continu
--bride                       garde la limite de GPUI à 30 images/s quand la fenêtre est inactive";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Piste {
    Native,
    Texture,
    Image,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Format {
    Nv12,
    Bgra,
    Cpu,
}

struct Options {
    piste: Piste,
    format: Format,
    duree: Option<Duration>,
    releve: Duration,
    masquer: Option<Duration>,
    redimensionner: bool,
    bride: bool,
    regarder: bool,
}

fn options(mut mots: impl Iterator<Item = String>, regarder: bool) -> Result<Options> {
    let mut o = Options {
        regarder,
        piste: Piste::Texture,
        format: Format::Nv12,
        duree: None,
        releve: Duration::from_secs(10),
        masquer: None,
        redimensionner: false,
        bride: false,
    };
    while let Some(mot) = mots.next() {
        let mut valeur = || mots.next().with_context(|| format!("valeur manquante pour {mot}"));
        let secondes = |texte: String| -> Result<Duration> {
            Ok(Duration::try_from_secs_f64(texte.parse()?)?)
        };
        match mot.as_str() {
            "--piste" => {
                o.piste = match valeur()?.as_str() {
                    "native" => Piste::Native,
                    "texture" => Piste::Texture,
                    "image" => Piste::Image,
                    autre => bail!("piste inconnue : {autre}\n{AIDE}"),
                }
            }
            "--format" => {
                o.format = match valeur()?.as_str() {
                    "nv12" => Format::Nv12,
                    "bgra" => Format::Bgra,
                    "cpu" => Format::Cpu,
                    autre => bail!("format inconnu : {autre}\n{AIDE}"),
                }
            }
            "--duree" => o.duree = Some(secondes(valeur()?)?),
            "--releve" => o.releve = secondes(valeur()?)?.max(Duration::from_secs(1)),
            "--masquer" => o.masquer = Some(secondes(valeur()?)?),
            "--redimensionner" => o.redimensionner = true,
            "--bride" => o.bride = true,
            autre => bail!("option inconnue : {autre}\n{AIDE}"),
        }
    }
    if o.piste == Piste::Native && o.format == Format::Cpu {
        bail!("la piste native attend des images du GPU");
    }
    Ok(o)
}

fn main() -> Result<()> {
    let mut mots = std::env::args().skip(1).peekable();
    let regarder = match mots.peek().map(String::as_str) {
        None => return essais::lancer(),
        Some(mot @ ("regarder" | "banc")) => {
            let regarder = mot == "regarder";
            mots.next();
            regarder
        }
        Some(_) => false,
    };
    let options = options(mots, regarder)?;
    gpui_kit::application().run(move |cx| {
        let taille = size(px(1280.), px(720.));
        let fenetre = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, taille, cx))),
            focus: false,
            // Par défaut, GPUI limite une fenêtre inactive à 30 images par seconde.
            inactive_frame_interval: options.bride.then_some(Duration::from_micros(33_333)),
            // La piste 1 se voit à travers la fenêtre.
            window_background: match options.piste {
                Piste::Native => WindowBackgroundAppearance::Transparent,
                _ => WindowBackgroundAppearance::Opaque,
            },
            app_id: Some("ondcord-essai-video".into()),
            ..Default::default()
        };
        let ouverture = cx.open_window(fenetre, move |window, cx| {
            window.set_window_title(if options.regarder {
                "OndCord, partage regardé"
            } else {
                "OndCord, essai vidéo"
            });
            match preparer(&options, window, cx) {
                Ok(vue) => vue,
                Err(erreur) => {
                    eprintln!("essai impossible : {erreur:#}");
                    std::process::exit(1);
                }
            }
        });
        cx.spawn(async move |_| {
            if let Err(erreur) = ouverture.await {
                eprintln!("fenêtre impossible : {erreur:#}");
                std::process::exit(1);
            }
        })
        .detach();
    });
    Ok(())
}

fn preparer(options: &Options, window: &mut Window, cx: &mut App) -> Result<Entity<Fenetre>> {
    let (partage, reveille) = Partage::new();
    if options.regarder {
        partage.dire("Connexion au salon");
    }
    println!(
        "piste {:?}, format {:?}, carte {:?}",
        options.piste,
        options.format,
        window.gpu_specs().map(|carte| carte.device_name)
    );

    #[cfg(target_os = "linux")]
    let ecran = linux::wayland::Ecran::new(window, partage.compteurs.clone())?.map(Arc::new);
    let deposer: Sortie = {
        let partage = partage.clone();
        Box::new(move |image| {
            partage.deposer(image);
            Ok(())
        })
    };
    let (affichage, fabrique, sortie): (Affichage, Fabrique, Sortie) = match options.piste {
        #[cfg(target_os = "linux")]
        Piste::Native => {
            let ecran = ecran.clone().context("la piste native n'est écrite que pour Wayland")?;
            let surface = Arc::new(linux::wayland::SousSurface::new(ecran.clone()));
            let fourcc = match options.format {
                Format::Bgra => linux::source::BGRA,
                _ => linux::source::NV12,
            };
            let acceptes: Vec<_> =
                ecran.formats.iter().filter(|(f, _)| *f == fourcc).map(|(_, m)| *m).collect();
            let sortie: Sortie = {
                let (surface, compteurs) = (surface.clone(), partage.compteurs.clone());
                Box::new(move |image| {
                    if let Image::Video(image) = image {
                        surface.presenter(image)?;
                        compteurs.remises.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                    Ok(())
                })
            };
            (Affichage::Native(surface), source_gpu(options.format, &acceptes)?, sortie)
        }
        #[cfg(windows)]
        Piste::Native => bail!("la piste native n'est écrite que pour Wayland, voir LISEZ-MOI.md"),
        Piste::Texture => {
            let fabrique = match options.format {
                _ if options.regarder => source::nv12_cpu(),
                Format::Cpu => source::nv12_cpu(),
                format => source_gpu(format, &[])?,
            };
            (Affichage::texture(), fabrique, deposer)
        }
        Piste::Image => {
            let fabrique = source::pixels_cpu(options.format != Format::Bgra);
            (Affichage::Image(None), fabrique, deposer)
        }
    };

    let vue = cx.new(|cx| {
        Fenetre::new(
            affichage,
            partage.clone(),
            #[cfg(target_os = "linux")]
            ecran,
            cx,
        )
    });

    // Chaque image réveille seulement la vue vidéo.
    let video = vue.read(cx).video.clone();
    cx.spawn(async move |cx| {
        while reveille.recv().await.is_ok() {
            cx.update(|cx| video.update(cx, |_, cx| cx.notify()));
        }
    })
    .detach();
    window
        .observe_window_visibility({
            let partage = partage.clone();
            move |visibilite, _, _| {
                println!("fenêtre : {visibilite:?}");
                partage.montrer(visibilite.is_visible());
            }
        })
        .detach();
    window.on_window_should_close(cx, {
        let partage = partage.clone();
        move |_, _| {
            println!("{}", rapport(&partage.compteurs));
            partage.quitter()
        }
    });
    suivre_l_essai(options, &vue, partage.clone(), window, cx);
    if options.regarder {
        reception::lancer(partage)?;
    } else {
        source::lancer(partage, fabrique, sortie)?;
    }
    Ok(vue)
}

fn source_gpu(format: Format, acceptes: &[u64]) -> Result<Fabrique> {
    let nv12 = format != Format::Bgra;
    #[cfg(target_os = "linux")]
    let mut source = linux::source::SourceDmaBuf::new(nv12, acceptes)?;
    #[cfg(windows)]
    let mut source = {
        let _ = acceptes;
        windows::source::SourceD3d11::new(nv12)?
    };
    Ok(Box::new(move |numero| Ok(source.produire(numero)?.map(Image::Video))))
}

/// Relevés, réduction, redimensionnement et fermeture automatiques.
fn suivre_l_essai(
    options: &Options,
    vue: &Entity<Fenetre>,
    partage: Arc<Partage>,
    window: &mut Window,
    cx: &mut App,
) {
    let vue = vue.downgrade();
    let (duree, pas) = (options.duree, options.releve);
    let (mut masquer, redimensionner) = (options.masquer, options.redimensionner);
    window
        .spawn(cx, async move |cx| {
            let compteurs = &partage.compteurs;
            let debut = Instant::now();
            let mut releve = Releve::new(compteurs);
            let mut prochain = pas;
            let mut tour = 0u32;
            loop {
                let attente = if redimensionner { 50 } else { 500 };
                cx.background_executor().timer(Duration::from_millis(attente)).await;
                let ecoule = debut.elapsed();
                tour += 1;
                let suite = cx.update(|window, cx| {
                    if window.is_visible() {
                        let _ = vue.update(cx, |vue, cx| vue.rafraichir_texte(cx));
                    }
                    if redimensionner {
                        let phase = (tour % 80).abs_diff(40) as f32 / 40.;
                        window.resize(size(px(900. + 380. * phase), px(560. + 240. * phase)));
                    }
                    if masquer.is_some_and(|quand| ecoule >= quand) {
                        masquer = None;
                        println!("réduction : {}", releve.bilan(compteurs));
                        window.minimize_window();
                        releve = Releve::new(compteurs);
                        prochain = ecoule + pas;
                    }
                });
                let fini = suite.is_err() || duree.is_some_and(|duree| ecoule >= duree);
                if ecoule >= prochain || fini {
                    let bilan = releve.bilan(compteurs);
                    println!("{bilan}, {} perdues", compteurs.perdues());
                    partage.mesurer(bilan);
                    releve = Releve::new(compteurs);
                    prochain = ecoule + pas;
                }
                if fini {
                    println!("{}", rapport(compteurs));
                    partage.quitter();
                }
            }
        })
        .detach();
}
