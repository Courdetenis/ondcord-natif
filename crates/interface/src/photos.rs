//! Photos de profil : lues, recadrées ici avant l'envoi, puis mises à la taille de chaque avatar.
//! Et les aperçus animés de la recherche de GIF.

use std::{io::Cursor, sync::Arc};

use gpui_kit::{App, RenderImage};
use image::{
    AnimationDecoder as _, Delay, DynamicImage, Frame, ImageDecoder as _, ImageFormat, ImageReader,
    RgbaImage,
    codecs::{gif::GifDecoder, webp::WebPDecoder},
    imageops,
};

/// Côté de la photo envoyée : assez pour le plus grand portrait sur un écran à deux fois l'échelle.
pub(crate) const COTE: u32 = 512;
/// Côté gardé pour recadrer : net jusqu'au plus fort agrandissement.
const TRAVAIL: u32 = 2048;
const COTE_MAX: u32 = 12_000;
/// Un avatar ne sert que dans une dizaine de tailles ; au-delà, les plus anciennes sortent.
const TAILLES: usize = 12;

/// Décode et redresse. `None` : abîmée, trop grande ou d'un autre format.
pub(crate) fn lire(octets: &[u8]) -> Option<RgbaImage> {
    let mut lecteur = ImageReader::new(Cursor::new(octets)).with_guessed_format().ok()?;
    if !matches!(lecteur.format()?, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP) {
        return None;
    }
    let mut limites = image::Limits::default();
    (limites.max_image_width, limites.max_image_height) = (Some(COTE_MAX), Some(COTE_MAX));
    lecteur.limits(limites);
    let mut decodeur = lecteur.into_decoder().ok()?;
    let sens = decodeur.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decodeur).ok()?;
    image.apply_orientation(sens);
    if image.width().max(image.height()) > TRAVAIL {
        image = image.resize(TRAVAIL, TRAVAIL, imageops::FilterType::Triangle);
    }
    Some(image.into_rgba8())
}

/// Coin et côté du carré gardé, en pixels de l'image. `centre` est en fraction de l'image et revient
/// au bord quand le carré en sortirait ; `zoom` commence à 1, tout le petit côté.
pub(crate) fn cadre((l, h): (u32, u32), centre: (f32, f32), zoom: f32) -> (f32, f32, f32) {
    let (l, h) = (l as f32, h as f32);
    let cote = l.min(h) / zoom.max(1.);
    let coin = |part: f32, total: f32| (part * total - cote / 2.).clamp(0., total - cote);
    (coin(centre.0, l), coin(centre.1, h), cote)
}

/// Le carré choisi, en PNG.
pub(crate) fn recadrer(image: &RgbaImage, centre: (f32, f32), zoom: f32) -> Option<Vec<u8>> {
    let (x, y, cote) = cadre(image.dimensions(), centre, zoom);
    let cote = (cote as u32).max(1);
    let carre = imageops::crop_imm(image, x as u32, y as u32, cote, cote).to_image();
    let carre = imageops::resize(&carre, COTE, COTE, imageops::FilterType::Lanczos3);
    let mut octets = Cursor::new(Vec::new());
    carre.write_to(&mut octets, ImageFormat::Png).ok()?;
    Some(octets.into_inner())
}

/// GPUI attend du BGRA.
fn bgra(mut image: RgbaImage) -> RgbaImage {
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    image
}

pub(crate) fn texture(image: RgbaImage) -> Arc<RenderImage> {
    Arc::new(RenderImage::new(vec![Frame::new(bgra(image))]))
}

/// Images gardées par seconde d'un GIF, et en tout.
const CADENCE: f32 = 12.;
const IMAGES: usize = 40;

/// Un GIF ou un WebP animé, le petit côté réduit à cette taille, sans dépasser cette mémoire. Trop
/// long, il garde toute sa durée avec moins d'images par seconde.
pub(crate) fn vignette_animee(
    octets: &[u8],
    cote: u32,
    memoire: usize,
) -> Option<Arc<RenderImage>> {
    let lecteur = Cursor::new(octets);
    let images = match image::guess_format(octets).ok()? {
        ImageFormat::Gif => GifDecoder::new(lecteur).ok()?.into_frames(),
        ImageFormat::WebP => {
            let decodeur = WebPDecoder::new(lecteur).ok()?;
            if !decodeur.has_animation() {
                return Some(texture(reduire(&lire(octets)?, cote)));
            }
            decodeur.into_frames()
        }
        _ => return Some(texture(reduire(&lire(octets)?, cote))),
    };
    // Une image de trop se fond dans la précédente, qui dure d'autant plus longtemps.
    let mut gardees: Vec<(RgbaImage, f32)> = Vec::new();
    let mut pas = 1000. / CADENCE;
    let mut max = IMAGES;
    for image in images.map_while(Result::ok) {
        let (numerateur, denominateur) = image.delay().numer_denom_ms();
        let duree = numerateur as f32 / denominateur.max(1) as f32;
        if let Some((_, avant)) = gardees.last_mut()
            && *avant < pas
        {
            *avant += duree;
            continue;
        }
        gardees.push((bgra(reduire(image.buffer(), cote)), duree));
        max = max.min(memoire / gardees[0].0.len()).max(1);
        if gardees.len() > max {
            // Une sur deux s'en va, la suivante lui donne sa durée.
            pas *= 2.;
            let mut anciennes = std::mem::take(&mut gardees).into_iter();
            while let Some((image, duree)) = anciennes.next() {
                let suivante = anciennes.next().map_or(0., |(_, duree)| duree);
                gardees.push((image, duree + suivante));
            }
        }
    }
    let images = gardees.into_iter().map(|(image, duree)| {
        // Les navigateurs aussi remplacent une durée absurde par un dixième de seconde.
        let duree = if duree < 20. { 100 } else { duree as u32 };
        Frame::from_parts(image, 0, 0, Delay::from_numer_denom_ms(duree, 1))
    });
    let images: Vec<_> = images.collect();
    (!images.is_empty()).then(|| Arc::new(RenderImage::new(images)))
}

/// Le petit côté à cette taille, sans agrandir.
fn reduire(image: &RgbaImage, cote: u32) -> RgbaImage {
    let (l, h) = image.dimensions();
    let echelle = (cote as f32 / l.min(h).max(1) as f32).min(1.);
    let taille = |x: u32| ((x as f32 * echelle).round() as u32).max(1);
    imageops::thumbnail(image, taille(l), taille(h))
}

/// Une photo reçue. GPUI réduit mal une grande image : chaque taille est préparée une fois.
pub(crate) struct Photo {
    image: RgbaImage,
    tailles: Vec<(u32, Arc<RenderImage>)>,
}

impl Photo {
    pub fn lire(octets: &[u8]) -> Option<Self> {
        let mut image = lire(octets)?;
        // Toujours le cas de ce que l'application envoie ; borne la mémoire pour le reste.
        if image.width().max(image.height()) > COTE || image.width() != image.height() {
            image = lire(&recadrer(&image, (0.5, 0.5), 1.)?)?;
        }
        Some(Self { image, tailles: Vec::new() })
    }

    /// Rend aussi la mémoire de la carte graphique.
    pub fn liberer(self, cx: &mut App) {
        for (_, image) in self.tailles {
            cx.drop_image(image, None);
        }
    }

    pub fn obtenir(&mut self, pixels: u32) -> Arc<RenderImage> {
        let pixels = pixels.clamp(1, COTE);
        if let Some((_, prete)) = self.tailles.iter().find(|(p, _)| *p == pixels) {
            return prete.clone();
        }
        let filtre = imageops::FilterType::Triangle;
        let prete = texture(imageops::resize(&self.image, pixels, pixels, filtre));
        if self.tailles.len() == TAILLES {
            self.tailles.remove(0);
        }
        self.tailles.push((pixels, prete.clone()));
        prete
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn le_cadre_reste_dans_l_image() {
        assert_eq!(cadre((400, 200), (0.5, 0.5), 1.), (100., 0., 200.));
        assert_eq!(cadre((400, 200), (0., 1.), 2.), (0., 100., 100.));
        assert_eq!(cadre((400, 200), (9., -9.), 1.), (200., 0., 200.));
    }

    #[test]
    fn la_partie_choisie_part_en_carre() {
        // Moitié gauche rouge, moitié droite bleue.
        let image = RgbaImage::from_fn(400, 200, |x, _| {
            image::Rgba(if x < 200 { [255, 0, 0, 255] } else { [0, 0, 255, 255] })
        });
        let envoyee = recadrer(&image, (1., 0.5), 1.).unwrap();
        let relue = lire(&envoyee).unwrap();
        assert_eq!(relue.dimensions(), (COTE, COTE));
        assert_eq!(relue.get_pixel(5, 5).0, [0, 0, 255, 255]);

        let mut photo = Photo::lire(&envoyee).unwrap();
        assert!(Arc::ptr_eq(&photo.obtenir(64), &photo.obtenir(64)));
        assert_eq!(photo.obtenir(64).size(0).width.0, 64);
        let gif = include_bytes!("../../../assets/discussion/gif-danse.gif");
        let animee = vignette_animee(gif, 32, usize::MAX).unwrap();
        assert!((2..=IMAGES).contains(&animee.frame_count()));
        assert_eq!(animee.size(0).width.0.min(animee.size(0).height.0), 32);
        assert!(vignette_animee(b"GIF89a", 32, usize::MAX).is_none());
        // À l'étroit : moins d'images, la même durée.
        let duree = |image: &RenderImage| -> Duration {
            (0..image.frame_count()).map(|i| Duration::from(image.delay(i))).sum()
        };
        let etroite = vignette_animee(gif, 32, 5 * 32 * 32 * 4).unwrap();
        assert!((2..=5).contains(&etroite.frame_count()), "{}", etroite.frame_count());
        let ecart = duree(&animee).abs_diff(duree(&etroite));
        assert!(ecart < Duration::from_millis(50), "{ecart:?}");
        assert_eq!(vignette_animee(gif, 32, 0).unwrap().frame_count(), 1);

        assert!(lire(b"GIF89a").is_none() && Photo::lire(b"rien").is_none());
    }
}
