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
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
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
            nom: "5a. dérive de 100 ppm",
            derive: 100.0,
            duree: 40.0,
            mesure: 20.0..40.0,
            ..MOYEN
        },
        Scene {
            nom: "5b. dérive de 300 ppm",
            derive: 300.0,
            duree: 40.0,
            mesure: 20.0..40.0,
            ..MOYEN
        },
        Scene {
            nom: "6. volume +12 dB à 10 s",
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
        for (trame, x) in voix_stereo.as_chunks_mut::<2>().0.iter_mut().zip(&distante) {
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
        for (trame, x) in joue[debut..].as_chunks_mut::<2>().0.iter_mut().zip(&son) {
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
    let mut blocs_reference = reference.as_chunks::<{ 2 * BLOC }>().0.iter().enumerate().peekable();
    let mut traite = [0i16; BLOC];
    let mut sortie = Vec::with_capacity(micro.len());
    for (j, bloc) in micro.as_chunks::<BLOC>().0.iter().enumerate() {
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
}

pub const LIVRAISON: Livraison = Livraison {
    paquet_micro: 480,
    paquet_reference: 480,
    gigue: 1.0,
    montage: Montage { apm: APM, marge_ms: 5.0, compenser: true },
};

/// B avec l'AEC3 réglé pour des enceintes.
pub const REGLEE: Livraison = Livraison {
    montage: Montage { apm: ReglagesApm { aec: Some(AEC_ENCEINTES), ..APM }, ..LIVRAISON.montage },
    ..LIVRAISON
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
        }
    }
    sortie.resize(micro.len(), 0.0);
    (sortie, chaine.ppm())
}

/// B avec un réglage changé.
fn avec(base: Livraison, changer: impl FnOnce(&mut Montage)) -> Livraison {
    let mut livraison = base;
    changer(&mut livraison.montage);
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

/// Façon de traiter une scène.
#[derive(Clone, Copy)]
pub enum Facon {
    A,
    B(Livraison),
}

pub fn passer(facon: Facon, scene: &Scene, prise: &Prise) -> Vec<f32> {
    match facon {
        Facon::A => passer_a(&prise.voix, &prise.micro, scene.derive, APM),
        Facon::B(livraison) => passer_b(&prise.joue, &prise.micro, scene.derive, livraison).0,
    }
}

/// Un essai, joué avec plusieurs voix, pièces et retards.
struct Essai {
    nom: String,
    scene: Scene,
    facon: Facon,
}

/// Lance `f` sur chaque travail, un fil par coeur, et rend les résultats dans l'ordre.
fn en_parallele<T: Sync, R: Send>(travaux: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let suivant = AtomicUsize::new(0);
    let fils = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut resultats: Vec<(usize, R)> = std::thread::scope(|portee| {
        let fils: Vec<_> = (0..fils)
            .map(|_| {
                portee.spawn(|| {
                    let mut faits = Vec::new();
                    loop {
                        let rang = suivant.fetch_add(1, Relaxed);
                        let Some(travail) = travaux.get(rang) else { return faits };
                        faits.push((rang, f(travail)));
                    }
                })
            })
            .collect();
        fils.into_iter()
            .flat_map(|fil| fil.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    resultats.sort_by_key(|(rang, _)| *rang);
    resultats.into_iter().map(|(_, resultat)| resultat).collect()
}

/// Médiane et pire valeur. `haut` : une grande valeur est bonne.
fn resume(valeurs: impl Iterator<Item = f32>, haut: bool) -> (f32, f32) {
    let mut valeurs: Vec<f32> = valeurs.collect();
    valeurs.sort_unstable_by(f32::total_cmp);
    if haut {
        valeurs.reverse();
    }
    (valeurs[valeurs.len() / 2], valeurs[valeurs.len() - 1])
}

fn entete() {
    println!(
        "{:<38}{:>16}{:>18}{:>16}{:>16}{:>14}",
        "médiane (pire essai)",
        "écho ôté, dB",
        "écho resté, dBFS",
        "s'entend, s",
        "voix : STOI",
        "hachée, %"
    );
}

/// Joue les essais et écrit une ligne pour chacun.
fn tableau(essais: &[Essai], voix: &Voix, tirages: u64) {
    let travaux: Vec<(&Essai, u64)> =
        essais.iter().flat_map(|e| (0..tirages).map(move |t| (e, t))).collect();
    let bilans = en_parallele(&travaux, |(essai, tirage)| {
        let prise = jouer(&essai.scene, voix, *tirage);
        mesurer(&essai.scene, &prise, &passer(essai.facon, &essai.scene, &prise))
    });
    for (essai, bilans) in essais.iter().zip(bilans.chunks(tirages as usize)) {
        let echo = resume(bilans.iter().map(|b| b.echo), true);
        let reste = resume(bilans.iter().map(|b| b.reste), false);
        let duree = resume(bilans.iter().map(|b| b.convergence.unwrap_or(f32::INFINITY)), false);
        let secondes = |s: f32| if s.is_finite() { format!("{s:.1}") } else { "fin".into() };
        print!(
            "{:<38}{:>16}{:>18}{:>16}",
            essai.nom,
            format!("{:.0} ({:.0})", echo.0, echo.1),
            format!("{:.0} ({:.0})", reste.0, reste.1),
            format!("{} ({})", secondes(duree.0), secondes(duree.1)),
        );
        let locales: Vec<VoixLocale> = bilans.iter().filter_map(|b| b.voix).collect();
        if locales.is_empty() {
            println!();
            continue;
        }
        let stoi = resume(locales.iter().map(|v| v.intelligible), true);
        let hachee = resume(locales.iter().map(|v| v.hachee), false);
        println!(
            "{:>16}{:>14}",
            format!("{:.2} ({:.2})", stoi.0, stoi.1),
            format!("{:.0} ({:.0})", hachee.0, hachee.1)
        );
    }
}

pub struct Options {
    pub wav: Option<PathBuf>,
    pub voix: Voix,
    pub reglages: bool,
}

pub fn lancer(options: &Options) -> Result<()> {
    let facons = [("A", Facon::A), ("B", Facon::B(LIVRAISON)), ("B réglé", Facon::B(REGLEE))];
    let essais: Vec<Essai> = six_tests()
        .into_iter()
        .flat_map(|scene| {
            facons.map(|(nom, facon)| Essai {
                nom: format!("{:<27}{nom}", scene.nom),
                scene: scene.clone(),
                facon,
            })
        })
        .collect();
    entete();
    tableau(&essais, &options.voix, 8);
    println!();
    cout("B", LIVRAISON.montage);
    cout("B réglé", REGLEE.montage);
    if options.reglages {
        reglages(&options.voix);
    }
    if let Some(dossier) = &options.wav {
        std::fs::create_dir_all(dossier)?;
        for scene in six_tests() {
            enregistrer(dossier, &scene, &jouer(&scene, &options.voix, 0))?;
        }
        println!("\nWAV dans {}", dossier.display());
    }
    Ok(())
}

fn enregistrer(dossier: &Path, scene: &Scene, prise: &Prise) -> Result<()> {
    let nom: String = scene
        .nom
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .replace("--", "-");
    let chemin = |quoi: &str| dossier.join(format!("{}_{quoi}.wav", nom.trim_matches('-')));
    wav::ecrire(&chemin("1-micro"), 1, &prise.micro)?;
    wav::ecrire(&chemin("2-reference"), 2, &prise.joue)?;
    wav::ecrire(&chemin("3-traite-A"), 1, &passer(Facon::A, scene, prise))?;
    wav::ecrire(&chemin("4-traite-B"), 1, &passer(Facon::B(LIVRAISON), scene, prise))?;
    wav::ecrire(&chemin("5-traite-B-regle"), 1, &passer(Facon::B(REGLEE), scene, prise))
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
        .as_chunks::<BLOC>()
        .0
        .iter()
        .zip(prise.joue.as_chunks::<{ 2 * BLOC }>().0.iter())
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
         pire {:.0} us, soit {:.2} % d'un cœur",
        centile(990),
        centile(1000),
        moyenne / 100.0
    );
}

/// Chaque réglage, avec et sans.
fn reglages(voix: &Voix) {
    let six = six_tests();
    let (double_moyen, double_fort, volume) = (&six[2], &six[3], &six[8]);
    let essai = |nom: &str, scene: &Scene, livraison: Livraison| Essai {
        nom: format!("  {nom}"),
        scene: scene.clone(),
        facon: Facon::B(livraison),
    };
    let montrer = |titre: &str, essais: Vec<Essai>| {
        println!("\n{titre}");
        tableau(&essais, voix, 5);
    };

    montrer(
        "Retard entre la référence et l'écho",
        [2.0, 8.0, 20.0, 60.0, 120.0, 250.0, 400.0, 500.0, 600.0]
            .map(|retard| essai(&format!("{retard} ms"), &Scene { retard, ..MOYEN }, REGLEE))
            .into(),
    );
    montrer(
        "Dérive d'horloge",
        [100.0, 300.0]
            .into_iter()
            .flat_map(|derive| {
                let scene = Scene { derive, duree: 40.0, mesure: 20.0..40.0, ..MOYEN };
                let brute = avec(REGLEE, |m| m.compenser = false);
                [
                    essai(&format!("{derive} ppm, rattrapée"), &scene, REGLEE),
                    essai(&format!("{derive} ppm, brute"), &scene, brute),
                ]
            })
            .collect(),
    );
    montrer(
        "Taille et gigue des paquets",
        [(480, 0.0), (480, 4.0), (1024, 1.0), (2048, 1.0)]
            .map(|(paquet, gigue)| {
                let livraison =
                    Livraison { paquet_micro: paquet, paquet_reference: paquet, gigue, ..REGLEE };
                essai(&format!("{paquet} trames, {gigue} ms"), &MOYEN, livraison)
            })
            .into(),
    );
    montrer(
        "Avance laissée à la référence",
        [0.0, 2.0, 5.0, 10.0]
            .map(|ms| essai(&format!("{ms} ms"), &MOYEN, avec(REGLEE, |m| m.marge_ms = ms)))
            .into(),
    );
    montrer(
        "Réverbération de la pièce, volume fort",
        [0.15, 0.3, 0.6, 1.0]
            .map(|reverberation| {
                let scene = Scene { reverberation, ..FORT };
                essai(&format!("{reverberation} s"), &scene, REGLEE)
            })
            .into(),
    );

    // Chaque valeur d'AEC_ENCEINTES, retirée seule.
    let sans = |changer: fn(&mut ReglageAec)| {
        let mut aec = AEC_ENCEINTES;
        changer(&mut aec);
        avec(REGLEE, |m| m.apm.aec = Some(aec))
    };
    let variantes = [
        ("réglages de WebRTC", LIVRAISON),
        ("réglages enceintes", REGLEE),
        ("sans le filtre long", sans(|a| a.filtre_blocs = AEC_WEBRTC.filtre_blocs)),
        (
            "sans la confiance au filtre",
            sans(|a| {
                a.erle_max_grave = AEC_WEBRTC.erle_max_grave;
                a.erle_max_aigu = AEC_WEBRTC.erle_max_aigu;
            }),
        ),
        (
            "sans les masques larges",
            sans(|a| {
                a.voix_transparent_grave = AEC_WEBRTC.voix_transparent_grave;
                a.voix_supprime_grave = AEC_WEBRTC.voix_supprime_grave;
                a.voix_transparent_aigu = AEC_WEBRTC.voix_transparent_aigu;
                a.voix_supprime_aigu = AEC_WEBRTC.voix_supprime_aigu;
            }),
        ),
        ("sans la pièce courte", sans(|a| a.reverberation = AEC_WEBRTC.reverberation)),
        ("réduction de bruit forte", sans(|a| a.niveau_bruit = 2)),
        ("sans réduction de bruit", avec(REGLEE, |m| m.apm.bruit = false)),
        ("avec gain automatique", avec(REGLEE, |m| m.apm.gain = true)),
    ];
    for scene in [double_moyen, double_fort, volume] {
        montrer(
            &format!("AEC3, {}", scene.nom),
            variantes.iter().map(|(nom, livraison)| essai(nom, scene, *livraison)).collect(),
        );
    }

    println!("\nVoix locale seule, sans aucun son dans les enceintes");
    let seule = Scene { distante: false, locale: Some(0.0..20.0), ..MOYEN };
    let prise = jouer(&seule, voix, 0);
    for (nom, livraison) in [
        ("ni écho ni bruit", avec(LIVRAISON, |m| (m.apm.echo, m.apm.bruit) = (false, false))),
        ("écho seul", avec(REGLEE, |m| m.apm.bruit = false)),
        ("écho et bruit", REGLEE),
    ] {
        let traite = passer(Facon::B(livraison), &seule, &prise);
        if let Some(v) = mesurer(&seule, &prise, &traite).voix {
            println!(
                "  {nom:<20} STOI {:.2}, perte {:.1} dB, hachée {:.0} %",
                v.intelligible, v.perte, v.hachee
            );
        }
    }
    let blanc = bruit_de_fond(77, -30.0, 4 * CADENCE);
    let silence = vec![0.0; 2 * blanc.len()];
    let sortie = passer_a(&silence, &blanc, 0.0, ReglagesApm { bruit: false, ..APM });
    println!(
        "\nAu-dessus de 16 kHz : {:.0} dB avant l'APM, {:.0} dB après",
        part_aigue(&blanc[CADENCE..], 16_500.0),
        part_aigue(&sortie[CADENCE..], 16_500.0)
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echo_retarde_et_double_parole() {
        let scene = Scene {
            duree: 14.0,
            retard: 50.0,
            mesure: 6.0..10.0,
            locale: Some(10.0..14.0),
            ..MOYEN
        };
        let prise = jouer(&scene, &Voix::default(), 0);
        let traite = passer(Facon::B(REGLEE), &scene, &prise);
        let bilan = mesurer(&scene, &prise, &traite);
        assert!(bilan.echo > 15., "{bilan:?}");
        assert!(bilan.voix.is_some_and(|v| v.intelligible > 0.7), "{bilan:?}");
    }
}
