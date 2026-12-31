//! Temps de chaque partie d'une image d'une pièce habitée, la nuit.
//! usage : mesure 1,5,10 [LxH] [image.png] [--rythme] [--piece=lagon]
//!
//! Les images s'enchaînent, ou suivent les soixante par seconde de l'application avec `--rythme`.
//! La fréquence de la carte varie sans cesse : toutes les cinquante images, le pilote NVIDIA la
//! donne et les durées sont ramenées à 2 100 MHz. La copie n'en dépend pas, elle reste brute.
use std::{
    fs::File,
    io::BufWriter,
    process::Command,
    time::{Duration, Instant},
};

use protocole::{Decor, Recette};
use scene3d::{
    gpu::{Durees, Rendu},
    pieces::Piece,
    vie::Etat,
    vivante::Scene,
};

type R<T> = Result<T, Box<dyn std::error::Error>>;
const PAS: f64 = 1. / 60.;
const IMAGES: usize = 400;

fn mediane(v: impl Iterator<Item = f32>) -> f32 {
    let mut v: Vec<_> = v.collect();
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(f32::NAN)
}
const PLEINE: f32 = 2100.;
/// Fréquence de la carte en MHz.
fn frequence() -> Option<f32> {
    let sortie = Command::new("nvidia-smi")
        .args(["--query-gpu=clocks.gr", "--format=csv,noheader,nounits"])
        .output()
        .ok()?;
    String::from_utf8_lossy(&sortie.stdout).lines().next()?.trim().parse().ok()
}
/// Mémoire privée du processus, en Mo (Windows).
fn memoire(etape: &str) {
    let demande = format!("(Get-Process -Id {}).PrivateMemorySize64 / 1MB", std::process::id());
    if let Ok(s) = Command::new("powershell").args(["-NoProfile", "-c", &demande]).output() {
        println!("  mémoire, {etape} : {} Mo", String::from_utf8_lossy(&s.stdout).trim());
    }
}
fn ecrit(chemin: &str, [l, h]: [u32; 2], mut pixels: Vec<u8>) -> R<()> {
    for p in pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    let mut e = png::Encoder::new(BufWriter::new(File::create(chemin)?), l, h);
    e.set_color(png::ColorType::Rgba);
    e.write_header()?.write_image_data(&pixels)?;
    Ok(())
}
fn avance(s: &mut Scene, i: usize) {
    let t = i as f64 * PAS;
    for id in 1..3 {
        let parle = 0.35 + 0.35 * (t * 9. + id as f64).sin() * (t * 2.3).sin();
        s.etat(id, Etat { parle, ..Etat::default() });
    }
    s.avance(PAS);
}

fn main() -> R<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rythme = args.iter().any(|a| a == "--rythme");
    let piece = args.iter().find_map(|a| a.strip_prefix("--piece=")).unwrap_or("salon");
    let decor = Decor::TOUS.iter().find(|d| format!("{d:?}").to_lowercase() == piece);
    let piece = Piece::from(*decor.ok_or("pièce inconnue")?);
    let mut a = args.iter().filter(|a| !a.starts_with("--"));
    let nombres =
        a.next().ok_or("usage : mesure 1,5,10 [LxH] [image.png] [--rythme] [--piece=lagon]")?;
    let (l, h) = a.next().map_or("1440x900", String::as_str).split_once('x').ok_or("taille")?;
    let taille: [u32; 2] = [l.parse()?, h.parse()?];
    let sortie = a.next();
    let v: serde_json::Value =
        serde_json::from_str(include_str!("../../../reference/geometrie.json"))?;
    let noms =
        ["Alexis", "Zélie", "Nono", "Baptou", "Kiwi", "Marlo", "Inès", "Tim", "Doudou", "Turbo"];
    memoire("départ");
    let mut rendu = Rendu::new()?;
    memoire("carte ouverte");
    println!("{}, {piece:?}, {} × {}", rendu.carte(), taille[0], taille[1]);
    for n in nombres.split(',') {
        let mut s = Scene::new(piece, true);
        for (i, nom) in noms.iter().take(n.parse()?).enumerate() {
            let mut r = v["personnes"][nom]["recette"].clone();
            r["version"] = 1.into();
            if r.get("effet").is_none() {
                r["effet"] = "auto".into();
            }
            s.entre(i as i64, serde_json::from_value::<Recette>(r)?, false);
        }
        for i in 0..240 {
            avance(&mut s, i);
        }
        s.cadre(f64::from(taille[0]) / f64::from(taille[1]));
        if let Some(sortie) = sortie {
            ecrit(
                &sortie.replace(".png", &format!("-{n}.png")),
                taille,
                rendu.image(&s.vue(), taille)?,
            )?;
        }
        memoire("scène bâtie");
        rendu.image(&s.vue(), taille)?;
        memoire("première image");
        rendu.bilan();
        let (mut passes, mut vie, mut attente) = (Vec::new(), Vec::new(), Vec::new());
        let (mut bloc, mut mhz) = (0, Vec::new());
        let depart = Instant::now();
        for i in 0..IMAGES {
            let debut = Instant::now();
            avance(&mut s, 240 + i);
            s.cadre(f64::from(taille[0]) / f64::from(taille[1]));
            vie.push(debut.elapsed().as_secs_f32() * 1e3);
            rendu.image(&s.vue(), taille)?;
            attente.push(debut.elapsed().as_secs_f32() * 1e3);
            passes.extend(rendu.durees());
            if i % 50 == 49 {
                let f = frequence().unwrap_or(PLEINE);
                mhz.push(f);
                for d in &mut passes[bloc..] {
                    let d: &mut Durees = d;
                    for v in [&mut d.ombres, &mut d.matieres, &mut d.fourrure, &mut d.fin] {
                        *v *= f / PLEINE;
                    }
                }
                bloc = passes.len();
            }
            if rythme {
                let suite = Duration::from_secs_f64((i + 1) as f64 * PAS);
                std::thread::sleep(suite.saturating_sub(depart.elapsed()));
            }
        }
        let m = |f: fn(&Durees) -> f32| mediane(passes.iter().map(f));
        println!(
            "{n:>2} persos : ombres {:.2}, matières {:.2}, fourrure {:.2}, fin {:.2}, copie {:.2}, \
             total {:.2} ms ; vie {:.2} ms, image complète {:.2} ms ({:.0} MHz)",
            m(|d| d.ombres),
            m(|d| d.matieres),
            m(|d| d.fourrure),
            m(|d| d.fin),
            m(|d| d.copie),
            m(|d| d.total()),
            mediane(vie.into_iter()),
            mediane(attente.into_iter()),
            mediane(mhz.into_iter())
        );
        memoire("après les images");
        for id in s.modeles() {
            rendu.oublie(id);
        }
        drop(s);
        rendu.image(&Scene::new(piece, true).vue(), taille)?;
        memoire("tout le monde parti");
    }
    Ok(())
}
