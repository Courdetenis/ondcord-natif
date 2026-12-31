//! Sans carte graphique : une image fixe par pièce, fabriquée par `examples/secours.rs`.
use std::sync::Arc;

use gpui_kit::{Image, ImageFormat};
use scene3d::pieces::Piece;

/// Taille des images livrées. Le cadrage garde la largeur de la pièce, quel que soit le format.
pub const TAILLE: [u32; 2] = [1280, 800];

/// `salon-nuit.jpg`
pub fn nom(piece: Piece, nuit: bool) -> String {
    format!("{piece:?}-{}.jpg", if nuit { "nuit" } else { "jour" }).to_lowercase()
}

pub fn image(piece: Piece, nuit: bool) -> Option<Arc<Image>> {
    let octets = crate::fichier(&format!("secours/{}", nom(piece, nuit)))?;
    Some(Arc::new(Image::from_bytes(ImageFormat::Jpeg, octets.to_vec())))
}

/// Un point de l'image, en part de sa taille, une fois l'image étendue sur toute la zone.
pub fn pose(zone: [f32; 2], [x, y]: [f32; 2]) -> [f32; 2] {
    let image = TAILLE.map(|t| t as f32);
    let k = (zone[0] / image[0]).max(zone[1] / image[1]);
    [
        (zone[0] - image[0] * k) / 2. + x * image[0] * k,
        (zone[1] - image[1] * k) / 2. + y * image[1] * k,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_image_couvre_la_zone_sans_deplacer_son_centre() {
        for zone in [[1440., 900.], [1120., 516.], [400., 900.]] {
            assert_eq!(pose(zone, [0.5; 2]), zone.map(|v| v / 2.));
            let ([g, h], [d, b]) = (pose(zone, [0.; 2]), pose(zone, [1.; 2]));
            assert!(g <= 0.01 && h <= 0.01 && d >= zone[0] - 0.01 && b >= zone[1] - 0.01);
        }
    }

    #[test]
    fn chaque_piece_a_ses_deux_images() {
        for decor in protocole::Decor::TOUS {
            for nuit in [false, true] {
                assert!(image((*decor).into(), nuit).is_some(), "{decor:?}");
            }
        }
    }
}
