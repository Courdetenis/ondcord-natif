//! Les sons de l'application, synthétisés : quelques notes rondes qui montent ou descendent comme
//! une onde. Calculés une fois, au premier usage, jamais dans le fil audio.

use crate::chaine::CADENCE;
use std::f32::consts::TAU;
use std::sync::{Arc, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SonApplication {
    Arrivee,
    Depart,
    Message,
    Mention,
    MicroCoupe,
    MicroRetabli,
    CasqueCoupe,
    CasqueRetabli,
    Partage,
    /// Un tour de la sonnerie, à relancer.
    Appel,
}

/// Début en secondes, hauteur en hertz, force.
type Note = (f32, f32, f32);

impl SonApplication {
    pub const TOUS: [Self; 10] = [
        Self::Arrivee,
        Self::Depart,
        Self::Message,
        Self::Mention,
        Self::MicroCoupe,
        Self::MicroRetabli,
        Self::CasqueCoupe,
        Self::CasqueRetabli,
        Self::Partage,
        Self::Appel,
    ];

    /// 48 kHz mono, crête à -14 dBFS. Prend une milliseconde la première fois.
    pub fn echantillons(self) -> Arc<[f32]> {
        static PRETS: [OnceLock<Arc<[f32]>>; 10] = [const { OnceLock::new() }; 10];
        PRETS[self as usize].get_or_init(|| self.synthetiser()).clone()
    }

    /// Les notes, et la durée de chacune en secondes. Toujours dans la gamme de do pentatonique :
    /// deux sons qui se chevauchent restent accordés.
    fn notes(self) -> (&'static [Note], f32) {
        match self {
            Self::Arrivee => (&[(0.0, 392.0, 0.8), (0.09, 587.3, 1.0)], 0.32),
            Self::Depart => (&[(0.0, 587.3, 0.8), (0.09, 392.0, 1.0)], 0.32),
            Self::Message => (&[(0.0, 784.0, 1.0)], 0.2),
            Self::Mention => (&[(0.0, 784.0, 0.8), (0.08, 1174.7, 1.0)], 0.28),
            Self::MicroCoupe => (&[(0.0, 440.0, 1.0), (0.06, 329.6, 0.9)], 0.14),
            Self::MicroRetabli => (&[(0.0, 329.6, 0.9), (0.06, 440.0, 1.0)], 0.14),
            Self::CasqueCoupe => (&[(0.0, 392.0, 1.0), (0.07, 261.6, 1.0)], 0.2),
            Self::CasqueRetabli => (&[(0.0, 261.6, 1.0), (0.07, 392.0, 1.0)], 0.2),
            Self::Partage => (&[(0.0, 392.0, 0.7), (0.08, 523.3, 0.8), (0.16, 784.0, 1.0)], 0.34),
            Self::Appel => (
                &[
                    (0.0, 392.0, 0.7),
                    (0.16, 523.3, 0.85),
                    (0.32, 659.3, 1.0),
                    (0.48, 784.0, 0.85),
                    (0.64, 659.3, 0.7),
                ],
                0.45,
            ),
        }
    }

    fn synthetiser(self) -> Arc<[f32]> {
        let (notes, duree) = self.notes();
        let trames = |secondes: f32| (secondes * CADENCE as f32) as usize;
        let mut son =
            vec![0.0; notes.iter().map(|n| trames(n.0) + trames(duree)).max().unwrap_or(0)];
        for (debut, hauteur, force) in notes {
            for (n, y) in son[trames(*debut)..].iter_mut().take(trames(duree)).enumerate() {
                let t = n as f32 / CADENCE as f32;
                // Monte en 12 ms, s'éteint en s'arrondissant, et finit exactement à zéro.
                let montee = (t / 0.012).min(1.0);
                let forme = montee * montee * (3.0 - 2.0 * montee);
                let declin = (-4.0 * t / duree).exp() * (1.0 - t / duree);
                let phase = TAU * hauteur * t;
                // Un peu d'octave au début seulement : rond, sans piquer.
                let octave = 0.18 * (-9.0 * t / duree).exp();
                *y += force * forme * declin * (phase.sin() + octave * (2.0 * phase).sin());
            }
        }
        let crete = son.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        son.iter().map(|x| x * 0.2 / crete).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_sons_sont_courts_doux_et_sans_claquement() {
        for son in SonApplication::TOUS {
            let lu = son.echantillons();
            crate::essais::ecrire_wav(&format!("son-{son:?}").to_lowercase(), &lu);
            let crete = lu.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            let duree = lu.len() as f32 / CADENCE as f32;
            assert!((crete - 0.2).abs() < 1e-3 && duree < 1.2, "{son:?} : {crete}, {duree} s");
            assert!(lu[0] == 0.0 && lu[lu.len() - 1].abs() < 1e-3, "{son:?} claque aux bords");
            // Au plus la pente d'une sinusoïde de 2,5 kHz à cette crête : aucune marche.
            let pente = lu.windows(2).map(|p| (p[1] - p[0]).abs()).fold(0.0, f32::max);
            assert!(pente < 0.2 * TAU * 2500.0 / CADENCE as f32, "{son:?} : {pente}");
            assert!(Arc::ptr_eq(&lu, &son.echantillons()), "calculé une seule fois");
        }
    }
}
