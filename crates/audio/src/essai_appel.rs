//! De vrais appels entre deux [`Appel`], à lancer par `essai-appel.sh` : PipeWire privé, LiveKit
//! jetable.
#![cfg(target_os = "linux")]

use crate::chaine::{CADENCE, LecteurVoix, file, maintenant};
use crate::essais::{dbfs, ecrire_wav, musique, voix};
use crate::natif::{self, Flux, Role};
use crate::*;
use livekit::options::{AudioEncoding, TrackPublishOptions};
use livekit::prelude::*;
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::{AudioSourceOptions, native::NativeAudioSource};
use livekit_token::{AccessToken, VideoGrants};
use protocole::Secret;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Une commande arrêtée avec cette valeur.
struct Programme(Child);

impl Drop for Programme {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn commande(programme: &str, arguments: &[&str]) {
    let etat = Command::new(programme).args(arguments).stdout(Stdio::null()).status();
    assert!(etat.expect(programme).success(), "{programme} {arguments:?}");
}

fn dormir(secondes: f32) {
    std::thread::sleep(Duration::from_secs_f32(secondes));
}

fn sortie_fictive(nom: &str, priorite: u32) {
    let proprietes = format!(
        "{{ factory.name = support.null-audio-sink, node.name = {nom}, media.class = Audio/Sink, \
         object.linger = true, audio.position = [ FL FR ], priority.session = {priorite}, \
         monitor.channel-volumes = true }}"
    );
    commande("pw-cli", &["create-node", "adapter", &proprietes]);
}

/// Ce qu'on joue vers `<nom>-bouche` sort du micro `<nom>-micro`.
fn micro_fictif(nom: &str, priorite: u32) -> Programme {
    let bouche = format!("node.name={nom}-bouche media.class=Audio/Sink priority.session=1");
    let micro =
        format!("node.name={nom}-micro media.class=Audio/Source priority.session={priorite}");
    let programme = Command::new("pw-loopback")
        .args(["-c", "2", "-i", &bouche, "-o", &micro])
        .stdout(Stdio::null())
        .spawn();
    let programme = Programme(programme.expect("pw-loopback"));
    dormir(0.5);
    programme
}

/// Joue un signal mono, une fois, vers une sortie.
fn parler(cible: &str, signal: Vec<f32>) -> Flux {
    let mut lu = 0;
    let role = Role::Sortie(Box::new(move |trames, _| {
        for trame in trames.as_chunks_mut::<2>().0 {
            trame.fill(signal.get(lu).copied().unwrap_or(0.0));
            lu += 1;
        }
    }));
    natif::ouvrir(role, Some(cible.into())).expect("sortie fictive")
}

/// Enregistre ce que joue une sortie.
struct Oreille {
    _flux: Flux,
    /// Instant du dernier échantillon, puis le son.
    recu: Arc<Mutex<(i64, Vec<f32>)>>,
}

impl Oreille {
    fn new(cible: &str) -> Self {
        Self::canal(cible, 0)
    }

    fn canal(cible: &str, canal: usize) -> Self {
        let recu = Arc::new(Mutex::new((0, Vec::new())));
        let role = Role::Reference(Box::new({
            let recu = recu.clone();
            move |trames, ns| {
                let mut recu = recu.lock().unwrap();
                recu.0 = ns;
                recu.1.extend(trames.as_chunks::<2>().0.iter().map(|t| t[canal]));
            }
        }));
        Self { _flux: natif::ouvrir(role, Some(cible.into())).expect("oreille"), recu }
    }

    /// Niveau des `secondes` à venir, en dBFS.
    fn niveau(&self, secondes: f32) -> f32 {
        let avant = self.recu.lock().unwrap().1.len();
        dormir(secondes);
        let recu = self.recu.lock().unwrap();
        // Rien ne joue : la sortie dort et ne livre rien.
        if recu.1.len() == avant { -120.0 } else { dbfs(&recu.1[avant..]) }
    }

    /// Instant du premier échantillon au-dessus de -34 dBFS depuis `depuis`, en ns.
    fn attaque(&self, depuis: i64) -> Option<i64> {
        let recu = self.recu.lock().unwrap();
        let instant = |k: usize| recu.0 - ((recu.1.len() - k) as f64 / CADENCE as f64 * 1e9) as i64;
        (0..recu.1.len()).find(|k| instant(*k) > depuis && recu.1[*k].abs() > 0.02).map(instant)
    }

    fn ecrire(&self, nom: &str) {
        ecrire_wav(nom, &self.recu.lock().unwrap().1);
    }
}

fn jeton(identite: &str, salon: &str) -> AccesVocal {
    let droits = VideoGrants { room_join: true, room: salon.into(), ..Default::default() };
    let jeton = AccessToken::with_api_key("essai", "secret-d-essai-sans-valeur-0123456789")
        .with_identity(identite)
        .with_grants(droits)
        .with_ttl(Duration::from_secs(600))
        .to_jwt()
        .unwrap();
    AccesVocal { url: "ws://127.0.0.1:17880".into(), jeton: Secret(jeton) }
}

fn reglages(nom: &str) -> ReglagesAudio {
    ReglagesAudio {
        micro: Some(format!("{nom}-micro")),
        sortie: Some(format!("{nom}-sortie")),
        ..Default::default()
    }
}

/// Attend un signal en notant les autres.
fn attendre(signaux: &mut UnboundedReceiver<Signal>, secondes: u64, voulu: fn(&Signal) -> bool) {
    let depart = Instant::now();
    loop {
        match signaux.try_recv() {
            Ok(signal) => {
                println!("    {:?} après {:.1} s", signal, depart.elapsed().as_secs_f32());
                if voulu(&signal) {
                    return;
                }
            }
            Err(_) => {
                assert!(depart.elapsed().as_secs() < secondes, "signal attendu jamais reçu");
                dormir(0.02);
            }
        }
    }
}

/// Le moteur tokio de `video`. Il vit autant que le salon : le SDK y négocie encore après le retrait
/// d'une piste, et une négociation interrompue bloque toutes les suivantes.
fn moteur() -> &'static tokio::runtime::Runtime {
    static MOTEUR: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    MOTEUR.get_or_init(|| {
        let mut moteur = tokio::runtime::Builder::new_multi_thread();
        moteur.worker_threads(1).enable_all().build().unwrap()
    })
}

/// Le son d'un partage, publié comme le fera `video`. Le lâcher retire la piste.
struct Partage {
    salon: Arc<Room>,
    envoi: tokio::task::JoinHandle<()>,
    piste: TrackSid,
}

impl Partage {
    fn new(appel: &Appel, gauche: Vec<f32>, droite: Vec<f32>) -> Self {
        let salon = appel.salon().expect("connecté");
        let source = NativeAudioSource::new(AudioSourceOptions::default(), 48_000, 2, 0);
        let piste =
            LocalAudioTrack::create_audio_track("son", RtcAudioSource::Native(source.clone()));
        let options = TrackPublishOptions {
            source: TrackSource::ScreenshareAudio,
            audio_encoding: Some(AudioEncoding { max_bitrate: 128_000 }),
            dtx: false,
            red: false,
            ..Default::default()
        };
        let publication = moteur()
            .block_on(salon.local_participant().publish_track(LocalTrack::Audio(piste), options))
            .unwrap();
        let envoi = moteur().spawn(async move {
            let mut rythme = tokio::time::interval(Duration::from_millis(10));
            for (gauche, droite) in gauche.as_chunks::<480>().0.iter().zip(droite.chunks(480)) {
                rythme.tick().await;
                let paires = gauche.iter().zip(droite).flat_map(|(g, d)| [*g, *d]);
                let trame = AudioFrame {
                    data: paires.map(chaine::vers_i16).collect::<Vec<_>>().into(),
                    sample_rate: 48_000,
                    num_channels: 2,
                    samples_per_channel: 480,
                };
                let _ = source.capture_frame(&trame).await;
            }
        });
        Self { salon, envoi, piste: publication.sid() }
    }
}

impl Drop for Partage {
    fn drop(&mut self) {
        self.envoi.abort();
        let retrait = self.salon.local_participant();
        let _ = moteur().block_on(retrait.unpublish_track(&self.piste));
    }
}

fn verifier_isolement() {
    let isole = std::env::var("XDG_RUNTIME_DIR").is_ok_and(|d| d.ends_with("-ondcord-bac"));
    assert!(isole, "à lancer par essai-appel.sh");
    let appareils = peripheriques().unwrap();
    assert_eq!(appareils, Peripheriques::default(), "un vrai appareil est visible");
}

#[test]
#[ignore = "demande essai-appel.sh"]
fn appel_a_deux() {
    verifier_isolement();
    for (rang, nom) in ["a", "b", "secours"].iter().enumerate() {
        sortie_fictive(&format!("{nom}-sortie"), 1000 + rang as u32);
    }
    let micro_a = micro_fictif("a", 1000);
    let _micro_b = micro_fictif("b", 1001);
    let appareils = peripheriques().unwrap();
    println!("périphériques : {appareils:?}");
    assert!(appareils.micros.iter().any(|m| m.id == "b-micro" && m.par_defaut));

    let depart = Instant::now();
    let (mut a, mut signaux_a) = Appel::rejoindre(jeton("1", "essai"), reglages("a"));
    let (mut b, mut signaux_b) = Appel::rejoindre(jeton("2", "essai"), reglages("b"));
    println!("rejoindre rend la main en {:?}", depart.elapsed() / 2);
    attendre(&mut signaux_a, 10, |s| *s == Signal::Connecte);
    attendre(&mut signaux_b, 10, |s| *s == Signal::Connecte);
    let (chez_a, chez_b) = (Oreille::new("a-sortie"), Oreille::new("b-sortie"));
    let bouche_a = Oreille::new("a-bouche");
    dormir(2.0);

    println!("1. A parle, B l'entend");
    let depuis = maintenant();
    let parole = parler("a-bouche", voix(5, 130.0, 90.0, -8.0));
    let normal = chez_b.niveau(6.0);
    let micro = a.niveaux_micro();
    println!("    chez B {normal:.0} dBFS, chez A {:.0}, {micro:?}", chez_a.niveau(0.5));
    assert!(normal > -35.0 && micro.capte > 0.2 && micro.envoye > 0.2);
    let retard = chez_b.attaque(depuis).unwrap() - bouche_a.attaque(depuis).unwrap();
    println!("    bouche de A aux enceintes de B : {} ms", retard / 1_000_000);

    println!("2. micro coupé");
    a.couper_micro(true);
    dormir(1.0);
    a.niveaux_micro();
    let coupe = chez_b.niveau(3.0);
    println!("    chez B {coupe:.0} dBFS, {:?}", a.niveaux_micro());
    assert!(coupe < -80.0 && a.niveaux_micro().envoye == 0.0 && b.niveau_personne(1) < 0.01);
    a.couper_micro(false);

    println!("3. sourdine");
    b.sourdine(true);
    dormir(1.0);
    let sourd = chez_b.niveau(3.0);
    let vu = (0..100)
        .map(|_| {
            dormir(0.01);
            b.niveau_personne(1)
        })
        .fold(0.0, f32::max);
    println!("    chez B {sourd:.0} dBFS, niveau de A affiché {vu:.2}");
    assert!(sourd < -80.0 && vu > 0.1);
    b.sourdine(false);

    println!("4. volume de A chez B : 25 %, puis 0");
    dormir(0.5);
    let avant = chez_b.niveau(6.0);
    b.volume(Canal::Personne(1), 0.25);
    dormir(0.5);
    let quart = chez_b.niveau(6.0);
    b.volume(Canal::Personne(1), 0.0);
    dormir(0.5);
    let zero = chez_b.niveau(1.0);
    println!("    {avant:.0}, {quart:.0}, {zero:.0} dBFS");
    assert!((avant - quart - 12.0).abs() < 4.0 && zero < -80.0);

    println!("5. son local chez B, sans voix");
    let corne: Arc<[f32]> = voix(9, 300.0, 1.5, -6.0).into();
    b.jouer_son(corne.clone());
    let son = chez_b.niveau(1.5);
    dormir(0.5);
    println!("    chez B {son:.0} dBFS, puis {:.0}", chez_b.niveau(0.5));
    assert!(son > -40.0);
    b.volume(Canal::Personne(1), 1.0);

    println!("6. touche pour parler");
    let mut touche = reglages("a");
    touche.ouverture = OuvertureMicro::Touche;
    a.regler(touche).unwrap();
    dormir(1.0);
    let relachee = chez_b.niveau(2.0);
    a.touche_parler(true);
    dormir(0.5);
    let appuyee = chez_b.niveau(3.0);
    println!("    relâchée {relachee:.0}, appuyée {appuyee:.0} dBFS");
    assert!(relachee < -80.0 && appuyee > -40.0);

    println!("7. réglages à chaud : enceintes, bruit fort, puis autre sortie");
    let mut autres = reglages("b");
    (autres.profil, autres.bruit) = (ProfilEcoute::Enceintes, ReductionBruit::Forte);
    b.regler(autres.clone()).unwrap();
    let pendant = chez_b.niveau(4.0);
    autres.sortie = Some("secours-sortie".into());
    b.regler(autres).unwrap();
    dormir(1.0);
    let secours = Oreille::new("secours-sortie");
    let ailleurs = secours.niveau(4.0);
    println!("    même sortie {pendant:.0}, autre sortie {ailleurs:.0} dBFS");
    assert!(pendant > -40.0 && ailleurs > -40.0);
    b.regler(reglages("b")).unwrap();
    dormir(1.0);

    println!("8. réseau coupé, puis rendu 5 s après l'alerte");
    drop(parole);
    let livekit = std::env::var("ONDCORD_LIVEKIT").unwrap();
    commande("docker", &["pause", &livekit]);
    attendre(&mut signaux_a, 60, |s| *s == Signal::Reconnexion);
    dormir(5.0);
    commande("docker", &["unpause", &livekit]);
    attendre(&mut signaux_a, 60, |s| *s == Signal::Connecte);
    attendre(&mut signaux_b, 60, |s| *s == Signal::Connecte);
    dormir(3.0);
    let depuis = maintenant();
    let _parole = parler("a-bouche", voix(6, 130.0, 120.0, -8.0));
    let revenu = chez_b.niveau(6.0);
    let retard = chez_b.attaque(depuis).unwrap() - bouche_a.attaque(depuis).unwrap();
    println!("    chez B {revenu:.0} dBFS, {} ms de retard", retard / 1_000_000);
    assert!(revenu > -40.0);

    println!("9. micro de A débranché, puis tous");
    drop(micro_a);
    let parole_b = parler("b-bouche", voix(7, 180.0, 60.0, -8.0));
    dormir(3.0);
    a.niveaux_micro();
    dormir(2.0);
    let repli = a.niveaux_micro();
    println!("    A prend le micro par défaut : {repli:?}");
    assert!(repli.capte > 0.1);
    drop(parole_b);
    drop(_micro_b);
    attendre(&mut signaux_a, 10, |s| matches!(s, Signal::SansMicro(_)));
    let micro_a = micro_fictif("a", 1000);
    attendre(&mut signaux_a, 10, |s| *s == Signal::Connecte);

    println!("10. sortie de B débranchée : repli sur celle par défaut");
    let _parole = parler("a-bouche", voix(8, 130.0, 60.0, -8.0));
    commande("pw-cli", &["destroy", "b-sortie"]);
    dormir(2.0);
    let repli = secours.niveau(4.0);
    println!("    sortie de secours {repli:.0} dBFS");
    assert!(repli > -40.0);
    chez_a.ecrire("chez-a");
    chez_b.ecrire("chez-b");
    bouche_a.ecrire("bouche-a");

    println!("11. A raccroche");
    let depart = Instant::now();
    drop(a);
    let lache = depart.elapsed();
    while !matches!(signaux_a.try_recv(), Err(e) if e.is_closed()) {
        dormir(0.01);
    }
    println!("    parti du salon et appareils rendus en {:?}", depart.elapsed());
    dormir(1.0);
    let restes = noeuds_ondcord();
    println!("    rendu en {lache:?}, flux encore ouverts pour B : {restes}");
    assert!(lache < Duration::from_millis(5));
    assert!(b.niveau_personne(1) == 0.0);
    drop(b);
    dormir(1.0);
    // Quatre oreilles et deux bouches de l'essai.
    assert_eq!(noeuds_ondcord(), 6);
    drop(micro_a);
}

/// Le son d'un partage ne vient que si on le regarde, en stéréo, à son volume.
#[test]
#[ignore = "demande essai-appel.sh"]
fn son_d_un_partage() {
    verifier_isolement();
    for nom in ["a", "b"] {
        sortie_fictive(&format!("{nom}-sortie"), 1000);
    }
    let _micros = (micro_fictif("a", 1000), micro_fictif("b", 1000));
    let (a, mut signaux_a) = Appel::rejoindre(jeton("1", "partage"), reglages("a"));
    let (mut b, mut signaux_b) = Appel::rejoindre(jeton("2", "partage"), reglages("b"));
    attendre(&mut signaux_a, 10, |s| *s == Signal::Connecte);
    attendre(&mut signaux_b, 10, |s| *s == Signal::Connecte);
    // Un exécuteur sans tokio, comme celui de l'interface.
    let salon = b.salon().expect("connecté");
    let suivi = std::thread::spawn({
        let mut evenements = salon.subscribe();
        move || {
            futures_executor::block_on(async {
                let mut vus = Vec::new();
                while let Some(evenement) = evenements.recv().await {
                    let nom = format!("{evenement:?}");
                    vus.push(nom.split([' ', '(', '{']).next().unwrap().to_owned());
                    if matches!(evenement, RoomEvent::Disconnected { .. }) {
                        break;
                    }
                }
                vus
            })
        }
    });
    let (gauche, droite) = (Oreille::new("b-sortie"), Oreille::canal("b-sortie", 1));
    let ecouter = |secondes: f32| {
        let gauche = gauche.niveau(secondes);
        let droite = droite.recu.lock().unwrap();
        let fin = droite.1.len().saturating_sub((secondes * CADENCE as f32) as usize);
        (gauche, dbfs(&droite.1[fin..]))
    };
    let son = || voix(5, 130.0, 120.0, -8.0);
    let partage = Partage::new(&a, son(), son().iter().map(|x| 0.25 * x).collect());
    let abonne = || {
        let personnes = salon.remote_participants();
        let pistes = personnes.values().flat_map(|p| p.track_publications().into_values());
        pistes.filter(|p| p.source() == TrackSource::ScreenshareAudio && p.is_subscribed()).count()
    };

    dormir(1.0);
    let (sans, _) = ecouter(3.0);
    println!("sans regarder : {sans:.0} dBFS, {} abonnement", abonne());
    assert!(sans < -80.0 && abonne() == 0);

    b.ecouter_partage(1, true);
    let demande = maintenant();
    dormir(1.0);
    let retard = gauche.attaque(demande).unwrap() - demande;
    let (normal, a_droite) = ecouter(6.0);
    println!("en regardant : {normal:.0} dBFS à gauche, {a_droite:.0} à droite");
    println!("    entendu {} ms après la demande", retard / 1_000_000);
    // Le SDK 0.15.0 publie en mono ; en stéréo avec le correctif d'outils/stereo.sh.
    let ecart = normal - a_droite;
    assert!(normal > -35.0 && (ecart.abs() < 1.5 || (ecart - 12.0).abs() < 1.5));

    // Le volume général et celui de ce partage se multiplient.
    b.volume(Canal::Partages, 0.5);
    b.volume(Canal::Partage(1), 0.5);
    dormir(0.5);
    let (quart, _) = ecouter(6.0);
    b.volume(Canal::Partages, 1.0);
    b.volume(Canal::Partage(1), 1.0);
    b.volume(Canal::Voix, 0.0);
    b.volume(Canal::Personne(1), 0.0);
    dormir(0.5);
    let (autres, _) = ecouter(6.0);
    b.sourdine(true);
    dormir(0.5);
    let (sourd, _) = ecouter(2.0);
    b.sourdine(false);
    println!("25 % : {quart:.0}, voix à zéro : {autres:.0}, sourdine : {sourd:.0} dBFS");
    assert!((normal - quart - 12.0).abs() < 4.0 && autres > -35.0 && sourd < -80.0);

    b.ecouter_partage(1, false);
    dormir(1.0);
    let (arrete, _) = ecouter(2.0);
    println!("arrêté : {arrete:.0} dBFS, {} abonnement", abonne());
    assert!(arrete < -80.0 && abonne() == 0);
    for tour in 0..12 {
        b.ecouter_partage(1, tour % 2 == 0);
    }
    dormir(1.0);
    assert_eq!(abonne(), 0);
    b.ecouter_partage(1, true);
    dormir(1.0);
    let (repris, _) = ecouter(4.0);
    println!("repris après douze bascules : {repris:.0} dBFS");
    assert!(repris > -35.0 && abonne() == 1);

    drop(partage);
    dormir(1.0);
    let (fini, _) = ecouter(2.0);
    let partage = Partage::new(&a, son(), son());
    dormir(1.0);
    let (nouveau, _) = ecouter(4.0);
    println!(
        "partage fini : {fini:.0}, partage suivant : {nouveau:.0} dBFS, {} abonnement",
        abonne()
    );
    assert!(fini < -80.0 && nouveau > -35.0);

    println!("reconnexion complète de B");
    moteur().block_on(salon.simulate_scenario(livekit::SimulateScenario::FullReconnect)).unwrap();
    attendre(&mut signaux_b, 30, |s| *s == Signal::Connecte);
    dormir(2.0);
    let (revenu, _) = ecouter(4.0);
    println!("    {revenu:.0} dBFS, {} abonnement", abonne());
    assert!(revenu > -35.0 && abonne() == 1);
    gauche.ecrire("partage-gauche");
    droite.ecrire("partage-droite");

    // Garder le salon ne retient pas l'appel.
    drop(b);
    while !matches!(signaux_b.try_recv(), Err(e) if e.is_closed()) {
        dormir(0.01);
    }
    let vus = suivi.join().unwrap();
    println!("vus par l'autre exécuteur : {vus:?}");
    for attendu in ["TrackPublished", "TrackSubscribed", "TrackUnsubscribed", "Disconnected"] {
        assert!(vus.iter().any(|v| v == attendu), "{attendu} manque");
    }
    drop((partage, a));
}

/// A porte un casque, parle, et partage la musique qu'il écoute. B doit entendre sa voix entière.
#[test]
#[ignore = "demande essai-appel.sh"]
fn voix_pendant_un_partage_avec_son() {
    verifier_isolement();
    for nom in ["a", "b"] {
        sortie_fictive(&format!("{nom}-sortie"), 1000);
    }
    let _micros = (micro_fictif("a", 1000), micro_fictif("b", 1000));
    let (a, mut signaux_a) = Appel::rejoindre(jeton("1", "voix"), reglages("a"));
    let (_b, mut signaux_b) = Appel::rejoindre(jeton("2", "voix"), reglages("b"));
    attendre(&mut signaux_a, 10, |s| *s == Signal::Connecte);
    attendre(&mut signaux_b, 10, |s| *s == Signal::Connecte);
    let (dit, entendu) = (Oreille::new("a-bouche"), Oreille::new("b-sortie"));
    dormir(1.0);
    let mesurer = |nom: &str| {
        let depuis = maintenant();
        let parole = parler("a-bouche", voix(5, 130.0, 20.0, -12.0));
        dormir(20.0);
        drop(parole);
        dormir(0.5);
        // Les deux enregistrements depuis le même instant, 20 secondes plus tôt.
        let extrait = |o: &Oreille| {
            let recu = o.recu.lock().unwrap();
            let fin = recu.1.len() - ((recu.0 - depuis) as f64 * CADENCE as f64 / 1e9) as usize;
            recu.1[fin..][..20 * CADENCE].to_vec()
        };
        let (dit, entendu) = (extrait(&dit), extrait(&entendu));
        // Blocs de 20 ms où la voix perd plus de 10 dB, au retard qui en perd le moins.
        let perdus = |retard: usize| {
            let parles = dit.chunks(960).take(18 * 50).enumerate().filter(|(_, b)| dbfs(b) > -40.0);
            let bilan = parles.map(|(n, bloc)| {
                dbfs(&entendu[n * 960 + retard * 240..][..960]) < dbfs(bloc) - 10.0
            });
            let bilan: Vec<bool> = bilan.collect();
            100.0 * bilan.iter().filter(|p| **p).count() as f32 / bilan.len() as f32
        };
        let hachee = (0..100).map(perdus).fold(100.0, f32::min);
        println!("{nom:<36} voix hachée {hachee:.0} % chez B");
        ecrire_wav(&format!("chez-b-{nom}"), &entendu);
        hachee
    };
    let seule = mesurer("voix seule");
    let son = || musique(12, 60.0, -3.0);
    let ecoute = parler("a-sortie", son());
    let avec_musique = mesurer("musique dans le casque");
    let _partage = Partage::new(&a, son(), son());
    let partagee = mesurer("musique dans le casque et partagée");
    drop(ecoute);
    assert!(seule < 5.0 && avec_musique < 5.0 && partagee < 5.0);
}

/// Le micro et la sortie sans appel, puis un son seul.
#[test]
#[ignore = "demande essai-appel.sh"]
fn essai_du_micro() {
    verifier_isolement();
    let absent = EssaiMicro::demarrer(ReglagesAudio::default()).err();
    assert_eq!(absent, Some(ErreurMedia::Introuvable));
    sortie_fictive("a-sortie", 1000);
    let _micro = micro_fictif("a", 1000);
    let chez_a = Oreille::new("a-sortie");
    let vides = noeuds_ondcord();

    let depart = Instant::now();
    // La touche n'existe pas ici : le micro s'ouvre quand même à la voix.
    let touche = ReglagesAudio { ouverture: OuvertureMicro::Touche, ..reglages("a") };
    let essai = EssaiMicro::demarrer(touche).unwrap();
    println!("démarré en {:?}", depart.elapsed());
    dormir(1.0);
    let parole = parler("a-bouche", voix(5, 130.0, 6.0, -8.0));
    essai.niveaux();
    dormir(6.0);
    let niveaux = essai.niveaux();
    let direct = chez_a.niveau(0.5);
    println!("{niveaux:?}, rien dans la sortie avant la réécoute : {direct:.0} dBFS");
    assert!(niveaux.capte > 0.2 && niveaux.envoye > 0.2 && direct < -80.0);
    let mut reecoutes = Vec::new();
    for tour in 0..2 {
        let demande = maintenant();
        essai.reecouter();
        dormir(1.0);
        // Un second clic ne double pas le son.
        essai.reecouter();
        let retard = chez_a.attaque(demande).unwrap() - demande;
        reecoutes.push(chez_a.niveau(3.0));
        dormir(1.0);
        let fini = chez_a.niveau(0.3);
        println!(
            "réécoute {} : {:.1} dBFS, {} ms après le clic, puis {fini:.0}",
            tour + 1,
            reecoutes[tour],
            retard / 1_000_000
        );
        assert!(reecoutes[tour] > -35.0 && fini < -80.0);
    }
    assert!((reecoutes[0] - reecoutes[1]).abs() < 0.5);
    drop(parole);

    let depart = Instant::now();
    drop(essai);
    let lache = depart.elapsed();
    while noeuds_ondcord() > vides {
        assert!(depart.elapsed().as_secs() < 3, "appareils jamais rendus");
        dormir(0.01);
    }
    println!("lâché en {lache:?}, appareils rendus en {:?}", depart.elapsed());
    assert!(lache < Duration::from_millis(5));

    let son: Arc<[f32]> = voix(9, 300.0, 1.0, -6.0).into();
    let demande = maintenant();
    jouer_hors_appel(Some("a-sortie".into()), son.clone(), 0.5).unwrap();
    println!("son lancé en {} ms", (maintenant() - demande) / 1_000_000);
    let niveau = chez_a.niveau(1.0);
    dormir(1.0);
    println!("son hors appel : {niveau:.0} dBFS, {} flux restant", noeuds_ondcord() - vides);
    assert!(niveau > -40.0 && noeuds_ondcord() == vides);
    assert_eq!(Arc::strong_count(&son), 1);
    chez_a.ecrire("essai-du-micro");
}

fn noeuds_ondcord() -> usize {
    let sortie = Command::new("pw-cli").args(["ls", "Node"]).output().unwrap().stdout;
    String::from_utf8_lossy(&sortie).matches("node.name = \"ondcord-audio-").count()
}

#[test]
#[ignore = "demande essai-appel.sh"]
fn refus_et_coupures() {
    verifier_isolement();
    let coupe = |s: &Signal| matches!(s, Signal::Coupe(_));
    println!("sans aucun appareil, jeton d'un autre serveur");
    let mut faux = jeton("1", "coupures");
    faux.jeton.0.push('x');
    let (_a, mut signaux) = Appel::rejoindre(faux, ReglagesAudio::default());
    attendre(&mut signaux, 20, coupe);
    println!("adresse sans serveur");
    let ailleurs = AccesVocal { url: "ws://127.0.0.1:17889".into(), ..jeton("1", "coupures") };
    let (_a, mut signaux) = Appel::rejoindre(ailleurs, ReglagesAudio::default());
    attendre(&mut signaux, 30, coupe);
    println!("la même personne rejoint deux fois, sans micro ni sortie");
    let (_a, mut signaux_a) = Appel::rejoindre(jeton("1", "coupures"), ReglagesAudio::default());
    attendre(&mut signaux_a, 10, |s| *s == Signal::Connecte);
    attendre(&mut signaux_a, 10, |s| matches!(s, Signal::SansMicro(_)));
    let (_b, mut signaux_b) = Appel::rejoindre(jeton("1", "coupures"), ReglagesAudio::default());
    attendre(&mut signaux_a, 10, coupe);
    attendre(&mut signaux_b, 10, |s| *s == Signal::Connecte);
    println!("raccroché pendant la connexion");
    drop(Appel::rejoindre(jeton("3", "coupures"), ReglagesAudio::default()));
    println!("serveur vocal arrêté pour de bon");
    commande("docker", &["stop", &std::env::var("ONDCORD_LIVEKIT").unwrap()]);
    attendre(&mut signaux_b, 120, coupe);
    dormir(2.0);
    assert_eq!(noeuds_ondcord(), 0);
}

/// PipeWire redémarre pendant l'appel : le son revient tout seul.
#[test]
#[ignore = "demande essai-appel.sh"]
fn pipewire_redemarre() {
    verifier_isolement();
    let appareils = || {
        sortie_fictive("a-sortie", 1000);
        (micro_fictif("a", 1000), parler("a-bouche", voix(5, 130.0, 60.0, -8.0)))
    };
    let _avant = appareils();
    let (a, mut signaux) = Appel::rejoindre(jeton("1", "panne"), reglages("a"));
    attendre(&mut signaux, 10, |s| *s == Signal::Connecte);
    dormir(2.0);
    assert!(a.niveaux_micro().capte > 0.1);
    commande("kill", &[&std::env::var("ONDCORD_PIPEWIRE").unwrap()]);
    attendre(&mut signaux, 10, |s| matches!(s, Signal::SansMicro(_)));
    let _pipewire = Programme(Command::new("pipewire").spawn().unwrap());
    dormir(1.0);
    let politique = Command::new("wireplumber").args(["--profile", "policy"]).spawn();
    let _politique = Programme(politique.unwrap());
    dormir(1.0);
    let _apres = appareils();
    attendre(&mut signaux, 10, |s| *s == Signal::Connecte);
    dormir(1.0);
    assert!(a.niveaux_micro().capte > 0.1);
}

/// CPU et mémoire d'un appel à cinq, chacun dans son processus. Les quatre autres parlent.
#[test]
#[ignore = "demande essai-appel.sh"]
fn cout() {
    if let Ok(identite) = std::env::var("ONDCORD_PAIR") {
        let (_a, _signaux) = Appel::rejoindre(jeton(&identite, "cout"), reglages("a"));
        return dormir(300.0);
    }
    verifier_isolement();
    for nom in ["a", "b"] {
        sortie_fictive(&format!("{nom}-sortie"), 1000);
    }
    let _micros = (micro_fictif("a", 1000), micro_fictif("b", 1000));
    let _parole = parler("a-bouche", voix(5, 130.0, 150.0, -20.0));
    let _pairs = ["1", "3", "4", "5"].map(|identite| {
        let pair = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "essai_appel::cout"])
            .env("ONDCORD_PAIR", identite)
            .stdout(Stdio::null())
            .spawn();
        Programme(pair.unwrap())
    });
    let depart = memoire();
    let (_b, mut signaux) = Appel::rejoindre(jeton("2", "cout"), reglages("b"));
    attendre(&mut signaux, 10, |s| *s == Signal::Connecte);
    for _ in 0..3 {
        dormir(10.0);
        let (cpu, instant) = (cpu(), Instant::now());
        dormir(20.0);
        let part = (self::cpu() - cpu) / instant.elapsed().as_secs_f64() * 100.0;
        println!("    {part:.1} % d'un cœur, {depart} Mio avant l'appel, {} pendant", memoire());
    }
}

/// Mémoire résidente du processus, en Mio.
fn memoire() -> u64 {
    let etat = std::fs::read_to_string("/proc/self/smaps_rollup").unwrap();
    let champ = |nom| etat.lines().find(|l| l.starts_with(nom)).unwrap().split_whitespace().nth(1);
    let kio = |nom| champ(nom).unwrap().parse::<u64>().unwrap();
    println!(
        "    résidente {} Mio, propre {} Mio, échangée {} Mio",
        kio("Rss:") / 1024,
        kio("Private_Dirty:") / 1024,
        kio("Swap:") / 1024
    );
    kio("Rss:") / 1024
}

/// Secondes de calcul du processus.
fn cpu() -> f64 {
    let etat = std::fs::read_to_string("/proc/self/stat").unwrap();
    let champs: Vec<&str> = etat.rsplit(')').next().unwrap().split_whitespace().collect();
    (champs[11].parse::<f64>().unwrap() + champs[12].parse::<f64>().unwrap()) / 100.0
}

/// B laisse son micro ouvert à côté de ses enceintes, sans parler : A ne doit pas s'entendre.
#[test]
#[ignore = "demande essai-appel.sh"]
fn echo_des_enceintes() {
    verifier_isolement();
    for nom in ["a", "b"] {
        sortie_fictive(&format!("{nom}-sortie"), 1000);
    }
    let _micros = (micro_fictif("a", 1000), micro_fictif("b", 1000));
    // La pièce : 16 dB plus bas, 40 ms plus tard en plus du trajet dans PipeWire.
    let (mut entree, sortie) = file(1, CADENCE);
    let mut lecteur = LecteurVoix::new(sortie, 40.0);
    let ecouter = Role::Reference(Box::new(move |trames, ns| {
        let mono: Vec<f32> = trames.as_chunks::<2>().0.iter().map(|t| 0.16 * t[0]).collect();
        entree.deposer(&mono, ns);
    }));
    let _enceintes = natif::ouvrir(ecouter, Some("b-sortie".into())).unwrap();
    let rendre = Role::Sortie(Box::new(move |trames, ns| {
        let mut mono = vec![0.0; trames.len() / 2];
        lecteur.rendre(&mut mono, ns);
        trames.as_chunks_mut::<2>().0.iter_mut().zip(mono).for_each(|(t, x)| t.fill(x));
    }));
    let _piece = natif::ouvrir(rendre, Some("b-bouche".into())).unwrap();
    let (chez_a, micro_b) = (Oreille::new("a-sortie"), Oreille::new("b-bouche"));

    for profil in [ProfilEcoute::Casque, ProfilEcoute::Enceintes] {
        let (_a, mut signaux_a) = Appel::rejoindre(jeton("1", "echo"), reglages("a"));
        let (_b, mut signaux_b) =
            Appel::rejoindre(jeton("2", "echo"), ReglagesAudio { profil, ..reglages("b") });
        attendre(&mut signaux_a, 10, |s| *s == Signal::Connecte);
        attendre(&mut signaux_b, 10, |s| *s == Signal::Connecte);
        dormir(1.0);
        let _parole = parler("a-bouche", voix(5, 130.0, 60.0, -8.0));
        let debut = chez_a.niveau(4.0);
        let ensuite = chez_a.niveau(10.0);
        let capte =
            dbfs(&micro_b.recu.lock().unwrap().1.split_last_chunk::<480_000>().unwrap().1[..]);
        println!(
            "{profil:?} : micro de B {capte:.0} dBFS ; A s'entend à {debut:.0} dBFS les quatre \
             premières secondes, puis {ensuite:.0}"
        );
        assert!(ensuite < capte - 15.0);
        // Le son d'un partage sort des mêmes enceintes : l'anti-écho doit aussi le connaître.
        drop(_parole);
        _b.ecouter_partage(1, true);
        let _partage = Partage::new(&_a, voix(21, 160.0, 60.0, -8.0), voix(22, 240.0, 60.0, -8.0));
        dormir(4.0);
        let retour = chez_a.niveau(10.0);
        let capte =
            dbfs(&micro_b.recu.lock().unwrap().1.split_last_chunk::<480_000>().unwrap().1[..]);
        println!("    partage : micro de B {capte:.0} dBFS, A s'entend à {retour:.0}");
        assert!(capte > -45.0 && retour < capte - 15.0);
        // Témoin : le silence chez A ne vient pas d'un micro muet.
        let _reponse = parler("b-bouche", voix(7, 180.0, 60.0, -8.0));
        let reponse = chez_a.niveau(6.0);
        println!("    B parle par-dessus : {reponse:.0} dBFS chez A");
        assert!(reponse > -40.0);
        chez_a.ecrire(&format!("echo-chez-a-{profil:?}"));
        micro_b.ecrire(&format!("echo-micro-b-{profil:?}"));
    }
}
