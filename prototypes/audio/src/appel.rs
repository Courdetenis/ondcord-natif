//! L'appel en direct, façon A ou façon B.

use crate::apm::{AEC_ENCEINTES, ReglagesApm};
use crate::chaine::*;
use crate::magnetophone::{Magnetophone, Piste, enregistrer};
use crate::natif::{self, Plan};
use crate::salon::{Acces, publication};
use crate::{signaux, wav};
use anyhow::{Context, Result, bail};
use clap::{Args, ValueEnum};
use futures_util::{FutureExt, StreamExt};
use livekit::prelude::*;
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::{AudioSourceOptions, native::NativeAudioSource};
use livekit::webrtc::audio_stream::native::NativeAudioStream;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

#[derive(Clone, Copy, ValueEnum, PartialEq)]
enum Facon {
    /// `PlatformAudio` du SDK.
    A,
    /// Chaîne maison, référence au choix.
    B,
}

#[derive(Clone, Copy, ValueEnum, PartialEq)]
enum Reference {
    /// Tout ce que joue la sortie : voix, soundboard, jeu, musique.
    Systeme,
    /// Seulement ce que joue OndCord.
    Propre,
}

#[derive(Clone, Copy, ValueEnum, PartialEq)]
enum AntiEcho {
    /// AEC3 réglé pour des enceintes et un micro studio.
    Regle,
    /// AEC3 tel que le SDK le donne.
    Sdk,
    Aucun,
}

#[derive(Args)]
pub struct Options {
    #[command(flatten)]
    acces: Acces,
    #[arg(long, value_enum)]
    facon: Facon,
    /// Identifiant ou morceau du nom. Sans : le périphérique par défaut.
    #[arg(long)]
    micro: Option<String>,
    #[arg(long)]
    sortie: Option<String>,
    #[arg(long, value_enum, default_value = "systeme")]
    reference: Reference,
    #[arg(long, value_enum, default_value = "regle")]
    anti_echo: AntiEcho,
    /// Fichier WAV joué comme un son de soundboard avec la touche `s` puis Entrée.
    #[arg(long)]
    son: Option<PathBuf>,
    /// Joue aussi le son à ces instants, en secondes, séparés par des virgules.
    #[arg(long, value_delimiter = ',')]
    son_a: Vec<f32>,
    /// Où écrire les WAV.
    #[arg(long, default_value = "enregistrements")]
    dossier: PathBuf,
    /// N'enregistre pas ce que les autres reçoivent. Sinon, un témoin muet entre dans le salon.
    #[arg(long)]
    sans_temoin: bool,
    /// Durée en secondes. Sans : jusqu'à `q` puis Entrée.
    #[arg(long)]
    duree: Option<f32>,
}

const VOIX_MAX: usize = 10;
/// Réserve de chaque voix reçue avant la carte son, en ms.
const RESERVE_VOIX: f64 = 40.0;

/// Tout ce qu'OndCord fait entendre, mélangé dans le fil audio.
struct Mixage {
    voix: Vec<LecteurVoix>,
    son: Arc<Vec<f32>>,
    demandes: Arc<AtomicU32>,
    lancees: u32,
    /// Position dans le son en cours.
    lecture: usize,
    tampon: Vec<f32>,
    /// Copie de ce mixage, quand il sert lui-même de référence.
    copie: Option<Entree>,
    compteurs: Arc<Compteurs>,
}

impl Mixage {
    fn remplir(&mut self, sortie: &mut [f32], ns: i64) {
        let demandes = self.demandes.load(Relaxed);
        if demandes != self.lancees {
            self.lancees = demandes;
            self.lecture = 0;
        }
        for morceau in sortie.chunks_mut(2 * BLOC) {
            morceau.fill(0.0);
            let trames = morceau.len() / 2;
            for voix in &mut self.voix {
                if voix.rendre(&mut self.tampon[..trames], ns, &self.compteurs) {
                    for (trame, x) in morceau.as_chunks_mut::<2>().0.iter_mut().zip(&self.tampon) {
                        trame.iter_mut().for_each(|y| *y += x);
                    }
                }
            }
            for trame in morceau.as_chunks_mut::<2>().0 {
                let son = self.son.get(self.lecture).copied().unwrap_or(0.0);
                self.lecture = self.lecture.saturating_add(1);
                trame.iter_mut().for_each(|y| *y = (*y + son).clamp(-1.0, 1.0));
            }
            if let Some(copie) = &mut self.copie {
                copie.deposer(morceau, ns);
            }
        }
    }
}

/// Mesures du fil de traitement, lues par l'affichage.
#[derive(Default)]
struct Direct {
    compteurs: Arc<Compteurs>,
    micro: AtomicU32,
    envoye: AtomicU32,
    ppm: AtomicU32,
    retard: AtomicU32,
    pire_ns: AtomicU64,
}

fn garder_crete(crete: &AtomicU32, x: f32) {
    // Un seul fil écrit ; l'affichage remet à zéro.
    if x > f32::from_bits(crete.load(Relaxed)) {
        crete.store(x.to_bits(), Relaxed);
    }
}

/// Le fil de traitement : hors du fil audio, il peut attendre une référence en retard.
fn traiter(
    mut chaine: Chaine,
    source: NativeAudioSource,
    mut pistes: Vec<Piste>,
    direct: &Direct,
    arret: &AtomicBool,
) {
    natif::prioriser();
    let mut attente: Option<Instant> = None;
    while !arret.load(Relaxed) {
        let depart = Instant::now();
        let trop = attente.is_some_and(|a| a.elapsed() > Duration::from_millis(8));
        // Référence déjà perdue : inutile de l'attendre à chaque bloc.
        let forcer = trop || !chaine.reference_presente();
        match chaine.bloc(maintenant(), forcer, &direct.compteurs) {
            Etat::PasDeMicro => std::thread::park_timeout(Duration::from_millis(5)),
            Etat::AttendReference => {
                attente.get_or_insert(depart);
                std::thread::park_timeout(Duration::from_millis(1));
            }
            Etat::Fait => {
                attente = None;
                let trame = AudioFrame {
                    data: chaine.bloc_traite.as_slice().into(),
                    sample_rate: CADENCE as u32,
                    num_channels: 1,
                    samples_per_channel: BLOC as u32,
                };
                // File de taille nulle : la trame part tout de suite, il n'y a rien à attendre.
                let _ = source.capture_frame(&trame).now_or_never();
                let _ = pistes[0].push_entire_slice(&chaine.bloc_micro);
                let _ = pistes[1].push_entire_slice(&chaine.bloc_reference);
                let mut crete = 0f32;
                for x in &chaine.bloc_traite {
                    let x = *x as f32 / 32768.0;
                    crete = crete.max(x.abs());
                    let _ = pistes[2].push(x);
                }
                garder_crete(&direct.envoye, crete);
                let micro = chaine.bloc_micro.iter().fold(0f32, |m, x| m.max(x.abs()));
                garder_crete(&direct.micro, micro);
                direct.ppm.store((chaine.ppm() as f32).to_bits(), Relaxed);
                direct.retard.store(chaine.retard_mesure().unwrap_or(-1) as u32, Relaxed);
                direct.pire_ns.fetch_max(depart.elapsed().as_nanos() as u64, Relaxed);
            }
        }
    }
}

/// Ce qui tourne pendant l'appel. L'ordre des champs est celui de l'arrêt.
struct Moteur {
    _flux: natif::Flux,
    arret: Arc<AtomicBool>,
    fil: Option<std::thread::JoinHandle<()>>,
    _magnetophone: Magnetophone,
}

impl Drop for Moteur {
    fn drop(&mut self) {
        self.arret.store(true, Relaxed);
        if let Some(fil) = self.fil.take() {
            let _ = fil.join();
        }
    }
}

pub async fn lancer(options: Options) -> Result<()> {
    if !options.sans_temoin && (options.acces.cle.is_none() || options.acces.secret.is_none()) {
        bail!("avec un jeton seul, ajouter --sans-temoin");
    }
    std::fs::create_dir_all(&options.dossier)?;
    let appareils = natif::lister()?;
    let micro = natif::choisir(&appareils.micros, &options.micro).context("--micro")?;
    let sortie = natif::choisir(&appareils.sorties, &options.sortie).context("--sortie")?;
    let son = Arc::new(match &options.son {
        Some(chemin) => {
            let mut son = wav::lire_mono(chemin)?;
            signaux::niveau(&mut son, -16.0);
            son
        }
        None => Vec::new(),
    });
    let demandes = Arc::new(AtomicU32::new(0));
    let direct = Arc::new(Direct::default());
    // Un son absent ou fini : la lecture commence au-delà de sa fin.
    let mixage = |voix, copie| Mixage {
        voix,
        son: son.clone(),
        demandes: demandes.clone(),
        lancees: 0,
        lecture: usize::MAX,
        tampon: vec![0.0; BLOC],
        copie,
        compteurs: Arc::default(),
    };
    let fichier = |nom: &str| options.dossier.join(nom);
    let fichiers = vec![(fichier("1-micro.wav"), 1), (fichier("2-reference.wav"), 2)];

    let mut places = Vec::new();
    let mut receptions = HashMap::new();
    let mut plateforme = None;
    let (moteur, source) = match options.facon {
        Facon::A => {
            let audio = PlatformAudio::new().context("PlatformAudio")?;
            if let Some(id) = &micro {
                let nom = nom_de(&appareils.micros, id);
                let appareil = audio
                    .recording_devices()
                    .find(|a| a.id.as_str() == id || a.name == nom)
                    .with_context(|| format!("PlatformAudio ne voit pas le micro « {nom} »"))?;
                audio.set_recording_device(&appareil.id)?;
            }
            if let Some(id) = &sortie {
                let nom = nom_de(&appareils.sorties, id);
                let appareil = audio
                    .playout_devices()
                    .find(|a| a.id.as_str() == id || a.name == nom)
                    .with_context(|| format!("PlatformAudio ne voit pas la sortie « {nom} »"))?;
                audio.set_playout_device(&appareil.id)?;
            }
            // Le SDK ne montre ni le micro brut ni sa référence : on les capte à côté. Et il ne
            // laisse rien ajouter à ce qu'il joue : la soundboard passe par une autre sortie.
            let (magnetophone, mut pistes) = enregistrer(fichiers)?;
            let (mut reference, mut brut) = (pistes.remove(1), pistes.remove(0));
            let mut mixage = mixage(Vec::new(), None);
            let flux = natif::ouvrir(Plan {
                micro: Some((
                    micro,
                    Box::new(move |recu, _| {
                        let _ = brut.push_entire_slice(recu);
                    }),
                )),
                reference: Some((
                    sortie.clone(),
                    Box::new(move |recu, _| {
                        let _ = reference.push_entire_slice(recu);
                    }),
                )),
                sortie: Some((sortie, Box::new(move |s, ns| mixage.remplir(s, ns)))),
            })?;
            let source = audio.rtc_source();
            plateforme = Some(audio);
            let arret = Arc::default();
            (Moteur { _flux: flux, arret, fil: None, _magnetophone: magnetophone }, source)
        }
        Facon::B => {
            let mut voix = Vec::new();
            for _ in 0..VOIX_MAX {
                let (entree, sortie) = file(1, CADENCE);
                places.push(entree);
                voix.push(LecteurVoix::new(sortie, RESERVE_VOIX));
            }
            let (mut entree_micro, sortie_micro) = file(1, CADENCE);
            let (mut entree_reference, sortie_reference) = file(2, CADENCE);
            let montage = Montage {
                apm: ReglagesApm {
                    echo: options.anti_echo != AntiEcho::Aucun,
                    bruit: true,
                    gain: false,
                    aec: (options.anti_echo == AntiEcho::Regle).then_some(AEC_ENCEINTES),
                },
                marge_ms: 5.0,
                compenser: true,
            };
            let chaine = Chaine::new(montage, sortie_micro, sortie_reference);
            let mut fichiers = fichiers;
            fichiers.push((fichier("3-traite.wav"), 1));
            let (magnetophone, pistes) = enregistrer(fichiers)?;
            let source =
                NativeAudioSource::new(AudioSourceOptions::default(), CADENCE as u32, 1, 0);
            let arret = Arc::new(AtomicBool::new(false));
            // Le flux peut échouer à l'ouverture. Garder la propriété du fil dès son départ
            // pour que Drop l'arrête aussi sur ce chemin d'erreur.
            let fil = std::thread::Builder::new().name("ondcord-traitement".into()).spawn({
                let (source, direct, arret) = (source.clone(), direct.clone(), arret.clone());
                move || traiter(chaine, source, pistes, &direct, &arret)
            })?;
            let reveil = fil.thread().clone();
            let recevoir_micro: natif::Recoit = Box::new(move |recu, ns| {
                entree_micro.deposer(recu, ns);
                reveil.unpark();
            });
            let mut plan = Plan { micro: Some((micro, recevoir_micro)), ..Plan::default() };
            let mut mixage = if options.reference == Reference::Propre {
                mixage(voix, Some(entree_reference))
            } else {
                plan.reference = Some((
                    sortie.clone(),
                    Box::new(move |recu, ns| {
                        entree_reference.deposer(recu, ns);
                    }),
                ));
                mixage(voix, None)
            };
            plan.sortie = Some((sortie, Box::new(move |s, ns| mixage.remplir(s, ns))));
            let flux = match natif::ouvrir(plan) {
                Ok(flux) => flux,
                Err(erreur) => {
                    arret.store(true, Relaxed);
                    let _ = fil.join();
                    return Err(erreur);
                }
            };
            let moteur = Moteur { _flux: flux, arret, fil: Some(fil), _magnetophone: magnetophone };
            (moteur, RtcAudioSource::Native(source))
        }
    };

    let (salon, mut evenements) = options.acces.entrer().await?;
    println!(
        "Dans le salon « {} ». Entrée après chaque lettre : s = son, q = quitter.",
        options.acces.salon
    );
    let piste = LocalAudioTrack::create_audio_track("voix", source);
    salon.local_participant().publish_track(LocalTrack::Audio(piste), publication()).await?;
    let mut temoin = (!options.sans_temoin).then(|| lancer_temoin(&options)).transpose()?;

    let (touches, mut touches_recues) = tokio::sync::mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for ligne in std::io::stdin().lines().map_while(Result::ok) {
            if touches.send(ligne).is_err() {
                break;
            }
        }
    });
    let depart = Instant::now();
    let mut sons: Vec<f32> = options.son_a.clone();
    let mut horloge = tokio::time::interval(Duration::from_millis(50));
    let mut affichage = 0u32;
    // Celui qui partage ne doit pas réentendre son jeu : `p1` quand on regarde, `p0` sinon.
    let mut entendre_partage = false;
    loop {
        tokio::select! {
            Some(touche) = touches_recues.recv() => match touche.trim() {
                "s" => { demandes.fetch_add(1, Relaxed); }
                "q" => break,
                "p0" | "p1" => {
                    entendre_partage = touche.trim() == "p1";
                    for distant in salon.remote_participants().values() {
                        for piste in distant.track_publications().values() {
                            if piste.source() == TrackSource::ScreenshareAudio {
                                piste.set_enabled(entendre_partage);
                            }
                        }
                    }
                }
                _ => {}
            },
            _ = tokio::signal::ctrl_c() => break,
            _ = horloge.tick() => {
                let t = depart.elapsed().as_secs_f32();
                let avant = sons.len();
                sons.retain(|instant| *instant > t);
                if sons.len() < avant {
                    demandes.fetch_add(1, Relaxed);
                }
                if options.duree.is_some_and(|d| t >= d) {
                    break;
                }
                affichage += 1;
                if affichage.is_multiple_of(100) && options.facon == Facon::B {
                    afficher(t, &direct);
                }
            }
            evenement = evenements.recv() => match evenement {
                None => break,
                Some(RoomEvent::Disconnected { reason }) => bail!("déconnecté : {reason:?}"),
                Some(RoomEvent::TrackSubscribed { track: RemoteTrack::Audio(piste), publication, participant }) => {
                    if publication.source() == TrackSource::ScreenshareAudio {
                        publication.set_enabled(entendre_partage);
                    } else {
                        println!("{} parle dans le salon", participant.identity());
                    }
                    // Façon A : le SDK joue la piste lui-même.
                    if options.facon == Facon::B {
                        let Some(entree) = places.pop() else { continue };
                        let (fin, arret) = oneshot::channel();
                        receptions.insert(piste.sid(), (fin, tokio::spawn(recevoir(piste, entree, arret))));
                    }
                }
                // Sans cela, une seconde vidéo serait décodée pour rien.
                Some(RoomEvent::TrackSubscribed {
                    track: RemoteTrack::Video(_), publication, ..
                }) => publication.set_subscribed(false),
                Some(RoomEvent::TrackUnsubscribed { track: RemoteTrack::Audio(piste), .. }) => {
                    // Le flux du SDK ne se ferme pas au simple départ d'un participant.
                    if let Some((fin, reception)) = receptions.remove(&piste.sid()) {
                        let _ = fin.send(());
                        places.push(reception.await?);
                    }
                }
                _ => {}
            },
        }
    }
    salon.close().await?;
    drop(moteur);
    drop(plateforme);
    if let Some(temoin) = &mut temoin {
        temoin.attendre().await?;
    }
    println!("WAV dans {}", options.dossier.display());
    Ok(())
}

fn nom_de<'a>(liste: &'a [natif::Appareil], id: &str) -> &'a str {
    liste.iter().find(|a| a.id == id).map_or("", |a| &a.nom)
}

async fn recevoir(
    piste: RemoteAudioTrack,
    mut entree: Entree,
    mut arret: oneshot::Receiver<()>,
) -> Entree {
    let mut flux = NativeAudioStream::new(piste.rtc_track(), CADENCE as i32, 1);
    let mut bloc = Vec::with_capacity(BLOC);
    loop {
        let trame = tokio::select! {
            _ = &mut arret => break,
            Some(trame) = flux.next() => trame,
        };
        bloc.clear();
        bloc.extend(trame.data.iter().map(|x| *x as f32 / 32768.0));
        entree.deposer(&bloc, maintenant());
    }
    entree
}

/// Un second processus reçoit la voix comme les autres personnes et l'enregistre.
struct Temoin(std::process::Child);

impl Temoin {
    async fn attendre(&mut self) -> Result<()> {
        let depart = Instant::now();
        while depart.elapsed() < Duration::from_secs(5) {
            if let Some(statut) = self.0.try_wait()? {
                anyhow::ensure!(statut.success(), "le témoin a échoué ({statut})");
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        bail!("le témoin ne répond plus, enregistrement peut-être incomplet")
    }
}

impl Drop for Temoin {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn lancer_temoin(options: &Options) -> Result<Temoin> {
    let nom = format!("temoin-{}", options.acces.identite);
    let jeton = options.acces.jeton_pour(&nom).context(
        "le témoin demande --cle et --secret ; avec un jeton seul, ajouter --sans-temoin",
    )?;
    let temoin = std::process::Command::new(std::env::current_exe()?)
        .args(["robot", "--muet", "--url", &options.acces.url, "--salon", &options.acces.salon])
        .args(["--identite", &nom, "--ecoute", &options.acces.identite, "--dossier"])
        .arg(&options.dossier)
        .env_remove("LIVEKIT_API_SECRET")
        .env_remove("LIVEKIT_API_KEY")
        .env("LIVEKIT_TOKEN", jeton)
        .stdin(std::process::Stdio::null())
        .spawn()?;
    Ok(Temoin(temoin))
}

fn afficher(t: f32, direct: &Direct) {
    let crete = |c: &AtomicU32| 20.0 * f32::from_bits(c.swap(0, Relaxed)).max(1e-5).log10();
    println!(
        "{t:>4.0} s  micro {:>4.0} dB, envoye {:>4.0} dB, derive {:>4.0} ppm, retard {} ms, \
         reference absente {}, recalages {}, bloc le plus long {:.1} ms",
        crete(&direct.micro),
        crete(&direct.envoye),
        f32::from_bits(direct.ppm.load(Relaxed)),
        direct.retard.load(Relaxed) as i32,
        direct.compteurs.reference_absente.load(Relaxed),
        direct.compteurs.recalages.load(Relaxed),
        direct.pire_ns.swap(0, Relaxed) as f32 / 1e6,
    );
}
