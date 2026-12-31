//! Rend une pièce habitée dans un PNG, à comparer à `reference/images/pc` et aux maquettes.
//! usage : scene [salon] [nuit|jour] [LxH] [secondes] [sortie.png] [--silence]
use std::{fs::File, io::BufWriter};

use protocole::Recette;
use scene3d::{gpu::Rendu, pieces::Piece, vie::Etat, vivante::Scene};

type R<T> = Result<T, Box<dyn std::error::Error>>;

fn main() -> R<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let silence = args.iter().any(|a| a == "--silence");
    let a: Vec<&str> = args.iter().map(String::as_str).filter(|a| !a.starts_with("--")).collect();
    let [_, moment, taille, secondes, sortie] = a[..] else {
        return Err("usage : scene salon nuit 1600x900 4 sortie.png".into());
    };
    let (l, h) = taille.split_once('x').ok_or("taille")?;
    let (l, h): (u32, u32) = (l.parse()?, h.parse()?);
    let v: serde_json::Value =
        serde_json::from_str(include_str!("../../../reference/geometrie.json"))?;
    let mut s = Scene::new(Piece::Salon, moment == "nuit");
    for (i, nom) in ["Alexis", "Zélie", "Nono", "Baptou", "Kiwi"].iter().enumerate() {
        let mut r = v["personnes"][nom]["recette"].clone();
        r["version"] = 1.into();
        if r.get("effet").is_none() {
            r["effet"] = "auto".into();
        }
        s.entre(i as i64, serde_json::from_value::<Recette>(r)?, false);
    }
    let mut rendu = Rendu::new()?;
    let n = (secondes.parse::<f64>()? * 60.) as usize;
    for i in 0..n {
        let t = i as f64 / 60.;
        for id in 0..5 {
            // Zélie et Nono parlent, Kiwi est muet.
            let parle = if silence || !(1..=2).contains(&id) {
                0.
            } else {
                0.35 + 0.35 * (t * 9. + id as f64).sin() * (t * 2.3).sin()
            };
            s.etat(id, Etat { parle, muet: id == 4, ..Etat::default() });
        }
        s.avance(1. / 60.);
    }
    s.cadre(f64::from(l) / f64::from(h));
    let mut pixels = rendu.image(&s.vue(), [l, h])?;
    for p in pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    let mut e = png::Encoder::new(BufWriter::new(File::create(sortie)?), l, h);
    e.set_color(png::ColorType::Rgba);
    e.write_header()?.write_image_data(&pixels)?;
    println!("{sortie} : {:?} ms sur {}", rendu.duree_gpu(), rendu.carte());
    println!("{:?}", s.noms());
    Ok(())
}
