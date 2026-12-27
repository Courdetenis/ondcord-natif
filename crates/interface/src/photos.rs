//! Photos de profil : lues, recadrées ici avant l'envoi, puis mises à la taille de chaque avatar.

use std::{io::Cursor, sync::Arc};

use gpui_kit::RenderImage;
use image::{
    DynamicImage, Frame, ImageDecoder as _, ImageFormat, ImageReader, RgbaImage, imageops,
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
pub(crate) fn texture(mut image: RgbaImage) -> Arc<RenderImage> {
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(image)]))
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
        assert!(lire(b"GIF89a").is_none() && Photo::lire(b"rien").is_none());
    }
}
