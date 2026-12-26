//! Prototype jetable de la phase 1 : l'anti-écho tient-il sur des enceintes ?
#![allow(unsafe_code)]

mod apm;
mod appel;
mod banc;
mod chaine;
mod magnetophone;
mod mesures;
mod natif;
mod piece;
mod robot;
mod salon;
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
    /// Liste les micros et les sorties du système.
    Peripheriques,
    /// Appelle avec le micro et les enceintes, et enregistre les WAV.
    Appel(appel::Options),
    /// Joue l'autre personne : diffuse un fichier et enregistre ce qu'elle reçoit.
    Robot(robot::Options),
    /// Pièce virtuelle entre deux sorties, pour essayer sans vrais appareils.
    Piece(piece::Options),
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
            let appareils = natif::lister()?;
            for (titre, liste) in [("Micros", appareils.micros), ("Sorties", appareils.sorties)] {
                println!("{titre} :");
                for appareil in liste {
                    let defaut = if appareil.defaut { " (par défaut)" } else { "" };
                    println!("  {} — {}{defaut}", appareil.id, appareil.nom);
                }
            }
            Ok(())
        }
        Commande::Appel(options) => executer(appel::lancer(options)),
        Commande::Robot(options) => executer(robot::lancer(options)),
        Commande::Piece(options) => piece::lancer(options),
        Commande::Banc { wav, reglages, voix_distante, voix_locale } => {
            let lire = |chemin: Option<PathBuf>| chemin.map(|c| wav::lire_mono(&c)).transpose();
            let voix = banc::Voix { distante: lire(voix_distante)?, locale: lire(voix_locale)? };
            banc::lancer(&banc::Options { wav, voix, reglages })
        }
    }
}

fn executer(tache: impl Future<Output = Result<()>>) -> Result<()> {
    tokio::runtime::Runtime::new()?.block_on(tache)
}
