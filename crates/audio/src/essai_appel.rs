//! De vrais appels entre deux [`Appel`], à lancer par `essai-appel.sh` : PipeWire privé, LiveKit
//! jetable.
#![cfg(target_os = "linux")]

use crate::chaine::{CADENCE, LecteurVoix, file, maintenant};
use crate::essais::{dbfs, voix};
use crate::natif::{self, Flux, Role};
use crate::*;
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
        let recu = Arc::new(Mutex::new((0, Vec::new())));
        let role = Role::Reference(Box::new({
            let recu = recu.clone();
            move |trames, ns| {
                let mut recu = recu.lock().unwrap();
                recu.0 = ns;
                recu.1.extend(trames.as_chunks::<2>().0.iter().map(|t| t[0]));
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
        let Ok(dossier) = std::env::var("ONDCORD_WAV") else { return };
        let recu = self.recu.lock().unwrap();
        let taille = 2 * recu.1.len() as u32;
        let mut octets = Vec::from(*b"RIFF");
        octets.extend((36 + taille).to_le_bytes());
        octets.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        octets.extend((CADENCE as u32).to_le_bytes());
        octets.extend((2 * CADENCE as u32).to_le_bytes());
        octets.extend(b"\x02\0\x10\0data");
        octets.extend(taille.to_le_bytes());
        octets.extend(recu.1.iter().flat_map(|x| chaine::vers_i16(*x).to_le_bytes()));
        std::fs::write(format!("{dossier}/{nom}.wav"), octets).unwrap();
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
        "    résidente {} Mio, propre {} Mio",
        kio("Rss:") / 1024,
        kio("Private_Dirty:") / 1024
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
        chez_a.ecrire(&format!("echo-chez-a-{profil:?}"));
        micro_b.ecrire(&format!("echo-micro-b-{profil:?}"));
    }
}
