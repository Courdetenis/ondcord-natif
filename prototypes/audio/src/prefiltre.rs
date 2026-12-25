//! Filtre linéaire placé avant l'APM : il soustrait l'écho avant qu'AEC3 n'ait à le masquer.
//!
//! AEC3 modélise 52 ms de pièce et suppose qu'il reste au mieux 6 dB d'écho en moins après son
//! filtre (`erle.max_l`), puis coupe ce qu'il croit être de l'écho : la voix locale avec. Ces
//! réglages ne sont pas exposés par le SDK. Moins d'écho à son entrée, c'est moins de voix coupée.
//!
//! Filtre de Kalman en fréquence, par blocs de 10 ms (Enzner et Vary, 2006) : il ralentit de
//! lui-même quand la personne au micro parle. Aucune latence ajoutée, aucune allocation après
//! la création.

use crate::chaine::BLOC;
use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::sync::Arc;

const RAIES: usize = BLOC + 1;
type Spectre = [Complex<f32>; RAIES];
const NUL: Complex<f32> = Complex { re: 0.0, im: 0.0 };

/// Constance supposée du chemin entre les enceintes et le micro, d'un bloc au suivant.
const TENUE: f32 = 0.9998;
/// Lissage du niveau de tout ce qui n'est pas l'écho.
const LISSAGE: f32 = 0.6;

pub struct Prefiltre {
    aller: Arc<dyn RealToComplex<f32>>,
    retour: Arc<dyn ComplexToReal<f32>>,
    travail: Vec<Complex<f32>>,
    canaux: usize,
    partitions: usize,
    /// Le plus récent bloc de référence est à `tete`, par canal et partition.
    reference: Vec<Spectre>,
    filtre: Vec<Spectre>,
    incertitude: Vec<[f32; RAIES]>,
    precedent: Vec<[f32; BLOC]>,
    autre: [f32; RAIES],
    tete: usize,
    temps: Vec<f32>,
    spectre: Spectre,
}

impl Prefiltre {
    /// `portee_ms` : longueur de pièce modélisée.
    pub fn new(canaux: usize, portee_ms: usize) -> Self {
        let partitions = portee_ms / 10;
        let mut plan = RealFftPlanner::new();
        let aller = plan.plan_fft_forward(2 * BLOC);
        let retour = plan.plan_fft_inverse(2 * BLOC);
        let travail = vec![NUL; aller.get_scratch_len().max(retour.get_scratch_len())];
        Self {
            aller,
            retour,
            travail,
            canaux,
            partitions,
            reference: vec![[NUL; RAIES]; canaux * partitions],
            filtre: vec![[NUL; RAIES]; canaux * partitions],
            incertitude: vec![[1.0; RAIES]; canaux * partitions],
            precedent: vec![[0.0; BLOC]; canaux],
            autre: [0.0; RAIES],
            tete: 0,
            temps: vec![0.0; 2 * BLOC],
            spectre: [NUL; RAIES],
        }
    }

    fn vers_frequences(&mut self) {
        // Tailles fixées à la création : ces transformées ne peuvent pas échouer.
        let _ =
            self.aller.process_with_scratch(&mut self.temps, &mut self.spectre, &mut self.travail);
    }

    fn vers_temps(&mut self) {
        self.spectre[0].im = 0.0;
        self.spectre[BLOC].im = 0.0;
        let _ =
            self.retour.process_with_scratch(&mut self.spectre, &mut self.temps, &mut self.travail);
        let echelle = 1.0 / (2 * BLOC) as f32;
        self.temps.iter_mut().for_each(|x| *x *= echelle);
    }

    /// Retire du micro l'écho prévu. `reference` est entrelacée.
    pub fn passer(&mut self, reference: &[f32], micro: &mut [f32]) {
        self.tete = (self.tete + self.partitions - 1) % self.partitions;
        for canal in 0..self.canaux {
            let (ancien, nouveau) = self.temps.split_at_mut(BLOC);
            ancien.copy_from_slice(&self.precedent[canal]);
            for (x, trame) in nouveau.iter_mut().zip(reference.chunks_exact(self.canaux)) {
                *x = trame[canal];
            }
            self.precedent[canal].copy_from_slice(nouveau);
            self.vers_frequences();
            self.reference[canal * self.partitions + self.tete] = self.spectre;
        }

        self.spectre.fill(NUL);
        for (i, filtre) in self.filtre.iter().enumerate() {
            let source = &self.reference[self.place(i)];
            for ((y, w), x) in self.spectre.iter_mut().zip(filtre).zip(source) {
                *y += w * x;
            }
        }
        self.vers_temps();
        for (m, y) in micro.iter_mut().zip(&self.temps[BLOC..]) {
            *m -= y;
        }

        let (zero, fin) = self.temps.split_at_mut(BLOC);
        zero.fill(0.0);
        fin.copy_from_slice(micro);
        self.vers_frequences();
        let erreur = self.spectre;

        // Énergie attendue de l'erreur : ce que le filtre ignore encore, plus tout le reste.
        let mut attendue = [1e-9f32; RAIES];
        for (i, incertitude) in self.incertitude.iter().enumerate() {
            let source = &self.reference[self.place(i)];
            for ((a, p), x) in attendue.iter_mut().zip(incertitude).zip(source) {
                *a += 0.5 * p * x.norm_sqr();
            }
        }
        for ((a, autre), e) in attendue.iter_mut().zip(&mut self.autre).zip(&erreur) {
            *autre = LISSAGE * *autre + (1.0 - LISSAGE) * e.norm_sqr();
            *a += *autre;
        }

        for i in 0..self.filtre.len() {
            let place = self.place(i);
            for k in 0..RAIES {
                let x = self.reference[place][k];
                let gain = self.incertitude[i][k] / attendue[k];
                self.spectre[k] = x.conj() * erreur[k] * gain;
                let reste = 1.0 - 0.5 * gain * x.norm_sqr();
                self.incertitude[i][k] = TENUE * TENUE * reste * self.incertitude[i][k]
                    + (1.0 - TENUE * TENUE) * self.filtre[i][k].norm_sqr()
                    + 1e-10;
            }
            // Le filtre de chaque partition ne dure que 10 ms : on efface ce qui déborde.
            self.vers_temps();
            self.temps[BLOC..].fill(0.0);
            self.vers_frequences();
            for (w, d) in self.filtre[i].iter_mut().zip(&self.spectre) {
                *w += d;
            }
        }
    }

    fn place(&self, i: usize) -> usize {
        let (canal, partition) = (i / self.partitions, i % self.partitions);
        canal * self.partitions + (self.tete + partition) % self.partitions
    }
}
