//! Fusion des calques, ombre et avatars. Les textures sont en BGRA, comme GPUI les attend.

use std::sync::Arc;

use gpui_kit::RenderImage;
use image::{Frame, GrayImage, Luma, Rgba, RgbaImage, imageops};
use protocole::{Accessoire, Bonhomme, CouleurAccessoire, CouleurCorps, Decor};

use crate::{
    cache::Cache,
    places::{Angle, Teinte},
};

fn charger(chemin: &str) -> Option<RgbaImage> {
    let octets = crate::fichier(chemin)?;
    image::load_from_memory_with_format(octets, image::ImageFormat::Png)
        .ok()
        .map(|i| i.into_rgba8())
}

fn calque(angle: Angle, nom: &str) -> Option<RgbaImage> {
    charger(&format!("bonhommes/{}/{nom}.png", angle.nom()))
}

fn nom_accessoire(a: Accessoire, corps: CouleurCorps) -> String {
    if a.suit_le_corps() {
        format!("accessoire-{}-{}", a.calque(), corps.calque())
    } else {
        format!("accessoire-{}", a.calque())
    }
}

/// Pastilles de la maquette 14.
const fn pastille(c: CouleurAccessoire) -> [u8; 3] {
    match c {
        CouleurAccessoire::Marine => [0x2C, 0x4A, 0x6B],
        CouleurAccessoire::Brique => [0xD9, 0x57, 0x3F],
        CouleurAccessoire::Bonbon => [0xFF, 0x9C, 0xC9],
        CouleurAccessoire::Soleil => [0xFF, 0xE0, 0x66],
        CouleurAccessoire::Menthe => [0x8F, 0xE3, 0xBE],
        CouleurAccessoire::Ciel => [0x7C, 0xCB, 0xFF],
        CouleurAccessoire::Lavande => [0xB9, 0x9B, 0xFF],
        CouleurAccessoire::Blanc => [0xFF, 0xFF, 0xFF],
    }
}

/// La matière principale de l'accessoire, à l'exclusion du bouton, des
/// coussinets, de la tige ou du pompon. Repérée par sa teinte dans le calque.
fn matiere_principale(a: Accessoire, [r, v, b]: [u8; 3]) -> bool {
    let [r, v, b] = [r, v, b].map(f32::from);
    let (max, min) = (r.max(v).max(b), r.min(v).min(b));
    let ecart = (max - min).max(1e-3);
    let saturation = (max - min) / max.max(1.);
    let teinte = 60.
        * if max == r {
            ((v - b) / ecart).rem_euclid(6.)
        } else if max == v {
            (b - r) / ecart + 2.
        } else {
            (r - v) / ecart + 4.
        };
    match a {
        Accessoire::Casquette => teinte > 170. && teinte < 260.,
        Accessoire::Bonnet => teinte > 230. && teinte < 320. && saturation > 0.2,
        Accessoire::Casque => !(teinte < 40. && saturation > 0.45),
        Accessoire::Feuille => teinte > 60. && teinte < 170.,
        _ => true,
    }
}

/// Change la couleur en gardant le modelé du rendu : la luminance médiane donne
/// la pastille, plus sombre va vers le noir, plus clair vers le blanc.
fn recolorer(image: &mut RgbaImage, a: Accessoire, couleur: CouleurAccessoire) {
    let luminance = |[r, v, b, _]: [u8; 4]| {
        (0.299 * f32::from(r) + 0.587 * f32::from(v) + 0.114 * f32::from(b)) / 255.
    };
    let visee = |p: &Rgba<u8>| p.0[3] > 0 && matiere_principale(a, [p.0[0], p.0[1], p.0[2]]);
    let mut opaques: Vec<f32> =
        image.pixels().filter(|p| p.0[3] > 200 && visee(p)).map(|p| luminance(p.0)).collect();
    if opaques.is_empty() {
        return;
    }
    let milieu = opaques.len() / 2;
    let mediane = (*opaques.select_nth_unstable_by(milieu, f32::total_cmp).1).clamp(0.01, 0.99);
    let cible = pastille(couleur).map(f32::from);
    for p in image.pixels_mut() {
        if !visee(p) {
            continue;
        }
        let y = luminance(p.0);
        for (canal, t) in p.0.iter_mut().zip(cible) {
            let c = if y < mediane {
                t * y / mediane
            } else {
                t + (255. - t) * (y - mediane) / (1. - mediane)
            };
            *canal = c.round().clamp(0., 255.) as u8;
        }
    }
}

/// Fusionne les calques : bouche fermée, puis bouche ouverte.
fn composer(b: &Bonhomme, angle: Angle) -> Option<[RgbaImage; 2]> {
    let mut base = calque(angle, &format!("corps-{}", b.corps.calque()))?;
    let joues = calque(angle, &format!("joues-{}", b.joues.calque()))?;
    imageops::overlay(&mut base, &joues, 0, 0);
    let accessoire = match b.accessoire {
        Some(a) => {
            let mut image = calque(angle, &nom_accessoire(a, b.corps))?;
            if let Some(couleur) = b.couleur_accessoire
                && !a.suit_le_corps()
            {
                recolorer(&mut image, a, couleur);
            }
            Some(image)
        }
        None => None,
    };
    let monter = |bouche: &str| {
        let visage = calque(angle, &format!("visage-{}-{bouche}", b.regard.calque()))?;
        let mut image = base.clone();
        imageops::overlay(&mut image, &visage, 0, 0);
        if let Some(a) = &accessoire {
            imageops::overlay(&mut image, a, 0, 0);
        }
        Some(image)
    };
    Some([monter("ferme")?, monter("parle")?])
}

pub(crate) fn texture(mut image: RgbaImage) -> Arc<RenderImage> {
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(image)]))
}

/// Le décor et ses quatre bords d'un pixel (gauche, droite, haut, bas), étirés
/// quand le cadrage recule.
pub(crate) struct Fond {
    pub image: Arc<RenderImage>,
    pub bords: [Arc<RenderImage>; 4],
}

pub(crate) fn decor(decor: Decor, nuit: bool) -> Option<Fond> {
    let nom = match decor {
        Decor::Salon => "salon",
        Decor::Campement => "campement",
    };
    let moment = if nuit { "nuit" } else { "jour" };
    let image = charger(&format!("decors/{nom}-{moment}.png"))?;
    let (l, h) = image.dimensions();
    let bords = [(0, 0, 1, h), (l - 1, 0, 1, h), (0, 0, l, 1), (0, h - 1, l, 1)]
        .map(|(x, y, l, h)| texture(imageops::crop_imm(&image, x, y, l, h).to_image()));
    Some(Fond { image: texture(image), bords })
}

/// Un bonhomme prêt à poser, rogné à ce qui se voit.
pub(crate) struct Sprite {
    /// Bouche fermée, bouche ouverte.
    pub images: [Arc<RenderImage>; 2],
    /// x, y, largeur, hauteur, en fraction du cadrage d'origine.
    pub cadre: [f32; 4],
}

/// Ce qui force une nouvelle fusion. La teinte de nuit en fait partie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cle {
    pub bonhomme: Bonhomme,
    pub angle: Angle,
    pub teinte: Option<Teinte>,
}

/// Rectangle (x, y, l, h) des pixels visibles.
fn contour(image: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let (mut g, mut h, mut d, mut b) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in image.enumerate_pixels() {
        if p.0[3] > 0 {
            (g, h, d, b) = (g.min(x), h.min(y), d.max(x + 1), b.max(y + 1));
        }
    }
    (d > 0).then(|| (g, h, d - g, b - h))
}

fn teinter(image: &mut RgbaImage, teinte: Teinte) {
    let courbes = teinte
        .gamma
        .map(|g| std::array::from_fn::<f32, 256, _>(|i| (i as f32 / 255.).powf(g) * 255.));
    for pixel in image.pixels_mut() {
        let entree: [f32; 3] = std::array::from_fn(|c| courbes[c][usize::from(pixel.0[c])]);
        for (canal, ligne) in pixel.0.iter_mut().zip(teinte.matrice) {
            let somme: f32 = ligne.iter().zip(entree).map(|(m, e)| m * e).sum();
            *canal = somme.round().clamp(0., 255.) as u8;
        }
    }
}

pub(crate) fn sprite(cle: Cle) -> Option<Sprite> {
    let images = composer(&cle.bonhomme, cle.angle)?;
    // Union des deux bouches, pour qu'elles se superposent au pixel près.
    let (x1, y1, l1, h1) = contour(&images[0])?;
    let (x2, y2, l2, h2) = contour(&images[1])?;
    let (x, y) = (x1.min(x2), y1.min(y2));
    let l = (x1 + l1).max(x2 + l2) - x;
    let h = (y1 + h1).max(y2 + h2) - y;
    let (total_l, total_h) = images[0].dimensions();
    let images = images.map(|image| {
        let mut rognee = imageops::crop_imm(&image, x, y, l, h).to_image();
        if let Some(teinte) = cle.teinte {
            teinter(&mut rognee, teinte);
        }
        texture(rognee)
    });
    Some(Sprite {
        images,
        cadre: [
            x as f32 / total_l as f32,
            y as f32 / total_h as f32,
            l as f32 / total_l as f32,
            h as f32 / total_h as f32,
        ],
    })
}

/// Taille de l'image d'ombre en unités `echelle` : ellipse de 1,24 × 0,36 et
/// trois écarts-types de flou de chaque côté.
pub(crate) const OMBRE: (f32, f32) = (1.24 + 6. * 0.09, 0.36 + 6. * 0.09);

/// L'ombre douce, la même pour tous : `#1C0E18` à 37 %.
pub(crate) fn ombre() -> Arc<RenderImage> {
    const PAR_UNITE: f32 = 100.;
    let (l, h) = ((OMBRE.0 * PAR_UNITE).round() as u32, (OMBRE.1 * PAR_UNITE).round() as u32);
    let (a, b) = (0.62 * PAR_UNITE, 0.18 * PAR_UNITE);
    let masque = GrayImage::from_fn(l, h, |x, y| {
        let dx = (x as f32 + 0.5 - l as f32 / 2.) / a;
        let dy = (y as f32 + 0.5 - h as f32 / 2.) / b;
        Luma([if dx * dx + dy * dy <= 1. { (0.37 * 255.) as u8 } else { 0 }])
    });
    let flou = imageops::blur(&masque, 0.09 * PAR_UNITE);
    texture(RgbaImage::from_fn(l, h, |x, y| Rgba([0x1C, 0x0E, 0x18, flou.get_pixel(x, y).0[0]])))
}

/// Le bonhomme entier, de face, fond transparent, haut de `pixels`. Le cadre
/// est le même pour tous : changer d'accessoire ne fait ni sauter ni grandir
/// le corps. Recompose à chaque appel, à garder par l'appelant.
pub fn portrait(
    bonhomme: &Bonhomme,
    bouche_ouverte: bool,
    pixels: u32,
) -> Option<Arc<RenderImage>> {
    let [ferme, ouvert] = composer(bonhomme, Angle::Face)?;
    let image = if bouche_ouverte { ouvert } else { ferme };
    // Sur 512 : des antennes (haut) aux pieds (bas), tous accessoires compris.
    let echelle = |v: u32| v * image.width() / 512;
    let (x, y, l, h) = (echelle(103), echelle(37), echelle(306), echelle(475));
    let entier = imageops::crop_imm(&image, x, y, l, h).to_image();
    let hauteur = pixels.clamp(1, 4096);
    let largeur = (hauteur * l / h).max(1);
    Some(texture(imageops::resize(&entier, largeur, hauteur, imageops::FilterType::Lanczos3)))
}

/// Le bonhomme de face dans le carré d'origine des calques, non rogné. À garder par l'appelant.
pub fn face(bonhomme: &Bonhomme, bouche_ouverte: bool) -> Option<Arc<RenderImage>> {
    let [ferme, ouvert] = composer(bonhomme, Angle::Face)?;
    Some(texture(if bouche_ouverte { ouvert } else { ferme }))
}

/// Fond du rond, relevé sur `maquettes/html/r/av-*.png`.
const fn fond_avatar(c: CouleurCorps) -> [u8; 3] {
    match c {
        CouleurCorps::Corail => [0xAC, 0xBA, 0xAF],
        CouleurCorps::Soleil => [0xCD, 0xA4, 0xA8],
        CouleurCorps::Ciel => [0xD0, 0xB1, 0x86],
        CouleurCorps::Menthe => [0xCC, 0x9B, 0x7E],
        CouleurCorps::Bonbon => [0xAC, 0xBB, 0xC2],
        CouleurCorps::Creme => [0x74, 0x8F, 0x77],
        CouleurCorps::Pomme => [0xC8, 0xB6, 0xB9],
        CouleurCorps::Lavande => [0xC8, 0xB3, 0x9B],
    }
}

/// `.av img{filter:saturate(1.2) contrast(1.04)}` des maquettes : formules de
/// la spécification CSS, sur les valeurs sRGB.
fn filtre_maquettes(rvb: [u8; 3]) -> [u8; 3] {
    const S: f32 = 1.2;
    const C: f32 = 1.04;
    let [r, v, b] = rvb.map(f32::from);
    [
        (0.213 + 0.787 * S) * r + (0.715 - 0.715 * S) * v + (0.072 - 0.072 * S) * b,
        (0.213 - 0.213 * S) * r + (0.715 + 0.285 * S) * v + (0.072 - 0.072 * S) * b,
        (0.213 - 0.213 * S) * r + (0.715 - 0.715 * S) * v + (0.072 + 0.928 * S) * b,
    ]
    // Chaque fonction CSS borne son résultat avant la suivante.
    .map(|x| ((x.clamp(0., 255.) - 127.5) * C + 127.5).clamp(0., 255.).round() as u8)
}

fn avatar(b: &Bonhomme, bouche_ouverte: bool, pixels: u32) -> Option<RgbaImage> {
    let [ferme, ouvert] = composer(b, Angle::Face)?;
    let bonhomme = if bouche_ouverte { ouvert } else { ferme };
    let [r, v, bleu] = fond_avatar(b.corps);
    let mut image =
        RgbaImage::from_pixel(bonhomme.width(), bonhomme.height(), Rgba([r, v, bleu, 255]));
    imageops::overlay(&mut image, &bonhomme, 0, 0);
    // Côté et haut du carré, sur 512 : plus large quand un accessoire dépasse.
    let (cote, haut) = match b.accessoire {
        Some(
            Accessoire::Antennes | Accessoire::Cornes | Accessoire::Bonnet | Accessoire::Feuille,
        ) => (420, 30),
        _ => (358, 74),
    };
    let echelle = |v: u32| v * image.width() / 512;
    let (cote, haut) = (echelle(cote), echelle(haut));
    let visage =
        imageops::crop_imm(&image, (image.width() - cote) / 2, haut, cote, cote).to_image();
    let mut rond = imageops::resize(&visage, pixels, pixels, imageops::FilterType::Lanczos3);
    let rayon = pixels as f32 / 2.;
    for (x, y, p) in rond.enumerate_pixels_mut() {
        let d = (x as f32 + 0.5 - rayon).hypot(y as f32 + 0.5 - rayon);
        let [r, v, bleu, _] = p.0;
        let [r, v, bleu] = filtre_maquettes([r, v, bleu]);
        p.0 = [r, v, bleu, ((rayon - d + 0.5).clamp(0., 1.) * 255.) as u8];
    }
    Some(rond)
}

/// Avatars ronds, fusionnés une fois par bonhomme, état de bouche et taille.
pub struct Avatars(Cache<(Bonhomme, bool, u32), Arc<RenderImage>>);

impl Default for Avatars {
    fn default() -> Self {
        Self(Cache::new(64))
    }
}

impl Avatars {
    /// `pixels` : côté en pixels physiques. Fusionne au premier appel.
    pub fn obtenir(
        &mut self,
        bonhomme: &Bonhomme,
        bouche_ouverte: bool,
        pixels: u32,
    ) -> Option<Arc<RenderImage>> {
        let cle = (*bonhomme, bouche_ouverte && bonhomme.bouche_animee, pixels);
        if let Some(image) = self.0.servir(&cle) {
            return Some(image.clone());
        }
        let image = texture(avatar(bonhomme, cle.1, pixels.max(1))?);
        self.0.ranger(cle, image.clone());
        Some(image)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::places::teinte_nuit;

    fn tous() -> impl Iterator<Item = Bonhomme> {
        std::iter::once(None)
            .chain(Accessoire::TOUS.iter().copied().map(Some))
            .map(|accessoire| Bonhomme { accessoire, ..Bonhomme::default() })
    }

    #[test]
    fn chaque_accessoire_se_fusionne_sous_les_trois_angles() {
        for bonhomme in tous() {
            for angle in [Angle::Face, Angle::Gauche, Angle::Droite] {
                let cle = Cle { bonhomme, angle, teinte: Some(teinte_nuit(Decor::Salon)) };
                let s = sprite(cle);
                assert!(s.is_some(), "{bonhomme:?} {angle:?}");
                let [x, y, l, h] = s.map(|s| s.cadre).unwrap_or_default();
                assert!(l > 0.4 && h > 0.6 && x + l <= 1. && y + h <= 1.);
            }
        }
    }

    /// `test --release -p salon -- --ignored --nocapture`
    #[test]
    #[ignore = "mesure, à lancer en release"]
    fn mesure_des_temps() {
        let depart = std::time::Instant::now();
        let octets: usize = tous()
            .filter_map(|bonhomme| {
                sprite(Cle {
                    bonhomme,
                    angle: Angle::Face,
                    teinte: Some(teinte_nuit(Decor::Salon)),
                })
            })
            .flat_map(|s| s.images.map(|i| i.as_bytes(0).map_or(0, <[u8]>::len)))
            .sum();
        let n = tous().count() as u32;
        println!(
            "bonhomme (2 bouches) : {:?}, {} Kio",
            depart.elapsed() / n,
            octets / 1024 / n as usize
        );
        let depart = std::time::Instant::now();
        assert!(decor(Decor::Salon, true).is_some());
        println!("décor : {:?}", depart.elapsed());
        let depart = std::time::Instant::now();
        assert!(Avatars::default().obtenir(&Bonhomme::default(), false, 64).is_some());
        println!("avatar : {:?}", depart.elapsed());
    }

    #[test]
    fn chaque_decor_se_charge() {
        for d in [Decor::Salon, Decor::Campement] {
            assert!(decor(d, false).is_some() && decor(d, true).is_some());
        }
    }

    #[test]
    fn filtre_css_des_maquettes() {
        assert_eq!(filtre_maquettes([0, 0, 0]), [0, 0, 0]);
        assert_eq!(filtre_maquettes([255, 255, 255]), [255, 255, 255]);
        assert_eq!(filtre_maquettes([128, 128, 128]), [128, 128, 128]);
        assert_eq!(filtre_maquettes([200, 100, 50]), [220, 95, 33]);
        assert_eq!(filtre_maquettes([255, 0, 0]), [255, 0, 0]);
    }

    #[test]
    fn seule_la_matiere_principale_change_de_couleur() {
        for accessoire in Accessoire::TOUS.iter().copied() {
            let de = |couleur_accessoire| {
                let b = Bonhomme {
                    accessoire: Some(accessoire),
                    couleur_accessoire,
                    ..Bonhomme::default()
                };
                portrait(&b, false, 475).and_then(|i| i.as_bytes(0).map(<[u8]>::to_vec))
            };
            let origine = de(None).unwrap();
            let brique = de(Some(CouleurAccessoire::Brique)).unwrap();
            assert_eq!(origine.len(), 306 * 475 * 4);
            assert_eq!(origine != brique, !accessoire.suit_le_corps(), "{accessoire:?}");
        }
    }

    #[test]
    fn avatar_rond_et_garde_en_cache() {
        let mut avatars = Avatars::default();
        let b = Bonhomme::default();
        let un = avatars.obtenir(&b, false, 48).unwrap();
        let deux = avatars.obtenir(&b, false, 48).unwrap();
        assert_eq!(un.id, deux.id);
        let octets = un.as_bytes(0).unwrap();
        assert_eq!(octets[3], 0, "coin transparent");
        assert_eq!(octets[(24 * 48 + 24) * 4 + 3], 255, "centre opaque");
    }
}
