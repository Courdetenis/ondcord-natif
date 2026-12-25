//! Banc hors ligne : les six tests de docs/04-media.md en signaux de synthèse, A contre B.
//!
//! A est simulé tel que `PlatformAudio` travaille : la référence est seulement ce que le SDK
//! joue, et rien ne compense la dérive. B passe par la vraie `Chaine`, avec tout ce que joue
//! la sortie en référence. L'APM est le même des deux côtés.

use crate::apm::*;
use crate::chaine::*;
use crate::mesures::*;
use crate::signaux::*;
use crate::wav;
use anyhow::Result;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub const APM: ReglagesApm = ReglagesApm { echo: true, bruit: true, gain: false, aec: None };

#[derive(Clone)]
pub struct Scene {
    pub nom: &'static str,
    pub duree: f32,
    pub distante: bool,
    pub musique: bool,
    /// Départs de la corne, en secondes.
    pub sons: &'static [f32],
    /// Moments où la personne au micro parle.
    pub locale: Option<Range<f32>>,
    /// Niveau de l'écho par rapport à ce qui est joué, en dB. La voix locale est à -24 dBFS et
    /// la voix jouée à -20 : à -16 l'écho est 12 dB sous la voix locale, à -4 il l'égale.
    pub couplage: f32,
    pub distorsion: f32,
    pub reverberation: f32,
    /// Horloge du micro par rapport à celle de la sortie, en millionièmes.
    pub derive: f64,
    /// (seconde, dB) : changement du volume système, après la référence.
    pub volume: Option<(f32, f32)>,
    /// De la livraison de la référence au retour dans le micro, en ms.
    pub retard: f32,
    /// Où mesurer l'atténuation de l'écho.
    pub mesure: Range<f32>,
}

pub const MOYEN: Scene = Scene {
    nom: "1a. voix, volume moyen",
    duree: 20.0,
    distante: true,
    musique: false,
    sons: &[],
    locale: None,
    couplage: -16.0,
    distorsion: 0.4,
    reverberation: 0.3,
    derive: 0.0,
    volume: None,
    retard: 45.0,
    mesure: 6.0..20.0,
};

const FORT: Scene =
    Scene { nom: "1b. voix, volume fort", couplage: -4.0, distorsion: 1.5, ..MOYEN };

pub fn six_tests() -> Vec<Scene> {
    let double =
        |base: Scene, nom| Scene { nom, locale: Some(8.0..20.0), mesure: 4.0..8.0, ..base };
    vec![
        MOYEN,
        FORT,
        double(MOYEN, "2a. double parole, moyen"),
        double(FORT, "2b. double parole, fort"),
        Scene {
            nom: "3. musique et voix",
            musique: true,
            locale: Some(12.0..20.0),
            mesure: 6.0..12.0,
            ..MOYEN
        },
        Scene {
            nom: "4. son de soundboard",
            distante: false,
            sons: &[1.0, 5.0, 8.0, 11.0],
            mesure: 5.0..12.5,
            ..MOYEN
        },
        Scene {
            nom: "5a. derive de 100 ppm",
            derive: 100.0,
            duree: 40.0,
            mesure: 20.0..40.0,
            ..MOYEN
        },
        Scene {
            nom: "5b. derive de 300 ppm",
            derive: 300.0,
            duree: 40.0,
            mesure: 20.0..40.0,
            ..MOYEN
        },
        Scene {
            nom: "6. volume +12 dB a 10 s",
            volume: Some((10.0, 12.0)),
            mesure: 10.0..20.0,
            ..MOYEN
        },
        Scene {
            nom: "tout ensemble, fort",
            musique: true,
            sons: &[5.0, 9.0, 13.0, 17.0],
            locale: Some(10.0..20.0),
            mesure: 4.0..10.0,
            derive: 100.0,
            ..FORT
        },
    ]
}

/// Les signaux d'une scène.
pub struct Prise {
    /// Tout ce que joue la sortie, stéréo.
    pub joue: Vec<f32>,
    /// Les seules voix, stéréo : ce que `PlatformAudio` connaît.
    pub voix: Vec<f32>,
    pub micro: Vec<f32>,
    pub locale: Vec<f32>,
}

/// Remplace les voix de synthèse par des enregistrements.
#[derive(Default)]
pub struct Voix {
    pub distante: Option<Vec<f32>>,
    pub locale: Option<Vec<f32>>,
}

fn boucler(source: &[f32], n: usize, tirage: u64) -> Vec<f32> {
    let depart = tirage as usize * source.len() / 7;
    source.iter().copied().cycle().skip(depart).take(n).collect()
}

/// `tirage` change les voix, la pièce et le retard : AEC3 est sensible au moindre détail, un
/// seul essai ne prouve rien.
pub fn jouer(scene: &Scene, voix_fournies: &Voix, tirage: u64) -> Prise {
    let n = echantillons(scene.duree);
    let mut voix_stereo = vec![0.0; 2 * n];
    if scene.distante {
        let mut distante = match &voix_fournies.distante {
            Some(source) => boucler(source, n, tirage),
            None => voix(11 + tirage, 105.0 + 12.0 * tirage as f32, scene.duree),
        };
        niveau(&mut distante, -20.0);
        for (trame, x) in voix_stereo.chunks_exact_mut(2).zip(&distante) {
            trame.fill(*x);
        }
    }
    let mut joue = voix_stereo.clone();
    if scene.musique {
        let mut air = musique(5 + tirage, scene.duree);
        niveau(&mut air, -20.0);
        joue.iter_mut().zip(&air).for_each(|(y, x)| *y += x);
    }
    let mut son = corne();
    niveau(&mut son, -16.0);
    for depart in scene.sons {
        let debut = 2 * echantillons(*depart);
        for (trame, x) in joue[debut..].chunks_exact_mut(2).zip(&son) {
            trame.iter_mut().for_each(|y| *y += x);
        }
    }

    let mut emis = joue.clone();
    if let Some((instant, hausse)) = scene.volume {
        emis[2 * echantillons(instant)..].iter_mut().for_each(|x| *x *= gain(hausse));
    }
    let piece = Piece::new(7 + tirage, scene.reverberation, scene.distorsion);
    let mut echo = piece.ecouter(&emis);
    // Le trajet direct de chaque enceinte a un gain de 1 : deux enceintes en donnent 2.
    let g = gain(scene.couplage) / 2.0;
    echo.iter_mut().for_each(|x| *x *= g);
    let retard = (scene.retard as f64 + 1.7 * tirage as f64) * CADENCE as f64 / 1000.0;
    let echo = autre_horloge(&echo, scene.derive, retard, &Noyau::new());

    let mut locale = vec![0.0; n];
    if let Some(moment) = &scene.locale {
        let (debut, fin) = (echantillons(moment.start), echantillons(moment.end));
        let mut propre = match &voix_fournies.locale {
            Some(source) => boucler(source, fin - debut, tirage),
            None => voix(523 + tirage, 220.0 - 13.0 * tirage as f32, moment.end - moment.start),
        };
        niveau(&mut propre, -24.0);
        locale[debut..fin].copy_from_slice(&propre[..fin - debut]);
    }
    let fond = bruit_de_fond(31, -72.0, n);
    let micro = echo.iter().zip(&locale).zip(&fond).map(|((e, l), f)| e + l + f).collect();
    Prise { joue, voix: voix_stereo, micro, locale }
}

/// Façon A : chaque appareil appelle l'APM à son rythme.
pub fn passer_a(reference: &[f32], micro: &[f32], derive: f64, reglages: ReglagesApm) -> Vec<f32> {
    let mut apm = Apm::new(reglages);
    let mut blocs_reference = reference.chunks_exact(2 * BLOC).enumerate().peekable();
    let mut traite = [0i16; BLOC];
    let mut sortie = Vec::with_capacity(micro.len());
    for (j, bloc) in micro.chunks_exact(BLOC).enumerate() {
        let instant = (j + 1) as f64 / (1.0 + derive * 1e-6);
        while let Some((_, r)) = blocs_reference.next_if(|(k, _)| (*k + 1) as f64 <= instant) {
            apm.reference(r);
        }
        apm.micro(bloc, &mut traite);
        sortie.extend(traite.iter().map(|x| *x as f32 / 32768.0));
    }
    sortie
}

/// Livraison par paquets, comme une vraie carte son.
#[derive(Clone, Copy)]
pub struct Livraison {
    pub paquet_micro: usize,
    pub paquet_reference: usize,
    /// Retard aléatoire de chaque paquet, en ms.
    pub gigue: f32,
    pub montage: Montage,
    /// Indication de retard donnée à l'APM au départ.
    pub indication: Option<i32>,
}

pub const LIVRAISON: Livraison = Livraison {
    paquet_micro: 480,
    paquet_reference: 480,
    gigue: 1.0,
    montage: Montage { apm: APM, marge_ms: 5.0, compenser: true, prefiltre_ms: 0 },
    indication: None,
};

/// Façon B : la `Chaine` du mode en direct, alimentée paquet par paquet.
pub fn passer_b(
    reference: &[f32],
    micro: &[f32],
    derive: f64,
    livraison: Livraison,
) -> (Vec<f32>, f64) {
    let canaux = reference.len() / micro.len();
    let (mut entree_micro, sortie_micro) = file(1, CADENCE);
    let (mut entree_reference, sortie_reference) = file(canaux, CADENCE);
    let mut chaine = Chaine::new(livraison.montage, sortie_micro, sortie_reference);
    if let Some(ms) = livraison.indication {
        chaine.retard(ms);
    }
    let compteurs = Compteurs::default();
    let mut alea = Alea::new(99);
    let mut evenements: Vec<(i64, bool, usize)> = Vec::new();
    let mut ajouter = |est_micro, paquet: usize, cadence: f64| {
        for k in 0..micro.len() / paquet {
            let fin = ((k + 1) * paquet) as f64 / cadence
                + alea.unite() as f64 * livraison.gigue as f64 / 1000.0;
            evenements.push(((fin * 1e9) as i64, est_micro, k * paquet));
        }
    };
    ajouter(false, livraison.paquet_reference, CADENCE as f64);
    ajouter(true, livraison.paquet_micro, CADENCE as f64 * (1.0 + derive * 1e-6));
    evenements.sort_unstable();
    let mut sortie = Vec::with_capacity(micro.len());
    for (ns, est_micro, debut) in evenements {
        if est_micro {
            entree_micro.deposer(&micro[debut..debut + livraison.paquet_micro], ns);
        } else {
            let plage = debut * canaux..(debut + livraison.paquet_reference) * canaux;
            entree_reference.deposer(&reference[plage], ns);
        }
        loop {
            // En direct, le fil de traitement attend 8 ms au plus une référence en retard.
            let trop_attendu = sortie_en_retard(&sortie, ns, derive, livraison.paquet_micro);
            if chaine.bloc(ns, trop_attendu, &compteurs) != Etat::Fait {
                break;
            }
            sortie.extend(chaine.bloc_traite.iter().map(|x| *x as f32 / 32768.0));
            if std::env::var("TRACE").is_ok() && sortie.len() % 24000 == 0 {
                eprint!(
                    "{:.0}/{} ",
                    chaine.ppm(),
                    compteurs.reference_absente.load(std::sync::atomic::Ordering::Relaxed)
                );
            }
        }
    }
    if std::env::var("TRACE").is_ok() {
        eprintln!();
    }
    sortie.resize(micro.len(), 0.0);
    (sortie, chaine.ppm())
}

/// B avec un réglage changé.
fn avec(changer: impl FnOnce(&mut Livraison)) -> Livraison {
    let mut livraison = LIVRAISON;
    changer(&mut livraison);
    livraison
}

fn sortie_en_retard(sortie: &[f32], ns: i64, derive: f64, paquet: usize) -> bool {
    let recu = ns as f64 * 1e-9 * CADENCE as f64 * (1.0 + derive * 1e-6);
    recu - sortie.len() as f64 > (BLOC.max(paquet) + 384) as f64
}

#[derive(Debug, Clone, Copy)]
pub struct Bilan {
    pub echo: f32,
    /// Écho restant, en dBFS.
    pub reste: f32,
    pub convergence: Option<f32>,
    pub voix: Option<VoixLocale>,
}

pub fn mesurer(scene: &Scene, prise: &Prise, traite: &[f32]) -> Bilan {
    let plage = |r: &Range<f32>| echantillons(r.start)..echantillons(r.end);
    let mesure = plage(&scene.mesure);
    let depart = match scene.volume {
        Some((instant, _)) => echantillons(instant),
        None => scene.sons.first().map_or(0, |s| echantillons(*s)),
    };
    let fin = scene.locale.as_ref().map_or(prise.micro.len(), |l| echantillons(l.start));
    let voix = scene.locale.as_ref().map(|moment| {
        let r = plage(moment);
        let latence = retard(&prise.locale[r.clone()], &traite[r.clone()], 2400).0;
        voix_locale(&prise.locale, &traite[latence..], r.start..r.end - latence)
    });
    Bilan {
        echo: erle(&prise.micro, traite, mesure.clone()),
        reste: dbfs(&traite[mesure]),
        convergence: convergence(&prise.micro, traite, depart..fin),
        voix,
    }
}

fn ligne(nom: &str, facon: &str, b: Bilan) {
    let convergence = b.convergence.map_or("jamais".into(), |s| format!("{s:.2} s"));
    let voix = b.voix.map_or(format!("{:>9}{:>9}", "-", "-"), |v| {
        format!("{:>6.1} dB{:>7.0} %", v.perte, v.hachee)
    });
    println!("{nom:<26}{facon:<4}{:>7.1} dB{:>9.1} dBFS{convergence:>10}{voix}", b.echo, b.reste);
}

pub struct Options {
    pub wav: Option<PathBuf>,
    pub voix: Voix,
    pub reglages: bool,
}

pub fn lancer(options: &Options) -> Result<()> {
    if let Some(dossier) = &options.wav {
        std::fs::create_dir_all(dossier)?;
    }
    println!(
        "Test                      Facon  Echo ote  Echo reste  Moins 20 dB  Voix locale : perte, hachee"
    );
    let mut suivi = 0.0;
    for scene in six_tests() {
        let prise = jouer(&scene, &options.voix, 0);
        let a = passer_a(&prise.voix, &prise.micro, scene.derive, APM);
        let (b, ppm) = passer_b(&prise.joue, &prise.micro, scene.derive, LIVRAISON);
        ligne(scene.nom, "A", mesurer(&scene, &prise, &a));
        ligne("", "B", mesurer(&scene, &prise, &b));
        let filtree = avec(|l| l.montage.prefiltre_ms = 200);
        let (c, _) = passer_b(&prise.joue, &prise.micro, scene.derive, filtree);
        ligne("", "B+", mesurer(&scene, &prise, &c));
        if scene.derive > 200.0 {
            suivi = ppm;
        }
        if let Some(dossier) = &options.wav {
            enregistrer(dossier, scene.nom, &prise, &a, &b)?;
        }
    }
    println!("\nDerive de 300 ppm retrouvee par B : {suivi:.0} ppm");
    cout("B", LIVRAISON.montage);
    cout("B+", avec(|l| l.montage.prefiltre_ms = 200).montage);
    if options.reglages {
        reglages(&options.voix);
    }
    Ok(())
}

fn enregistrer(dossier: &Path, nom: &str, prise: &Prise, a: &[f32], b: &[f32]) -> Result<()> {
    let nom: String = nom
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .replace("--", "-");
    let chemin = |quoi: &str| dossier.join(format!("{}_{quoi}.wav", nom.trim_matches('-')));
    wav::ecrire(&chemin("1-micro"), 1, &prise.micro)?;
    wav::ecrire(&chemin("2-reference"), 2, &prise.joue)?;
    wav::ecrire(&chemin("3-traite-A"), 1, a)?;
    wav::ecrire(&chemin("4-traite-B"), 1, b)
}

/// Temps de calcul par bloc de 10 ms, sur la scène la plus chargée.
fn cout(nom: &str, montage: Montage) {
    let scene = Scene { musique: true, locale: Some(5.0..20.0), ..MOYEN };
    let prise = jouer(&scene, &Voix::default(), 0);
    let (mut entree_micro, micro) = file(1, CADENCE);
    let (mut entree_reference, reference) = file(2, CADENCE);
    let mut chaine = Chaine::new(montage, micro, reference);
    let compteurs = Compteurs::default();
    let mut temps: Vec<f32> = prise
        .micro
        .chunks_exact(BLOC)
        .zip(prise.joue.chunks_exact(2 * BLOC))
        .enumerate()
        .map(|(k, (m, r))| {
            let ns = (k as i64 + 1) * 10_000_000;
            entree_reference.deposer(r, ns);
            entree_micro.deposer(m, ns);
            let depart = Instant::now();
            chaine.bloc(ns, true, &compteurs);
            depart.elapsed().as_secs_f32() * 1e6
        })
        .collect();
    temps.sort_unstable_by(f32::total_cmp);
    let moyenne = temps.iter().sum::<f32>() / temps.len() as f32;
    let centile = |p: usize| temps[(temps.len() * p / 1000).min(temps.len() - 1)];
    println!(
        "{nom}, calcul par bloc de 10 ms : moyenne {moyenne:.0} us, 99 % sous {:.0} us, \
         pire {:.0} us, soit {:.2} % d'un coeur",
        centile(990),
        centile(1000),
        moyenne / 100.0
    );
}

/// Chaque réglage de B, avec et sans.
fn reglages(voix: &Voix) {
    let essai = |scene: &Scene, livraison: Livraison| {
        let prise = jouer(scene, voix, 0);
        let (b, _) = passer_b(&prise.joue, &prise.micro, scene.derive, livraison);
        mesurer(scene, &prise, &b)
    };
    println!("\nRetard entre la reference et l'echo");
    for retard in [2.0, 8.0, 20.0, 60.0, 120.0, 250.0, 400.0, 500.0, 600.0] {
        ligne(&format!("  {retard} ms"), "B", essai(&Scene { retard, ..MOYEN }, LIVRAISON));
    }
    println!("\nDerive : B avec et sans rattrapage");
    for derive in [20.0, 100.0, 300.0] {
        let scene = Scene { derive, duree: 40.0, mesure: 20.0..40.0, ..MOYEN };
        ligne(&format!("  {derive} ppm, rattrapee"), "B", essai(&scene, LIVRAISON));
        let sans = avec(|l| l.montage.compenser = false);
        ligne(&format!("  {derive} ppm, brute"), "B", essai(&scene, sans));
    }
    println!("\nGigue et taille des paquets");
    for (paquet, gigue) in [(480, 0.0), (480, 4.0), (1024, 1.0), (2048, 1.0)] {
        let livraison =
            Livraison { paquet_micro: paquet, paquet_reference: paquet, gigue, ..LIVRAISON };
        ligne(&format!("  {paquet} trames, {gigue} ms"), "B", essai(&MOYEN, livraison));
    }
    println!("\nIndication de retard au depart");
    for indication in [None, Some(45)] {
        let livraison = Livraison { indication, ..LIVRAISON };
        ligne(&format!("  {indication:?}"), "B", essai(&MOYEN, livraison));
    }
    println!("\nMusique : reference stereo ou ramenee en mono");
    let scene = &six_tests()[4];
    let prise = jouer(scene, voix, 0);
    let mono: Vec<f32> = prise.joue.chunks_exact(2).map(|t| (t[0] + t[1]) / 2.0).collect();
    for (nom, reference) in [("  stereo", &prise.joue), ("  mono", &mono)] {
        let (b, _) = passer_b(reference, &prise.micro, scene.derive, LIVRAISON);
        ligne(nom, "B", mesurer(scene, &prise, &b));
    }
    println!("\nReverberation de la piece (volume fort)");
    for reverberation in [0.15, 0.3, 0.6, 1.0] {
        let scene = Scene { reverberation, ..FORT };
        ligne(&format!("  {reverberation} s"), "B", essai(&scene, LIVRAISON));
    }
    println!("\nDouble parole : reduction de bruit et gain automatique");
    for (nom, apm) in [
        ("  echo seul", ReglagesApm { bruit: false, ..APM }),
        ("  echo et bruit", APM),
        ("  echo, bruit et gain", ReglagesApm { gain: true, ..APM }),
    ] {
        ligne(nom, "B", essai(&six_tests()[2], avec(|l| l.montage.apm = apm)));
    }
    println!("\nVoix locale seule, sans aucun son dans les enceintes");
    let seule = Scene { distante: false, locale: Some(0.0..20.0), ..MOYEN };
    for (nom, apm) in [
        (
            "  chaine sans echo ni bruit",
            ReglagesApm { echo: false, bruit: false, gain: false, aec: None },
        ),
        ("  echo seul", ReglagesApm { bruit: false, ..APM }),
        ("  echo et bruit", APM),
    ] {
        let v = essai(&seule, avec(|l| l.montage.apm = apm)).voix;
        let v = v.map_or((0.0, 0.0), |v| (v.perte, v.hachee));
        println!("{nom:<30} perte {:.1} dB, hachee {:.0} %", v.0, v.1);
    }
    let blanc = bruit_de_fond(77, -30.0, 4 * CADENCE);
    let silence = vec![0.0; 2 * blanc.len()];
    for (nom, echo) in [("sans", false), ("avec", true)] {
        let apm = ReglagesApm { echo, bruit: false, gain: false, aec: None };
        let sortie = passer_a(&silence, &blanc, 0.0, apm);
        println!(
            "Au-dessus de 16 kHz, APM {nom} anti-echo : {:.0} dB en entree, {:.0} dB en sortie",
            part_aigue(&blanc[CADENCE..], 16_500.0),
            part_aigue(&sortie[CADENCE..], 16_500.0)
        );
    }
}
