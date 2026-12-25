//! Prototype jetable de la phase 1 : l'anti-écho tient-il sur des enceintes ?
#![allow(unsafe_code, clippy::unwrap_used, clippy::expect_used, clippy::undocumented_unsafe_blocks)]

mod apm;
mod banc;
mod chaine;
mod explorer;
mod mesures;
mod natif;
mod prefiltre;
mod signaux;
mod wav;

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(about = "Prototype audio d'OndCord : anti-écho sur enceintes")]
struct Arguments {
    #[command(subcommand)]
    commande: Commande,
}

#[derive(Subcommand)]
enum Commande {
    /// Liste les micros et les sorties vus par la chaîne maison et par `PlatformAudio`.
    Peripheriques,
    /// Compare A et B hors ligne, sans toucher au son de la machine.
    Banc {
        /// Écrit les WAV de chaque test dans ce dossier.
        #[arg(long)]
        wav: Option<PathBuf>,
        /// Essaie aussi chaque réglage de B, avec et sans.
        #[arg(long)]
        reglages: bool,
        /// Voix enregistrée à la place de la voix distante de synthèse.
        #[arg(long)]
        voix_distante: Option<PathBuf>,
        /// Voix enregistrée à la place de la voix locale de synthèse.
        #[arg(long)]
        voix_locale: Option<PathBuf>,
    },
}

fn main() -> Result<()> {
    match Arguments::parse().commande {
        Commande::Peripheriques => {
            println!("{:#?}", natif::lister()?);
            Ok(())
        }
        Commande::Banc { wav, reglages, voix_distante, voix_locale } => {
            let lire = |chemin: Option<PathBuf>| chemin.map(|c| wav::lire_mono(&c)).transpose();
            let voix = banc::Voix { distante: lire(voix_distante)?, locale: lire(voix_locale)? };
            if std::env::var("CAS").is_ok() {
                explorer::lancer(voix);
                return Ok(());
            }
            banc::lancer(&banc::Options { wav, voix, reglages })
        }
    }
}
