//! Les portraits du moteur face à ceux des maquettes (`maquettes/html/r/`).
//! `portraits <dossier de sortie> [dossier r/]`
//!
//! `familles.png` : les onze familles, en avatar puis en carte. `avatars.png` : les amis des
//! maquettes, les nôtres au-dessus des leurs. `gestes.png` : les dix gestes, pareil.
use std::{path::Path, time::Instant};

use protocole::{Effet, Famille, Geste, Recette};
use scene3d::{
    gpu::Rendu,
    portrait::{Cadrage, Dessin, SOBRE, Solo, VITRINE, amis},
    vie,
};

struct Planche {
    pixels: Vec<u8>,
    l: usize,
    cote: usize,
}
impl Planche {
    fn new(colonnes: usize, rangs: usize, cote: usize) -> Self {
        let l = cote * colonnes;
        // Gris moyen, pour voir la transparence.
        let pixels = [120, 120, 120, 255].repeat(l * cote * rangs);
        Self { pixels, l, cote }
    }
    /// Pose une image carrée, dans l'ordre RVB ou BVR.
    fn pose(&mut self, x: usize, y: usize, image: &[u8], bvr: bool) {
        for (i, p) in image.as_chunks::<4>().0.iter().enumerate() {
            let o = ((y * self.cote + i / self.cote) * self.l + x * self.cote + i % self.cote) * 4;
            let rvb = if bvr { [p[2], p[1], p[0]] } else { [p[0], p[1], p[2]] };
            for (c, v) in rvb.into_iter().enumerate() {
                let v = u32::from(v) * u32::from(p[3]) + 120 * (255 - u32::from(p[3]));
                self.pixels[o + c] = (v / 255) as u8;
            }
        }
    }
    fn ecrit(&self, chemin: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let fichier = std::io::BufWriter::new(std::fs::File::create(chemin)?);
        let h = self.pixels.len() / 4 / self.l;
        let mut png = png::Encoder::new(fichier, self.l as u32, h as u32);
        png.set_color(png::ColorType::Rgba);
        png.write_header()?.write_image_data(&self.pixels)?;
        Ok(())
    }
}

/// Une image de référence réduite à `cote`, au plus proche.
fn lit(chemin: &Path, cote: usize) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let fichier = std::io::BufReader::new(std::fs::File::open(chemin)?);
    let mut lecteur = png::Decoder::new(fichier).read_info()?;
    let mut octets = vec![0; lecteur.output_buffer_size().ok_or("image trop grande")?];
    let i = lecteur.next_frame(&mut octets)?;
    let (l, h) = (i.width as usize, i.height as usize);
    let n = i.color_type.samples();
    Ok((0..cote * cote)
        .flat_map(|p| {
            let o = (p / cote * h / cote * l + p % cote * l / cote) * n;
            let a = if n == 4 { octets[o + 3] } else { 255 };
            [octets[o], octets[o + 1], octets[o + 2], a]
        })
        .collect())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let sortie = args.next().ok_or("portraits <dossier de sortie> [dossier r/]")?;
    let sortie = Path::new(&sortie);
    let r = args.next().unwrap_or_else(|| "maquettes/html/r".into());
    let r = Path::new(&r);
    let mut rendu = Rendu::new()?;
    let cote = 240;
    let taille = [cote as u32; 2];
    let pose = [1.1, 0., 0.12];

    let mut familles = Planche::new(Famille::TOUS.len(), 2, cote);
    for (x, famille) in Famille::TOUS.iter().enumerate() {
        let mut d = Dessin::new(Recette::de(*famille));
        familles.pose(x, 0, &d.image(&mut rendu, pose, Cadrage::Tete, taille, true)?, true);
        d.entoure(SOBRE);
        familles.pose(x, 1, &d.image(&mut rendu, pose, Cadrage::Entier, taille, true)?, true);
    }
    familles.ecrit(&sortie.join("familles.png"))?;

    // Ce que coûtent un avatar de 72 pixels et les douze images de sa bouche.
    for (nom, recette) in [("laine", amis()[1]), ("poils", amis()[0])] {
        let debut = Instant::now();
        let mut d = Dessin::new(recette);
        d.image(&mut rendu, pose, Cadrage::Tete, [72; 2], true)?;
        let fixe = debut.elapsed();
        for i in 0..12 {
            let q = [1.1 + f64::from(i) / 15., 0.6, 0.12];
            d.image(&mut rendu, q, Cadrage::Tete, [72; 2], true)?;
        }
        println!("{nom} : avatar {fixe:?}, bouche en plus {:?}", debut.elapsed() - fixe);
    }

    let noms = ["Alexis", "Zélie", "Nono", "Baptou", "Kiwi", "Marlo", "Inès", "Tim"];
    let autres = ["Doudou", "Turbo", "Zappy"];
    let mut avatars = Planche::new(amis().len(), 2, cote);
    for (x, (recette, nom)) in amis().into_iter().zip(noms.into_iter().chain(autres)).enumerate() {
        let mut d = Dessin::new(recette);
        avatars.pose(x, 0, &d.image(&mut rendu, pose, Cadrage::Tete, taille, true)?, true);
        avatars.pose(x, 1, &lit(&r.join(format!("av-{nom}0.png")), cote)?, false);
    }
    avatars.ecrit(&sortie.join("avatars.png"))?;

    // Les acteurs du menu des gestes de la maquette 55.
    let acteurs = [1, 1, 3, 4, 8, 6, 4, 1, 10, 8];
    let mut gestes = Planche::new(Geste::TOUS.len(), 2, cote);
    for (x, geste) in Geste::TOUS.iter().enumerate() {
        let mut solo = Solo::new(amis()[acteurs[x]], 1);
        let g = vie::Geste::from(*geste);
        solo.joue(g);
        for _ in 0..(g.duree() * 15.).round() as usize {
            solo.avance(1. / 30., true);
        }
        solo.cadre(Cadrage::Geste, 1.);
        gestes.pose(x, 0, &rendu.image(&solo.vue(), taille)?, true);
        let nom = format!("ge-{}.png", format!("{geste:?}").to_lowercase());
        gestes.pose(x, 1, &lit(&r.join(nom), cote)?, false);
    }
    gestes.ecrit(&sortie.join("gestes.png"))?;

    // Les cartes d'effet de la maquette 54.
    let mut effets = Planche::new(Effet::TOUS.len(), 1, cote);
    for (x, effet) in Effet::TOUS.iter().enumerate() {
        let mut d = Dessin::new(Recette { effet: *effet, ..Recette::de(Famille::Farceur) });
        d.entoure(VITRINE);
        effets.pose(x, 0, &d.image(&mut rendu, pose, Cadrage::Entier, taille, true)?, true);
    }
    effets.ecrit(&sortie.join("effets.png"))?;
    Ok(())
}
