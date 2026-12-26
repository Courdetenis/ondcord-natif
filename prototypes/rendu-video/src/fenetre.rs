//! L'écran d'essai : la vidéo, des commandes par-dessus et une fausse discussion à côté.

use std::{
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Instant,
};

use anyhow::Result;
use gpui_kit::{prelude::*, *};
use image::{Frame, RgbaImage};
use smallvec::smallvec;

#[cfg(target_os = "linux")]
use crate::linux::{
    texture::Textures,
    wayland::{Ecran, SousSurface},
};
#[cfg(windows)]
use crate::windows::texture::Textures;
use crate::{
    mesures::Compteurs,
    mire::{HAUTEUR, LARGEUR},
    source::{Image, Partage},
};

const FOND: u32 = 0x1e1f29;
const PANNEAU: u32 = 0x262735;
const TEXTE: u32 = 0xe8e6f0;
const RAYON: Pixels = px(20.);
const MARGE: Pixels = px(16.);

pub enum Affichage {
    #[cfg(target_os = "linux")]
    Native(Arc<SousSurface>),
    Texture {
        textures: Textures,
        /// Image d'un pixel qui sert d'identité à la vidéo pour `paint_image`.
        support: Arc<RenderImage>,
        prete: bool,
    },
    Image(Option<Arc<RenderImage>>),
}

impl Affichage {
    pub fn texture() -> Self {
        let support = Arc::new(RenderImage::new(smallvec![Frame::new(RgbaImage::new(1, 1))]));
        Self::Texture { textures: Textures::new(support.id), support, prete: false }
    }
}

pub struct Video {
    affichage: Affichage,
    partage: Arc<Partage>,
    /// Largeur sur hauteur de la dernière image.
    rapport: f32,
    /// Pour suivre les images de GPUI jusqu'à l'écran.
    #[cfg(target_os = "linux")]
    ecran: Option<Arc<Ecran>>,
}

impl Video {
    fn peindre(&mut self, zone: Bounds<Pixels>, window: &mut Window) -> Result<()> {
        let compteurs = &self.partage.compteurs;
        compteurs.dessins.fetch_add(1, Relaxed);
        let image = self.partage.prendre();
        if let Some(Image::Video(video)) = &image {
            self.rapport = video.largeur as f32 / video.hauteur.max(1) as f32;
        }
        let cadre = cadrer(zone, self.rapport);
        #[cfg(target_os = "linux")]
        if let Affichage::Native(sous_surface) = &self.affichage {
            sous_surface.placer(media_api::ZoneVideo {
                x: cadre.origin.x.into(),
                y: cadre.origin.y.into(),
                largeur: cadre.size.width.into(),
                hauteur: cadre.size.height.into(),
                rayon: RAYON.into(),
            });
            percer(zone, cadre, window);
            return Ok(());
        }
        window.paint_quad(fill(zone, rgb(FOND)));
        if let Some(image) = image {
            let debut = Instant::now();
            let _horodatage_us = match (image, &mut self.affichage) {
                (Image::Video(video), Affichage::Texture { textures, prete, .. }) => {
                    textures.presenter(&video)?;
                    *prete = true;
                    video.horodatage_us
                }
                (Image::Pixels { pixels, horodatage_us }, Affichage::Image(courante)) => {
                    *courante = Some(pixels);
                    horodatage_us
                }
                _ => anyhow::bail!("cette source ne va pas avec cette piste"),
            };
            compteurs.remises.fetch_add(1, Relaxed);
            compteurs.remise.ajouter(debut.elapsed().as_micros() as i64);
            #[cfg(target_os = "linux")]
            if let Some(ecran) = &self.ecran {
                ecran.suivre(_horodatage_us);
            }
        }
        let image = match &self.affichage {
            Affichage::Texture { support, prete: true, .. } => Some(support),
            Affichage::Image(courante) => courante.as_ref(),
            _ => None,
        };
        if let Some(image) = image {
            window.paint_image(cadre, cadre, RAYON.into(), image.clone(), 0, false)?;
        }
        Ok(())
    }
}

impl Render for Video {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vue = cx.entity();
        canvas(
            |_, _, _| (),
            move |zone, _, window, cx| {
                if let Err(erreur) = vue.update(cx, |vue, _| vue.peindre(zone, window)) {
                    eprintln!("affichage impossible : {erreur:#}");
                    std::process::exit(1);
                }
            },
        )
        .size_full()
    }
}

const RAPPORT: f32 = LARGEUR as f32 / HAUTEUR as f32;

/// Le plus grand cadre de ce rapport qui tient dans la zone, au pixel près.
fn cadrer(zone: Bounds<Pixels>, rapport: f32) -> Bounds<Pixels> {
    let zone = zone.inset(MARGE);
    let largeur = zone.size.width.min(zone.size.height * rapport).max(px(1.));
    let taille = size(largeur.floor(), (largeur / rapport).floor());
    let origine = zone.center() - point(taille.width / 2., taille.height / 2.);
    Bounds::new(point(origine.x.floor(), origine.y.floor()), taille)
}

/// Piste 1 : la vidéo est sous la fenêtre. GPUI ne sait pas effacer, donc le fond se peint autour
/// d'elle, avec un anneau pour arrondir les coins.
#[cfg(target_os = "linux")]
fn percer(zone: Bounds<Pixels>, trou: Bounds<Pixels>, window: &mut Window) {
    let fond = rgb(FOND);
    for (haut_gauche, bas_droit) in [
        (zone.origin, point(zone.right(), trou.top())),
        (point(zone.left(), trou.bottom()), zone.bottom_right()),
        (point(zone.left(), trou.top()), trou.bottom_left()),
        (trou.top_right(), point(zone.right(), trou.bottom())),
    ] {
        window.paint_quad(fill(Bounds::from_corners(haut_gauche, bas_droit), fond));
    }
    let bord = RAYON / 2.;
    window.paint_quad(quad(
        trou.dilate(bord),
        RAYON + bord,
        transparent_black(),
        bord,
        fond,
        BorderStyle::Solid,
    ));
}

/// Un bouton et un texte posés sur la vidéo.
struct Commandes {
    partage: Arc<Partage>,
    compteurs: Arc<Compteurs>,
    clics: usize,
}

impl Render for Commandes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let message = self.partage.message();
        let banc = message.is_empty();
        let texte = if banc {
            format!(
                "{} images, {} perdues",
                self.compteurs.generees.load(Relaxed),
                self.compteurs.perdues()
            )
        } else {
            message
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(12.))
            .rounded(px(12.))
            .bg(rgba(0x000000a0))
            .text_color(rgb(TEXTE))
            .children(banc.then(|| {
                div()
                    .id("bouton")
                    .px(px(12.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .bg(rgb(0x7c5cff))
                    .hover(|style| style.bg(rgb(0x957bff)))
                    .cursor_pointer()
                    .on_click(cx.listener(|commandes, _, _, cx| {
                        commandes.clics += 1;
                        cx.notify();
                    }))
                    .child(format!("Clics : {}", self.clics))
            }))
            .child(texte)
    }
}

/// Du texte à côté de la vidéo, pour mesurer avec une interface qui ressemble à la vraie.
struct Discussion;

impl Render for Discussion {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .overflow_hidden()
            .bg(rgb(PANNEAU))
            .text_color(rgb(TEXTE))
            .text_size(px(13.))
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .children((1..=60).map(|i| {
                div()
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .bg(rgb(FOND))
                    .child(format!("Message {i} : ce texte ne change pas pendant la vidéo."))
            }))
    }
}

pub struct Fenetre {
    pub video: Entity<Video>,
    commandes: Entity<Commandes>,
    /// Absente quand on regarde un vrai partage.
    discussion: Option<Entity<Discussion>>,
}

impl Fenetre {
    pub fn new(
        affichage: Affichage,
        partage: Arc<Partage>,
        #[cfg(target_os = "linux")] ecran: Option<Arc<Ecran>>,
        cx: &mut App,
    ) -> Self {
        let compteurs = partage.compteurs.clone();
        let banc = partage.message().is_empty();
        let commandes = Commandes { partage: partage.clone(), compteurs, clics: 0 };
        Self {
            video: cx.new(|_| Video {
                affichage,
                partage,
                rapport: RAPPORT,
                #[cfg(target_os = "linux")]
                ecran,
            }),
            commandes: cx.new(|_| commandes),
            discussion: banc.then(|| cx.new(|_| Discussion)),
        }
    }

    pub fn rafraichir_texte(&self, cx: &mut App) {
        self.commandes.update(cx, |_, cx| cx.notify());
    }
}

impl Render for Fenetre {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let style = StyleRefinement::default;
        div()
            .size_full()
            .flex()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .h_full()
                    .child(self.video.clone().cached(style().absolute().inset_0().size_full()))
                    .child(
                        self.commandes.clone().cached(
                            style()
                                .absolute()
                                .left(px(40.))
                                .bottom(if self.discussion.is_some() {
                                    relative(0.2).into()
                                } else {
                                    Length::from(px(24.))
                                })
                                .w(px(if self.discussion.is_some() { 420. } else { 900. }))
                                .h(px(52.)),
                        ),
                    ),
            )
            .children(self.discussion.clone().map(|d| d.cached(style().w(px(260.)).h_full())))
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    // Sinon, `test` désigne la macro de GPUI.
    use core::prelude::v1::test;

    use gpui_kit::platform::current_headless_renderer;
    use gpui_renderer_wgpu::CosmicTextSystem;

    use super::*;
    use crate::{linux::source::SourceDmaBuf, mire, source};

    /// Dessine la fenêtre hors écran, avec le vrai moteur de GPUI, et relit ses pixels.
    #[test]
    #[ignore = "nécessite un GPU Vulkan avec export DMA-BUF"]
    fn video_coins_et_bouton() -> Result<()> {
        current_headless_renderer()?;
        let cartes = [
            ("nv12", dmabuf(true)?, Affichage::texture()),
            ("bgra", dmabuf(false)?, Affichage::texture()),
            ("nv12 du CPU", source::nv12_cpu(), Affichage::texture()),
            ("image", source::pixels_cpu(true), Affichage::Image(None)),
        ];
        for (nom, mut fabrique, affichage) in cartes {
            let (partage, _reveille) = Partage::new();
            let mut cx = HeadlessAppContext::with_platform(
                Arc::new(CosmicTextSystem::new("DejaVu Sans")),
                Arc::new(()),
                current_headless_renderer,
            );
            let fenetre = cx.open_window(size(px(1280.), px(720.)), |_, cx| {
                cx.new(|cx| Fenetre::new(affichage, partage.clone(), None, cx))
            })?;
            let cadre = cadrer(Bounds::new(Point::default(), size(px(1020.), px(720.))), RAPPORT);
            for numero in 0..6 {
                let image = fabrique(numero).unwrap().expect("la place précédente est rendue");
                partage.deposer(image);
                let capture = capturer(&mut cx, fenetre)?;
                let echelle = capture.width() as f32 / 1280.;
                let couleur = |x: Pixels, y: Pixels| {
                    let (x, y) = (f32::from(x) * echelle, f32::from(y) * echelle);
                    capture.get_pixel(x as u32, y as u32).0
                };
                // Au centre de chaque rectangle assez grand et que le suivant ne couvre pas.
                let rects: Vec<_> = mire::rects(numero).collect();
                let mut compares = 0;
                for (rang, r) in rects.iter().enumerate() {
                    let (x, y) = (r.x + r.l / 2, r.y + r.h / 2);
                    let couvert = rects[rang + 1..]
                        .iter()
                        .any(|s| (s.x..s.x + s.l).contains(&x) && (s.y..s.y + s.h).contains(&y));
                    let point = cadre.origin
                        + point(
                            cadre.size.width * (x as f32 / LARGEUR as f32),
                            cadre.size.height * (y as f32 / HAUTEUR as f32),
                        );
                    let sous_les_commandes =
                        point.x < px(470.) && (px(516.)..px(584.)).contains(&point.y);
                    if couvert || r.l < 16 || r.h < 16 || sous_les_commandes {
                        continue;
                    }
                    let obtenu = couleur(point.x, point.y);
                    for (attendu, obtenu) in r.rvb.iter().zip(obtenu) {
                        assert!(
                            attendu.abs_diff(obtenu) <= 4,
                            "{nom}, image {numero}, {x},{y} : {:?} devient {obtenu:?}",
                            r.rvb
                        );
                    }
                    compares += 1;
                }
                assert!(compares > 8, "{nom} : {compares} rectangles comparés");
                let fond = [0x1e, 0x1f, 0x29, 0xff];
                let coin = couleur(cadre.left() + px(2.), cadre.top() + px(2.));
                assert_eq!(coin, fond, "{nom} : coin arrondi");
                let bord = couleur(cadre.left() + px(2.), cadre.center().y);
                assert_ne!(bord, fond, "{nom} : le bord droit, lui, montre la vidéo");
                assert_eq!(couleur(px(56.), px(550.)), [0x7c, 0x5c, 0xff, 0xff], "{nom} : bouton");
            }
            cliquer(&mut cx, fenetre, point(px(60.), px(550.)))?;
            let clics = cx.update(|cx| {
                let vue = fenetre.read(cx).unwrap();
                vue.commandes.read(cx).clics
            });
            assert_eq!(clics, 1, "{nom} : le bouton reçoit le clic au-dessus de la vidéo");
        }
        Ok(())
    }

    fn dmabuf(nv12: bool) -> Result<source::Fabrique> {
        let mut source = SourceDmaBuf::new(nv12, &[])?;
        Ok(Box::new(move |numero| Ok(source.produire(numero)?.map(Image::Video))))
    }

    fn capturer(cx: &mut HeadlessAppContext, fenetre: WindowHandle<Fenetre>) -> Result<RgbaImage> {
        cx.update_window(fenetre.into(), |_, window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            window.render_to_image()
        })?
    }

    fn cliquer(
        cx: &mut HeadlessAppContext,
        fenetre: WindowHandle<Fenetre>,
        position: Point<Pixels>,
    ) -> Result<()> {
        cx.update_window(fenetre.into(), |_, window, cx| {
            let bouton = MouseButton::Left;
            window.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    button: bouton,
                    position,
                    click_count: 1,
                    ..Default::default()
                }),
                cx,
            );
            window.dispatch_event(
                PlatformInput::MouseUp(MouseUpEvent {
                    button: bouton,
                    position,
                    click_count: 1,
                    ..Default::default()
                }),
                cx,
            );
        })?;
        Ok(())
    }
}
