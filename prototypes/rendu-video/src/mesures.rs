//! Compteurs d'images et coût du processus. Rien n'est alloué pendant l'essai, pour ne pas
//! fausser la recherche de fuites.

use std::{
    fmt::Write as _,
    sync::atomic::{AtomicI64, AtomicU32, AtomicU64, Ordering::Relaxed},
    time::{Duration, Instant},
};

const CASES: usize = 1000;

/// Durées par cases de 0,1 ms. La dernière case reçoit tout ce qui dépasse 100 ms.
pub struct Histogramme([AtomicU32; CASES]);

impl Default for Histogramme {
    fn default() -> Self {
        Self([const { AtomicU32::new(0) }; CASES])
    }
}

impl Histogramme {
    pub fn ajouter(&self, us: i64) {
        self.0[(us.max(0) as usize / 100).min(CASES - 1)].fetch_add(1, Relaxed);
    }

    fn total(&self) -> u64 {
        self.0.iter().map(|case| u64::from(case.load(Relaxed))).sum()
    }

    /// En millisecondes, 0 sans mesure.
    pub fn centile(&self, centile: f64) -> f64 {
        let rang = (self.total() as f64 * centile / 100.).ceil() as u64;
        let mut cumul = 0;
        self.0
            .iter()
            .position(|case| {
                cumul += u64::from(case.load(Relaxed));
                rang > 0 && cumul >= rang
            })
            .unwrap_or(0) as f64
            / 10.
    }

    /// Nombre de durées d'au moins `ms` millisecondes.
    fn au_dela(&self, ms: usize) -> u64 {
        self.0[ms * 10..].iter().map(|case| u64::from(case.load(Relaxed))).sum()
    }
}

#[derive(Default)]
pub struct Compteurs {
    pub generees: AtomicU64,
    /// La source n'avait plus de place libre.
    pub sautees: AtomicU64,
    /// Données à GPUI, ou directement au compositeur pour la piste 1.
    pub remises: AtomicU64,
    /// Confirmées à l'écran par le compositeur.
    pub montrees: AtomicU64,
    pub ecartees: AtomicU64,
    /// Dessins de la vue vidéo par GPUI, avec ou sans nouvelle image.
    pub dessins: AtomicU64,
    pub source_cpu_us: AtomicU64,
    /// Temps passé à amener l'image jusqu'à GPUI, sur le fil de l'interface.
    pub remise: Histogramme,
    /// De la fin de la génération à l'écran.
    pub latence: Histogramme,
    /// Entre deux images montrées. À 60 images par seconde, chacune devrait durer 16,7 ms.
    pub intervalle: Histogramme,
    #[cfg_attr(windows, expect(dead_code))]
    derniere_montree_us: AtomicI64,
}

// GPUI garde sa chaîne d'images Windows : rien ne confirme l'arrivée à l'écran.
#[cfg_attr(windows, expect(dead_code))]
impl Compteurs {
    pub fn montree(&self, horodatage_us: i64, a_l_ecran_us: i64) {
        self.montrees.fetch_add(1, Relaxed);
        self.latence.ajouter(a_l_ecran_us - horodatage_us);
        let precedente = self.derniere_montree_us.swap(a_l_ecran_us, Relaxed);
        if precedente != 0 {
            self.intervalle.ajouter(a_l_ecran_us - precedente);
        }
    }

    pub fn ecartee(&self) {
        self.ecartees.fetch_add(1, Relaxed);
    }
}

impl Compteurs {
    /// Images créées qui ne sont jamais arrivées à l'affichage.
    pub fn perdues(&self) -> u64 {
        let arrivees = match self.montrees.load(Relaxed) {
            // Hors de Wayland, le compositeur ne confirme rien.
            0 => self.remises.load(Relaxed),
            montrees => montrees,
        };
        (self.generees.load(Relaxed) + self.sautees.load(Relaxed)).saturating_sub(arrivees)
    }
}

/// État du processus à un instant, pour mesurer une période.
#[derive(Clone, Copy)]
pub struct Releve {
    instant: Instant,
    cpu: Duration,
    source_cpu_us: u64,
    generees: u64,
    dessins: u64,
}

impl Releve {
    pub fn new(compteurs: &Compteurs) -> Self {
        Self {
            instant: Instant::now(),
            cpu: systeme::cpu(),
            source_cpu_us: compteurs.source_cpu_us.load(Relaxed),
            generees: compteurs.generees.load(Relaxed),
            dessins: compteurs.dessins.load(Relaxed),
        }
    }

    /// Une ligne sur la période écoulée depuis ce relevé.
    pub fn bilan(&self, compteurs: &Compteurs) -> String {
        let fin = Self::new(compteurs);
        let duree = (fin.instant - self.instant).as_secs_f64();
        let coeurs = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        // Pourcentages de la machine entière, comme les objectifs de docs/03-architecture.md.
        let cpu = (fin.cpu - self.cpu).as_secs_f64() / duree / coeurs * 100.;
        let source = (fin.source_cpu_us - self.source_cpu_us) as f64 / 1e6 / duree / coeurs * 100.;
        let (resident, propre) = systeme::memoire_mo();
        format!(
            "{duree:.0} s : CPU {cpu:.2} % (dont source {source:.2} %), RAM {resident:.0} Mio \
             (propre {propre:.0} Mio), {:.1} images/s générées, {:.1} dessins/s",
            (fin.generees - self.generees) as f64 / duree,
            (fin.dessins - self.dessins) as f64 / duree,
        )
    }
}

pub fn rapport(compteurs: &Compteurs) -> String {
    let c = |compteur: &AtomicU64| compteur.load(Relaxed);
    let mut texte = String::new();
    let _ = writeln!(
        texte,
        "images : {} générées, {} sautées par la source, {} remises, {} montrées, {} écartées, \
         {} perdues",
        c(&compteurs.generees),
        c(&compteurs.sautees),
        c(&compteurs.remises),
        c(&compteurs.montrees),
        c(&compteurs.ecartees),
        compteurs.perdues(),
    );
    for (nom, h) in [
        ("remise sur le fil de l'interface", &compteurs.remise),
        ("latence jusqu'à l'écran", &compteurs.latence),
        ("intervalle entre images montrées", &compteurs.intervalle),
    ] {
        if h.total() == 0 {
            let _ = writeln!(texte, "{nom} : aucune mesure");
            continue;
        }
        let _ = writeln!(
            texte,
            "{nom} : médiane {:.1} ms, 99 % {:.1} ms, 99,9 % {:.1} ms, max {:.1} ms",
            h.centile(50.),
            h.centile(99.),
            h.centile(99.9),
            h.centile(100.),
        );
    }
    if compteurs.intervalle.total() > 0 {
        let _ = write!(texte, "à-coups de 25 ms ou plus : {}", compteurs.intervalle.au_dela(25));
    }
    texte
}

#[cfg(target_os = "linux")]
mod systeme {
    use std::time::Duration;

    fn horloge(id: libc::clockid_t) -> Duration {
        let mut temps = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: `temps` est valide pendant l'appel, et ces horloges existent toujours.
        unsafe { libc::clock_gettime(id, &mut temps) };
        Duration::new(temps.tv_sec as u64, temps.tv_nsec as u32)
    }

    pub fn maintenant() -> Duration {
        horloge(libc::CLOCK_MONOTONIC)
    }

    pub fn cpu() -> Duration {
        horloge(libc::CLOCK_PROCESS_CPUTIME_ID)
    }

    pub fn cpu_du_fil() -> Duration {
        horloge(libc::CLOCK_THREAD_CPUTIME_ID)
    }

    /// Résidente, puis propre au processus : sans les bibliothèques partagées, mais avec ce que
    /// le système a mis de côté dans le swap.
    pub fn memoire_mo() -> (f64, f64) {
        let texte = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let lire = |nom: &str| {
            let ligne = texte.lines().find_map(|ligne| ligne.strip_prefix(nom));
            let valeur = ligne.and_then(|ligne| ligne.split_whitespace().next()?.parse().ok());
            valeur.unwrap_or(0.) / 1024.
        };
        (lire("VmRSS:"), lire("RssAnon:") + lire("VmSwap:"))
    }
}

#[cfg(windows)]
mod systeme {
    use std::time::Duration;

    use windows::Win32::{
        Foundation::FILETIME,
        System::{
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            ProcessStatus::{
                K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
            },
            Threading::{GetCurrentProcess, GetCurrentThread, GetProcessTimes, GetThreadTimes},
        },
    };

    pub fn maintenant() -> Duration {
        let (mut valeur, mut frequence) = (0, 1);
        // SAFETY: les deux adresses sont valides pendant l'appel.
        unsafe {
            let _ = QueryPerformanceCounter(&mut valeur);
            let _ = QueryPerformanceFrequency(&mut frequence);
        }
        Duration::from_nanos((i128::from(valeur) * 1_000_000_000 / i128::from(frequence)) as u64)
    }

    fn somme(temps: [FILETIME; 4]) -> Duration {
        let cent_ns =
            |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        Duration::from_nanos((cent_ns(temps[2]) + cent_ns(temps[3])) * 100)
    }

    pub fn cpu() -> Duration {
        let mut t = [FILETIME::default(); 4];
        let [creation, fin, noyau, utilisateur] = &mut t;
        // SAFETY: les quatre adresses sont valides pendant l'appel.
        let _ = unsafe { GetProcessTimes(GetCurrentProcess(), creation, fin, noyau, utilisateur) };
        somme(t)
    }

    pub fn cpu_du_fil() -> Duration {
        let mut t = [FILETIME::default(); 4];
        let [creation, fin, noyau, utilisateur] = &mut t;
        // SAFETY: les quatre adresses sont valides pendant l'appel.
        let _ = unsafe { GetThreadTimes(GetCurrentThread(), creation, fin, noyau, utilisateur) };
        somme(t)
    }

    /// Résidente, puis propre au processus.
    pub fn memoire_mo() -> (f64, f64) {
        let mut m = PROCESS_MEMORY_COUNTERS_EX::default();
        let taille = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        // SAFETY: la structure étendue commence comme la simple, et sa taille est donnée.
        let _ = unsafe {
            K32GetProcessMemoryInfo(
                GetCurrentProcess(),
                (&raw mut m).cast::<PROCESS_MEMORY_COUNTERS>(),
                taille,
            )
        };
        let mo = |octets: usize| octets as f64 / 1_048_576.;
        (mo(m.WorkingSetSize), mo(m.PrivateUsage))
    }
}

pub use systeme::cpu_du_fil;

/// Horloge monotone du système, celle de `ImageVideo::horodatage_us`.
pub fn maintenant_us() -> i64 {
    systeme::maintenant().as_micros() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pas_de_latence_fictive_sans_confirmation() {
        let compteurs = Compteurs::default();
        compteurs.generees.store(6, Relaxed);
        compteurs.remises.store(5, Relaxed);
        assert_eq!(compteurs.perdues(), 1);
        assert!(rapport(&compteurs).contains("latence jusqu'à l'écran : aucune mesure"));
        compteurs.montree(1_000, 6_000);
        assert_eq!(compteurs.perdues(), 5);
        assert!(rapport(&compteurs).contains("latence jusqu'à l'écran : médiane 5.0 ms"));
    }

    #[test]
    fn centiles_et_a_coups() {
        let h = Histogramme::default();
        for _ in 0..99 {
            h.ajouter(16_700);
        }
        h.ajouter(40_000);
        assert_eq!(h.centile(50.), 16.7);
        assert_eq!(h.centile(99.), 16.7);
        assert_eq!(h.centile(100.), 40.);
        assert_eq!(h.au_dela(25), 1);
        assert_eq!(Histogramme::default().centile(50.), 0.);
    }
}
