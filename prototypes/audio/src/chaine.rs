//! La chaîne maison : files sans verrou, rattrapage de dérive, anti-écho.
//! Le banc hors ligne et l'appel en direct passent par ce même code.

use crate::apm::{Apm, ReglagesApm};
use crate::prefiltre::Prefiltre;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

pub const CADENCE: usize = 48_000;
/// 10 ms à 48 kHz, la taille imposée par l'APM.
pub const BLOC: usize = 480;

pub fn vers_i16(x: f32) -> i16 {
    (x * 32768.0).round().clamp(-32768.0, 32767.0) as i16
}

/// Horloge commune à tous les fils, en nanosecondes. Ne prend ni verrou ni mémoire.
pub fn maintenant() -> i64 {
    static ORIGINE: OnceLock<Instant> = OnceLock::new();
    ORIGINE.get_or_init(Instant::now).elapsed().as_nanos() as i64
}

/// Nombre total de trames déposées à un instant donné.
#[derive(Debug, Clone, Copy)]
struct Marque {
    total: u64,
    ns: i64,
}

/// Bout écriture d'une file, tenu par un rappel temps réel.
pub struct Entree {
    donnees: Producer<f32>,
    marques: Producer<Marque>,
    canaux: usize,
    total: u64,
}

/// Bout lecture d'une file.
pub struct Sortie {
    donnees: Consumer<f32>,
    marques: Consumer<Marque>,
    canaux: usize,
    lues: u64,
    derniere: Option<Marque>,
}

pub fn file(canaux: usize, trames: usize) -> (Entree, Sortie) {
    let (ecrit, lit) = RingBuffer::new(canaux * trames);
    let (ecrit_marques, lit_marques) = RingBuffer::new(1024);
    (
        Entree { donnees: ecrit, marques: ecrit_marques, canaux, total: 0 },
        Sortie { donnees: lit, marques: lit_marques, canaux, lues: 0, derniere: None },
    )
}

impl Entree {
    /// Dépose un paquet entier, ou rien si la file est pleine. Rend faux dans ce cas.
    pub fn deposer(&mut self, trames: &[f32], ns: i64) -> bool {
        if self.donnees.push_entire_slice(trames).is_err() {
            return false;
        }
        self.total += (trames.len() / self.canaux) as u64;
        // File de marques pleine : la suivante dira la même chose, en plus frais.
        let _ = self.marques.push(Marque { total: self.total, ns });
        true
    }
}

impl Sortie {
    pub fn disponibles(&self) -> usize {
        self.donnees.slots() / self.canaux
    }

    pub fn lire(&mut self, sortie: &mut [f32]) -> bool {
        let lu = self.donnees.pop_entire_slice(sortie).is_ok();
        if lu {
            self.lues += (sortie.len() / self.canaux) as u64;
        }
        lu
    }

    fn jeter(&mut self, trames: usize) {
        let n = trames.min(self.disponibles());
        if let Ok(morceau) = self.donnees.read_chunk(n * self.canaux) {
            morceau.commit_all();
            self.lues += n as u64;
        }
    }

    /// Trames en attente à l'instant `ns`, comme si l'appareil livrait en continu.
    ///
    /// Un comptage simple avancerait par paquets entiers et cacherait une dérive lente.
    pub fn stock(&mut self, ns: i64) -> Option<f64> {
        while let Ok(marque) = self.marques.pop() {
            self.derniere = Some(marque);
        }
        self.derniere.map(|m| {
            (m.total as f64 - self.lues as f64) + (ns - m.ns) as f64 * CADENCE as f64 * 1e-9
        })
    }
}

const PRISES: usize = 32;
const PHASES: usize = 256;

/// Sinus cardinal fenêtré, tabulé : interpole un signal entre deux échantillons.
pub struct Noyau(Box<[[f32; PRISES]]>);

impl Noyau {
    pub fn new() -> Self {
        let demi = PRISES as f64 / 2.0;
        Self(
            (0..=PHASES)
                .map(|phase| {
                    let fraction = phase as f64 / PHASES as f64;
                    let brut: [f64; PRISES] = std::array::from_fn(|k| {
                        let x = k as f64 - (demi - 1.0) - fraction;
                        let sinc = if x.abs() < 1e-9 {
                            1.0
                        } else {
                            (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x)
                        };
                        let u = (x / demi).clamp(-1.0, 1.0);
                        sinc * (0.5 + 0.5 * (std::f64::consts::PI * u).cos())
                    });
                    let somme: f64 = brut.iter().sum();
                    brut.map(|c| (c / somme) as f32)
                })
                .collect(),
        )
    }

    /// `voisins` : les `PRISES` échantillons autour du point, `fraction` entre 0 et 1.
    fn interpoler(&self, voisins: &[f32], fraction: f64) -> f32 {
        let place = fraction * PHASES as f64;
        let rang = (place as usize).min(PHASES - 1);
        let reste = (place - rang as f64) as f32;
        let (avant, apres) = (&self.0[rang], &self.0[rang + 1]);
        voisins
            .iter()
            .zip(avant.iter().zip(apres))
            .map(|(x, (a, b))| x * (a + (b - a) * reste))
            .sum()
    }

    /// Valeur du signal à une position quelconque, zéro en dehors.
    pub fn lire(&self, signal: &[f32], position: f64) -> f32 {
        let base = position.floor();
        let debut = base as i64 - (PRISES as i64 / 2 - 1);
        if debut < 0 || debut as usize + PRISES > signal.len() {
            return 0.0;
        }
        self.interpoler(&signal[debut as usize..][..PRISES], position - base)
    }
}

/// Lit une file à la cadence d'une autre horloge, en gardant un stock constant.
pub struct Compensateur {
    noyau: Noyau,
    canaux: usize,
    /// Écrit en double pour toujours offrir `PRISES` échantillons contigus.
    memoire: Vec<[f32; 2 * PRISES]>,
    tete: usize,
    position: f64,
    tampon: Vec<f32>,
    ratio: f64,
    lisse: f64,
    /// Écart moyen de la première seconde : on le garde au lieu de le corriger en accélérant.
    origine: f64,
    integrale: f64,
    /// Secondes depuis le dernier calage.
    age: f64,
    /// Trames de silence à rendre avant la suite de la file.
    silence: usize,
    /// Écart au-delà duquel on saute au lieu de rattraper.
    saut: f64,
    actif: bool,
}

/// Vitesse de la boucle, en rad/s : rapide pour trouver la dérive, puis lente. La gigue des
/// paquets ferait sinon varier la cadence de la référence, et AEC3 perdrait son filtre.
const PULSATION: (f64, f64) = (0.25, 0.05);
const RATIO_MAX: f64 = 2e-3;

impl Compensateur {
    pub fn new(canaux: usize, actif: bool) -> Self {
        Self {
            noyau: Noyau::new(),
            canaux,
            memoire: vec![[0.0; 2 * PRISES]; canaux],
            tete: 0,
            position: 0.0,
            tampon: vec![0.0; 8 * BLOC * canaux],
            ratio: 1.0,
            lisse: 0.0,
            origine: 0.0,
            integrale: 0.0,
            age: 0.0,
            silence: 0,
            saut: 0.04 * CADENCE as f64,
            actif,
        }
    }

    pub fn ppm(&self) -> f64 {
        (self.ratio - 1.0) * 1e6
    }

    /// Trames à avoir en stock pour rendre `n` trames.
    fn besoin(&self, n: usize) -> usize {
        (self.position + self.ratio * n as f64) as usize
    }

    /// `ecart` : trames en trop dans la file (négatif : en manque). `duree` : secondes depuis
    /// l'appel précédent. Rend le nombre de trames à jeter, 0 en marche normale.
    fn asservir(&mut self, ecart: f64, duree: f64) -> usize {
        let ecart = ecart + self.silence as f64;
        if ecart.abs() > self.saut {
            self.caler();
            return ecart.max(0.0) as usize;
        }
        if !self.actif {
            return 0;
        }
        self.age += duree;
        if self.age < 1.0 {
            self.origine += (ecart - self.origine) * duree / self.age;
            return 0;
        }
        let pulsation = (4.0 / self.age).clamp(PULSATION.1, PULSATION.0);
        self.lisse += (ecart - self.origine - self.lisse) * (duree / (duree + 0.25 / pulsation));
        let cadence = CADENCE as f64;
        self.integrale = (self.integrale + self.lisse * pulsation * pulsation / cadence * duree)
            .clamp(-RATIO_MAX, RATIO_MAX);
        self.ratio = (1.0 + self.integrale + 2.0 * pulsation / cadence * self.lisse)
            .clamp(1.0 - RATIO_MAX, 1.0 + RATIO_MAX);
        0
    }

    /// Nouveau départ après une coupure. La dérive déjà mesurée reste bonne.
    fn caler(&mut self) {
        self.lisse = 0.0;
        self.origine = 0.0;
        self.age = 0.0;
        self.ratio = 1.0 + self.integrale;
    }

    fn avancer(&mut self, trame: usize) {
        for (canal, memoire) in self.memoire.iter_mut().enumerate() {
            let x = self.tampon[trame * self.canaux + canal];
            memoire[self.tete] = x;
            memoire[self.tete + PRISES] = x;
        }
        self.tete = (self.tete + 1) % PRISES;
    }

    /// Rend un bloc, ou faux sans rien consommer s'il manque des trames.
    fn rendre(&mut self, source: &mut Sortie, sortie: &mut [f32]) -> bool {
        let n = sortie.len() / self.canaux;
        let besoin = self.besoin(n);
        if besoin * self.canaux > self.tampon.len() {
            return false;
        }
        let silence = self.silence.min(besoin);
        let (debut, suite) =
            self.tampon[..besoin * self.canaux].split_at_mut(silence * self.canaux);
        if !source.lire(suite) {
            return false;
        }
        debut.fill(0.0);
        self.silence -= silence;
        let mut avancees = 0;
        for (i, trame) in sortie.chunks_exact_mut(self.canaux).enumerate() {
            let place = self.position + i as f64 * self.ratio;
            while avancees < place as usize {
                self.avancer(avancees);
                avancees += 1;
            }
            let fraction = place - avancees as f64;
            for (x, memoire) in trame.iter_mut().zip(&self.memoire) {
                *x = self.noyau.interpoler(&memoire[self.tete..][..PRISES], fraction);
            }
        }
        while avancees < besoin {
            self.avancer(avancees);
            avancees += 1;
        }
        self.position = self.position + n as f64 * self.ratio - besoin as f64;
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Etat {
    PasDeMicro,
    AttendReference,
    Fait,
}

/// Compteurs lus par l'affichage, écrits par le fil de traitement.
#[derive(Default)]
pub struct Compteurs {
    pub blocs: AtomicU64,
    pub reference_absente: AtomicU64,
    pub recalages: AtomicU64,
}

#[derive(Debug, Clone, Copy)]
pub struct Montage {
    pub apm: ReglagesApm,
    /// Avance laissée à la référence pour absorber la gigue.
    pub marge_ms: f64,
    pub compenser: bool,
    /// Longueur de pièce retirée avant l'APM. 0 : APM seul.
    pub prefiltre_ms: usize,
}

/// Micro et référence, chacun sur son horloge, vers une voix nettoyée.
pub struct Chaine {
    apm: Apm,
    prefiltre: Option<Prefiltre>,
    micro: Sortie,
    reference: Sortie,
    compensateur: Compensateur,
    marge: f64,
    calee: bool,
    pub bloc_micro: Vec<f32>,
    bloc_filtre: Vec<f32>,
    pub bloc_reference: Vec<f32>,
    pub bloc_traite: Vec<i16>,
}

impl Chaine {
    pub fn new(montage: Montage, micro: Sortie, reference: Sortie) -> Self {
        let canaux = reference.canaux;
        Self {
            apm: Apm::new(montage.apm),
            prefiltre: (montage.prefiltre_ms > 0)
                .then(|| Prefiltre::new(canaux, montage.prefiltre_ms)),
            micro,
            reference,
            compensateur: Compensateur::new(canaux, montage.compenser),
            marge: montage.marge_ms * CADENCE as f64 / 1000.0,
            calee: false,
            bloc_micro: vec![0.0; BLOC],
            bloc_filtre: vec![0.0; BLOC],
            bloc_reference: vec![0.0; BLOC * canaux],
            bloc_traite: vec![0; BLOC],
        }
    }

    pub fn ppm(&self) -> f64 {
        self.compensateur.ppm()
    }

    pub fn retard(&mut self, ms: i32) {
        self.apm.indiquer_retard(ms);
    }

    /// Traite 10 ms si le micro les a. `forcer` : ne plus attendre une référence en retard.
    pub fn bloc(&mut self, ns: i64, forcer: bool, compteurs: &Compteurs) -> Etat {
        if self.micro.disponibles() < BLOC {
            return Etat::PasDeMicro;
        }
        let besoin = self.compensateur.besoin(BLOC);
        let ecart = match (self.reference.stock(ns), self.micro.stock(ns)) {
            (Some(reference), Some(micro)) => reference - micro - self.marge,
            _ => 0.0,
        };
        let manque = self.reference.disponibles() + self.compensateur.silence < besoin;
        if manque && !forcer {
            return Etat::AttendReference;
        }
        if manque {
            // Du silence. À son retour, la référence sera réalignée d'un coup.
            self.calee = false;
            self.bloc_reference.fill(0.0);
            compteurs.reference_absente.fetch_add(1, Ordering::Relaxed);
        } else {
            let trop = if self.calee {
                self.compensateur.asservir(ecart, BLOC as f64 / CADENCE as f64)
            } else {
                self.calee = true;
                self.compensateur.caler();
                self.compensateur.silence = (-ecart).max(0.0) as usize;
                ecart.max(0.0) as usize
            };
            if trop > 0 {
                self.reference.jeter(trop);
                compteurs.recalages.fetch_add(1, Ordering::Relaxed);
            }
            if !self.compensateur.rendre(&mut self.reference, &mut self.bloc_reference) {
                self.calee = false;
                self.bloc_reference.fill(0.0);
            }
        }
        self.micro.lire(&mut self.bloc_micro);
        self.bloc_filtre.copy_from_slice(&self.bloc_micro);
        if let Some(prefiltre) = &mut self.prefiltre {
            prefiltre.passer(&self.bloc_reference, &mut self.bloc_filtre);
        }
        self.apm.reference(&self.bloc_reference);
        self.apm.micro(&self.bloc_filtre, &mut self.bloc_traite);
        compteurs.blocs.fetch_add(1, Ordering::Relaxed);
        Etat::Fait
    }
}

/// Une voix distante vers le mixage : même rattrapage, entre le réseau et la carte son.
pub struct LecteurVoix {
    source: Sortie,
    compensateur: Compensateur,
    cible: f64,
    lance: bool,
}

impl LecteurVoix {
    pub fn new(source: Sortie, cible_ms: f64) -> Self {
        let canaux = source.canaux;
        let mut compensateur = Compensateur::new(canaux, true);
        compensateur.saut = 0.06 * CADENCE as f64;
        Self { source, compensateur, cible: cible_ms * CADENCE as f64 / 1000.0, lance: false }
    }

    /// Remplit `sortie`. Faux : rien à jouer, `sortie` est intacte.
    pub fn rendre(&mut self, sortie: &mut [f32], ns: i64, compteurs: &Compteurs) -> bool {
        let trames = sortie.len() / self.compensateur.canaux;
        let Some(stock) = self.source.stock(ns) else { return false };
        if !self.lance {
            if (self.source.disponibles() as f64) < self.cible {
                return false;
            }
            self.lance = true;
            self.compensateur.caler();
        }
        let duree = trames as f64 / CADENCE as f64;
        let trop = self.compensateur.asservir(stock - self.cible, duree);
        if trop > 0 {
            self.source.jeter(trop);
            compteurs.recalages.fetch_add(1, Ordering::Relaxed);
        }
        if self.compensateur.rendre(&mut self.source, sortie) {
            return true;
        }
        // File vide : on attend qu'elle se remplisse au lieu de hacher la suite.
        self.lance = false;
        compteurs.reference_absente.fetch_add(1, Ordering::Relaxed);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// Lit une file remplie par une horloge décalée et rend le stock et le ratio finaux.
    fn suivre(ppm: f64, secondes: usize) -> (f64, Vec<f32>) {
        let (mut entree, sortie) = file(1, 48_000);
        let mut lecteur = LecteurVoix::new(sortie, 20.0);
        let compteurs = Compteurs::default();
        let (mut ecrites, mut rendu) = (0u64, Vec::new());
        for bloc in 0..secondes * 100 {
            let ns = (bloc as i64 + 1) * 10_000_000;
            let visees = ((bloc + 1) as f64 * 480.0 * (1.0 + ppm * 1e-6)) as u64 / 480 * 480;
            while ecrites < visees {
                let paquet: Vec<f32> = (ecrites..ecrites + 480)
                    .map(|n| (TAU * 1000.0 * n as f64 / 48_000.0).sin() as f32 * 0.5)
                    .collect();
                let fin = (ecrites + 480) as f64 / 48_000.0 / (1.0 + ppm * 1e-6);
                assert!(entree.deposer(&paquet, (fin * 1e9) as i64));
                ecrites += 480;
            }
            let mut sortie = [0.0; 480];
            if lecteur.rendre(&mut sortie, ns, &compteurs) {
                rendu.extend(sortie);
            }
        }
        assert_eq!(compteurs.recalages.load(Ordering::Relaxed), 0);
        (lecteur.compensateur.ppm(), rendu)
    }

    #[test]
    fn retrouve_la_derive_entre_deux_horloges() {
        for ppm in [-300.0, -50.0, 0.0, 120.0, 300.0] {
            let (mesure, _) = suivre(ppm, 60);
            assert!((mesure - ppm).abs() < 5.0, "{ppm} ppm demandés, {mesure} mesurés");
        }
    }

    #[test]
    fn le_reechantillonnage_reste_propre() {
        let (_, rendu) = suivre(150.0, 60);
        // Sinus parfait : x[n+1] + x[n-1] = 2 cos(w) x[n]. Le résidu mesure le bruit ajouté.
        let fin = &rendu[rendu.len() - 48_000..];
        let c = 2.0 * (TAU * 1000.0 * (1.0 + 150e-6) / 48_000.0).cos();
        let residu: f64 = fin
            .windows(3)
            .map(|f| (f[2] as f64 + f[0] as f64 - c * f[1] as f64).powi(2))
            .sum::<f64>()
            / fin.len() as f64;
        let signal: f64 = fin.iter().map(|x| (*x as f64).powi(2)).sum::<f64>() / fin.len() as f64;
        let rapport = 10.0 * (signal / residu).log10();
        assert!(rapport > 80.0, "{rapport:.1} dB");
    }
}
