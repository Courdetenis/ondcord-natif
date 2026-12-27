//! Calculs du partage, sans appel au système.

use std::time::{Duration, Instant};

/// Taille de la source ramenée dans `max` sans la grossir, en nombres pairs.
///
/// Jamais moins de 256 x 144 : les encodeurs matériels refusent les images trop petites.
pub fn taille_sortie(source: (u32, u32), max: (u32, u32)) -> (u32, u32) {
    let (l, h) = (u64::from(source.0.max(1)), u64::from(source.1.max(1)));
    let (ml, mh) = (u64::from(max.0).min(l), u64::from(max.1).min(h));
    let (l, h) =
        if l * mh > ml * h { (ml, (ml * h + l / 2) / l) } else { ((mh * l + h / 2) / h, mh) };
    ((l as u32 & !1).max(256), (h as u32 & !1).max(144))
}

/// Limite une source plus rapide que demandé, sans rien perdre d'une source à la bonne vitesse dont
/// les images arrivent un peu irrégulièrement.
pub struct Cadence {
    pub intervalle: Duration,
    prochaine: Instant,
}

impl Cadence {
    pub fn new(images_par_seconde: u32) -> Self {
        let intervalle = Duration::from_secs(1) / images_par_seconde.max(1);
        Self { intervalle, prochaine: Instant::now() }
    }

    /// Moment à partir duquel une nouvelle image peut partir.
    pub fn echeance(&self) -> Instant {
        self.prochaine - self.intervalle / 4
    }

    pub fn emise(&mut self, instant: Instant) {
        self.prochaine = self.prochaine.max(instant - self.intervalle / 4) + self.intervalle;
    }
}

/// Débit à appliquer, ou `None` si l'écart avec l'actuel ne vaut pas un réglage.
pub fn nouveau_debit(demande: u64, actuel: u32, max: u32) -> Option<u32> {
    let voulu = demande.clamp(300_000, u64::from(max).max(300_000)) as u32;
    (voulu.abs_diff(actuel) > actuel / 20).then_some(voulu)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tailles() {
        let max = (1920, 1080);
        for (source, sortie) in [
            ((1920, 1080), max),
            ((3840, 2160), max),
            ((3440, 1440), (1920, 804)),
            ((1080, 1920), (608, 1080)),
            ((1281, 721), (1280, 720)),
            ((0, 0), (256, 144)),
        ] {
            assert_eq!(taille_sortie(source, max), sortie, "{source:?}");
        }
    }

    #[test]
    fn cadence_garde_60_sur_60_et_ramene_144_a_60() {
        for (source, attendues) in [(60, 600), (144, 600), (30, 300)] {
            let mut cadence = Cadence::new(60);
            let depart = Instant::now();
            let emises = (0..source * 10)
                .filter(|i| {
                    // Irrégularité de 3 ms, comme une vraie capture.
                    let gigue = Duration::from_millis(u64::from(i % 3) * 3 / 2);
                    let instant = depart + Duration::from_secs(1) * *i / source + gigue;
                    let part = instant >= cadence.echeance();
                    if part {
                        cadence.emise(instant);
                    }
                    part
                })
                .count();
            assert!(emises.abs_diff(attendues) <= 6, "{source} : {emises}");
        }
    }

    #[test]
    fn debit_suivi_sans_a_coups() {
        assert_eq!(nouveau_debit(7_900_000, 8_000_000, 8_000_000), None);
        assert_eq!(nouveau_debit(4_000_000, 8_000_000, 8_000_000), Some(4_000_000));
        assert_eq!(nouveau_debit(50_000_000, 4_000_000, 8_000_000), Some(8_000_000));
        assert_eq!(nouveau_debit(0, 1_000_000, 8_000_000), Some(300_000));
    }
}
