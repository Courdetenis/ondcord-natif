//! Signaux de synthèse du banc : voix, musique, son de soundboard, pièce avec enceintes.
//! Tout est déterministe : même graine, même signal.

use crate::chaine::{CADENCE, Noyau};
use std::f32::consts::TAU;

pub struct Alea(u64);

impl Alea {
    pub fn new(graine: u64) -> Self {
        Self(graine.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    /// Uniforme de 0 à 1.
    pub fn unite(&mut self) -> f32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u32 << 24) as f32
    }
    pub fn entre(&mut self, bas: f32, haut: f32) -> f32 {
        bas + (haut - bas) * self.unite()
    }
    pub fn bruit(&mut self) -> f32 {
        self.entre(-1.0, 1.0)
    }
}

pub fn echantillons(secondes: f32) -> usize {
    (secondes * CADENCE as f32) as usize
}

pub fn gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

/// Résonateur du second ordre, gain 1 à la résonance.
struct Resonateur {
    a1: f32,
    a2: f32,
    b: f32,
    y1: f32,
    y2: f32,
}

impl Resonateur {
    fn new() -> Self {
        Self { a1: 0.0, a2: 0.0, b: 0.0, y1: 0.0, y2: 0.0 }
    }
    fn regler(&mut self, frequence: f32, largeur: f32) {
        let r = (-std::f32::consts::PI * largeur / CADENCE as f32).exp();
        let w = TAU * frequence / CADENCE as f32;
        self.a1 = 2.0 * r * w.cos();
        self.a2 = -r * r;
        self.b = (1.0 - r) * (1.0 - 2.0 * r * (2.0 * w).cos() + r * r).sqrt();
    }
    fn passer(&mut self, x: f32) -> f32 {
        let y = self.b * x + self.a1 * self.y1 + self.a2 * self.y2;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

const VOYELLES: [[f32; 4]; 7] = [
    [750.0, 1200.0, 2600.0, 3600.0],
    [550.0, 1750.0, 2550.0, 3600.0],
    [400.0, 2100.0, 2700.0, 3700.0],
    [280.0, 2250.0, 3000.0, 3800.0],
    [500.0, 950.0, 2500.0, 3400.0],
    [330.0, 800.0, 2400.0, 3300.0],
    [290.0, 1850.0, 2300.0, 3400.0],
];

/// Suite de syllabes : bruit de consonne puis voyelle à quatre formants, avec des pauses.
pub fn voix(graine: u64, hauteur: f32, secondes: f32) -> Vec<f32> {
    let total = echantillons(secondes);
    let mut alea = Alea::new(graine);
    let mut sortie = Vec::with_capacity(total);
    let mut formants: [Resonateur; 4] = std::array::from_fn(|_| Resonateur::new());
    let mut souffle = Resonateur::new();
    let (mut phase, mut lisse) = (0f32, 0f32);
    let mut reste = 0;
    while sortie.len() < total {
        if reste == 0 {
            reste = 5 + (alea.unite() * 6.0) as usize;
            let pause = echantillons(alea.entre(0.25, 0.6));
            sortie.extend(std::iter::repeat_n(0.0, pause));
        }
        reste -= 1;
        let consonne = echantillons(alea.entre(0.03, 0.08));
        souffle.regler(alea.entre(2500.0, 6500.0), 1800.0);
        for i in 0..consonne {
            let enveloppe = (std::f32::consts::PI * i as f32 / consonne as f32).sin();
            sortie.push(0.25 * enveloppe * souffle.passer(alea.bruit()));
        }
        let voyelle = VOYELLES[(alea.unite() * 6.99) as usize];
        for (formant, f) in formants.iter_mut().zip(voyelle) {
            formant.regler(f * alea.entre(0.95, 1.05), 60.0 + f * 0.04);
        }
        let duree = echantillons(alea.entre(0.11, 0.24));
        let (depart, arrivee) = (hauteur * alea.entre(0.9, 1.25), hauteur * alea.entre(0.85, 1.1));
        let force = alea.entre(0.6, 1.0);
        for i in 0..duree {
            let t = i as f32 / duree as f32;
            phase += (depart + (arrivee - depart) * t) / CADENCE as f32;
            // Une impulsion par période, adoucie : la pente du spectre d'une vraie glotte.
            let mut impulsion = 0.0;
            if phase >= 1.0 {
                phase -= 1.0;
                impulsion = 60.0;
            }
            lisse += 0.12 * (impulsion + 0.15 * alea.bruit() - lisse);
            let enveloppe = (t / 0.12).min(1.0) * ((1.0 - t) / 0.3).min(1.0) * force;
            let poids = [1.0, 0.6, 0.35, 0.2];
            let somme: f32 = formants.iter_mut().zip(poids).map(|(r, p)| p * r.passer(lisse)).sum();
            sortie.push(somme * enveloppe);
        }
    }
    sortie.truncate(total);
    sortie
}

/// Musique stéréo entrelacée : nappe large, basse au centre, batterie, mélodie à gauche.
pub fn musique(graine: u64, secondes: f32) -> Vec<f32> {
    let mut alea = Alea::new(graine);
    let accords = [
        [220.0, 261.6, 329.6],
        [174.6, 220.0, 261.6],
        [196.0, 246.9, 293.7],
        [164.8, 207.7, 246.9],
    ];
    let temps = 60.0 / 112.0;
    let dent = |f: f32, t: f32| {
        let p = f * t;
        2.0 * (p - p.floor()) - 1.0
    };
    let (mut filtre_g, mut filtre_d) = (0.0, 0.0);
    let mut sortie = Vec::with_capacity(2 * echantillons(secondes));
    for n in 0..echantillons(secondes) {
        let t = n as f32 / CADENCE as f32;
        let battement = t / temps;
        let accord = accords[(battement / 4.0) as usize % 4];
        let depuis = battement.fract() * temps;
        let nappe = |detune: f32| accord.iter().map(|f| dent(f * detune, t)).sum::<f32>() / 3.0;
        filtre_g += 0.15 * (nappe(1.003) - filtre_g);
        filtre_d += 0.15 * (nappe(0.997) - filtre_d);
        let basse = 0.5 * (TAU * accord[0] / 4.0 * t).sin();
        let caisse =
            (-depuis * 18.0).exp() * (TAU * 55.0 * depuis + 6.0 * (-depuis * 40.0).exp()).sin();
        let demi = (battement * 2.0).fract() * temps / 2.0;
        let cymbale = 0.25 * (-demi * 60.0).exp() * alea.bruit();
        let note = accord[(battement * 2.0) as usize % 3] * 4.0;
        let melodie = 0.35 * (-demi * 6.0).exp() * (TAU * note * t).sin();
        let centre = basse + 0.8 * caisse;
        sortie.push(centre + 0.5 * filtre_g + 0.3 * cymbale + melodie);
        sortie.push(centre + 0.5 * filtre_d + cymbale + 0.15 * melodie);
    }
    sortie
}

/// Corne de 1,5 s, mono : fort, riche en harmoniques, début brutal.
pub fn corne() -> Vec<f32> {
    let total = echantillons(1.5);
    let mut filtre = 0.0;
    (0..total)
        .map(|n| {
            let t = n as f32 / CADENCE as f32;
            let vibrato = 1.0 + 0.004 * (TAU * 6.0 * t).sin();
            let somme: f32 = [311.0, 370.0, 415.0, 466.0]
                .iter()
                .map(|f| 2.0 * (f * vibrato * t).fract() - 1.0)
                .sum();
            filtre += 0.35 * (somme / 4.0 - filtre);
            filtre * (t / 0.005).min(1.0) * ((1.5 - t) / 0.1).min(1.0)
        })
        .collect()
}

/// Règle le niveau efficace des passages actifs, en dBFS.
pub fn niveau(signal: &mut [f32], dbfs: f32) {
    let g = gain(dbfs) / efficace_actif(signal).max(1e-9);
    signal.iter_mut().for_each(|x| *x *= g);
}

pub fn efficace_actif(signal: &[f32]) -> f32 {
    let trames: Vec<f32> =
        signal.chunks(960).map(|t| t.iter().map(|x| x * x).sum::<f32>() / t.len() as f32).collect();
    let seuil = trames.iter().cloned().fold(0.0, f32::max) * 1e-3;
    let actives: Vec<f32> = trames.into_iter().filter(|p| *p > seuil).collect();
    (actives.iter().sum::<f32>() / actives.len().max(1) as f32).sqrt()
}

/// Chemin des deux enceintes au micro : trajet direct, puis réverbération en impulsions éparses.
pub struct Piece {
    /// (retard en échantillons, gain) pour l'enceinte gauche puis la droite.
    trajets: [Vec<(usize, f32)>; 2],
    /// Saturation de l'enceinte. 0 : linéaire.
    pub distorsion: f32,
}

impl Piece {
    /// `reverberation` : temps de décroissance de 60 dB, en secondes.
    pub fn new(graine: u64, reverberation: f32, distorsion: f32) -> Self {
        let mut alea = Alea::new(graine);
        let trajets = [0.0017, 0.0023].map(|direct: f32| {
            let depart = echantillons(direct);
            let mut trajet = vec![(depart, 1.0)];
            let mut n = depart as f32;
            loop {
                n += alea.entre(0.3, 1.7) * 32.0;
                let t = (n - depart as f32) / CADENCE as f32;
                if t > reverberation {
                    break;
                }
                let signe = if alea.unite() < 0.5 { -1.0 } else { 1.0 };
                trajet.push((n as usize, signe * 0.18 * 10f32.powf(-3.0 * t / reverberation)));
            }
            trajet
        });
        Self { trajets, distorsion }
    }

    pub fn portee(&self) -> usize {
        self.trajets.iter().flatten().map(|(retard, _)| *retard).max().unwrap_or(0)
    }

    /// Ce que le micro entend des enceintes. `stereo` est entrelacé.
    pub fn ecouter(&self, stereo: &[f32]) -> Vec<f32> {
        let trames = stereo.len() / 2;
        let mut micro = vec![0.0; trames];
        for (canal, trajets) in self.trajets.iter().enumerate() {
            let (mut grave, mut aigu) = (0.0, 0.0);
            let emis: Vec<f32> = stereo[canal..]
                .iter()
                .step_by(2)
                .map(|x| self.enceinte(*x, &mut grave, &mut aigu))
                .collect();
            for &(retard, g) in trajets {
                if retard < trames {
                    for (y, x) in micro[retard..].iter_mut().zip(&emis) {
                        *y += g * x;
                    }
                }
            }
        }
        micro
    }

    /// Petite enceinte : coupe sous 110 Hz et au-dessus de 11 kHz, sature quand elle pousse.
    pub fn enceinte(&self, x: f32, grave: &mut f32, aigu: &mut f32) -> f32 {
        let x = if self.distorsion > 0.0 {
            (x * self.distorsion).tanh() / self.distorsion + 0.04 * self.distorsion * x * x
        } else {
            x
        };
        *grave += 0.0143 * (x - *grave);
        *aigu += 0.76 * (x - *grave - *aigu);
        *aigu
    }

    /// Même calcul, un échantillon à la fois, pour la pièce virtuelle en direct.
    pub fn en_direct(self) -> PieceDirecte {
        let taille = (self.portee() + 1).next_power_of_two();
        PieceDirecte {
            memoire: [vec![0.0; taille], vec![0.0; taille]],
            filtres: [(0.0, 0.0); 2],
            n: 0,
            piece: self,
        }
    }
}

pub struct PieceDirecte {
    piece: Piece,
    memoire: [Vec<f32>; 2],
    filtres: [(f32, f32); 2],
    n: usize,
}

impl PieceDirecte {
    pub fn passer(&mut self, gauche: f32, droite: f32) -> f32 {
        let masque = self.memoire[0].len() - 1;
        let mut somme = 0.0;
        for (canal, x) in [gauche, droite].into_iter().enumerate() {
            let (grave, aigu) = &mut self.filtres[canal];
            self.memoire[canal][self.n & masque] = self.piece.enceinte(x, grave, aigu);
            for &(retard, g) in &self.piece.trajets[canal] {
                somme += g * self.memoire[canal][self.n.wrapping_sub(retard) & masque];
            }
        }
        self.n = self.n.wrapping_add(1);
        somme
    }
}

/// Le même signal vu par une horloge plus rapide de `ppm` millionièmes, retardé de `retard`
/// échantillons. Sert à donner au micro sa propre horloge.
pub fn autre_horloge(signal: &[f32], ppm: f64, retard: f64, noyau: &Noyau) -> Vec<f32> {
    let pas = 1.0 / (1.0 + ppm * 1e-6);
    (0..signal.len()).map(|m| noyau.lire(signal, m as f64 * pas - retard)).collect()
}

pub fn bruit_de_fond(graine: u64, dbfs: f32, n: usize) -> Vec<f32> {
    let mut alea = Alea::new(graine);
    let g = gain(dbfs) * 3f32.sqrt();
    (0..n).map(|_| g * alea.bruit()).collect()
}
