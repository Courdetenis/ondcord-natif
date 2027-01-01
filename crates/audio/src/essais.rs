//! La chaîne et le mixage, essayés sur des signaux de synthèse déterministes.

mod banc_bruit;

use crate::apm::{Apm, Gain, ReglagesApm};
use crate::chaine::*;
use crate::mixage::{self, Mixage};
use crate::traitement::Porte;
use crate::{Commun, Personne};
use media_api::{ProfilEcoute, ReductionBruit, ReglagesAudio};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

/// Compte ce que chaque fil alloue et libère.
struct Compteur;

thread_local! {
    static MEMOIRE: Cell<usize> = const { Cell::new(0) };
    /// Le plus gros morceau demandé d'un coup, en octets.
    pub static PLUS_GROS: Cell<usize> = const { Cell::new(0) };
}

// SAFETY: tout est confié à l'allocateur du système.
unsafe impl GlobalAlloc for Compteur {
    unsafe fn alloc(&self, forme: Layout) -> *mut u8 {
        MEMOIRE.set(MEMOIRE.get() + 1);
        PLUS_GROS.set(PLUS_GROS.get().max(forme.size()));
        // SAFETY: mêmes arguments.
        unsafe { System.alloc(forme) }
    }
    unsafe fn dealloc(&self, adresse: *mut u8, forme: Layout) {
        MEMOIRE.set(MEMOIRE.get() + 1);
        // SAFETY: mêmes arguments.
        unsafe { System.dealloc(adresse, forme) }
    }
}

#[global_allocator]
static COMPTEUR: Compteur = Compteur;

pub struct Alea(u64);

impl Alea {
    pub fn new(graine: u64) -> Self {
        Self(graine.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn entre(&mut self, bas: f32, haut: f32) -> f32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let unite = (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u32 << 24) as f32;
        bas + (haut - bas) * unite
    }
}

fn gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

pub fn dbfs(signal: &[f32]) -> f32 {
    10.0 * (signal.iter().map(|x| x * x).sum::<f32>() / signal.len() as f32).max(1e-12).log10()
}

/// Syllabes : une consonne soufflée, puis une voyelle à trois formants, avec des pauses. Crête à
/// `crete` dBFS.
pub fn voix(graine: u64, hauteur: f32, secondes: f32, crete: f32) -> Vec<f32> {
    let total = (secondes * CADENCE as f32) as usize;
    let mut alea = Alea::new(graine);
    let mut sortie = vec![0.0; CADENCE / 4];
    let (mut phase, mut reste) = (0.0f32, 6);
    while sortie.len() < total {
        let mut avant = 0.0;
        let consonne = alea.entre(1400.0, 3800.0) as usize;
        for i in 0..consonne {
            let bruit = alea.entre(-1.0, 1.0);
            sortie.push(0.12 * (PI * i as f32 / consonne as f32).sin() * (bruit - avant));
            avant = bruit;
        }
        let formants = [alea.entre(300.0, 750.0), alea.entre(900.0, 2200.0), 2600.0];
        let (duree, ton) = (alea.entre(5300.0, 11_500.0) as usize, alea.entre(0.85, 1.2) * hauteur);
        for i in 0..duree {
            let t = i as f32 / duree as f32;
            phase = (phase + ton * (1.0 - 0.1 * t) / CADENCE as f32).fract();
            let harmoniques: f32 = (1..=(4000.0 / ton) as usize)
                .map(|h| {
                    let f = h as f32 * ton;
                    let force: f32 =
                        formants.iter().map(|c| 1.0 / (1.0 + ((f - c) / 90.0).powi(2))).sum();
                    (force + 0.02) * (TAU * phase * h as f32).sin()
                })
                .sum();
            sortie.push(0.4 * harmoniques * (t / 0.1).min(1.0) * ((1.0 - t) / 0.3).min(1.0));
        }
        reste -= 1;
        if reste == 0 {
            reste = alea.entre(5.0, 11.0) as usize;
            let pause = alea.entre(12_000.0, 29_000.0) as usize;
            sortie.extend(std::iter::repeat_n(0.0, pause));
        }
    }
    sortie.truncate(total);
    let maximum = sortie.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    sortie.iter_mut().for_each(|x| *x *= gain(crete) / maximum);
    sortie
}

/// Ce que joue le système pendant un partage : accords tenus, basse et percussions, sans pause.
/// Crête à `crete` dBFS.
pub fn musique(graine: u64, secondes: f32, crete: f32) -> Vec<f32> {
    let total = (secondes * CADENCE as f32) as usize;
    let mut alea = Alea::new(graine);
    let mut sortie = Vec::with_capacity(total + CADENCE);
    while sortie.len() < total {
        let base = 110.0 * 2f32.powf((alea.entre(0.0, 12.0) as u32) as f32 / 12.0);
        let notes = [0.5, 1.0, 1.26, 1.5, 2.0, 3.0, 4.0, 6.0].map(|n| n * base);
        for i in 0..CADENCE / 4 {
            let t = i as f32 / CADENCE as f32;
            let accord: f32 = notes
                .iter()
                .flat_map(|f| (1..=5).map(move |h| (f * h as f32, 1.0 / h as f32)))
                .map(|(f, force)| force * (TAU * f * t).sin())
                .sum();
            let attaque = (-t * 40.0).exp() * alea.entre(-1.0, 1.0);
            sortie.push(0.1 * accord * (1.0 - 1.5 * t) + 0.8 * attaque);
        }
    }
    sortie.truncate(total);
    let maximum = sortie.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    sortie.iter_mut().for_each(|x| *x *= gain(crete) / maximum);
    sortie
}

/// Dans le dossier `ONDCORD_WAV`, s'il est donné.
pub fn ecrire_wav(nom: &str, signal: &[f32]) {
    let Ok(dossier) = std::env::var("ONDCORD_WAV") else { return };
    let taille = 2 * signal.len() as u32;
    let mut octets = Vec::from(*b"RIFF");
    octets.extend((36 + taille).to_le_bytes());
    octets.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    octets.extend((CADENCE as u32).to_le_bytes());
    octets.extend((2 * CADENCE as u32).to_le_bytes());
    octets.extend(b"\x02\0\x10\0data");
    octets.extend(taille.to_le_bytes());
    octets.extend(signal.iter().flat_map(|x| vers_i16(*x).to_le_bytes()));
    std::fs::write(format!("{dossier}/{nom}.wav"), octets).unwrap();
}

/// Ce qui sort des enceintes ou du casque.
#[derive(Clone, Copy, PartialEq)]
enum Distante {
    Rien,
    Voix,
    /// Le son d'un jeu ou d'une musique, pas celui d'OndCord.
    Systeme,
    /// Le son d'un partage regardé : le même genre de son, mais joué par OndCord.
    Partage,
}

#[derive(Clone, Copy)]
struct Scene {
    /// Une vraie voix au micro, avec le réseau de neurones ou non. Vide : une voix de synthèse.
    vraie: &'static [f32],
    reseau: bool,
    profil: ProfilEcoute,
    distante: Distante,
    /// Niveau de l'écho par rapport à ce qui est joué. `None` : casque parfait.
    couplage: Option<f32>,
    /// Seconde où l'écho commence : le casque débranché en plein appel, par exemple.
    ecoute: f32,
    /// Bruit de fond du micro, en crête.
    fond: f32,
    /// Horloge du micro par rapport à celle de la sortie, en millionièmes.
    derive: f64,
    /// Seconde où la personne au micro commence à parler.
    locale: f32,
    duree: f32,
    gain: bool,
    /// Petits haut-parleurs poussés à fond : ils déforment, et l'écho n'est plus linéaire.
    sature: bool,
    /// Retard de la capture du son du système sur ce qui s'entend, en blocs.
    systeme_en_retard: usize,
    /// Le système ne donne jamais son son.
    systeme_refuse: bool,
    /// Blocs livrés d'un coup, comme le font certaines cartes son.
    paquets: usize,
    /// Retard donné à la voix en « Enceintes », en blocs : huit sur Mac.
    retard_voix: usize,
}

struct Bilan {
    micro: Vec<f32>,
    locale: Vec<f32>,
    traite: Vec<f32>,
    /// Ce que les autres reçoivent, après la porte.
    envoye: Vec<f32>,
    /// Ce que le réseau de neurones ajoute de retard, en échantillons.
    retard: usize,
}

/// Une voix distante sort des enceintes, revient 50 ms plus tard avec une pièce de 200 ms, et se
/// mêle à la voix locale. Chaque appareil livre à son horloge, par la vraie [`Chaine`].
fn jouer(scene: &Scene) -> Bilan {
    let distante = match scene.distante {
        Distante::Rien => vec![0.0; (scene.duree * CADENCE as f32) as usize],
        Distante::Voix => voix(11, 110.0, scene.duree, -8.0),
        Distante::Systeme | Distante::Partage => musique(12, scene.duree, -3.0),
    };
    let n = distante.len();
    let mut echo = vec![0.0; n];
    if let Some(couplage) = scene.couplage {
        let mut alea = Alea::new(7);
        let mut trajets = vec![(2400, gain(couplage))];
        for k in 1..50 {
            let force = 0.18 * gain(couplage) * 10f32.powf(-3.0 * k as f32 / 50.0);
            trajets.push((2400 + k * 192, force * alea.entre(-1.0, 1.0)));
        }
        for (retard, g) in trajets {
            for (y, x) in echo[retard..].iter_mut().zip(&distante) {
                let x = if scene.sature { (4.0 * x).tanh() / 4.0 } else { *x };
                *y += g * x;
            }
        }
        echo[..(scene.ecoute * CADENCE as f32) as usize].fill(0.0);
    }
    let debut = (scene.locale * CADENCE as f32) as usize;
    let mut locale = vec![0.0; debut];
    if scene.vraie.is_empty() {
        locale.extend(voix(523, 205.0, scene.duree - scene.locale, -12.0));
    } else {
        locale.extend(scene.vraie.iter().cycle().take(n - debut));
    }
    let (noyau, pas) = (Noyau::new(), 1.0 / (1.0 + scene.derive * 1e-6));
    let (mut fond, mut grave) = (Alea::new(31), 0.0);
    let micro: Vec<f32> = (0..n)
        .map(|k| {
            // Un portable souffle surtout dans le grave.
            grave = 0.95 * grave + 0.31 * fond.entre(-1.0, 1.0);
            let souffle = if scene.sature { grave } else { fond.entre(-1.0, 1.0) };
            noyau.lire(&echo, k as f64 * pas) + locale[k] + gain(scene.fond) * souffle
        })
        .collect();

    let (mut entree_micro, sortie_micro) = file(1, CADENCE);
    let (mut entree_systeme, systeme) = file(2, CADENCE);
    let (mut entree_ondcord, ondcord) = file(2, CADENCE);
    let reglages =
        ReglagesAudio { profil: scene.profil, gain_automatique: scene.gain, ..Default::default() };
    let (commun, mut porte) = (Commun::default(), Porte::new().expect("détecteur de parole"));
    let mut gain_auto = scene.gain.then(Gain::new).flatten();
    let mut envoye = Vec::with_capacity(n);
    let apm = Apm::new(ReglagesApm::from(&reglages)).expect("réglages acceptés par WebRTC");
    let apm = if scene.reseau { apm } else { apm.sans_reseau() };
    let mut chaine = Chaine::new(apm, sortie_micro, References { systeme, ondcord });
    let mut traite = Vec::with_capacity(n);
    let mut livrees = 0;
    chaine.retard = scene.retard_voix * BLOC;
    let retard = if scene.profil == ProfilEcoute::Enceintes { chaine.retard } else { 0 };
    for (k, bloc) in micro.as_chunks::<BLOC>().0.iter().enumerate() {
        let fin = (k + 1) as f64 * 0.01 * pas;
        while (livrees + 1) as f64 * 0.01 <= fin && (livrees + 1) * BLOC <= n {
            let trames: Vec<f32> =
                distante[livrees * BLOC..][..BLOC].iter().flat_map(|x| [*x, *x]).collect();
            livrees += 1;
            let ns = (livrees as f64 * 1e7) as i64;
            // Le rappel remplit en avance tous les tampons libres.
            let ns = ns / (scene.paquets as i64 * 10_000_000) * scene.paquets as i64 * 10_000_000;
            // En retard, la capture livre ce qui a été joué quelques blocs plus tôt.
            let ancien = livrees.checked_sub(1 + scene.systeme_en_retard);
            let ancien = ancien.map_or(vec![0.0; 2 * BLOC], |k| {
                distante[k * BLOC..][..BLOC].iter().flat_map(|x| [*x, *x]).collect()
            });
            if !scene.systeme_refuse {
                entree_systeme.deposer(&ancien, ns);
            }
            // Le jeu et la musique ne passent pas par OndCord.
            let nous =
                if scene.distante == Distante::Systeme { vec![0.0; 2 * BLOC] } else { trames };
            entree_ondcord.deposer(&nous, ns);
        }
        entree_micro.deposer(bloc, (fin * 1e9) as i64);
        let mut forcer = false;
        while traite.len() < (k + 1) * BLOC {
            match chaine.bloc((fin * 1e9) as i64, forcer) {
                Etat::Fait => {
                    traite.extend(chaine.bloc_traite.iter().map(|x| *x as f32 / 32768.0));
                    let (parole, echo) = (chaine.parole(), chaine.echo_seul());
                    porte.passer(&mut chaine.bloc_traite, parole, echo, &commun);
                    if let Some(g) = &mut gain_auto {
                        g.passer(&mut chaine.bloc_traite);
                    }
                    envoye.extend(chaine.bloc_traite.iter().map(|x| *x as f32 / 32768.0));
                }
                // En direct, la référence en retard arrive au bloc suivant.
                Etat::AttendReference if traite.len() + BLOC + retard > k * BLOC => break,
                Etat::AttendReference => forcer = true,
                Etat::PasDeMicro => break,
            }
        }
    }
    traite.resize(n, 0.0);
    envoye.resize(n, 0.0);
    let retard = if scene.reseau { BLOC } else { 0 };
    Bilan { micro, locale, traite, envoye, retard }
}

impl Bilan {
    /// Atténuation en dB entre deux instants.
    fn echo_ote(&self, de: f32, a: f32) -> f32 {
        let plage = (de * CADENCE as f32) as usize..(a * CADENCE as f32) as usize;
        dbfs(&self.micro[plage.clone()]) - dbfs(&self.traite[plage])
    }

    /// Part du temps où les autres entendent quelque chose, en %, et le niveau de ce qui passe.
    fn entendu(&self, de: f32, a: f32) -> (f32, f32) {
        let plage = (de * CADENCE as f32) as usize..(a * CADENCE as f32) as usize;
        let blocs = self.envoye[plage].as_chunks::<BLOC>().0;
        let forts: Vec<f32> =
            blocs.iter().filter(|b| dbfs(&b[..]) > -70.0).flatten().copied().collect();
        (100.0 * forts.len() as f32 / (BLOC * blocs.len()) as f32, dbfs(&forts))
    }

    /// Part des instants parlés où la voix locale perd plus de 10 dB, en %.
    fn hachee(&self, de: f32) -> f32 {
        self.perdue(&self.traite, de)
    }

    /// La même chose dans ce que les autres reçoivent.
    fn perdue(&self, recu: &[f32], de: f32) -> f32 {
        let debut = (de * CADENCE as f32) as usize;
        let (mut parlees, mut perdues) = (0, 0);
        for n in (debut..self.locale.len() - 8192).step_by(1024) {
            let avant = dbfs(&self.locale[n..n + 1024]);
            if avant > -45.0 {
                parlees += 1;
                // Le traitement ajoute quelques ms : la fenêtre suivante compte aussi.
                let recu = &recu[n + self.retard..];
                let apres = dbfs(&recu[..1024]).max(dbfs(&recu[480..][..1024]));
                perdues += usize::from(apres < avant - 10.0);
            }
        }
        100.0 * perdues as f32 / parlees as f32
    }
}

const PIECE: Scene = Scene {
    vraie: &[],
    reseau: false,
    profil: ProfilEcoute::Enceintes,
    distante: Distante::Voix,
    couplage: Some(-16.0),
    ecoute: 0.0,
    fond: -70.0,
    derive: 0.0,
    locale: 12.0,
    duree: 20.0,
    gain: false,
    sature: false,
    systeme_en_retard: 0,
    systeme_refuse: false,
    paquets: 1,
    retard_voix: 0,
};

/// Un portable posé sur la table : micro près des haut-parleurs, son fort, et un souffle.
const PORTABLE: Scene =
    Scene { couplage: Some(-3.0), fond: -48.0, sature: true, locale: 20.0, duree: 28.0, ..PIECE };

#[test]
fn un_portable_sans_casque_ne_renvoie_ni_echo_ni_souffle() {
    use ProfilEcoute::{Casque, Enceintes};
    let cas = [
        ("casque", Scene { profil: Casque, ..PORTABLE }),
        ("casque, gain", Scene { profil: Casque, gain: true, ..PORTABLE }),
        ("casque, fort", Scene { profil: Casque, couplage: Some(6.0), gain: true, ..PORTABLE }),
        ("casque, paquets", Scene { profil: Casque, paquets: 3, ..PORTABLE }),
        ("casque, partage", Scene { profil: Casque, distante: Distante::Partage, ..PORTABLE }),
        ("enceintes", PORTABLE),
        ("enceintes, gain", Scene { gain: true, ..PORTABLE }),
        ("enceintes, fort", Scene { couplage: Some(6.0), gain: true, ..PORTABLE }),
        ("retard 4", Scene { systeme_en_retard: 4, ..PORTABLE }),
        ("mac, retard 0", Scene { systeme_en_retard: 0, gain: true, retard_voix: 8, ..PORTABLE }),
        ("mac, retard 7", Scene { systeme_en_retard: 7, gain: true, retard_voix: 8, ..PORTABLE }),
        ("mac, retard 10", Scene { systeme_en_retard: 10, gain: true, retard_voix: 8, ..PORTABLE }),
        (
            "mac, jeu",
            Scene { distante: Distante::Systeme, systeme_en_retard: 4, retard_voix: 8, ..PORTABLE },
        ),
        ("enceintes, son refusé", Scene { systeme_refuse: true, gain: true, ..PORTABLE }),
        ("mac, son refusé", Scene { systeme_refuse: true, retard_voix: 8, ..PORTABLE }),
        ("enceintes, paquets", Scene { paquets: 3, gain: true, ..PORTABLE }),
        ("enceintes, jeu", Scene { distante: Distante::Systeme, gain: true, ..PORTABLE }),
        ("studio", Scene { profil: Enceintes, locale: 20.0, duree: 28.0, ..PIECE }),
    ];
    let faire = |scene: Scene| std::thread::spawn(move || jouer(&scene));
    let essais = cas.map(|(nom, scene)| {
        let seul = Scene { distante: Distante::Rien, ..scene };
        (nom, faire(scene), faire(seul))
    });
    for (nom, avec, seul) in essais {
        let (avec, seul) = (avec.join().unwrap(), seul.join().unwrap());
        let (echo, niveau) = avec.entendu(5.0, 20.0);
        let (souffle, force) = seul.entendu(3.0, 20.0);
        let a_deux = avec.perdue(&avec.envoye, 20.0);
        let seule = seul.perdue(&seul.envoye, 20.0);
        println!(
            "{nom} : écho {echo:.0} % ({niveau:.0} dBFS), souffle {souffle:.0} % ({force:.0}), \
             voix perdue {a_deux:.0} % à deux ({:.0} avant la porte), {seule:.0} % seule ({:.0})",
            avec.hachee(20.0),
            seul.hachee(20.0)
        );
        assert!(souffle == 0.0 && echo < 3.0 && seule < 12.0, "{nom}");
    }
}

/// Un ventilateur et une pièce : du bruit coloré dont la force varie sans cesse.
#[test]
fn un_souffle_qui_varie_ne_passe_pas_pour_de_la_voix() {
    for niveau in [-60.0, -50.0, -40.0] {
        for bruit in [ReductionBruit::Aucune, ReductionBruit::Douce, ReductionBruit::Forte] {
            let reglages = ReglagesAudio { bruit, ..Default::default() };
            let mut apm = Apm::new(ReglagesApm::from(&reglages)).expect("réglages acceptés");
            let (commun, mut porte) = (Commun::default(), Porte::new().expect("détecteur"));
            let (mut alea, mut etats, mut force) = (Alea::new(21), [0.0f32; 2], 0.0f32);
            let (mut passes, mut fort) = (0, -120.0f32);
            for bloc in 0..2000 {
                force = 0.97 * force + alea.entre(-1.0, 1.0);
                let g = gain(niveau + force.clamp(-6.0, 6.0));
                let brut: [f32; BLOC] = std::array::from_fn(|_| {
                    let x = alea.entre(-1.0, 1.0);
                    etats[0] = 0.98 * etats[0] + 0.2 * x;
                    etats[1] = 0.7 * etats[1] + 0.3 * x;
                    g * (etats[0] + etats[1])
                });
                let mut traite = [0; BLOC];
                apm.micro(&brut, &mut traite);
                porte.passer(&mut traite, apm.parole(), false, &commun);
                if bloc > 300 && traite.iter().any(|x| *x != 0) {
                    passes += 1;
                    fort = fort.max(dbfs(&traite.map(|x| x as f32 / 32768.0)));
                }
            }
            let part = passes as f32 / 17.0;
            println!(
                "souffle à {niveau} dBFS, {bruit:?} : {part:.0} % du temps envoyé, {fort:.0} dBFS"
            );
            // À -40 dBFS, le fond couvre presque une voix : la porte ne peut pas tout trier.
            assert!(part < if niveau < -45.0 { 1.0 } else { 40.0 });
        }
    }
}

#[test]
fn l_echo_retarde_disparait_et_la_double_parole_passe() {
    for (profil, hachee_max) in [(ProfilEcoute::Casque, 60.0), (ProfilEcoute::Enceintes, 20.0)] {
        let bilan = jouer(&Scene { profil, ..PIECE });
        let (echo, hachee) = (bilan.echo_ote(5.0, 12.0), bilan.hachee(12.0));
        println!("{profil:?} : écho {echo:.0} dB, voix locale hachée {hachee:.0} %");
        assert!(echo > 20.0, "{profil:?} : {echo} dB");
        assert!(hachee < hachee_max, "{profil:?} : {hachee} %");
    }
}

#[test]
fn deux_horloges_qui_derivent_ne_rendent_pas_l_echo() {
    for profil in [ProfilEcoute::Casque, ProfilEcoute::Enceintes] {
        for derive in [-300.0, 300.0] {
            let bilan = jouer(&Scene { profil, derive, locale: 30.0, duree: 31.0, ..PIECE });
            let echo = bilan.echo_ote(15.0, 30.0);
            println!("{profil:?}, {derive} ppm : écho {echo:.0} dB");
            assert!(echo > 20.0, "{profil:?}, {derive} ppm : {echo} dB");
        }
    }
}

#[test]
fn au_casque_la_voix_passe() {
    let casque = Scene { profil: ProfilEcoute::Casque, couplage: None, locale: 0.0, ..PIECE };
    let seule = jouer(&Scene { distante: Distante::Rien, ..casque }).hachee(0.5);
    // Sans le guetteur, AEC3 suppose un écho dès que l'autre parle : 27 %.
    let a_deux = jouer(&casque).hachee(0.5);
    println!("Casque : voix hachée {seule:.0} % seule, {a_deux:.0} % en même temps que l'autre");
    assert!(seule < 3.0, "{seule} %");
    assert!(a_deux < 20.0, "{a_deux} %");
}

#[test]
fn au_casque_regarder_un_partage_n_abime_pas_la_voix() {
    let casque = Scene { profil: ProfilEcoute::Casque, locale: 0.0, ..PIECE };
    let casque = Scene { distante: Distante::Partage, ..casque };
    for (oreille, couplage) in [("fermé", None), ("qui fuit", Some(-45.0))] {
        let bilan = jouer(&Scene { couplage, ..casque });
        let hachee = bilan.hachee(0.5);
        println!("casque {oreille}, son d'un partage regardé : voix hachée {hachee:.0} %");
        ecrire_wav(&format!("casque-{oreille}-partage-regarde"), &bilan.traite);
        assert!(hachee < 15.0, "{hachee} %");
    }
}

#[test]
fn un_echo_qui_arrive_en_plein_appel_est_vite_repris() {
    let casque = Scene { profil: ProfilEcoute::Casque, ecoute: 10.0, locale: 19.9, ..PIECE };
    // Sans le guetteur, l'écho d'une musique perd 26 dB sur la même durée.
    for (nom, distante, delai, attendu) in
        [("voix", Distante::Voix, 1.0, 40.0), ("partage", Distante::Partage, 3.0, 12.0)]
    {
        let bilan = jouer(&Scene { distante, ..casque });
        let echo = bilan.echo_ote(10.0 + delai, 19.9);
        println!("casque retiré, {nom} : écho {echo:.0} dB à partir de {delai} s");
        ecrire_wav(&format!("casque-retire-{nom}"), &bilan.traite);
        assert!(echo > attendu, "{nom} : {echo} dB");
    }
}

#[test]
fn au_casque_un_echo_faible_reste_retire() {
    // Des enceintes à volume modéré chez un ami qui n'a rien réglé.
    let casque = Scene { profil: ProfilEcoute::Casque, locale: 19.9, ..PIECE };
    for distante in [Distante::Voix, Distante::Partage] {
        let bilan = jouer(&Scene { distante, couplage: Some(-35.0), ..casque });
        let echo = bilan.echo_ote(3.0, 19.9);
        println!("écho à -35 dB : {echo:.0} dB retirés");
        assert!(echo > 20.0, "{echo} dB");
    }
}

fn passer_porte(porte: &mut Porte, commun: &Commun, signal: &[f32]) -> (Vec<f32>, usize) {
    let mut parles = 0;
    let sortie = signal
        .as_chunks::<BLOC>()
        .0
        .iter()
        .flat_map(|bloc| {
            let mut bloc = bloc.map(vers_i16);
            parles += usize::from(porte.passer(&mut bloc, None, false, commun));
            bloc.map(|x| x as f32 / 32768.0)
        })
        .collect();
    (sortie, parles)
}

#[test]
fn la_porte_laisse_la_voix_et_arrete_le_reste() {
    let commun = Commun::default();
    let mut porte = Porte::new().expect("détecteur de parole");
    let parole = voix(3, 140.0, 10.0, -15.0);
    let (sortie, parles) = passer_porte(&mut porte, &commun, &parole);
    let ecart = dbfs(&parole) - dbfs(&sortie);
    let perdus = parole.iter().zip(&sortie).filter(|(x, y)| x.abs() > 0.02 && y.abs() < 1e-3);
    let perdus =
        100.0 * perdus.count() as f32 / parole.iter().filter(|x| x.abs() > 0.02).count() as f32;
    println!("voix : {ecart:.2} dB perdus, {perdus:.1} % coupés, {parles} blocs parlés");
    assert!(ecart < 0.5 && perdus < 3.0 && parles > 500);

    // Un souffle à -65 dBFS, une fois passé le maintien.
    let mut alea = Alea::new(4);
    let souffle: Vec<f32> = (0..3 * CADENCE).map(|_| gain(-60.0) * alea.entre(-1.0, 1.0)).collect();
    let (sortie, _) = passer_porte(&mut porte, &commun, &souffle);
    assert!(sortie[CADENCE..].iter().all(|x| *x == 0.0));

    // Micro coupé : des zéros dès le deuxième bloc, et personne ne parle.
    commun.micro_coupe.store(true, Relaxed);
    let (sortie, parles) = passer_porte(&mut porte, &commun, &parole);
    assert!(sortie[BLOC..].iter().all(|x| *x == 0.0) && parles == 0);
    commun.micro_coupe.store(false, Relaxed);

    // Touche relâchée, puis appuyée. La touche ouvre aussi pour un murmure.
    commun.par_touche.store(true, Relaxed);
    let (sortie, _) = passer_porte(&mut porte, &commun, &parole);
    assert!(sortie[BLOC..].iter().all(|x| *x == 0.0));
    commun.touche_appuyee.store(true, Relaxed);
    let (sortie, _) = passer_porte(&mut porte, &commun, &souffle);
    assert!(dbfs(&sortie[BLOC..]) > -70.0);

    // Deux fois plus fort, sans jamais saturer.
    commun.niveau_micro.ecrire(2.0);
    let fort: Vec<f32> = parole.iter().map(|x| x * gain(12.0)).collect();
    let (sortie, _) = passer_porte(&mut porte, &commun, &fort);
    let crete = sortie.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    assert!(crete > 0.95 && crete <= 1.0, "{crete}");
}

/// Passe `signal` par la porte. `appuyee` : l'état de la touche à chaque bloc.
fn par_touche(signal: &[f32], appuyee: impl Fn(usize) -> bool) -> Vec<f32> {
    let commun = Commun::default();
    commun.par_touche.store(true, Relaxed);
    let mut porte = Porte::new().expect("détecteur de parole");
    let mut sortie = Vec::with_capacity(signal.len());
    for (rang, bloc) in signal.as_chunks::<BLOC>().0.iter().enumerate() {
        commun.touche_appuyee.store(appuyee(rang), Relaxed);
        let mut bloc = bloc.map(vers_i16);
        let avant = MEMOIRE.get();
        porte.passer(&mut bloc, None, false, &commun);
        assert_eq!(MEMOIRE.get(), avant, "la porte a alloué ou libéré");
        sortie.extend(bloc.map(|x| x as f32 / 32768.0));
    }
    sortie
}

/// Ce qui manque de `voulu` dans `sortie`, qui peut être en retard de quelques blocs, en dB : 0 quand
/// tout manque. Rend aussi ce retard.
fn manque(voulu: &[f32], sortie: &[f32], place: usize) -> (f32, usize) {
    (0..=20)
        .map(|retard| {
            let recu = &sortie[place + retard * BLOC..][..voulu.len()];
            let ecart: Vec<f32> = voulu.iter().zip(recu).map(|(x, y)| x - y).collect();
            (dbfs(&ecart) - dbfs(voulu), retard)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .expect("vingt retards essayés")
}

/// Du bruit de fond, puis deux secondes de parole à partir de `debut` blocs, puis du bruit de fond.
fn phrase(fond: f32, debut: usize) -> Vec<f32> {
    let mut alea = Alea::new(9);
    let mut signal: Vec<f32> =
        (0..6 * CADENCE).map(|_| 1.7 * gain(fond) * alea.entre(-1.0, 1.0)).collect();
    // `voix` commence par un quart de seconde de silence.
    let parole = voix(3, 140.0, 2.25, -15.0).split_off(CADENCE / 4);
    signal[debut * BLOC..].iter_mut().zip(parole).for_each(|(x, y)| *x += y);
    signal
}

#[test]
fn la_touche_ne_perd_pas_la_premiere_syllabe() {
    for fond in [-90.0, -50.0] {
        let signal = phrase(fond, 300);
        // La parole commence jusqu'à 140 ms avant l'appui.
        for avance in [0, 2, 5, 10, 14] {
            let sortie = par_touche(&signal, |bloc| bloc >= 300 + avance);
            let syllabe = &signal[300 * BLOC..][..15 * BLOC];
            let (perdu, retard) = manque(syllabe, &sortie, 300 * BLOC);
            // Une fois la phrase finie, plus aucun retard.
            let (_, ensuite) = manque(&signal[520 * BLOC..][..20 * BLOC], &sortie, 520 * BLOC);
            println!(
                "fond {fond} dBFS, parole {} ms avant l'appui : manque {perdu:.0} dB, retard {} ms \
                 puis {} ms",
                avance * 10,
                retard * 10,
                ensuite * 10
            );
            ecrire_wav(&format!("touche-fond{fond}-avance{}ms", avance * 10), &sortie);
            assert!(perdu < -25.0 && retard <= avance + 1 && ensuite == 0);
            // Rien ne part avant l'appui.
            assert!(sortie[..(300 + avance) * BLOC].iter().all(|x| *x == 0.0));
        }
    }
}

#[test]
fn la_touche_relachee_laisse_finir_le_mot_puis_se_tait() {
    let signal = phrase(-90.0, 300);
    // Relâchée en pleine parole, à la seconde quatre.
    let sortie = par_touche(&signal, |bloc| (290..400).contains(&bloc));
    let (perdu, _) = manque(&signal[380 * BLOC..][..38 * BLOC], &sortie, 380 * BLOC);
    println!("180 ms de plus après le relâchement : manque {perdu:.0} dB");
    assert!(perdu < -25.0);
    let silence = sortie.iter().rposition(|x| *x != 0.0).expect("du son") / BLOC;
    println!("silence {} ms après le relâchement", (silence + 1 - 400) * 10);
    assert!((418..=422).contains(&silence));

    // Relâchée puis rappuyée aussitôt : rien n'est perdu ni répété.
    let sortie =
        par_touche(&signal, |bloc| bloc >= 305 && bloc != 350 && !(400..425).contains(&bloc));
    let (perdu, _) = manque(&signal[300 * BLOC..][..115 * BLOC], &sortie, 300 * BLOC);
    println!("rappuyée aussitôt : manque {perdu:.0} dB");
    assert!(perdu < -15.0 && dbfs(&sortie) < dbfs(&signal) + 0.1);
}

#[test]
fn rien_de_dit_micro_coupe_ne_part_avec_la_touche() {
    let commun = Commun::default();
    commun.par_touche.store(true, Relaxed);
    commun.touche_appuyee.store(true, Relaxed);
    let mut porte = Porte::new().expect("détecteur de parole");
    let signal = phrase(-90.0, 0);
    let (_, reste) = signal.split_at(20 * BLOC);
    passer_porte(&mut porte, &commun, &signal[..20 * BLOC]);
    commun.micro_coupe.store(true, Relaxed);
    let (sortie, _) = passer_porte(&mut porte, &commun, &reste[..100 * BLOC]);
    assert!(sortie[BLOC..].iter().all(|x| *x == 0.0));
    // Le micro se rouvre, touche encore appuyée, pendant un silence complet.
    commun.micro_coupe.store(false, Relaxed);
    let (sortie, _) = passer_porte(&mut porte, &commun, &vec![0.0; 50 * BLOC]);
    assert!(sortie.iter().all(|x| *x == 0.0));
}

#[test]
fn le_mixage_suit_les_volumes_sans_allouer() {
    let commun = Arc::new(Commun::default());
    let (mut entree, sortie) = file(1, CADENCE);
    let (mut sons, lecture) = mixage::sons();
    let mut mixage = Mixage::new(vec![sortie], vec![], lecture, commun.clone());
    let sinus = |hz: f32| move |n: usize| 0.25 * (TAU * hz * n as f32 / CADENCE as f32).sin();
    let mut ns = 0;
    // Niveau et mémoire touchée pendant 300 ms, après 200 ms de mise en place.
    let mut entendre = || {
        let (mut rendu, mut memoire) = (Vec::with_capacity(CADENCE), 0);
        for tour in 0..50 {
            let depart = ns as usize / 10_000_000 * BLOC;
            let bloc: Vec<f32> = (depart..depart + BLOC).map(sinus(500.0)).collect();
            ns += 10_000_000;
            let mut trames = [0.0; 2 * BLOC];
            let avant = MEMOIRE.get();
            entree.deposer(&bloc, ns);
            mixage.remplir(&mut trames, ns);
            memoire += MEMOIRE.get() - avant;
            if tour >= 20 {
                rendu.extend(trames);
            }
        }
        assert_eq!(memoire, 0, "le fil audio a alloué ou libéré");
        dbfs(&rendu)
    };
    let pres = |mesure: f32, attendu: f32| {
        assert!((mesure - attendu).abs() < 0.3, "{mesure} au lieu de {attendu} dBFS")
    };
    let seul = gain(-3.01) * 0.25;
    let seul = 20.0 * seul.log10();
    pres(entendre(), seul);
    commun.volume_voix.ecrire(2.0);
    pres(entendre(), seul + 6.0);
    commun.volume_voix.ecrire(0.0);
    assert!(entendre() < -100.0);
    // Un son de deux tours, fini pendant le second : sa mémoire revient à l'interface.
    let son: Arc<[f32]> = (0..CADENCE / 2 + CADENCE / 4).map(sinus(800.0)).collect();
    sons.jouer(son.clone());
    pres(entendre(), seul);
    entendre();
    assert_eq!(Arc::strong_count(&son), 2);
    sons.jouer(Arc::new([0.0; 4]));
    assert_eq!(Arc::strong_count(&son), 1);
    // Sourdine : voix et soundboard.
    commun.volume_voix.ecrire(1.0);
    commun.sourdine.store(true, Relaxed);
    sons.jouer(son.clone());
    assert!(entendre() < -100.0);
    // Un son de l'application s'entend quand même, à son propre volume.
    entendre();
    commun.volume_sons.ecrire(0.0);
    sons.jouer_application(son, 0.5);
    pres(entendre(), seul - 6.0);
}

#[test]
fn un_partage_reste_stereo_et_suit_son_volume() {
    let commun = Arc::new(Commun::default());
    let (mut entree, sortie) = file(2, CADENCE);
    let (_sons, lecture) = mixage::sons();
    let mut mixage = Mixage::new(vec![], vec![sortie], lecture, commun.clone());
    let mut ns = 0;
    // Niveaux à gauche et à droite pendant 300 ms, après 200 ms de mise en place.
    let mut entendre = |volume: f32| {
        commun.volume_partages.ecrire(volume);
        let mut rendu = [const { Vec::new() }; 2];
        for tour in 0..50 {
            let depart = ns as usize / 10_000_000 * BLOC;
            let gauche = |n: usize| 0.25 * (TAU * 500.0 * n as f32 / CADENCE as f32).sin();
            let bloc: Vec<f32> =
                (depart..depart + BLOC).flat_map(|n| [gauche(n), 0.5 * gauche(n)]).collect();
            ns += 10_000_000;
            let mut trames = [0.0; 2 * BLOC];
            let avant = MEMOIRE.get();
            entree.deposer(&bloc, ns);
            mixage.remplir(&mut trames, ns);
            assert_eq!(MEMOIRE.get(), avant, "le fil audio a alloué ou libéré");
            if tour >= 20 {
                for trame in trames.as_chunks::<2>().0 {
                    rendu[0].push(trame[0]);
                    rendu[1].push(trame[1]);
                }
            }
        }
        rendu.map(|canal| dbfs(&canal))
    };
    let [gauche, droite] = entendre(1.0);
    assert!((gauche + 15.05).abs() < 0.3 && (gauche - droite - 6.02).abs() < 0.1);
    let [double, _] = entendre(2.0);
    assert!((double - gauche - 6.02).abs() < 0.3);
    assert!(entendre(0.0)[0] < -100.0);
    commun.sourdine.store(true, Relaxed);
    assert!(entendre(1.0)[0] < -100.0);
}

#[test]
fn une_personne_garde_son_volume_avant_d_arriver() {
    let commun = Commun::default();
    commun.personne(7).volume.ecrire(0.5);
    let personne: Arc<Personne> = commun.personne(7);
    assert_eq!((personne.volume.lire(), commun.personne(8).volume.lire()), (0.5, 1.0));
}

#[test]
fn soundboard_seule_a_gauche() {
    // 250 ms de sinus à 440 Hz à gauche, silence à droite.
    let son = crate::lire_opus(include_bytes!("../essais/gauche.ogg")).unwrap();
    assert_eq!(son.len(), CADENCE / 4 * 2);
    let (mut sons, lecture) = mixage::sons();
    let mut mixage = Mixage::new(vec![], vec![], lecture, Arc::new(Commun::default()));
    sons.jouer_stereo(son);
    let mut sortie = vec![0.0; CADENCE];
    mixage.remplir(&mut sortie, 0);
    let crete = |c| {
        sortie[CADENCE / 4..CADENCE / 2]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|t| f32::abs(t[c]))
            .fold(0.0, f32::max)
    };
    assert!(crete(0) > 0.1);
    assert!(crete(1) < 0.01);
    assert!(sortie[CADENCE / 2..].iter().all(|x| *x == 0.0));
}
