//! Journal texte à renvoyer, informations sur la machine et mesures par seconde.

use crate::calcul::{masquer, resumer};
use anyhow::{Context, Result};
use std::{
    fs::File,
    io::Write,
    sync::{
        Mutex, OnceLock, PoisonError,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::Instant,
};
use windows::{
    Wdk::System::SystemServices::RtlGetVersion,
    Win32::{
        Foundation::FILETIME,
        System::{
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
            SystemInformation::{GetLocalTime, OSVERSIONINFOW},
            Threading::{GetCurrentProcess, GetProcessTimes},
        },
    },
};

static JOURNAL: Mutex<Option<File>> = Mutex::new(None);
static SECRETS: OnceLock<Vec<String>> = OnceLock::new();

/// Ouvre le journal. `secrets` et le nom d'utilisateur en sont effacés partout.
pub fn ouvrir(commande: &str, mut secrets: Vec<String>) -> Result<()> {
    // Un nom d'un ou deux caractères rendrait le journal illisible.
    secrets.extend(std::env::var("USERNAME").ok().filter(|n| n.chars().count() > 2));
    let _ = SECRETS.set(secrets);
    // SAFETY: sans argument.
    let h = unsafe { GetLocalTime() };
    let nom = format!(
        "journal-{commande}-{:04}{:02}{:02}-{:02}{:02}{:02}.txt",
        h.wYear, h.wMonth, h.wDay, h.wHour, h.wMinute, h.wSecond
    );
    let mut fichier =
        File::create_new(&nom).context("création du journal dans le dossier courant")?;
    // Sans cette marque, PowerShell 5 affiche mal les accents.
    fichier.write_all("\u{feff}".as_bytes())?;
    *JOURNAL.lock().unwrap_or_else(PoisonError::into_inner) = Some(fichier);
    noter(&format!("Journal : {nom}"));
    Ok(())
}

/// Écrit à l'écran et dans le journal. Chaque ligne est écrite tout de suite : elle survit à un
/// plantage.
pub fn noter(texte: &str) {
    let secrets: Vec<&str> = SECRETS.get().into_iter().flatten().map(String::as_str).collect();
    let texte = masquer(texte, &secrets);
    // Efface l'animation du diagnostic sur la même ligne.
    let _ = writeln!(std::io::stdout(), "\r{texte:<62}");
    if let Some(f) = JOURNAL.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        let _ = write!(f, "{texte}\r\n");
        let _ = f.flush();
    }
}

#[macro_export]
macro_rules! note {
    ($($t:tt)*) => { $crate::journal::noter(&format!($($t)*)) };
}

/// Temps de QueryPerformanceCounter en centaines de ns : l'horloge des images capturées.
pub fn horloge() -> i64 {
    static FREQUENCE: OnceLock<i64> = OnceLock::new();
    let frequence = *FREQUENCE.get_or_init(|| {
        let mut f = 0;
        // SAFETY: écrit un i64 local.
        let _ = unsafe { QueryPerformanceFrequency(&mut f) };
        f.max(1)
    });
    let mut t = 0;
    // SAFETY: écrit un i64 local.
    let _ = unsafe { QueryPerformanceCounter(&mut t) };
    (i128::from(t) * 10_000_000 / i128::from(frequence)) as i64
}

/// Version majeure et numéro de build. Windows 11 commence au build 22000.
pub fn version_windows() -> (u32, u32) {
    let mut v = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: la structure est locale et sa taille est remplie.
    let _ = unsafe { RtlGetVersion(&mut v) };
    (v.dwMajorVersion, v.dwBuildNumber)
}

/// Temps de calcul du processus, tous cœurs confondus, en centaines de ns.
fn temps_processeur() -> u64 {
    let [mut creation, mut fin, mut noyau, mut utilisateur] = [FILETIME::default(); 4];
    // SAFETY: le pseudo-descripteur du processus courant est toujours valide, les sorties sont
    // locales.
    let _ = unsafe {
        GetProcessTimes(GetCurrentProcess(), &mut creation, &mut fin, &mut noyau, &mut utilisateur)
    };
    let total = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    total(noyau) + total(utilisateur)
}

fn memoire_mo() -> usize {
    let mut m = PROCESS_MEMORY_COUNTERS::default();
    // SAFETY: la structure est locale et sa taille est passée.
    let _ = unsafe {
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut m,
            size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
    };
    m.WorkingSetSize / 1_048_576
}

#[derive(Default)]
pub struct Mesures {
    pub capturees: AtomicU64,
    /// Remplacées par une plus récente : l'écran va plus vite que le partage. Normal.
    pub ecartees: AtomicU64,
    /// Auraient dû partir : encodeur ou carte graphique en retard.
    pub perdues: AtomicU64,
    /// Renvois de la dernière image quand rien ne bouge.
    pub repetees: AtomicU64,
    pub encodees: AtomicU64,
    pub cles: AtomicU64,
    pub cles_demandees: AtomicU64,
    pub octets: AtomicU64,
    pub debit_vise: AtomicU64,
    /// Blocs de 10 ms.
    pub son: AtomicU64,
    pub son_perdu: AtomicU64,
    /// De ProcessInput à ProcessOutput, en µs.
    pub temps: Mutex<Vec<u32>>,
}

pub fn ajouter(compteur: &AtomicU64, valeur: u64) {
    compteur.fetch_add(valeur, Relaxed);
}

/// Écrit une ligne par seconde, puis un bilan.
pub struct Rapport<'a> {
    mesures: &'a Mesures,
    debut: Instant,
    precedent: Instant,
    compteurs: [u64; 9],
    processeur: u64,
    coeurs: f64,
    temps: Vec<u32>,
    secondes_lentes: u32,
    processeur_debut: u64,
    memoire_max: usize,
}

impl<'a> Rapport<'a> {
    pub fn new(mesures: &'a Mesures) -> Self {
        let processeur = temps_processeur();
        Self {
            mesures,
            debut: Instant::now(),
            precedent: Instant::now(),
            compteurs: Self::lire(mesures),
            processeur,
            coeurs: std::thread::available_parallelism().map_or(1.0, |n| n.get() as f64),
            temps: vec![],
            secondes_lentes: 0,
            processeur_debut: processeur,
            memoire_max: 0,
        }
    }

    fn lire(m: &Mesures) -> [u64; 9] {
        [
            &m.capturees,
            &m.encodees,
            &m.perdues,
            &m.ecartees,
            &m.repetees,
            &m.cles,
            &m.octets,
            &m.son,
            &m.son_perdu,
        ]
        .map(|c| c.load(Relaxed))
    }

    /// À appeler chaque seconde.
    pub fn ligne(&mut self) {
        let secondes = self.precedent.elapsed().as_secs_f64().max(0.001);
        self.precedent = Instant::now();
        let compteurs = Self::lire(self.mesures);
        let [capturees, encodees, perdues, ecartees, repetees, cles, octets, son, son_perdu] =
            std::array::from_fn(|i| compteurs[i] - self.compteurs[i]);
        self.compteurs = compteurs;
        let processeur = temps_processeur();
        let cpu = (processeur - self.processeur) as f64 / 1e5 / secondes / self.coeurs;
        self.processeur = processeur;
        let memoire = memoire_mo();
        self.memoire_max = self.memoire_max.max(memoire);
        let mut temps =
            std::mem::take(&mut *self.mesures.temps.lock().unwrap_or_else(PoisonError::into_inner));
        let (moyenne, p95, max) = resumer(&mut temps);
        self.temps.extend(temps);
        self.secondes_lentes += u32::from(encodees < 57);
        note!(
            "{:4.0} s | captées {capturees:3} | encodées {encodees:3} | perdues {perdues} | \
             écartées {ecartees} | répétées {repetees} | encodage {:.1} ms (95 % {:.1}, max {:.1}) \
             | {:.1} Mb/s (visé {:.1}) | clés {cles} | son {son} (perdus {son_perdu}) \
             | CPU {cpu:.1} % | RAM {memoire} Mo",
            self.debut.elapsed().as_secs_f64(),
            f64::from(moyenne) / 1000.0,
            f64::from(p95) / 1000.0,
            f64::from(max) / 1000.0,
            octets as f64 * 8.0 / 1e6 / secondes,
            self.mesures.debit_vise.load(Relaxed) as f64 / 1e6,
        );
    }

    pub fn bilan(mut self) {
        let secondes = self.debut.elapsed().as_secs_f64().max(0.001);
        let [capturees, encodees, perdues, ecartees, repetees, cles, octets, _, son_perdu] =
            Self::lire(self.mesures);
        self.temps.append(&mut self.mesures.temps.lock().unwrap_or_else(PoisonError::into_inner));
        let (moyenne, p95, max) = resumer(&mut self.temps);
        let cpu =
            (temps_processeur() - self.processeur_debut) as f64 / 1e5 / secondes / self.coeurs;
        note!("--- Bilan sur {secondes:.0} s ---");
        note!(
            "Images captées {capturees}, encodées {encodees} ({:.1} par seconde), perdues \
             {perdues}, écartées {ecartees}, répétées {repetees}",
            encodees as f64 / secondes
        );
        note!("Secondes sous 57 images encodées : {}", self.secondes_lentes);
        note!(
            "Encodage : moyenne {:.1} ms, 95 % {:.1} ms, max {:.1} ms",
            f64::from(moyenne) / 1000.0,
            f64::from(p95) / 1000.0,
            f64::from(max) / 1000.0
        );
        note!(
            "Débit moyen {:.1} Mb/s, images clés {cles} (demandées {}), blocs de son perdus \
             {son_perdu}",
            octets as f64 * 8.0 / 1e6 / secondes,
            self.mesures.cles_demandees.load(Relaxed)
        );
        note!("CPU moyen {cpu:.1} % de la machine, RAM max {} Mo", self.memoire_max);
    }
}
