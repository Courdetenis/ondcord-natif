//! Ce que le niveau de voix donne à voir : bouche ouverte ou non, étiquette jaune ou non.

use std::time::{Duration, Instant};

/// Niveau à partir duquel la bouche s'ouvre.
const OUVERTURE: f32 = 0.12;
/// La bouche ne se referme qu'en dessous : l'écart évite le clignotement.
const FERMETURE: f32 = 0.06;
/// Durée minimale d'un état de la bouche.
const TENUE_BOUCHE: Duration = Duration::from_millis(60);
/// L'étiquette reste jaune entre deux mots.
const TENUE_PAROLE: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Voix {
    pub bouche_ouverte: bool,
    pub parle: bool,
    bouche_depuis: Option<Instant>,
    dernier_son: Option<Instant>,
}

impl Voix {
    /// Prend un niveau de 0 à 1, silences compris : c'est lui qui referme la
    /// bouche. Rend vrai si quelque chose de visible a changé.
    pub fn niveau(&mut self, niveau: f32, maintenant: Instant) -> bool {
        let avant = (self.bouche_ouverte, self.parle);
        if niveau >= OUVERTURE {
            self.parle = true;
        }
        if niveau >= FERMETURE && self.parle {
            self.dernier_son = Some(maintenant);
        } else if self.dernier_son.is_none_or(|t| maintenant.duration_since(t) >= TENUE_PAROLE) {
            self.parle = false;
        }
        let voulue = if self.bouche_ouverte { niveau >= FERMETURE } else { niveau >= OUVERTURE };
        let libre = self.bouche_depuis.is_none_or(|t| maintenant.duration_since(t) >= TENUE_BOUCHE);
        if voulue != self.bouche_ouverte && libre {
            self.bouche_ouverte = voulue;
            self.bouche_depuis = Some(maintenant);
        }
        avant != (self.bouche_ouverte, self.parle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(t0: Instant, ms: u64) -> Instant {
        t0 + Duration::from_millis(ms)
    }

    #[test]
    fn hysteresis() {
        let t = Instant::now();
        let mut v = Voix::default();
        assert!(!v.niveau(0.10, t), "sous le seuil d'ouverture");
        assert!(v.niveau(0.20, a(t, 100)));
        assert!(!v.niveau(0.08, a(t, 200)), "entre les deux seuils, reste ouverte");
        assert!(v.bouche_ouverte);
        assert!(v.niveau(0.02, a(t, 300)));
        assert!(!v.bouche_ouverte);
        assert!(!v.niveau(0.08, a(t, 400)), "entre les deux seuils, reste fermée");
    }

    #[test]
    fn tenue_de_la_bouche() {
        let t = Instant::now();
        let mut v = Voix::default();
        v.niveau(0.5, t);
        v.niveau(0.0, a(t, 30));
        assert!(v.bouche_ouverte, "moins de 60 ms");
        v.niveau(0.0, a(t, 60));
        assert!(!v.bouche_ouverte);
        v.niveau(0.5, a(t, 90));
        assert!(!v.bouche_ouverte);
        v.niveau(0.5, a(t, 120));
        assert!(v.bouche_ouverte);
    }

    #[test]
    fn etiquette_tient_entre_deux_mots() {
        let t = Instant::now();
        let mut v = Voix::default();
        v.niveau(0.5, t);
        v.niveau(0.0, a(t, 200));
        assert!(v.parle && !v.bouche_ouverte);
        assert!(v.niveau(0.0, a(t, 400)));
        assert!(!v.parle);
        assert!(!v.niveau(f32::NAN, a(t, 500)));
    }
}
