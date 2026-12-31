//! Fabrique nos images à comparer à `reference/images` : pièces, gestes, familles.
//! usage : planches <dossier> [pieces|gestes|familles] [filtre]
use std::{fs::File, io::BufWriter, path::Path};

use protocole::{Decor, Famille, Recette};
use scene3d::{
    gpu::Rendu,
    portrait::{Cadrage, Solo},
    vie::{Etat, Geste, TOUS},
    vivante::Scene,
};

type R<T> = Result<T, Box<dyn std::error::Error>>;

fn enregistre(fichier: &Path, l: u32, h: u32, mut bvra: Vec<u8>) -> R<()> {
    // Posé sur le fond sombre des images de référence.
    let fond = [0x24, 0x12, 0x25];
    for p in bvra.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        let a = u32::from(p[3]);
        for (c, f) in p.iter_mut().zip(fond) {
            *c = ((u32::from(*c) * a + f * (255 - a)) / 255) as u8;
        }
        p[3] = 255;
    }
    let mut e = png::Encoder::new(BufWriter::new(File::create(fichier)?), l, h);
    e.set_color(png::ColorType::Rgba);
    e.write_header()?.write_image_data(&bvra)?;
    println!("{}", fichier.display());
    Ok(())
}

/// Les amis fictifs de `gens.js`.
fn recette(personnes: &serde_json::Value, nom: &str) -> R<Recette> {
    let mut r = personnes[nom]["recette"].clone();
    r["version"] = 1.into();
    if r.get("effet").is_none() {
        r["effet"] = "auto".into();
    }
    Ok(serde_json::from_value(r)?)
}

fn main() -> R<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dossier = Path::new(args.first().ok_or("planches <dossier> [sorte] [filtre]")?);
    let sorte = args.get(1).map_or("", String::as_str);
    let filtre = args.get(2).map_or("", String::as_str);
    std::fs::create_dir_all(dossier)?;
    let v: serde_json::Value =
        serde_json::from_str(include_str!("../../../reference/geometrie.json"))?;
    let gens = &v["personnes"];
    let mut rendu = Rendu::new()?;

    // `piece()` de `reference/images.js` : cent pas, les mêmes gens aux mêmes places.
    for d in Decor::TOUS.iter().filter(|_| sorte.is_empty() || sorte == "pieces") {
        const FOULE: [&str; 6] = ["Alexis", "Zélie", "Nono", "Baptou", "Kiwi", "Marlo"];
        let (noms, parlent): (Vec<&str>, &[&str]) = match d {
            Decor::Salon => (FOULE[..5].into(), &["Nono"]),
            Decor::Campement => {
                (vec!["Zélie", "Alexis", "Nono", "Baptou", "Marlo"], &["Zélie", "Alexis"])
            }
            Decor::Toit => ([&FOULE[..], &["Tim"]].concat(), &["Baptou"]),
            Decor::Station => ([&FOULE[..], &["Inès", "Tim"]].concat(), &["Nono"]),
            Decor::Lagon => ([&FOULE[..], &["Tim"]].concat(), &["Alexis"]),
        };
        for (nuit, moment) in [(true, "nuit"), (false, "jour")] {
            let nom = format!("{d:?}-{moment}").to_lowercase();
            if !nom.contains(filtre) {
                continue;
            }
            let mut s = Scene::new((*d).into(), nuit);
            for _ in 0..180 {
                s.avance(1. / 30.);
            }
            for (i, n) in noms.iter().enumerate() {
                s.entre(i as i64, recette(gens, n)?, false);
                let parle = if parlent.contains(n) { 0.75 } else { 0. };
                s.etat(i as i64, Etat { parle, ..Etat::default() });
            }
            for _ in 0..100 {
                s.avance(1. / 30.);
            }
            let (l, h) = (2240, 1032);
            s.cadre(f64::from(l) / f64::from(h));
            let image = rendu.image(&s.vue(), [l, h])?;
            enregistre(&dossier.join(format!("{nom}.png")), l, h, image)?;
            for m in s.modeles() {
                rendu.oublie(m);
            }
        }
    }
    // Douze gestes en six temps, comme `solo()`.
    for g in TOUS.into_iter().filter(|_| sorte.is_empty() || sorte == "gestes") {
        let nom = format!("{g:?}").to_lowercase();
        if !nom.contains(filtre) {
            continue;
        }
        // Les mêmes acteurs que dans `reference/images/gestes`.
        let acteur = match g {
            Geste::Danse => "Baptou",
            Geste::Sursaut | Geste::Coeur => "Kiwi",
            Geste::Applaudir | Geste::Etirement => "Doudou",
            Geste::Saut => "Inès",
            Geste::Facepalm => "Zappy",
            _ => "Zélie",
        };
        let mut bande = vec![0; 1800 * 300 * 4];
        for i in 0..6usize {
            let mut solo = Solo::new(recette(gens, acteur)?, 1);
            solo.joue(g);
            let n = (g.duree() * [0.08, 0.25, 0.42, 0.58, 0.75, 0.92][i] * 30.).round() as usize;
            for _ in 0..n {
                solo.avance(1. / 30., true);
            }
            solo.cadre(Cadrage::Geste, 1.);
            let image = rendu.image(&solo.vue(), [300, 300])?;
            for (y, ligne) in image.as_chunks::<1200>().0.iter().enumerate() {
                let o = (y * 1800 + i * 300) * 4;
                bande[o..o + 1200].copy_from_slice(ligne);
            }
            for m in solo.modeles() {
                rendu.oublie(m);
            }
        }
        enregistre(&dossier.join(format!("geste-{nom}.png")), 1800, 300, bande)?;
    }
    for f in Famille::TOUS.iter().filter(|_| sorte.is_empty() || sorte == "familles") {
        let nom = format!("{f:?}").to_lowercase();
        if !nom.contains(filtre) {
            continue;
        }
        let mut solo = Solo::new(Recette::de(*f), 1);
        for _ in 0..90 {
            solo.avance(1. / 30., true);
        }
        solo.cadre(Cadrage::Entier, 360. / 320.);
        let image = rendu.image(&solo.vue(), [360, 320])?;
        enregistre(&dossier.join(format!("famille-{nom}.png")), 360, 320, image)?;
        for m in solo.modeles() {
            rendu.oublie(m);
        }
    }
    Ok(())
}
