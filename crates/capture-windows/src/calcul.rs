//! Calculs sans appel au système.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zone {
    pub x: u32,
    pub y: u32,
    pub largeur: u32,
    pub hauteur: u32,
}

/// Taille de la source ramenée dans `max` sans la grossir, en nombres pairs (imposé par NV12).
///
/// Jamais moins de 256 x 144 : les encodeurs matériels refusent les images trop petites.
pub fn taille_sortie(source: (u32, u32), max: (u32, u32)) -> (u32, u32) {
    let z = zone(source, (max.0.min(source.0), max.1.min(source.1)));
    (z.largeur.max(256), z.hauteur.max(144))
}

/// Place de la source dans la sortie : proportions gardées, bandes noires autour.
pub fn zone(source: (u32, u32), sortie: (u32, u32)) -> Zone {
    let (sl, sh) = (u64::from(source.0.max(1)), u64::from(source.1.max(1)));
    let (l, h) = (u64::from(sortie.0), u64::from(sortie.1));
    let (largeur, hauteur) =
        if sl * h > l * sh { (l, (l * sh + sl / 2) / sl) } else { ((h * sl + sh / 2) / sh, h) };
    let pair = |v: u64| (v as u32 & !1).max(2);
    let (largeur, hauteur) = (pair(largeur), pair(hauteur));
    Zone {
        x: (sortie.0.saturating_sub(largeur) / 2) & !1,
        y: (sortie.1.saturating_sub(hauteur) / 2) & !1,
        largeur,
        hauteur,
    }
}

/// Garde la taille envoyée pendant qu'on étire une fenêtre : chaque changement relance l'encodeur.
#[derive(Default)]
pub struct TailleStable {
    actuelle: Option<(u32, u32)>,
    voulue: (u32, u32),
    depuis: i64,
}

impl TailleStable {
    /// En centaines de ns.
    const CALME: i64 = 5_000_000;

    pub fn suivre(&mut self, voulue: (u32, u32), instant: i64) -> (u32, u32) {
        if voulue != self.voulue {
            (self.voulue, self.depuis) = (voulue, instant);
        }
        match self.actuelle {
            Some(actuelle) if instant - self.depuis < Self::CALME => actuelle,
            _ => *self.actuelle.insert(voulue),
        }
    }
}

/// Limite le nombre d'images par seconde d'une source plus rapide, sans rien perdre d'une source à
/// la bonne vitesse dont les images arrivent un peu irrégulièrement. Temps en centaines de ns.
pub struct Cadence {
    intervalle: i64,
    prochaine: i64,
}

impl Cadence {
    pub fn new(images_par_seconde: u32) -> Self {
        Self { intervalle: 10_000_000 / i64::from(images_par_seconde.max(1)), prochaine: 0 }
    }

    fn tolerance(&self) -> i64 {
        self.intervalle / 4
    }

    /// Moment à partir duquel une nouvelle image peut partir.
    pub fn echeance(&self) -> i64 {
        self.prochaine - self.tolerance()
    }

    pub fn emise(&mut self, instant: i64) {
        self.prochaine = self.prochaine.max(instant - self.tolerance()) + self.intervalle;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tailles() {
        let max = (1920, 1080);
        assert_eq!(taille_sortie((1920, 1080), max), max);
        assert_eq!(taille_sortie((2560, 1440), max), max);
        assert_eq!(taille_sortie((3840, 2160), max), max);
        assert_eq!(taille_sortie((3440, 1440), max), (1920, 804));
        assert_eq!(taille_sortie((1080, 1920), max), (608, 1080));
        assert_eq!(taille_sortie((1281, 721), max), (1280, 720));
        assert_eq!(taille_sortie((10, 10), max), (256, 144));
        assert_eq!(taille_sortie((0, 0), max), (256, 144));
    }

    #[test]
    fn zones() {
        let sortie = (1920, 1080);
        assert_eq!(zone((2560, 1440), sortie), Zone { x: 0, y: 0, largeur: 1920, hauteur: 1080 });
        assert_eq!(zone((1000, 1000), sortie), Zone { x: 420, y: 0, largeur: 1080, hauteur: 1080 });
        assert_eq!(zone((4000, 1000), sortie), Zone { x: 0, y: 300, largeur: 1920, hauteur: 480 });
        for source in [(1, 5000), (5000, 1), (333, 777), (1919, 1079)] {
            let z = zone(source, sortie);
            assert!(z.x + z.largeur <= 1920 && z.y + z.hauteur <= 1080, "{source:?} {z:?}");
        }
    }

    #[test]
    fn taille_fixe_pendant_l_etirement() {
        let mut taille = TailleStable::default();
        assert_eq!(taille.suivre((800, 600), 0), (800, 600));
        // Une taille de plus toutes les 100 ms.
        for n in 1..20 {
            let instant = i64::from(n) * 1_000_000;
            assert_eq!(taille.suivre((800 + n * 2, 600), instant), (800, 600));
        }
        assert_eq!(taille.suivre((838, 600), 23_000_000), (800, 600));
        assert_eq!(taille.suivre((838, 600), 24_000_000), (838, 600));
        assert_eq!(taille.suivre((838, 600), 24_100_000), (838, 600));
    }

    /// Nombre d'images gardées sur 10 secondes, avec une image en attente au plus.
    fn simuler(hertz: f64) -> i32 {
        let mut cadence = Cadence::new(60);
        let (mut gardees, mut attente) = (0, false);
        let periode = 1e7 / hertz;
        for n in 0..(hertz * 10.0) as i64 {
            let gigue = [0, 9_000, -7_000, 3_000][n as usize % 4];
            let instant = 1_000_000 + (n as f64 * periode) as i64 + gigue;
            // Une image gardée en réserve part à l'échéance si aucune autre n'arrive avant.
            if attente && cadence.echeance() <= instant {
                cadence.emise(cadence.echeance());
                gardees += 1;
            }
            attente = instant < cadence.echeance();
            if !attente {
                cadence.emise(instant);
                gardees += 1;
            }
        }
        gardees
    }

    #[test]
    fn cadence() {
        assert_eq!(simuler(60.0), 600);
        assert_eq!(simuler(59.94), 599);
        assert_eq!(simuler(30.0), 300);
        for hertz in [75.0, 120.0, 144.0, 165.0, 240.0] {
            let gardees = simuler(hertz);
            assert!((597..=603).contains(&gardees), "{hertz} Hz : {gardees}");
        }
    }
}
