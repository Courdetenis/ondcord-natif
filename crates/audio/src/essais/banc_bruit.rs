//! Banc du bruit de micro : de vraies voix (fichiers WAV mono 48 kHz du dossier `ONDCORD_VOIX`), un
//! souffle de casque et de petits chocs.
use super::{Alea, Distante, PIECE, Scene, dbfs, ecrire_wav, jouer};
use crate::Commun;
use crate::apm::{Apm, Gain, ReglagesApm};
use crate::chaine::*;
use crate::traitement::Porte;
use media_api::{ProfilEcoute, ReductionBruit, ReglagesAudio};

const DEBUT: usize = 15 * CADENCE;
const CHOC: usize = 2 * CADENCE;

fn signal(voix: &[f32], souffle: f32) -> (Vec<f32>, Vec<f32>) {
    let mut alea = Alea::new(5);
    let mut propre = vec![0.0; DEBUT];
    propre.extend(voix);
    propre.extend(vec![0.0; CADENCE]);
    let g = 1.73 * 10f32.powf(souffle / 20.0);
    let sale = propre.iter().enumerate().map(|(i, x)| {
        // Un choc toutes les deux secondes : le clavier, le bras du casque, la table.
        let k = i % CHOC;
        let choc =
            if (CHOC..DEBUT).contains(&i) { 0.25 * (-(k as f32) / 500.0).exp() } else { 0.0 };
        x + (g + choc) * alea.entre(-1.0, 1.0)
    });
    let sale = sale.collect();
    (propre, sale)
}

fn lire(nom: &str) -> Vec<f32> {
    let dossier = std::env::var("ONDCORD_VOIX").unwrap();
    let octets = std::fs::read(format!("{dossier}/{nom}.wav")).unwrap();
    let x = octets[46..].as_chunks::<2>().0.iter();
    x.map(|o| 0.5 * i16::from_le_bytes(*o) as f32 / 32768.0).collect()
}

/// Un casque qui souffle, et des chocs : avant le réseau, la porte s'ouvrait 25 % du temps.
#[test]
fn un_choc_n_ouvre_pas_le_micro_sur_le_souffle() {
    for niveau in [-60.0, -50.0, -42.0] {
        let (_, sale) = signal(&[], niveau);
        let reglages = ReglagesApm::from(&ReglagesAudio::default());
        let mut apm = Apm::new(reglages).expect("réglages acceptés");
        let (commun, mut porte) = (Commun::default(), Porte::new().expect("détecteur"));
        let blocs = sale[..DEBUT].as_chunks::<BLOC>().0;
        let passes = blocs.iter().filter(|bloc| {
            let mut traite = [0; BLOC];
            apm.micro(&bloc[..], &mut traite);
            porte.passer(&mut traite, apm.parole(), false, &commun);
            traite.iter().any(|x| *x != 0)
        });
        let part = 100.0 * passes.count() as f32 / blocs.len() as f32;
        println!("chocs sur un souffle à {niveau} dBFS : {part:.0} % du temps envoyé");
        assert!(part < 8.0, "{niveau} : {part} %");
    }
}

/// Le réseau ne doit pas abîmer la voix pendant que l'autre parle, au casque ou sur enceintes.
#[test]
#[ignore = "demande des voix dans ONDCORD_VOIX"]
fn a_deux() {
    use ProfilEcoute::{Casque, Enceintes};
    for nom in ["voix0", "voix1"] {
        let vraie = lire(nom).leak();
        for (cas, profil, distante, couplage) in [
            ("casque, seul", Casque, Distante::Rien, None),
            ("casque, à deux", Casque, Distante::Voix, None),
            ("casque, partage", Casque, Distante::Partage, None),
            ("enceintes, à deux", Enceintes, Distante::Voix, Some(-16.0)),
        ] {
            let locale = if couplage.is_some() { 6.0 } else { 0.0 };
            let scene = Scene { vraie, profil, distante, couplage, locale, ..PIECE };
            let [sans, avec] = [false, true].map(|reseau| {
                let b = jouer(&Scene { reseau, ..scene });
                (b.hachee(locale + 0.5), b.perdue(&b.envoye, locale + 0.5))
            });
            println!(
                "{nom}, {cas} : hachée, envoyée en moins : sans {sans:.1?} %, avec {avec:.1?} %"
            );
        }
    }
}

#[test]
#[ignore = "demande des voix dans ONDCORD_VOIX"]
fn banc() {
    for voix in ["voix0", "voix1"] {
        let x = lire(voix);
        for souffle in [-60.0, -50.0, -42.0] {
            let (propre, sale) = signal(&x, souffle);
            for (nom, bruit, gain) in [
                ("aucune", ReductionBruit::Aucune, false),
                ("douce", ReductionBruit::Douce, false),
                ("douce+gain", ReductionBruit::Douce, true),
                ("forte", ReductionBruit::Forte, false),
            ] {
                let reglages = ReglagesAudio { bruit, ..Default::default() };
                let mut apm = Apm::new(ReglagesApm::from(&reglages)).unwrap();
                let (commun, mut porte) = (Commun::default(), Porte::new().unwrap());
                let mut gain = gain.then(Gain::new).flatten();
                let mut sortie = Vec::new();
                let debut = std::time::Instant::now();
                for bloc in sale.as_chunks::<BLOC>().0 {
                    let mut t = [0i16; BLOC];
                    apm.micro(bloc, &mut t);
                    porte.passer(&mut t, apm.parole(), false, &commun);
                    if let Some(g) = &mut gain {
                        g.passer(&mut t);
                    }
                    sortie.extend(t.map(|v| v as f32 / 32768.0));
                }
                let cout = debut.elapsed().as_secs_f32() / sortie.len() as f32 * 48_000.0 * 100.0;
                // Le souffle derrière un choc : de 60 à 500 ms après lui.
                let derriere: Vec<f32> =
                    (1..7).flat_map(|c| sortie[c * CHOC + 2880..][..21_120].to_vec()).collect();
                let passe = sortie[CHOC..DEBUT].as_chunks::<BLOC>().0;
                let part = passe.iter().filter(|b| dbfs(&b[..]) > -75.0).count() as f32
                    / passe.len() as f32
                    * 100.0;
                // Le souffle dans les blancs de la parole.
                let blancs: Vec<f32> = (DEBUT / BLOC + 5..propre.len() / BLOC - 3)
                    .filter(|b| dbfs(&propre[(b - 3) * BLOC..][..5 * BLOC]) < -65.0)
                    .flat_map(|b| sortie[b * BLOC..][..BLOC].to_vec())
                    .collect();
                // Part de la voix forte que les autres perdent : plus de 10 dB, à 25 ms près.
                let forts: Vec<usize> = (DEBUT..DEBUT + x.len())
                    .step_by(1024)
                    .filter(|n| dbfs(&propre[*n..][..1024]) > -40.0)
                    .collect();
                let perdus = forts.iter().filter(|n| {
                    let recu = (0..5).map(|k| dbfs(&sortie[**n + 240 * k..][..1024]));
                    recu.fold(-120.0, f32::max) < dbfs(&propre[**n..][..1024]) - 10.0
                });
                let perdus = 100.0 * perdus.count() as f32 / forts.len() as f32;
                println!(
                    "{voix} {souffle} {nom:10} : choc {part:3.0} % passé, derrière {:4.0}, blancs \
                     {:4.0} dBFS, perdue {perdus:4.1} %, voix {:4.0}, \
                     calcul {cout:.2} %",
                    dbfs(&derriere),
                    dbfs(&blancs),
                    dbfs(&sortie[DEBUT..])
                );
                ecrire_wav(&format!("{voix}{souffle}-{nom}"), &sortie);
            }
        }
    }
}
