//! Ce qui vit dans le décor : la flamme, la guirlande et les étoiles. Posé sur l'image fixe, derrière
//! les bonshommes. Les positions sont en pixels de l'image du décor.

use std::{f32::consts::TAU, sync::Arc, time::Duration};

use gpui_kit::{prelude::*, *};
use image::{Rgba, RgbaImage, imageops};
use protocole::Decor;

use crate::{
    images::texture,
    places::{Recadrage, Rect},
};

/// Une boucle entière. Chaque mouvement y fait un nombre entier de tours : elle se referme sans saut.
const BOUCLE: Duration = Duration::from_secs(12);
/// La flamme demande de la fluidité ; un scintillement lent, non.
const IMAGES_FEU: f32 = 24.;
const IMAGES_ETOILES: f32 = 12.;

/// Milieu de la flamme, sommet et base.
const FLAMME: (f32, f32, f32) = (860., 794., 1038.);
/// Demi-largeur de la flamme à différentes hauteurs.
const PROFIL: [(f32, f32); 7] =
    [(794., 0.), (860., 34.), (910., 63.), (960., 82.), (995., 92.), (1020., 84.), (1038., 50.)];
const MARGE: u32 = 4;

const AMPOULES: [(f32, f32, usize); 11] = [
    (92., 239., 3),
    (245., 218., 4),
    (396., 168., 0),
    (550., 168., 1),
    (704., 218., 2),
    (858., 239., 3),
    (1012., 218., 4),
    (1166., 168., 0),
    (1322., 168., 1),
    (1474., 218., 2),
    (1626., 239., 3),
];
/// Rose, crème, corail, menthe, ciel.
const TEINTES: [[u8; 3]; 5] =
    [[255, 190, 235], [255, 225, 170], [255, 175, 155], [190, 255, 215], [185, 225, 255]];

const ETOILES_SALON: [(f32, f32); 7] = [
    (1236., 200.),
    (1290., 246.),
    (1256., 354.),
    (1366., 345.),
    (1418., 402.),
    (1300., 414.),
    (1362., 274.),
];
const ETOILES_CAMPEMENT: [(f32, f32); 8] = [
    (440., 24.),
    (500., 62.),
    (560., 18.),
    (532., 100.),
    (598., 44.),
    (1376., 22.),
    (1424., 66.),
    (1470., 26.),
];

pub(crate) struct Lueurs {
    flamme: Option<(Arc<RenderImage>, Rect)>,
    foyer: Option<Arc<RenderImage>>,
    ampoules: Vec<Arc<RenderImage>>,
    etoile: Option<Arc<RenderImage>>,
    etoiles: &'static [(f32, f32)],
    nuit: bool,
}

/// Un halo rond, plein au centre et nul au bord.
fn halo([r, v, b]: [u8; 3], cote: u32) -> Arc<RenderImage> {
    let milieu = cote as f32 / 2.;
    texture(RgbaImage::from_fn(cote, cote, |x, y| {
        let d = (x as f32 + 0.5 - milieu).hypot(y as f32 + 0.5 - milieu) / milieu;
        Rgba([r, v, b, ((1. - d).max(0.).powi(2) * 255.) as u8])
    }))
}

fn demi_largeur(y: f32) -> f32 {
    PROFIL
        .windows(2)
        .find(|p| (p[0].0..=p[1].0).contains(&y))
        .map_or(0., |p| p[0].1 + (p[1].1 - p[0].1) * (y - p[0].0) / (p[1].0 - p[0].0))
}

/// La flamme seule, découpée dans le décor avec un bord fondu.
fn flamme(decor: &RgbaImage) -> (Arc<RenderImage>, Rect) {
    let (cx, haut, bas) = FLAMME;
    let (x0, y0) = (cx as u32 - 92 - MARGE, haut as u32);
    let (l, h) = (2 * (92 + MARGE), (bas - haut) as u32);
    let mut image = imageops::crop_imm(decor, x0, y0, l, h).to_image();
    for (x, y, p) in image.enumerate_pixels_mut() {
        let dedans = demi_largeur((y0 + y) as f32) - ((x0 + x) as f32 + 0.5 - cx).abs();
        p.0[3] = ((dedans / 4.).clamp(0., 1.) * 255.) as u8;
    }
    (texture(image), Rect { x: x0 as f32, y: y0 as f32, l: l as f32, h: h as f32 })
}

impl Lueurs {
    /// `None` : ce décor n'a rien qui bouge.
    pub(crate) fn new(decor: Decor, nuit: bool, image: &RgbaImage) -> Option<Self> {
        let feu = decor == Decor::Campement;
        (feu || nuit).then(|| Self {
            flamme: feu.then(|| flamme(image)),
            foyer: feu.then(|| halo([255, 165, 80], 256)),
            ampoules: if feu { TEINTES.map(|t| halo(t, 64)).into() } else { Vec::new() },
            etoile: nuit.then(|| halo([255, 255, 255], 16)),
            etoiles: if feu { &ETOILES_CAMPEMENT } else { &ETOILES_SALON },
            nuit,
        })
    }

    fn images(&self) -> f32 {
        if self.flamme.is_some() { IMAGES_FEU } else { IMAGES_ETOILES }
    }

    /// Tout le décor vivant à l'instant `t`, de 0 à 1 dans la boucle.
    fn peindre(&self, calque: Div, cadre: &Recadrage, t: f32) -> Div {
        let onde = |tours: f32, decalage: f32| 0.5 + 0.5 * (TAU * tours * t + decalage).sin();
        let rond = |image: &Arc<RenderImage>, x: f32, y: f32, rayon: f32, opacite: f32| {
            let r = Rect { x: x - rayon, y: y - rayon, l: 2. * rayon, h: 2. * rayon };
            poser(image, cadre.appliquer(r)).opacity(opacite)
        };
        // Trois ondes sans rapport simple : le feu ne paraît pas se répéter.
        let feu = 0.5 * onde(13., 0.) + 0.3 * onde(29., 1.) + 0.2 * onde(47., 2.);
        let force = if self.nuit { 1. } else { 0.55 };
        calque
            .children(self.foyer.iter().map(|image| {
                rond(image, FLAMME.0, 950., 300. + 30. * feu, force * (0.15 + 0.3 * feu))
            }))
            .children(self.flamme.iter().map(|(image, r)| {
                // Les pieds de la flamme restent sur les bûches.
                let plus = r.h * 0.09 * feu;
                poser(image, cadre.appliquer(Rect { y: r.y - plus, h: r.h + plus, ..*r }))
            }))
            .children((!self.ampoules.is_empty()).then(|| {
                div().absolute().size_full().children(AMPOULES.iter().enumerate().map(
                    |(i, (x, y, teinte))| {
                        let v = onde(4., i as f32 * -0.9);
                        rond(&self.ampoules[*teinte], *x, *y, 46., force * (0.15 + 0.75 * v))
                    },
                ))
            }))
            .children(self.etoile.iter().flat_map(|image| {
                self.etoiles.iter().enumerate().map(move |(i, (x, y))| {
                    let v = onde(2. + (i % 3) as f32, i as f32 * 2.1);
                    rond(image, *x, *y, 5. + (i % 2) as f32 * 2., 0.25 + 0.75 * v)
                })
            }))
    }
}

/// Le calque du décor vivant. Immobile, il ne demande aucun dessin.
pub(crate) fn dessiner(lueurs: Arc<Lueurs>, cadre: Recadrage, anime: bool) -> AnyElement {
    let calque = div().absolute().left_0().top_0().size_full();
    if !anime {
        return lueurs.peindre(calque, &cadre, 0.).into_any_element();
    }
    let boucle = Animation::new(BOUCLE).repeat().with_max_fps(lueurs.images());
    calque
        .with_animation("lueurs", boucle, move |calque, t| lueurs.peindre(calque, &cadre, t))
        .into_any_element()
}

/// Une image prête, posée dans la vue.
pub(crate) fn poser(image: &Arc<RenderImage>, r: Rect) -> Img {
    img(image.clone())
        .absolute()
        .left(px(r.x))
        .top(px(r.y))
        .w(px(r.l))
        .h(px(r.h))
        .object_fit(ObjectFit::Fill)
}

#[cfg(test)]
mod tests {
    // Pas de `super::*` : `gpui_kit::test` masquerait `#[test]`.
    use super::{Decor, FLAMME, Lueurs, Rgba, RgbaImage, flamme};

    #[test]
    fn la_flamme_est_detouree() {
        let mut vide = RgbaImage::from_pixel(1720, 1280, Rgba([200, 100, 30, 255]));
        vide.put_pixel(860, 990, Rgba([1, 2, 3, 255]));
        let (image, r) = flamme(&vide);
        assert_eq!((r.x + r.l / 2., r.y + r.h), (FLAMME.0, FLAMME.2));
        let octets = image.as_bytes(0).unwrap();
        let alpha = |x: usize, y: usize| octets[(y * r.l as usize + x) * 4 + 3];
        assert_eq!((alpha(0, 0), alpha(96, 196)), (0, 255), "coin vide, cœur plein");
    }

    #[test]
    fn seul_le_salon_de_jour_est_immobile() {
        let image = RgbaImage::new(1720, 1280);
        let vivant = |decor, nuit| Lueurs::new(decor, nuit, &image).is_some();
        assert!(!vivant(Decor::Salon, false) && vivant(Decor::Salon, true));
        assert!(vivant(Decor::Campement, false) && vivant(Decor::Campement, true));
    }
}
