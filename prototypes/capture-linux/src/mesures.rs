//! Compteurs partagés, et une ligne de résumé par seconde.

use std::{
    sync::atomic::{AtomicU64, Ordering::Relaxed},
    time::Instant,
};

#[derive(Default)]
pub struct Mesures {
    /// Images reçues de la source.
    pub capturees: AtomicU64,
    pub encodees: AtomicU64,
    /// Dernière image encodée de nouveau, parce que l'écran ne change plus.
    pub repetees: AtomicU64,
    /// Au-dessus de la cadence demandée : écartées exprès.
    pub ecartees: AtomicU64,
    /// Remplacées par une plus récente avant l'encodage, en erreur, ou refusées par WebRTC.
    pub perdues: AtomicU64,
    pub cles: AtomicU64,
    pub octets: AtomicU64,
    pub debit_demande: AtomicU64,
    /// Conversion et encodage, de l'arrivée de l'image au flux H.264.
    pub encodage_us: AtomicU64,
    pub encodage_max_us: AtomicU64,
    /// Âge de l'image à son arrivée, d'après l'horodatage de la source.
    pub age_us: AtomicU64,
}

pub fn ajouter(c: &AtomicU64, n: u64) {
    c.fetch_add(n, Relaxed);
}

pub fn prendre(c: &AtomicU64) -> u64 {
    c.swap(0, Relaxed)
}

pub struct Processus {
    instant: Instant,
    ticks: u64,
}

impl Processus {
    pub fn nouveau() -> Self {
        Self { instant: Instant::now(), ticks: ticks() }
    }

    /// CPU en % d'un cœur depuis le dernier appel, puis RAM en Mio.
    pub fn relever(&mut self) -> (f64, f64) {
        let (instant, t) = (Instant::now(), ticks());
        let duree = (instant - self.instant).as_secs_f64();
        // SAFETY: lecture d'une constante du système.
        let (hz, page) =
            unsafe { (libc::sysconf(libc::_SC_CLK_TCK), libc::sysconf(libc::_SC_PAGESIZE)) };
        let cpu = (t - self.ticks) as f64 / hz as f64 / duree * 100.0;
        (self.instant, self.ticks) = (instant, t);
        let pages: f64 = std::fs::read_to_string("/proc/self/statm")
            .ok()
            .and_then(|s| s.split(' ').nth(1)?.parse().ok())
            .unwrap_or(0.0);
        (cpu, pages * page as f64 / 1_048_576.0)
    }
}

fn ticks() -> u64 {
    let texte = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    // Le nom du programme, entre parenthèses, peut contenir des espaces.
    let apres = texte.rsplit(") ").next().unwrap_or("");
    apres.split(' ').skip(11).take(2).filter_map(|v| v.parse::<u64>().ok()).sum()
}

impl Mesures {
    pub fn ligne(&self, seconde: u64, processus: &mut Processus) -> String {
        let encodees = prendre(&self.encodees);
        let par_image = |total| total as f64 / 1000.0 / encodees.max(1) as f64;
        let (cpu, ram) = processus.relever();
        format!(
            "{seconde:>4} s | capturées {:>3} encodées {encodees:>3} (répétées {}, clés {}) \
             écartées {} perdues {} | encodage {:.2} ms max {:.2} | âge {:.2} ms | {:.2} Mb/s \
             (demandé {:.2}) | CPU {cpu:.1} % RAM {ram:.0} Mio",
            prendre(&self.capturees),
            prendre(&self.repetees),
            prendre(&self.cles),
            prendre(&self.ecartees),
            prendre(&self.perdues),
            par_image(prendre(&self.encodage_us)),
            prendre(&self.encodage_max_us) as f64 / 1000.0,
            par_image(prendre(&self.age_us)),
            prendre(&self.octets) as f64 * 8.0 / 1e6,
            self.debit_demande.load(Relaxed) as f64 / 1e6,
        )
    }
}
