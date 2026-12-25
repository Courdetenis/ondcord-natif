use std::{
    fs::File,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread::JoinHandle,
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail};
use clap::{Parser, Subcommand};

use crate::{
    chaine::{self, Chaine},
    ecran::{self, Cible},
    mesures::{Mesures, Processus},
    nvenc::Reglages,
    portail,
    salon::{self, Acces},
    son::{self, Compteurs, Mode},
};

static ARRET: AtomicBool = AtomicBool::new(false);
static SON: Compteurs = Compteurs {
    recus: std::sync::atomic::AtomicU64::new(0),
    perdus: std::sync::atomic::AtomicU64::new(0),
};

/// Prototype OndCord : partage d'écran et son du système sous Linux.
#[derive(Parser)]
struct Options {
    #[command(subcommand)]
    commande: Commande,
    /// Durée en secondes. Sinon, jusqu'à Ctrl+C.
    #[arg(long, global = true)]
    duree: Option<u64>,
}

#[derive(Subcommand)]
enum Commande {
    /// Capture, encode et envoie.
    Partager(Partager),
    /// Second client : reçoit, décode et mesure.
    Recevoir {
        #[command(flatten)]
        acces: Acces,
        /// Fréquences à chercher dans le son reçu, pour les essais.
        #[arg(long, value_delimiter = ',')]
        frequences: Vec<f32>,
        /// Écrit le son reçu dans ce fichier, pour l'écouter ensuite.
        #[arg(long)]
        wav: Option<PathBuf>,
    },
    /// Capture le son seul et l'écrit dans un fichier WAV.
    Son {
        #[command(flatten)]
        choix: ChoixSon,
        #[arg(long)]
        wav: Option<PathBuf>,
        #[arg(long, value_delimiter = ',')]
        frequences: Vec<f32>,
    },
    /// Nœud PipeWire de test qui joue le rôle du bureau.
    Mire {
        #[arg(long, default_value = "ondcord-test-capture-ecran")]
        nom: String,
        #[arg(long, default_value = "2560x1440", value_parser = taille)]
        taille: (u32, u32),
        #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u32).range(1..=240))]
        ips: u32,
    },
    /// Raccourcis globaux du bureau : appui et relâchement.
    Raccourcis {
        /// Identifiant d'une application qui a un fichier .desktop installé.
        #[arg(long)]
        app: Option<String>,
        /// Ouvre la fenêtre du bureau. Sans cette option, rien ne s'affiche.
        #[arg(long)]
        demander: bool,
    },
}

#[derive(clap::Args)]
struct Partager {
    #[command(flatten)]
    acces: Acces,
    /// `portail`, `synthetique`, ou le nom d'un nœud PipeWire.
    #[arg(long, default_value = "portail")]
    source: String,
    /// Écrit aussi le H.264 dans ce fichier.
    #[arg(long)]
    fichier: Option<PathBuf>,
    #[arg(long, default_value = "1920x1080", value_parser = taille)]
    taille: (u32, u32),
    #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u32).range(1..=240))]
    ips: u32,
    /// En Mb/s.
    #[arg(long, default_value_t = 8.0)]
    debit: f64,
    /// Taille de la mire synthétique.
    #[arg(long, default_value = "2560x1440", value_parser = taille)]
    taille_source: (u32, u32),
    /// La mire synthétique se fige après ce nombre d'images.
    #[arg(long)]
    figer_apres: Option<u32>,
    /// Partage aussi le son.
    #[arg(long)]
    avec_son: bool,
    #[command(flatten)]
    choix: ChoixSon,
}

#[derive(clap::Args)]
struct ChoixSon {
    /// Seulement cette application : numéro de processus, nom, ou programme. Sinon, tout sauf OndCord.
    #[arg(long)]
    application: Option<String>,
    /// Essais : ne relier que les nœuds dont le nom commence ainsi.
    #[arg(long)]
    prefixe: Option<String>,
}

fn taille(texte: &str) -> Result<(u32, u32), String> {
    let lire = |v: &str| v.parse::<u32>().ok().filter(|v| (16..=8192).contains(v) && v % 2 == 0);
    texte
        .split_once('x')
        .and_then(|(l, h)| Some((lire(l)?, lire(h)?)))
        .ok_or_else(|| "attendu : LARGEURxHAUTEUR, nombres pairs".to_owned())
}

pub fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,libwebrtc=off".into()),
        )
        .with_writer(std::io::stderr)
        .init();
    let o = Options::parse();
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?
        .block_on(lancer(o))
}

async fn lancer(o: Options) -> Result<()> {
    let duree = Duration::from_secs(o.duree.unwrap_or(u64::MAX / 4));
    match o.commande {
        Commande::Partager(p) => partager(p, duree).await,
        Commande::Recevoir { acces, frequences, wav } => {
            let mut tout = Vec::new();
            let garder = |bloc: &[f32]| {
                if wav.is_some() {
                    tout.extend_from_slice(bloc);
                }
            };
            salon::recevoir(&acces, duree, frequences, garder).await?;
            wav.map_or(Ok(()), |chemin| ecrire_wav(&chemin, &tout))
        }
        Commande::Son { choix, wav, frequences } => {
            let (fil, anneau) = lancer_son(choix)?;
            let mut tout = Vec::new();
            let mut seconde = Vec::new();
            let mut n = 0;
            let garder = |bloc: &[f32]| {
                seconde.extend_from_slice(bloc);
                if wav.is_some() {
                    tout.extend_from_slice(bloc);
                }
                if seconde.len() >= son::CADENCE as usize * 2 {
                    n += 1;
                    println!(
                        "{n:>4} s de son | {} | perdus {}",
                        salon::niveaux(&seconde, &frequences),
                        SON.perdus.load(Relaxed)
                    );
                    seconde.clear();
                }
            };
            attendre(duree, &[&fil], salon::envoyer_son(anneau, None, garder)).await?;
            if let Some(chemin) = wav {
                ecrire_wav(&chemin, &tout)?;
            }
            finir(fil)
        }
        Commande::Mire { nom, taille, ips } => {
            let fil = std::thread::spawn(move || ecran::mire(&nom, taille, ips, &ARRET));
            attendre(duree, &[&fil], std::future::pending()).await?;
            finir(fil)
        }
        Commande::Raccourcis { app, demander } => {
            portail::raccourcis(app.as_deref(), demander, duree).await
        }
    }
}

async fn partager(p: Partager, duree: Duration) -> Result<()> {
    if !(0.2..=100.0).contains(&p.debit) {
        bail!("débit attendu entre 0,2 et 100 Mb/s");
    }
    let debit = (p.debit * 1e6) as u32;
    let reglages = Reglages { largeur: p.taille.0, hauteur: p.taille.1, ips: p.ips, debit };
    if p.acces.url.is_none() && p.fichier.is_none() {
        bail!("donne --url, --fichier, ou les deux");
    }
    // Le choix de l'écran d'abord : rien n'est publié si la personne annule.
    let mut partage = match p.source.as_str() {
        "portail" => Some(portail::choisir_ecran().await?),
        _ => None,
    };

    let source = p.acces.url.is_some().then(|| salon::nouvelle_source(p.taille.0, p.taille.1));
    let emission = match &source {
        Some(s) => Some(salon::publier(&p.acces, Some((s, p.ips, debit)), p.avec_son).await?),
        None => None,
    };

    let mesures = Arc::new(Mesures::default());
    let fichier = p.fichier.map(File::create).transpose()?;
    let cible = partage.as_mut().and_then(|partage| {
        Some(Cible::Portail { acces: partage.acces.take()?, noeud: partage.noeud })
    });
    let audio = p.avec_son.then(|| lancer_son(p.choix)).transpose()?;
    let video = std::thread::Builder::new().name("ecran".into()).spawn({
        let mesures = mesures.clone();
        move || {
            let chaine = Chaine::nouvelle(reglages, fichier, source, mesures)?;
            match (cible, p.source) {
                (Some(cible), _) => ecran::capturer(cible, chaine, p.ips, &ARRET),
                (None, nom) if nom == "synthetique" => {
                    chaine::synthetique(chaine, p.taille_source, p.figer_apres, &ARRET)
                }
                (None, nom) => ecran::capturer(Cible::Noeud(nom), chaine, p.ips, &ARRET),
            }
        }
    })?;
    let mut fils = vec![video];

    let piste = emission.as_ref().and_then(|e| e.video.clone());
    let sortie_son = emission.as_ref().and_then(|e| e.son.clone());
    let anneau = audio.map(|(fil, anneau)| {
        fils.push(fil);
        anneau
    });
    let son = async {
        if let Some(anneau) = anneau {
            salon::envoyer_son(anneau, sortie_son, |_| {}).await
        } else {
            std::future::pending().await
        }
    };
    let affichage = async {
        let mut processus = Processus::nouveau();
        let mut seconde = tokio::time::interval(Duration::from_secs(1));
        seconde.tick().await;
        for n in 1u64.. {
            seconde.tick().await;
            println!("{}", mesures.ligne(n, &mut processus));
            if n % 5 == 0 {
                if let Some(piste) = &piste {
                    println!("       {}", salon::etat_envoi(piste).await?);
                }
                if p.avec_son {
                    println!(
                        "       son : {} échantillons reçus, {} perdus",
                        SON.recus.load(Relaxed),
                        SON.perdus.load(Relaxed)
                    );
                }
            }
        }
        Ok(())
    };
    let refs: Vec<_> = fils.iter().collect();
    let mut resultat =
        attendre(duree, &refs, async { tokio::try_join!(son, affichage).map(|_: ((), ())| ()) })
            .await;
    for fil in fils {
        resultat = resultat.and(finir(fil));
    }
    resultat
}

type Fil = JoinHandle<Result<()>>;

/// Rend la main à la fin du temps, sur Ctrl+C, sur une erreur, ou quand un fil s'arrête.
async fn attendre(
    duree: Duration,
    fils: &[&Fil],
    travail: impl Future<Output = Result<()>>,
) -> Result<()> {
    let fini = async {
        while !fils.iter().any(|f| f.is_finished()) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    let r = tokio::select! {
        r = travail => r,
        () = fini => Ok(()),
        () = tokio::time::sleep(duree) => Ok(()),
        r = tokio::signal::ctrl_c() => r.map_err(Into::into),
    };
    ARRET.store(true, Relaxed);
    r
}

fn finir(fil: Fil) -> Result<()> {
    ARRET.store(true, Relaxed);
    fil.join().map_err(|_| anyhow!("un fil s'est arrêté brutalement"))?
}

fn lancer_son(choix: ChoixSon) -> Result<(Fil, rtrb::Consumer<f32>)> {
    // Une demi-seconde de marge.
    let (ecrire, lire) = rtrb::RingBuffer::new(son::CADENCE as usize);
    let mode = choix.application.map_or(Mode::ToutSaufOndCord, Mode::Application);
    let fil = std::thread::Builder::new()
        .name("son".into())
        .spawn(move || son::capturer(mode, choix.prefixe, ecrire, &SON, &ARRET))?;
    Ok((fil, lire))
}

/// WAV en virgule flottante, 48 kHz stéréo.
fn ecrire_wav(chemin: &PathBuf, valeurs: &[f32]) -> Result<()> {
    let taille = valeurs.len() as u32 * 4;
    let mut f = Vec::with_capacity(44 + taille as usize);
    f.extend(b"RIFF");
    f.extend((36 + taille).to_le_bytes());
    f.extend(b"WAVEfmt ");
    f.extend(16u32.to_le_bytes());
    f.extend([3u16, 2].map(u16::to_le_bytes).concat());
    f.extend([son::CADENCE, son::CADENCE * 8].map(u32::to_le_bytes).concat());
    f.extend([8u16, 32].map(u16::to_le_bytes).concat());
    f.extend(b"data");
    f.extend(taille.to_le_bytes());
    f.extend(valeurs.iter().flat_map(|v| v.to_le_bytes()));
    std::fs::write(chemin, f).context("écriture du WAV")
}
