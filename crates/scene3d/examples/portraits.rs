//! Une planche : les onze familles, en avatar puis en pied.
//! `portraits <sortie.png> [côté]`
use protocole::{Famille, Recette};
use scene3d::{
    gpu::Rendu,
    portrait::{Cadrage, Solo},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let sortie = args.next().ok_or("portraits <sortie.png> [côté]")?;
    let cote: usize = args.next().map_or(Ok(200), |c| c.parse())?;
    let mut rendu = Rendu::new()?;
    let (l, h) = (cote * Famille::TOUS.len(), cote * 2);
    let mut planche = vec![255; l * h * 4];
    for (x, famille) in Famille::TOUS.iter().enumerate() {
        let mut solo = Solo::new(Recette::de(*famille), 1);
        for _ in 0..45 {
            solo.avance(1. / 30., true);
        }
        for (y, cadrage) in [Cadrage::Tete, Cadrage::Entier].into_iter().enumerate() {
            solo.cadre(cadrage, 1.);
            let image = rendu.image(&solo.vue(), [cote as u32; 2])?;
            for (i, p) in image.as_chunks::<4>().0.iter().enumerate() {
                let o = ((y * cote + i / cote) * l + x * cote + i % cote) * 4;
                // Posé sur un gris moyen, pour voir la transparence.
                for (c, v) in [p[2], p[1], p[0]].into_iter().enumerate() {
                    let v = u32::from(v) * u32::from(p[3]) + 120 * (255 - u32::from(p[3]));
                    planche[o + c] = (v / 255) as u8;
                }
            }
        }
    }
    let fichier = std::io::BufWriter::new(std::fs::File::create(sortie)?);
    let mut png = png::Encoder::new(fichier, l as u32, h as u32);
    png.set_color(png::ColorType::Rgba);
    png.write_header()?.write_image_data(&planche)?;
    Ok(())
}
