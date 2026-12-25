//! Essaie chaque étape l'une après l'autre. Une étape ratée n'arrête pas les suivantes.

use crate::{
    calcul::amplitude,
    commandes::{
        Source, decrire_cartes, decrire_ecrans, demarrer_media_foundation, publier_son, suivre,
    },
    conversion::{Convertisseur, relire},
    encodeur::{ImageH264, Reglages, lister, type_video},
    gpu::{Carte, Ecran, Gpu, cartes, ecrans},
    journal::{Mesures, version_windows},
    note,
    partage::{Chaine, Message, Sortie},
    publication::Publication,
    son::{self, BUILD_MINIMAL, CaptureSon, Mode},
    source::{Capture, element},
    touches::{Ecoute, simuler},
};
use anyhow::{Context, Result, anyhow, bail};
use std::{
    cell::OnceCell,
    fs::File,
    io::Write,
    process::Command,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU32, AtomicU64, Ordering::Relaxed},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use tokio::runtime::Runtime;
use windows::Win32::Media::MediaFoundation::MFVideoFormat_NV12;

const REGLAGES: Reglages =
    Reglages { largeur: 1920, hauteur: 1080, images_par_seconde: 60, debit: 8_000_000 };
const DEBIT_REDUIT: u32 = 3_000_000;

/// Une étape plus longue est bloquée dans un pilote.
const LIMITE_S: u64 = 60;
static ETAPE: AtomicU32 = AtomicU32::new(0);
static SECONDES: AtomicU64 = AtomicU64::new(0);

struct Machine {
    cartes: Vec<Carte>,
    ecrans: Vec<Ecran>,
    gpu: OnceCell<Gpu>,
}

impl Machine {
    /// Appareil sur la carte de l'écran principal, créé une seule fois.
    fn gpu(&self) -> Result<&Gpu> {
        if self.gpu.get().is_none() {
            let numero = self.ecrans.first().map_or(0, |e| e.carte);
            let carte = self.cartes.get(numero).context("aucune carte graphique")?;
            let _ = self.gpu.set(Gpu::nouveau(carte)?);
        }
        self.gpu.get().context("aucune carte graphique")
    }
}

type Etape<'a> = (&'static str, Box<dyn Fn() -> Result<String> + 'a>);

pub fn lancer(depuis: u32, salon: Option<(&str, String)>) -> Result<()> {
    surveiller();
    // Commun à toutes les étapes. Un échec ici est noté par l'étape 2 ou 4.
    let cartes = cartes();
    let liste_ecrans = cartes.as_ref().map_err(|e| anyhow!("{e:#}")).and_then(|c| ecrans(c));
    let erreur_cartes = cartes.as_ref().err().map(|e| format!("{e:#}"));
    let erreur_ecrans = liste_ecrans.as_ref().err().map(|e| format!("{e:#}"));
    let media_foundation = demarrer_media_foundation().err().map(|e| format!("{e:#}"));
    let machine = Machine {
        cartes: cartes.unwrap_or_default(),
        ecrans: liste_ecrans.unwrap_or_default(),
        gpu: OnceCell::new(),
    };
    let m = &machine;

    let mut etapes: Vec<Etape> = vec![
        ("Version de Windows", Box::new(systeme)),
        (
            "Cartes graphiques et écrans",
            Box::new(|| match erreur_cartes.as_ref().or(erreur_ecrans.as_ref()) {
                Some(e) => bail!("{e}"),
                None => materiel(m),
            }),
        ),
        ("Appareil Direct3D 11", Box::new(|| Ok(format!("créé sur {}", m.gpu()?.nom)))),
        (
            "Encodeurs H.264 matériels",
            Box::new(|| match &media_foundation {
                Some(e) => bail!("{e}"),
                None => encodeurs(m),
            }),
        ),
        ("Conversion NV12 et couleurs", Box::new(|| conversion(m))),
        ("Encodage d'une image synthétique, chaque carte", Box::new(|| encodage(m))),
        ("Capture de l'écran principal", Box::new(|| capture(m))),
        ("Capture et encodage, 10 s", Box::new(|| complet(m))),
        ("Son par application", Box::new(sons)),
        ("Raccourci global", Box::new(raccourci)),
    ];
    if let Some((url, jeton)) = &salon {
        etapes.push(("Publication dans le salon, 10 s", Box::new(move || publier(m, url, jeton))));
    } else {
        note!("Publication non essayée : il manque --url ou le jeton dans ONDCORD_JETON");
    }

    let total = etapes.len();
    let mut resultats = vec![];
    for (i, (nom, essai)) in etapes.iter().enumerate() {
        let numero = i as u32 + 1;
        if numero < depuis {
            continue;
        }
        note!("");
        note!("=== Étape {numero}/{total} : {nom}, début");
        SECONDES.store(0, Relaxed);
        ETAPE.store(numero, Relaxed);
        let resultat = essai();
        ETAPE.store(0, Relaxed);
        let texte = match &resultat {
            Ok(detail) => format!("RÉUSSI  {numero:2}. {nom} : {detail}"),
            Err(e) => format!("RATÉ    {numero:2}. {nom} : {e:#}"),
        };
        note!("{texte}");
        resultats.push(texte);
    }
    note!("");
    note!("=== Résumé ===");
    for r in &resultats {
        note!("{r}");
    }
    note!("Le journal est complet : c'est le fichier à renvoyer.");
    Ok(())
}

fn surveiller() {
    thread::spawn(|| {
        loop {
            thread::sleep(Duration::from_secs(1));
            let etape = ETAPE.load(Relaxed);
            if etape != 0 && SECONDES.fetch_add(1, Relaxed) >= LIMITE_S {
                note!("BLOQUÉ  étape {etape} : aucune fin après {LIMITE_S} s, arrêt du programme");
                note!("Relancer avec : diagnostic --depuis {}", etape + 1);
                std::process::exit(3);
            }
        }
    });
}

fn systeme() -> Result<String> {
    let (version, build) = version_windows();
    let coeurs = thread::available_parallelism().map_or(0, |n| n.get());
    let detail = format!("Windows {version}, build {build}, {coeurs} fils de calcul");
    if build < BUILD_MINIMAL {
        bail!("{detail}. Le son par application demande le build {BUILD_MINIMAL}");
    }
    let nom = if build >= 22_000 { "Windows 11" } else { "avant Windows 11" };
    Ok(format!("{detail} ({nom})"))
}

fn materiel(m: &Machine) -> Result<String> {
    decrire_cartes(&m.cartes);
    decrire_ecrans(&m.ecrans);
    if m.ecrans.is_empty() {
        bail!("aucun écran actif");
    }
    Ok(format!("{} cartes, {} écrans", m.cartes.len(), m.ecrans.len()))
}

fn encodeurs(m: &Machine) -> Result<String> {
    let mut trouves = 0;
    for c in m.cartes.iter().filter(|c| !c.logicielle) {
        let liste = lister(Some(c.luid))?;
        trouves += liste.len();
        for (_, nom) in &liste {
            note!("{} : {nom}", c.nom);
        }
        if liste.is_empty() {
            note!("{} : aucun encodeur", c.nom);
        }
    }
    let tous = lister(None)?;
    for (_, nom) in &tous {
        note!("Sans filtre de carte : {nom}");
    }
    if trouves + tous.len() == 0 {
        bail!("aucun encodeur H.264 matériel sur ce PC");
    }
    Ok(format!("{trouves} rattachés à une carte, {} au total", tous.len()))
}

fn conversion(m: &Machine) -> Result<String> {
    let gpu = m.gpu()?;
    let gestionnaire = gpu.gestionnaire()?;
    let format = type_video(&MFVideoFormat_NV12, &REGLAGES)?;
    let mut convertisseur = Convertisseur::nouveau(gpu, &gestionnaire, &format, (1920, 1080), 60)?;
    let (envoi, reception) = mpsc::channel();
    let source = Source::synthese(gpu, 60, envoi, Arc::default())?;
    let image = match reception.recv_timeout(Duration::from_secs(5)) {
        Ok(Message::Image(image)) => image,
        _ => bail!("la source synthétique n'a pas rendu d'image"),
    };
    let echantillon = convertisseur.convertir(&image)?.context("aucune texture libre")?;
    let points = relire(gpu, &echantillon, &[(100, 100), (600, 337)])?;
    drop(source);
    // Valeurs de la norme BT.709 en plage réduite.
    for (nom, attendu, lu) in
        [("gris", [126, 128, 128], points.first()), ("rouge", [63, 102, 240], points.get(1))]
    {
        let lu = lu.context("lecture incomplète")?;
        note!("{nom} : YUV {lu:?}, attendu {attendu:?}");
        if lu.iter().zip(attendu).any(|(a, b): (&u8, u8)| a.abs_diff(b) > 6) {
            bail!("couleur fausse, {nom} : YUV {lu:?} au lieu de {attendu:?}");
        }
    }
    Ok("couleurs justes à 6 près".into())
}

#[derive(Default)]
struct Vu {
    images: u32,
    sans_en_tete: bool,
    b_frame: bool,
    profil: Option<(u8, u8)>,
    cle_apres: Option<Duration>,
    octets: [usize; 2],
}

/// Demande une image clé à 3 s et un débit réduit à 5 s, puis regarde ce qui arrive.
struct Controle {
    debut: Option<Instant>,
    vu: Arc<Mutex<Vu>>,
    fichier: File,
    cle: bool,
    debit: bool,
}

const CLE: Duration = Duration::from_secs(3);
const CHANGEMENT: Duration = Duration::from_secs(5);
const DUREE: Duration = Duration::from_secs(8);

impl Controle {
    fn temps(&self) -> Duration {
        self.debut.map_or(Duration::ZERO, |d| d.elapsed())
    }
}

impl Sortie for Controle {
    fn recevoir(&mut self, image: &ImageH264) -> Result<()> {
        self.debut.get_or_insert_with(Instant::now);
        let temps = self.temps();
        let mut vu = self.vu.lock().unwrap_or_else(PoisonError::into_inner);
        vu.images += 1;
        vu.b_frame |= image.analyse.b_frame;
        vu.profil = vu.profil.or(image.analyse.sps);
        if image.analyse.cle {
            vu.sans_en_tete |= image.analyse.sps.is_none() || !image.analyse.pps;
            if temps >= CLE && vu.cle_apres.is_none() {
                vu.cle_apres = Some(temps - CLE);
            }
        }
        // Mesures loin des changements, le temps que l'encodeur suive.
        let phases = [(2.0, 5.0), (6.0, 8.0)];
        for (total, (de, a)) in vu.octets.iter_mut().zip(phases) {
            if (de..a).contains(&temps.as_secs_f64()) {
                *total += image.donnees.len();
            }
        }
        self.fichier.write_all(&image.donnees)?;
        Ok(())
    }

    fn cle_demandee(&mut self) -> bool {
        if self.cle || self.temps() < CLE {
            return false;
        }
        self.cle = true;
        true
    }

    fn debit_demande(&mut self) -> Option<u64> {
        if self.debit || self.temps() < CHANGEMENT {
            return None;
        }
        self.debit = true;
        Some(DEBIT_REDUIT.into())
    }
}

fn encodage(m: &Machine) -> Result<String> {
    let mut bilans = vec![];
    let mut reussie = false;
    for (i, carte) in m.cartes.iter().enumerate().filter(|(_, c)| !c.logicielle) {
        note!("--- {} ---", carte.nom);
        let essai = Gpu::nouveau(carte).and_then(|gpu| encoder_synthese(&gpu, i));
        reussie |= essai.is_ok();
        let bilan = match essai {
            Ok(b) => format!("{} : {b}", carte.nom),
            Err(e) => format!("{} : RATÉ, {e:#}", carte.nom),
        };
        note!("{bilan}");
        bilans.push(bilan);
    }
    if bilans.is_empty() {
        bail!("aucune carte graphique");
    }
    if !reussie {
        bail!("{}", bilans.join(" ; "));
    }
    Ok(bilans.join(" ; "))
}

fn encoder_synthese(gpu: &Gpu, numero: usize) -> Result<String> {
    let vu = Arc::new(Mutex::new(Vu::default()));
    let fichier = File::create_new(format!("synthese-carte{numero}.h264"))
        .context("création de la mire impossible, utiliser un dossier vide")?;
    let controle = Controle { debut: None, vu: vu.clone(), fichier, cle: false, debit: false };
    let mesures = Arc::new(Mesures::default());
    let chaine = Chaine::lancer(gpu, REGLAGES, vec![Box::new(controle)], mesures.clone())?;
    let source = Source::synthese(gpu, 60, chaine.envoi(), mesures.clone())?;
    Runtime::new()?.block_on(suivre(&mesures, Some(DUREE), || chaine.finie()));
    drop(source);
    chaine.terminer()?;

    let vu = vu.lock().unwrap_or_else(PoisonError::into_inner);
    let debits = [vu.octets[0] as f64 * 8.0 / 3e6, vu.octets[1] as f64 * 8.0 / 2e6];
    let cle = vu.cle_apres.map_or("jamais".into(), |d| format!("en {} ms", d.as_millis()));
    let detail = format!(
        "{:.1} images par seconde, profil et niveau {:?}, image clé demandée reçue {cle}, débit \
         {:.1} puis {:.1} Mb/s (visés 8 puis 3)",
        f64::from(vu.images) / DUREE.as_secs_f64(),
        vu.profil,
        debits[0],
        debits[1]
    );
    let mut defauts = vec![];
    if f64::from(vu.images) < 57.0 * DUREE.as_secs_f64() {
        defauts.push("moins de 57 images par seconde");
    }
    if vu.sans_en_tete {
        defauts.push("image clé sans SPS ou PPS");
    }
    if vu.b_frame {
        defauts.push("B-frames présentes");
    }
    if vu.cle_apres.is_none_or(|d| d > Duration::from_millis(500)) {
        defauts.push("image clé sur demande ignorée");
    }
    if debits[1] > 4.5 {
        defauts.push("changement de débit ignoré");
    }
    if !defauts.is_empty() {
        bail!("{}. {detail}", defauts.join(", "));
    }
    Ok(detail)
}

/// Fait bouger la console pendant `duree` : sans mouvement, Windows ne capture rien.
fn animer(duree: Duration) {
    let debut = Instant::now();
    let mut sortie = std::io::stdout();
    while debut.elapsed() < duree {
        let place = (debut.elapsed().as_millis() / 16 % 60) as usize;
        let _ = write!(sortie, "\r{:place$}O{:reste$}", "", "", reste = 60 - place);
        let _ = sortie.flush();
        thread::sleep(Duration::from_millis(8));
    }
    let _ = write!(sortie, "\r{:62}\r", "");
}

fn capture(m: &Machine) -> Result<String> {
    let gpu = m.gpu()?;
    let (element, _) = element(crate::calcul::Choix::Ecran(0), &m.ecrans)?;
    let mesures = Arc::new(Mesures::default());
    let (envoi, reception) = mpsc::channel();
    let capture = Capture::demarrer(gpu, element, 60, envoi, mesures.clone())?;
    let compte = thread::spawn(move || {
        let (mut taille, mut instants) = (None, vec![]);
        while let Ok(message) = reception.recv() {
            if let Message::Image(image) = message {
                taille.get_or_insert((image.largeur, image.hauteur));
                instants.push(image.instant);
            }
        }
        (taille, instants)
    });
    animer(Duration::from_secs(5));
    drop(capture);
    let (taille, instants) = compte.join().map_err(|_| anyhow!("fil de comptage arrêté"))?;
    let Some((largeur, hauteur)) = taille else { bail!("aucune image en 5 s") };
    if instants.windows(2).any(|i| i[1] < i[0]) {
        bail!("les images n'arrivent pas dans l'ordre");
    }
    Ok(format!("{} images de {largeur} x {hauteur} en 5 s", instants.len()))
}

fn complet(m: &Machine) -> Result<String> {
    let gpu = m.gpu()?;
    let (element, _) = element(crate::calcul::Choix::Ecran(0), &m.ecrans)?;
    let mesures = Arc::new(Mesures::default());
    // Pas de fichier : il montrerait l'écran d'Alexis.
    let chaine = Chaine::lancer(gpu, REGLAGES, vec![], mesures.clone())?;
    let capture = Capture::demarrer(gpu, element, 60, chaine.envoi(), mesures.clone())?;
    let duree = Duration::from_secs(10);
    let animation = thread::spawn(move || animer(duree));
    Runtime::new()?.block_on(suivre(&mesures, Some(duree), || chaine.finie()));
    let _ = animation.join();
    drop(capture);
    chaine.terminer()?;
    let (encodees, perdues) = (mesures.encodees.load(Relaxed), mesures.perdues.load(Relaxed));
    if encodees == 0 {
        bail!("aucune image encodée");
    }
    Ok(format!("{encodees} images encodées, {perdues} perdues"))
}

const NOTRE_TON: f32 = 1000.0;
const AUTRE_TON: f32 = 440.0;

/// Ce programme joue 1000 Hz, un second programme joue 440 Hz. Chaque mode doit en laisser passer un
/// seul.
fn sons() -> Result<String> {
    let mut autre = Command::new(std::env::current_exe()?)
        .args(["ton", "--frequence", "440", "--duree", "12"])
        .spawn()
        .context("lancement du second programme")?;
    let notre = thread::spawn(|| son::jouer(NOTRE_TON, 0.05, Duration::from_secs(12)));
    thread::sleep(Duration::from_secs(1));
    let ecoutes = [
        ("sans l'autre programme", Mode::Sauf(autre.id())),
        ("l'autre programme seul", Mode::Seulement(autre.id())),
        // Notre arbre de processus contient l'autre programme : silence attendu.
        ("sans OndCord", Mode::Sauf(std::process::id())),
    ];
    let mesures: Vec<_> =
        ecoutes.iter().map(|(nom, mode)| ecouter(*mode).with_context(|| *nom)).collect();
    let _ = autre.kill();
    let _ = autre.wait();
    let joue = notre.join().map_err(|_| anyhow!("fil de lecture arrêté"))?;
    let niveaux = mesures.into_iter().collect::<Result<Vec<_>>>()?;
    for ((nom, _), (n, a)) in ecoutes.iter().zip(&niveaux) {
        note!("{nom} : notre son {:.2} %, l'autre {:.2} %", n * 100.0, a * 100.0);
    }
    joue.context("lecture du son de test")?;
    let (present, absent) = (|v: f32| v > 0.005, |v: f32| v < 0.001);
    let justes = [
        present(niveaux[0].0) && absent(niveaux[0].1),
        absent(niveaux[1].0) && present(niveaux[1].1),
        absent(niveaux[2].0) && absent(niveaux[2].1),
    ];
    for ((nom, _), juste) in ecoutes.iter().zip(justes) {
        if !juste {
            bail!("« {nom} » ne donne pas le bon mélange (son du PC coupé ?)");
        }
    }
    Ok("les deux modes séparent bien les programmes".into())
}

/// Niveaux de notre son et de l'autre, de 0 à 1.
fn ecouter(mode: Mode) -> Result<(f32, f32)> {
    let (mut envoi, mut reception) = rtrb::RingBuffer::<son::Bloc>::new(400);
    let capture = CaptureSon::demarrer(mode, move |bloc| {
        let _ = envoi.push(*bloc);
    })?;
    thread::sleep(Duration::from_millis(2500));
    drop(capture);
    let gauche: Vec<f32> = std::iter::from_fn(|| reception.pop().ok())
        .flat_map(|b| b.into_iter().step_by(2))
        .map(|v| f32::from(v) / 32_768.0)
        .collect();
    note!("{mode:?} : {:.2} s de son reçues", gauche.len() as f32 / 48_000.0);
    if gauche.len() < 48_000 {
        bail!("moins d'une seconde de son reçue en 2,5 s");
    }
    // La dernière seconde, loin du démarrage.
    let fin = &gauche[gauche.len() - 48_000..];
    Ok((amplitude(fin, NOTRE_TON, 48_000.0), amplitude(fin, AUTRE_TON, 48_000.0)))
}

fn raccourci() -> Result<String> {
    /// F24 n'existe sur presque aucun clavier.
    const F24: u16 = 0x87;
    let ecoute = Ecoute::nouvelle()?;
    let envoi = thread::spawn(|| {
        thread::sleep(Duration::from_millis(300));
        simuler(F24)
    });
    let mut recus = vec![];
    ecoute.ecouter(F24, Duration::from_secs(1), |appuyee| recus.push(appuyee));
    envoi.join().map_err(|_| anyhow!("fil d'envoi arrêté"))??;
    if recus != [true, false] {
        bail!("reçu {recus:?} au lieu d'un appui puis un relâchement");
    }
    Ok("appui et relâchement reçus".into())
}

fn publier(m: &Machine, url: &str, jeton: &str) -> Result<String> {
    let gpu = m.gpu()?;
    let execution = Runtime::new()?;
    let mesures = Arc::new(Mesures::default());
    let publication = execution.block_on(Publication::ouvrir(url, jeton, REGLAGES, true))?;
    let essai = diffuser(gpu, &publication, &execution, &mesures);
    // Même après un échec : le SDK panique si la connexion est abandonnée.
    execution.block_on(publication.fermer());
    essai?;
    Ok(format!(
        "{} images encodées, {} blocs de son captés",
        mesures.encodees.load(Relaxed),
        mesures.son.load(Relaxed)
    ))
}

fn diffuser(
    gpu: &Gpu,
    publication: &Publication,
    execution: &Runtime,
    mesures: &Arc<Mesures>,
) -> Result<()> {
    let sorties: Vec<Box<dyn Sortie>> = vec![Box::new(publication.sortie())];
    let chaine = Chaine::lancer(gpu, REGLAGES, sorties, mesures.clone())?;
    let source = Source::synthese(gpu, 60, chaine.envoi(), mesures.clone())?;
    let sortie = publication.son().context("piste de son absente")?;
    let son = publier_son(Mode::Sauf(std::process::id()), sortie, mesures, execution)?;
    execution.block_on(suivre(mesures, Some(Duration::from_secs(10)), || {
        chaine.finie() || publication.coupee()
    }));
    let coupee = publication.coupee();
    drop(son);
    drop(source);
    chaine.terminer()?;
    if coupee {
        bail!("le salon a coupé la connexion");
    }
    if mesures.encodees.load(Relaxed) == 0 || mesures.son.load(Relaxed) == 0 {
        bail!("aucune image ou aucun bloc de son produit");
    }
    Ok(())
}
