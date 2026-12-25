use std::{
    fs::File,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};

use anyhow::Result;
use clap::Parser;

use crate::{
    chaine::{self, Chaine},
    mesures::{Mesures, Processus},
    nvenc::Reglages,
};

#[derive(Parser)]
struct Options {
    #[arg(long)]
    fichier: Option<PathBuf>,
    #[arg(long, default_value_t = 10)]
    duree: u64,
}

pub fn main() -> Result<()> {
    let o = Options::parse();
    let mesures = Arc::new(Mesures::default());
    let arret = Arc::new(AtomicBool::new(false));
    let fichier = o.fichier.map(File::create).transpose()?;
    let fil = std::thread::spawn({
        let (mesures, arret) = (mesures.clone(), arret.clone());
        move || {
            let r = Reglages { largeur: 1920, hauteur: 1080, ips: 60, debit: 8_000_000 };
            let c = Chaine::nouvelle(r, fichier, None, mesures)?;
            chaine::synthetique(c, (2560, 1440), None, &arret)
        }
    });
    let mut p = Processus::nouveau();
    for s in 1..=o.duree {
        std::thread::sleep(Duration::from_secs(1));
        println!("{}", mesures.ligne(s, &mut p));
        if fil.is_finished() {
            break;
        }
    }
    arret.store(true, Relaxed);
    fil.join().unwrap()
}
