//! Ligne de commande.

use crate::{
    calcul::{Choix, LimiteCles, choix, en_tete_wav, taille_sortie, touche},
    diagnostic,
    encodeur::{Reglages, lister as encodeurs},
    gpu::{Carte, Ecran, Gpu, cartes, ecrans},
    h264,
    journal::{Mesures, Rapport, ajouter, horloge, ouvrir},
    note,
    partage::{Chaine, Fichier, Message, Sortie},
    publication::{Publication, envoyer_son},
    son::{self, CaptureSon, Mode},
    source::{Capture, Synthese, TAILLE_SYNTHESE, element, fenetres},
    touches::Ecoute,
};
use anyhow::{Context, Result, bail};
use livekit::webrtc::audio_source::native::NativeAudioSource;
use std::{
    fs::File,
    io::{Seek, Write},
    process::ExitCode,
    str::FromStr,
    sync::{Arc, atomic::Ordering::Relaxed, mpsc::Sender},
    thread,
    time::{Duration, Instant},
};
use tokio::runtime::Runtime;
use windows::Win32::{
    Media::{
        MediaFoundation::{MF_VERSION, MFSTARTUP_FULL, MFStartup},
        timeBeginPeriod,
    },
    System::Com::CoIncrementMTAUsage,
    UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
};

const AIDE: &str = "\
Prototype de partage d'écran d'OndCord.

  lister       Cartes graphiques, encodeurs, écrans et fenêtres
  diagnostic   Essaie chaque étape l'une après l'autre
                 --depuis N   --url wss://…
  partager     Capture, encode, publie
                 --source ecran:0 | fenetre:0x1234 | synthese   (ecran:0 par défaut)
                 --url wss://…        salon LiveKit
                 --fichier x.h264     écrit la vidéo dans un fichier
                 --son tout|jeu|aucun (tout par défaut, avec --url)
                 --sauf N             avec --son tout : processus écarté, enfants compris
                 --duree S   --hauteur 1080   --images 60   --debit 8
                 --carte N   --priorite -7 à 7
  rejouer      Publie un fichier H.264 en boucle : --fichier x.h264 --url wss://… --duree S
                 --ton 440            ajoute un son pur, à l'octave au-dessus à droite
  son          Enregistre un WAV : --fichier x.wav --duree 10 [--processus N]
  raccourci    Affiche l'appui et le relâchement : --touche F8 --duree 30

Le jeton du salon se donne seulement par la variable d'environnement ONDCORD_JETON.";

pub fn lancer() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let commande = arguments.next().unwrap_or_default();
    std::panic::set_hook(Box::new(|p| note!("PANIQUE : {p}")));
    match executer(&commande, arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            note!("ERREUR : {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn executer(commande: &str, arguments: impl Iterator<Item = String>) -> Result<()> {
    let permises: &[&str] = match commande {
        "lister" => &[],
        "diagnostic" => &["depuis", "url"],
        "partager" => &[
            "source", "url", "fichier", "son", "sauf", "duree", "hauteur", "images", "debit",
            "carte", "priorite",
        ],
        "rejouer" => &["fichier", "url", "duree", "images", "hauteur", "ton"],
        "son" => &["fichier", "duree", "processus"],
        "raccourci" => &["touche", "duree"],
        "ton" => &["frequence", "duree"],
        _ => {
            println!("{AIDE}");
            return Ok(());
        }
    };
    let options = Options::lire(arguments, permises)?;
    // SAFETY: appels sans précondition, faits avant tout autre fil. Le MTA reste ouvert jusqu'à la
    // fin : tous les fils du programme en font partie d'office.
    unsafe {
        CoIncrementMTAUsage().context("CoIncrementMTAUsage")?;
        // Sans cela, les tailles des écrans seraient réduites par la mise à l'échelle.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Attentes à la milliseconde plutôt qu'à 15 ms.
        timeBeginPeriod(1);
    }
    match commande {
        "ton" => {
            return son::jouer(options.nombre("frequence", 440.0)?, 0.05, options.duree(5)?);
        }
        "lister" => {}
        _ => {
            let secrets = [options.valeur("url").map(hote), jeton()];
            ouvrir(commande, secrets.into_iter().flatten().collect())?;
        }
    }
    match commande {
        "son" => return enregistrer(&options),
        "raccourci" => return raccourci(&options),
        "rejouer" => return rejouer(&options),
        _ => {}
    }
    if commande == "diagnostic" {
        let salon = options.valeur("url").zip(jeton());
        return diagnostic::lancer(options.nombre("depuis", 1)?, salon);
    }
    demarrer_media_foundation()?;
    match commande {
        "lister" => lister(),
        _ => partager(&options),
    }
}

pub fn demarrer_media_foundation() -> Result<()> {
    // SAFETY: appelé une fois. Pas de MFShutdown : le programme se termine juste après.
    unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }
        .context("MFStartup (une édition N de Windows demande le Media Feature Pack)")
}

fn jeton() -> Option<String> {
    std::env::var("ONDCORD_JETON").ok().filter(|j| !j.is_empty())
}

/// Partie de l'adresse à cacher dans le journal.
fn hote(url: &str) -> String {
    let reste = url.split_once("://").map_or(url, |(_, r)| r);
    reste.split(['/', ':', '?']).next().unwrap_or(reste).to_owned()
}

struct Options(Vec<(String, String)>);

impl Options {
    fn lire(mut arguments: impl Iterator<Item = String>, permises: &[&str]) -> Result<Self> {
        let mut options = vec![];
        while let Some(nom) = arguments.next() {
            let nom =
                nom.strip_prefix("--").filter(|n| permises.contains(n)).with_context(|| {
                    format!("option inconnue : {nom}. Options : {}", permises.join(", "))
                })?;
            let valeur =
                arguments.next().with_context(|| format!("il manque la valeur de --{nom}"))?;
            options.push((nom.to_owned(), valeur));
        }
        Ok(Self(options))
    }

    fn valeur(&self, nom: &str) -> Option<&str> {
        self.0.iter().find(|(n, _)| n == nom).map(|(_, v)| v.as_str())
    }

    fn nombre<T: FromStr>(&self, nom: &str, defaut: T) -> Result<T> {
        self.valeur(nom).map_or(Ok(defaut), |v| {
            v.parse().ok().with_context(|| format!("valeur refusée pour --{nom} : {v}"))
        })
    }

    fn duree(&self, defaut: u64) -> Result<Duration> {
        self.nombre("duree", defaut).map(Duration::from_secs)
    }

    fn salon(&self) -> Result<Option<(&str, String)>> {
        let Some(url) = self.valeur("url") else { return Ok(None) };
        let jeton = jeton().context("il manque le jeton dans la variable ONDCORD_JETON")?;
        Ok(Some((url, jeton)))
    }
}

pub fn decrire_cartes(cartes: &[Carte]) {
    for (i, c) in cartes.iter().enumerate() {
        note!(
            "Carte {i} : {} | pilote {} | {} Mo{}",
            c.nom,
            c.pilote,
            c.memoire_mo,
            if c.logicielle { " | logicielle, ignorée" } else { "" }
        );
    }
}

pub fn decrire_ecrans(ecrans: &[Ecran]) {
    for (i, e) in ecrans.iter().enumerate() {
        note!(
            "Écran {i} : {} x {} à {} Hz, carte {}{}{}",
            e.largeur,
            e.hauteur,
            e.hertz,
            e.carte,
            if e.principal { ", principal" } else { "" },
            if e.hdr { ", HDR actif : couleurs délavées attendues" } else { "" }
        );
    }
}

/// Affiche à l'écran seulement : les titres des fenêtres ne vont jamais dans le journal.
fn lister() -> Result<()> {
    let cartes = cartes()?;
    decrire_cartes(&cartes);
    for c in cartes.iter().filter(|c| !c.logicielle) {
        for (_, nom) in encodeurs(Some(c.luid))? {
            println!("Encodeur : {nom}, sur {}", c.nom);
        }
    }
    decrire_ecrans(&ecrans(&cartes)?);
    for f in fenetres()? {
        println!("fenetre:{:#x} | processus {} | {}", f.poignee.0 as usize, f.processus, f.titre);
    }
    Ok(())
}

/// La source s'arrête quand la valeur est détruite.
pub enum Source {
    Capture { _capture: Capture },
    Synthese { _synthese: Synthese },
}

impl Source {
    pub fn synthese(
        gpu: &Gpu,
        images: u32,
        envoi: Sender<Message>,
        mesures: Arc<Mesures>,
    ) -> Result<Self> {
        Ok(Self::Synthese { _synthese: Synthese::demarrer(gpu, images, envoi, mesures)? })
    }
}

fn partager(options: &Options) -> Result<()> {
    let texte = options.valeur("source").unwrap_or("ecran:0");
    let choix = choix(texte).with_context(|| format!("source inconnue : {texte}"))?;
    let salon = options.salon()?;
    let fichier = options.valeur("fichier");
    if salon.is_none() && fichier.is_none() {
        note!("Ni --url ni --fichier : la vidéo est encodée puis jetée");
    }

    let cartes = cartes()?;
    decrire_cartes(&cartes);
    let ecrans = ecrans(&cartes)?;
    decrire_ecrans(&ecrans);
    let voulue = match choix {
        Choix::Ecran(n) => ecrans.get(n).map_or(0, |e| e.carte),
        _ => ecrans.first().map_or(0, |e| e.carte),
    };
    let numero = options.nombre("carte", voulue)?;
    let gpu = Gpu::nouveau(cartes.get(numero).context("carte graphique introuvable")?)?;
    note!("Carte utilisée : {}", gpu.nom);
    let priorite = options.nombre("priorite", 0)?;
    if priorite != 0 {
        match gpu.priorite(priorite) {
            Ok(()) => note!("Priorité de la carte graphique : {priorite}"),
            Err(e) => note!("Priorité {priorite} refusée : {e:#}"),
        }
    }

    let (cible, processus) = match choix {
        Choix::Synthese => (None, None),
        _ => {
            let (element, processus) = element(choix, &ecrans)?;
            (Some(element), processus)
        }
    };
    let taille = match &cible {
        Some(e) => {
            let t = e.Size().context("GraphicsCaptureItem::Size")?;
            (t.Width.max(0) as u32, t.Height.max(0) as u32)
        }
        None => TAILLE_SYNTHESE,
    };
    let hauteur: u32 = options.nombre("hauteur", 1080)?;
    let images: u32 = options.nombre("images", 60)?;
    let debit: f64 = options.nombre("debit", 8.0)?;
    if !(144..=2160).contains(&hauteur) || !(1..=240).contains(&images) {
        bail!("--hauteur va de 144 à 2160, --images de 1 à 240");
    }
    if !(0.3..=100.0).contains(&debit) {
        bail!("--debit va de 0.3 à 100 Mb/s");
    }
    let (largeur, hauteur) = taille_sortie(taille, (hauteur * 16 / 9, hauteur));
    note!("Source : {} x {}", taille.0, taille.1);
    let reglages =
        Reglages { largeur, hauteur, images_par_seconde: images, debit: (debit * 1e6) as u32 };

    let mode = match (options.valeur("son").unwrap_or("tout"), processus) {
        _ if salon.is_none() => None,
        ("aucun", _) => None,
        ("tout", _) => Some(Mode::Sauf(options.nombre("sauf", std::process::id())?)),
        ("jeu", Some(processus)) => Some(Mode::Seulement(processus)),
        ("jeu", None) => bail!("--son jeu demande --source fenetre:…"),
        (autre, _) => bail!("valeur refusée pour --son : {autre}"),
    };

    let execution = Runtime::new()?;
    let mesures = Arc::new(Mesures::default());
    let publication = salon
        .map(|(url, jeton)| {
            execution.block_on(Publication::ouvrir(url, &jeton, reglages, mode.is_some()))
        })
        .transpose()?;
    let partage = || {
        let mut sorties: Vec<Box<dyn Sortie>> = vec![];
        if let Some(p) = &publication {
            sorties.push(Box::new(p.sortie()));
        }
        if let Some(nom) = fichier {
            sorties.push(Box::new(Fichier(
                File::create_new(nom)
                    .context("création du fichier vidéo (choisir un nom libre)")?,
            )));
        }

        let chaine = Chaine::lancer(&gpu, reglages, sorties, mesures.clone())?;
        let source = match cible {
            Some(element) => {
                Capture::demarrer(&gpu, element, images, chaine.envoi(), mesures.clone())
                    .map(|c| Source::Capture { _capture: c })
            }
            None => Source::synthese(&gpu, images, chaine.envoi(), mesures.clone()),
        }?;
        let son = match (mode, publication.as_ref().and_then(Publication::son)) {
            (Some(mode), Some(sortie)) => match publier_son(mode, sortie, &mesures, &execution) {
                Ok(son) => Some(son),
                // La vidéo continue : une panne du son ne doit pas cacher le reste de l'essai.
                Err(e) => {
                    note!("Partage sans son : {e:#}");
                    None
                }
            },
            _ => None,
        };

        note!("Partage en cours, Ctrl+C pour arrêter");
        let duree = options.valeur("duree").map(|_| options.duree(0)).transpose()?;
        execution.block_on(suivre(&mesures, duree, || {
            chaine.finie() || publication.as_ref().is_some_and(Publication::coupee)
        }));
        drop(son);
        drop(source);
        chaine.terminer()
    };
    let fin = partage();
    // Même après un échec : le SDK panique si la connexion est abandonnée.
    if let Some(p) = publication {
        execution.block_on(p.fermer());
    }
    fin
}

/// Écrit une ligne par seconde jusqu'à Ctrl+C, la fin de `duree` ou `finie`.
pub async fn suivre(mesures: &Mesures, duree: Option<Duration>, finie: impl Fn() -> bool) {
    let mut rapport = Rapport::new(mesures);
    let debut = Instant::now();
    let mut seconde = tokio::time::interval(Duration::from_secs(1));
    seconde.tick().await;
    let arret = tokio::signal::ctrl_c();
    tokio::pin!(arret);
    loop {
        tokio::select! {
            _ = seconde.tick() => rapport.ligne(),
            _ = &mut arret => break,
        }
        // Marge : la dernière seconde peut tomber un peu avant la durée demandée.
        let ecoulee = debut.elapsed() + Duration::from_millis(100);
        if finie() || duree.is_some_and(|d| ecoulee >= d) {
            break;
        }
    }
    rapport.bilan();
}

pub fn publier_son(
    mode: Mode,
    sortie: NativeAudioSource,
    mesures: &Arc<Mesures>,
    execution: &Runtime,
) -> Result<CaptureSon> {
    // Demi-seconde de réserve. Le producteur WASAPI ne réveille aucun lecteur.
    let (mut envoi, mut reception) = rtrb::RingBuffer::<son::Bloc>::new(50);
    let execution = execution.handle().clone();
    thread::spawn(move || {
        while let Some(bloc) = son::attendre(&mut reception, None) {
            if let Err(e) = execution.block_on(envoyer_son(&sortie, &bloc)) {
                note!("Son arrêté : {e:#}");
                break;
            }
        }
    });
    let mesures = mesures.clone();
    let capture = CaptureSon::demarrer(mode, move |bloc| match envoi.push(*bloc) {
        Ok(()) => ajouter(&mesures.son, 1),
        Err(_) => ajouter(&mesures.son_perdu, 1),
    })?;
    note!("Son capté : {mode:?}");
    Ok(capture)
}

/// Publie une vidéo déjà encodée : sépare les problèmes de réseau de ceux de l'encodage.
fn rejouer(options: &Options) -> Result<()> {
    let nom = options.valeur("fichier").context("il manque --fichier")?;
    let (url, jeton) = options.salon()?.context("il manque --url")?;
    let images_par_seconde: u32 = options.nombre("images", 60)?;
    let hauteur: u32 = options.nombre("hauteur", 1080)?;
    if !(144..=2160).contains(&hauteur) || !(1..=240).contains(&images_par_seconde) {
        bail!("--hauteur va de 144 à 2160, --images de 1 à 240");
    }
    let duree = options.valeur("duree").map(|_| options.duree(0)).transpose()?;
    let images: Vec<_> = h264::images(&std::fs::read(nom).context("lecture de la vidéo")?)
        .into_iter()
        .map(|donnees| (h264::analyser(&donnees), donnees))
        .collect();
    if !images.first().is_some_and(|(a, _)| a.cle && a.sps.is_some() && a.pps) {
        bail!("la vidéo doit commencer par une image clé avec SPS et PPS");
    }
    note!("{} images dans le fichier", images.len());
    let reglages =
        Reglages { largeur: hauteur * 16 / 9, hauteur, images_par_seconde, debit: 8_000_000 };
    let execution = Runtime::new()?;
    let frequence: f32 = options.nombre("ton", 0.0)?;
    let avec_son = frequence > 0.0;
    let publication = execution.block_on(Publication::ouvrir(url, &jeton, reglages, avec_son))?;
    let mut sortie = publication.sortie();
    let mesures = Arc::new(Mesures::default());
    let son =
        publication.son().map(|son| execution.spawn(siffler(son, frequence, mesures.clone())));
    let m = mesures.clone();
    let (arret, fin) = std::sync::mpsc::channel::<()>();
    let video = thread::spawn(move || {
        let periode = Duration::from_secs(1) / reglages.images_par_seconde;
        let mut prochaine = Instant::now();
        let mut position = 0;
        let mut limite = LimiteCles::new();
        while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
            fin.recv_timeout(prochaine.saturating_duration_since(Instant::now()))
        {
            // Le début du fichier est la seule image clé certaine.
            if sortie.cle_demandee() && limite.accorder(horloge()) {
                ajouter(&m.cles_demandees, 1);
                position = 0;
            }
            if let Some(debit) = sortie.debit_demande() {
                m.debit_vise.store(debit, Relaxed);
            }
            let (analyse, donnees) = &images[position];
            position = (position + 1) % images.len();
            ajouter(&m.encodees, 1);
            ajouter(&m.octets, donnees.len() as u64);
            ajouter(&m.cles, analyse.cle.into());
            sortie.envoyer(donnees, horloge(), analyse.cle);
            // Ne pas rattraper tout le retard en rafale après un blocage.
            prochaine = (prochaine + periode).max(Instant::now());
        }
    });
    execution.block_on(suivre(&mesures, duree, || publication.coupee() || video.is_finished()));
    let _ = arret.send(());
    let resultat = video.join();
    if let Some(son) = son {
        son.abort();
        let _ = execution.block_on(son);
    }
    execution.block_on(publication.fermer());
    resultat.map_err(|_| anyhow::anyhow!("le fil vidéo s’est arrêté"))
}

/// Un son pur de `frequence` à gauche, du double à droite, pour vérifier la stéréo à l'arrivée.
async fn siffler(sortie: NativeAudioSource, frequence: f32, mesures: Arc<Mesures>) {
    let mut horloge = tokio::time::interval(Duration::from_millis(10));
    let pas = std::f64::consts::TAU * f64::from(frequence) / 48_000.0;
    let mut n = 0u32;
    loop {
        horloge.tick().await;
        let mut bloc = [0i16; son::VALEURS];
        for trame in bloc.as_chunks_mut::<2>().0 {
            for (voie, v) in trame.iter_mut().enumerate() {
                *v = ((pas * f64::from(n) * (voie + 1) as f64).sin() * 1600.0) as i16;
            }
            n = (n + 1) % 48_000;
        }
        if let Err(e) = envoyer_son(&sortie, &bloc).await {
            note!("Son arrêté : {e:#}");
            return;
        }
        ajouter(&mesures.son, 1);
    }
}

fn enregistrer(options: &Options) -> Result<()> {
    let nom = options.valeur("fichier").unwrap_or("son.wav");
    let mode = match options.nombre("processus", 0)? {
        0 => Mode::Sauf(std::process::id()),
        processus => Mode::Seulement(processus),
    };
    let duree = options.duree(10)?;
    if duree.as_secs() > u64::from(u32::MAX - 36) / 192_000 {
        bail!("la durée dépasse la capacité du fichier WAV");
    }
    let mut fichier =
        File::create_new(nom).context("création du fichier son (choisir un nom libre)")?;
    fichier.write_all(&en_tete_wav(0))?;
    let (mut envoi, mut reception) = rtrb::RingBuffer::<son::Bloc>::new(100);
    let capture = CaptureSon::demarrer(mode, move |bloc| {
        let _ = envoi.push(*bloc);
    })?;
    note!("Enregistrement de {} s : {mode:?}", duree.as_secs());
    let fin = Instant::now() + duree;
    let (mut octets, mut maximum) = (0u32, 0u16);
    while let Some(bloc) = son::attendre(&mut reception, Some(fin)) {
        maximum = bloc.iter().fold(maximum, |m, v| m.max(v.unsigned_abs()));
        let brut: Vec<u8> = bloc.iter().flat_map(|v| v.to_le_bytes()).collect();
        fichier.write_all(&brut)?;
        octets += brut.len() as u32;
        if Instant::now() >= fin {
            break;
        }
    }
    drop(capture);
    fichier.rewind()?;
    fichier.write_all(&en_tete_wav(octets))?;
    note!(
        "{:.1} s écrites, niveau maximal {:.1} %",
        f64::from(octets) / 192_000.0,
        f64::from(maximum) / 327.68
    );
    Ok(())
}

fn raccourci(options: &Options) -> Result<()> {
    let nom = options.valeur("touche").unwrap_or("F8");
    let code = touche(nom).with_context(|| format!("touche inconnue : {nom}"))?;
    let duree = options.duree(30)?;
    let ecoute = Ecoute::nouvelle()?;
    note!("Écoute de {nom} pendant {} s, même dans un jeu", duree.as_secs());
    let debut = Instant::now();
    let mut appuis = 0;
    ecoute.ecouter(code, duree, |appuyee| {
        appuis += u32::from(appuyee);
        let etat = if appuyee { "appuyée" } else { "relâchée" };
        note!("{:7.3} s : {nom} {etat}", debut.elapsed().as_secs_f64());
    });
    note!("{appuis} appuis");
    Ok(())
}
