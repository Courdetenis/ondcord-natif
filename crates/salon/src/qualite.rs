//! Baisse l'image quand la machine ne suit pas, la remonte quand elle souffle. Les mouvements,
//! eux, ne changent jamais.
use std::time::{Duration, Instant};

use scene3d::gpu::Qualite;

/// Ce qu'on retire, dans l'ordre : ombres, fourrure, résolution, particules.
const PALIERS: [(Qualite, f64); 9] = [
    (Qualite { ombres: 2048, fourrure: 1., echelle: 1. }, 1.),
    (Qualite { ombres: 1024, fourrure: 1., echelle: 1. }, 1.),
    (Qualite { ombres: 0, fourrure: 1., echelle: 1. }, 1.),
    (Qualite { ombres: 0, fourrure: 0.65, echelle: 1. }, 1.),
    (Qualite { ombres: 0, fourrure: 0.4, echelle: 1. }, 1.),
    (Qualite { ombres: 0, fourrure: 0.4, echelle: 0.75 }, 1.),
    (Qualite { ombres: 0, fourrure: 0.4, echelle: 0.5 }, 1.),
    (Qualite { ombres: 0, fourrure: 0.4, echelle: 0.5 }, 0.5),
    (Qualite { ombres: 0, fourrure: 0.4, echelle: 0.5 }, 0.),
];
const TROP: Duration = Duration::from_secs(2);
const CALME: Duration = Duration::from_secs(10);
/// Une remontée ratée double l'attente avant la suivante, jusqu'à cette limite.
const CALME_MAX: Duration = Duration::from_secs(320);
/// Part du budget sous laquelle la machine souffle. Entre les deux, rien ne change.
const REPOS: f32 = 0.7;
/// Sans image depuis ce temps, la vue était cachée : on ne conclut rien de l'attente.
const PAUSE: Duration = Duration::from_millis(500);

/// Rythme des images. Il suit l'horloge et non l'écran : la moyenne reste juste à 144 comme à 280
/// tours par seconde.
#[derive(Default)]
pub struct Cadence(Option<Instant>);
impl Cadence {
    /// À chaque tour de l'écran : vrai s'il est temps de commencer une image.
    pub fn tour(&mut self, maintenant: Instant, pas: Duration) -> bool {
        let prevue = self.0.unwrap_or(maintenant);
        let commence = maintenant >= prevue;
        if commence {
            self.0 = Some((prevue + pas).max(maintenant));
        }
        commence
    }
}

pub struct Regulateur {
    palier: usize,
    /// Part du budget, lissée : une image lente isolée ne compte pas.
    charge: f32,
    dernier: Option<Instant>,
    trop: Duration,
    calme: Duration,
    attente: Duration,
    /// Temps passé depuis la dernière remontée, tant qu'elle reste à confirmer.
    essai: Option<Duration>,
}
impl Default for Regulateur {
    fn default() -> Self {
        Self {
            palier: 0,
            charge: 0.,
            dernier: None,
            trop: Duration::ZERO,
            calme: Duration::ZERO,
            attente: CALME,
            essai: None,
        }
    }
}
impl Regulateur {
    pub fn qualite(&self) -> Qualite {
        PALIERS[self.palier].0
    }
    /// Densité des particules.
    pub fn dense(&self) -> f64 {
        PALIERS[self.palier].1
    }
    /// Une image vient de prendre `duree` sur les `budget` permis.
    pub fn note(&mut self, maintenant: Instant, duree: Duration, budget: Duration) {
        let ecoule = self.dernier.map_or(PAUSE, |d| maintenant.duration_since(d));
        self.dernier = Some(maintenant);
        let charge = (duree.as_secs_f32() / budget.as_secs_f32()).min(3.);
        if ecoule >= PAUSE {
            (self.charge, self.trop, self.calme) = (charge, Duration::ZERO, Duration::ZERO);
            return;
        }
        self.charge += (charge - self.charge) * (1. - (-ecoule.as_secs_f32() / 0.4).exp());
        self.trop = if self.charge > 1. { self.trop + ecoule } else { Duration::ZERO };
        self.calme = if self.charge < REPOS { self.calme + ecoule } else { Duration::ZERO };
        if let Some(e) = &mut self.essai {
            *e += ecoule;
            if *e > 2 * CALME {
                (self.essai, self.attente) = (None, CALME);
            }
        }
        if self.trop >= TROP && self.palier + 1 < PALIERS.len() {
            self.palier += 1;
            if self.essai.take().is_some() {
                self.attente = (self.attente * 2).min(CALME_MAX);
            }
        } else if self.calme >= self.attente && self.palier > 0 {
            self.palier -= 1;
            self.essai = Some(Duration::ZERO);
        } else {
            return;
        }
        (self.trop, self.calme) = (Duration::ZERO, Duration::ZERO);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUDGET: Duration = Duration::from_micros(16_667);

    #[test]
    fn soixante_images_sur_tous_les_ecrans() {
        for (ecran, pas, attendu) in [
            (59.94, crate::vue::ACTIVE, 59.94),
            (60.2, crate::vue::ACTIVE, 60.2),
            (144., crate::vue::ACTIVE, 61.),
            (280., crate::vue::ACTIVE, 61.),
            (60., crate::vue::VISIBLE, 30.),
            (280., crate::vue::VISIBLE, 30.5),
        ] {
            let (mut c, debut) = (Cadence::default(), Instant::now());
            let images = (0..(ecran * 20.) as u32)
                .filter(|i| {
                    // L'écran tremble un peu.
                    let gigue = if i % 3 == 0 { 0.0003 } else { 0. };
                    let t = f64::from(*i) / ecran + gigue;
                    c.tour(debut + Duration::from_secs_f64(t), pas)
                })
                .count() as f64
                / 20.;
            assert!((images - attendu).abs() < 0.3, "{ecran} Hz : {images} au lieu de {attendu}");
        }
    }

    /// Une machine simulée : `cout` donne la part du budget pour un palier.
    struct Machine {
        r: Regulateur,
        debut: Instant,
        t: Instant,
        /// Moment et palier de chaque changement.
        changements: Vec<(f32, usize)>,
    }
    impl Machine {
        fn new() -> Self {
            let t = Instant::now();
            Self { r: Regulateur::default(), debut: t, t, changements: Vec::new() }
        }
        fn secondes(&self) -> f32 {
            self.t.duration_since(self.debut).as_secs_f32()
        }
        fn tourne(&mut self, secondes: f32, cout: impl Fn(usize) -> f32) {
            let fin = self.t + Duration::from_secs_f32(secondes);
            while self.t < fin {
                let avant = self.r.palier;
                let duree = BUDGET.mul_f32(cout(avant));
                self.t += duree.max(BUDGET);
                self.r.note(self.t, duree, BUDGET);
                if self.r.palier != avant {
                    self.changements.push((self.secondes(), self.r.palier));
                }
            }
        }
    }

    #[test]
    fn baisse_dans_l_ordre_un_palier_toutes_les_deux_secondes() {
        let mut m = Machine::new();
        m.tourne(1.9, |_| 1.5);
        assert!(m.changements.is_empty(), "deux secondes avant de baisser");
        m.tourne(30., |_| 1.5);
        let paliers: Vec<_> = m.changements.iter().map(|c| c.1).collect();
        assert_eq!(paliers, (1..PALIERS.len()).collect::<Vec<_>>(), "chacun son tour");
        assert!(m.changements.windows(2).all(|c| c[1].0 - c[0].0 >= 2.));
        // Ombres, puis fourrure, puis résolution, puis particules : jamais deux à la fois.
        let rang = |i: usize| {
            let (q, d) = PALIERS[i];
            [d < 1., q.echelle < 1., q.fourrure < 1., q.ombres < 2048].map(usize::from)
        };
        for i in 1..PALIERS.len() {
            assert!(rang(i) >= rang(i - 1), "palier {i}");
        }
        assert_eq!(rang(PALIERS.len() - 1), [1; 4]);
    }

    #[test]
    fn une_image_lente_isolee_ne_change_rien() {
        let mut m = Machine::new();
        for _ in 0..30 {
            m.tourne(1., |_| 0.5);
            m.tourne(0.01, |_| 6.);
        }
        assert!(m.changements.is_empty());
    }

    #[test]
    fn remonte_apres_dix_secondes_calmes() {
        let mut m = Machine::new();
        m.tourne(5., |_| 1.5);
        let (debut, bas) = (m.secondes(), m.r.palier);
        assert!(bas > 0);
        m.tourne(12. * bas as f32, |_| 0.3);
        assert_eq!(m.r.palier, 0);
        let remontees = &m.changements[bas..];
        assert!(remontees[0].0 - debut >= 10. && remontees[0].0 - debut < 12.);
        assert_eq!(m.r.qualite(), Qualite::default());
    }

    #[test]
    fn pas_de_va_et_vient_quand_le_palier_du_dessus_est_trop_cher() {
        let mut m = Machine::new();
        // Tient au deuxième palier, jamais au premier.
        m.tourne(1200., |palier| if palier < 2 { 1.4 } else { 0.5 });
        assert_eq!(m.r.palier, 2);
        let essais = m.changements.iter().filter(|c| c.1 == 1).count() - 1;
        assert!(essais <= 7, "{essais} remontées ratées en vingt minutes");
        // Entre repos et budget, rien ne bouge.
        let avant = m.changements.len();
        m.tourne(600., |_| 0.85);
        assert_eq!(m.changements.len(), avant);
    }

    #[test]
    fn une_fenetre_cachee_ne_compte_pas_comme_du_calme() {
        let mut m = Machine::new();
        m.tourne(3., |_| 1.5);
        assert_eq!(m.r.palier, 1);
        m.tourne(1., |_| 0.3);
        m.t += Duration::from_secs(60);
        m.tourne(5., |_| 0.3);
        assert_eq!(m.r.palier, 1);
        m.tourne(8., |_| 0.3);
        assert_eq!(m.r.palier, 0);
    }
}
