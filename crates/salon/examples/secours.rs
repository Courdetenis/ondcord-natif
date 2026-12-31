//! Refait les images affichées sans carte graphique, une par pièce et par moment.
//!
//! ```text
//! ./outils/compiler.sh run --release -p salon --example secours
//! ```
//!
//! À relancer quand une pièce change.
use std::{error::Error, fs, path::Path};

use image::{ExtendedColorType, codecs::jpeg::JpegEncoder};
use protocole::Decor;
use salon::secours::{TAILLE, nom};
use scene3d::{gpu::Rendu, pieces::Piece, vivante::Scene};

fn main() -> Result<(), Box<dyn Error>> {
    let dossier = Path::new(env!("CARGO_MANIFEST_DIR")).join("secours");
    fs::create_dir_all(&dossier)?;
    let mut rendu = Rendu::new()?;
    for piece in Decor::TOUS.iter().map(|d| Piece::from(*d)) {
        for nuit in [false, true] {
            let mut s = Scene::new(piece, nuit);
            // Fumées, bulles et lampe à lave ont le temps de s'installer.
            for _ in 0..240 {
                s.avance(1. / 60.);
            }
            s.cadre(f64::from(TAILLE[0]) / f64::from(TAILLE[1]));
            let pixels = rendu.image(&s.vue(), TAILLE)?;
            let rvb: Vec<u8> =
                pixels.as_chunks::<4>().0.iter().flat_map(|[b, v, r, _]| [*r, *v, *b]).collect();
            let mut jpeg = Vec::new();
            JpegEncoder::new_with_quality(&mut jpeg, 88).encode(
                &rvb,
                TAILLE[0],
                TAILLE[1],
                ExtendedColorType::Rgb8,
            )?;
            let chemin = dossier.join(nom(piece, nuit));
            fs::write(&chemin, &jpeg)?;
            println!("{} : {} Ko", chemin.display(), jpeg.len() / 1000);
        }
    }
    Ok(())
}
