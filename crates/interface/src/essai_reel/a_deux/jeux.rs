//! Le jeu en cours, de bout en bout : deux applications neuves, aucun réglage touché, un faux jeu
//! dans une fausse bibliothèque Steam. L'un passe par un relais qui garde ce qu'il envoie et qui
//! coupe le réseau quand on veut.

use std::{
    io::{Read as _, Write as _},
    net::{Shutdown, TcpListener, TcpStream},
    process::{Child, Command},
};

use ::jeux::Sources;
use protocole::{Presence, Utilisateur};

use super::*;
use crate::{etat::PageReglages, jeu::EnCours};

/// Plus que deux relevés : il faut deux absences pour dire qu'un jeu est fermé.
const FERME: Duration = Duration::from_secs(30);
const OUVERT: Duration = Duration::from_secs(15);

/// Ce que le client a envoyé, une liste par connexion.
type Envois = Arc<Mutex<Vec<Vec<u8>>>>;

struct Relais {
    adresse: String,
    coupe: Arc<AtomicBool>,
    liens: Arc<Mutex<Vec<TcpStream>>>,
    envois: Envois,
}

impl Relais {
    fn vers(serveur: &str) -> Self {
        let serveur = serveur.trim_start_matches("http://").to_owned();
        let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
        let adresse = format!("http://{}", ecoute.local_addr().unwrap());
        let coupe = Arc::<AtomicBool>::default();
        let liens = Arc::<Mutex<Vec<TcpStream>>>::default();
        let envois = Envois::default();
        let (c, l, e) = (coupe.clone(), liens.clone(), envois.clone());
        std::thread::spawn(move || {
            for client in ecoute.incoming().map_while(Result::ok) {
                let Some(amont) =
                    (!c.load(Relaxed)).then(|| TcpStream::connect(&serveur).ok()).flatten()
                else {
                    continue;
                };
                l.lock().unwrap().extend([&client, &amont].map(|f| f.try_clone().unwrap()));
                let rang = {
                    let mut envois = e.lock().unwrap();
                    envois.push(Vec::new());
                    envois.len() - 1
                };
                let e = e.clone();
                let aller = (client.try_clone().unwrap(), amont.try_clone().unwrap());
                std::thread::spawn(move || {
                    copier(aller.0, aller.1, |b| e.lock().unwrap()[rang].extend(b));
                });
                std::thread::spawn(move || copier(amont, client, |_| ()));
            }
        });
        Self { adresse, coupe, liens, envois }
    }

    fn couper(&self, coupe: bool) {
        self.coupe.store(coupe, Relaxed);
        if coupe {
            for lien in self.liens.lock().unwrap().drain(..) {
                _ = lien.shutdown(Shutdown::Both);
            }
        }
    }

    /// Tout ce qui est parti, démasqué : les demandes HTTP et les trames WebSocket.
    fn envoye(&self) -> String {
        let envois = self.envois.lock().unwrap();
        envois.iter().map(|octets| lisible(octets) + "\n").collect()
    }

    /// Les annonces de jeu parties, dans l'ordre.
    fn annonces(&self) -> Vec<String> {
        let tout = self.envoye();
        tout.lines().filter(|l| l.contains("\"activite\"")).map(str::to_owned).collect()
    }
}

fn copier(mut de: TcpStream, mut vers: TcpStream, garder: impl Fn(&[u8])) {
    let mut bloc = [0; 16 * 1024];
    while let Ok(n @ 1..) = de.read(&mut bloc) {
        garder(&bloc[..n]);
        if vers.write_all(&bloc[..n]).is_err() {
            break;
        }
    }
    _ = (de.shutdown(Shutdown::Both), vers.shutdown(Shutdown::Both));
}

fn lisible(octets: &[u8]) -> String {
    let brut = String::from_utf8_lossy(octets);
    let fin = octets.windows(4).position(|f| f == b"\r\n\r\n");
    let (Some(fin), true) = (fin, brut.to_lowercase().contains("upgrade: websocket")) else {
        return brut.into_owned();
    };
    let mut texte = String::from_utf8_lossy(&octets[..fin]).into_owned();
    let mut reste = &octets[fin + 4..];
    while let [_, longueur, suite @ ..] = reste {
        let (taille, suite) = match (longueur & 127, suite) {
            (126, [a, b, suite @ ..]) => (usize::from(u16::from_be_bytes([*a, *b])), suite),
            (127, _) => panic!("trame trop longue pour un essai"),
            (n, suite) => (usize::from(n), suite),
        };
        let Some((masque, suite)) = suite.split_at_checked(4) else { break };
        let Some((corps, suite)) = suite.split_at_checked(taille) else { break };
        let clair: Vec<_> = corps.iter().zip(masque.iter().cycle()).map(|(c, m)| c ^ m).collect();
        texte = texte + "\n" + &String::from_utf8_lossy(&clair);
        reste = suite;
    }
    texte
}

/// Un programme du système, copié dans la bibliothèque : il attend sans rien faire.
struct FauxJeu(Child);

impl FauxJeu {
    fn lancer(programme: &Path) -> Self {
        let mut commande = Command::new(programme);
        #[cfg(windows)]
        commande.args(["-n", "3600", "127.0.0.1"]);
        #[cfg(not(windows))]
        commande.arg("3600");
        Self(commande.stdout(std::process::Stdio::null()).spawn().unwrap())
    }
}

impl Drop for FauxJeu {
    fn drop(&mut self) {
        _ = self.0.kill();
        _ = self.0.wait();
    }
}

/// « Turbo Colline » et « Secret Inavouable », installés par Steam.
fn bibliotheque(dossier: &Path) -> (Sources, [PathBuf; 2]) {
    let source = if cfg!(windows) {
        PathBuf::from(env::var_os("SystemRoot").unwrap()).join("System32/PING.EXE")
    } else {
        "/bin/sleep".into()
    };
    let steam = dossier.join("Steam");
    let jeux = [(10, "Turbo Colline"), (11, "Secret Inavouable")].map(|(numero, nom)| {
        let installe = steam.join("steamapps/common").join(nom);
        fs::create_dir_all(&installe).unwrap();
        let manifeste =
            format!(r#""AppState" {{ "appid" "{numero}" "name" "{nom}" "installdir" "{nom}" }}"#);
        fs::write(steam.join(format!("steamapps/appmanifest_{numero}.acf")), manifeste).unwrap();
        let programme = installe.join(if cfg!(windows) { "jeu.exe" } else { "jeu" });
        fs::copy(&source, &programme).unwrap();
        programme
    });
    (Sources { steam: vec![steam], ..Sources::default() }, jeux)
}

fn vu(p: &Poste, qui: IdUtilisateur) -> Option<Utilisateur> {
    p.lire(|e| e.utilisateur(qui).cloned())
}

fn joue(p: &Poste, qui: IdUtilisateur) -> Option<EnCours> {
    EnCours::de(&vu(p, qui)?)
}

fn presence(p: &mut Poste, presence: Presence) {
    let reponse = p.client.modifier_profil(ModificationProfil {
        pseudo: None,
        description: None,
        bonhomme: None,
        presence: Some(presence),
        presence_jusqu_a: None,
        statut: None,
    });
    p.demander(reponse);
}

/// Les deux applications vivent pendant `duree`. Leur horloge suit la vraie : les relevés aussi.
fn laisser(a: &mut Poste, b: &mut Poste, duree: Duration) {
    let pas = Duration::from_millis(5);
    let debut = Instant::now();
    while debut.elapsed() < duree {
        let tour = Instant::now();
        a.tourner(pas);
        b.tourner(pas);
        let retard = tour.elapsed().saturating_sub(pas);
        a.cx.advance_clock(retard);
        b.cx.advance_clock(retard);
    }
}

/// `b` continue de vivre pendant qu'on attend `a`.
#[track_caller]
fn voir(
    quoi: &str,
    limite: Duration,
    a: &mut Poste,
    b: &mut Poste,
    vrai: impl Fn(&Poste) -> bool,
) -> Duration {
    let debut = Instant::now();
    while !vrai(a) {
        assert!(debut.elapsed() < limite, "{quoi} : rien au bout de {limite:?}");
        laisser(a, b, Duration::from_millis(20));
    }
    println!("{quoi} : {:?}", debut.elapsed());
    debut.elapsed()
}

#[test]
#[ignore = "demande essai-a-deux.sh"]
fn jeux() {
    let adresse = env::var("ONDCORD_ESSAI").expect("ONDCORD_ESSAI");
    let secret = env::var("ONDCORD_ESSAI_SECRET").expect("ONDCORD_ESSAI_SECRET");
    let images = PathBuf::from(env::var("ONDCORD_IMAGES").expect("ONDCORD_IMAGES"));
    // Un serveur d'avant l'Alpha 0.6.1 donne le jeu sans la durée.
    let ancien = env::var_os("ONDCORD_ESSAI_ANCIEN").is_some();
    fs::create_dir_all(&images).unwrap();
    let dossier = env::temp_dir().join(format!("ondcord-jeux-a-deux-{}", std::process::id()));
    let (sources, [turbo, secret_jeu]) = bibliotheque(&dossier);
    let (trousseau_a, trousseau_b) = <(Arc<EnMemoire>, Arc<EnMemoire>)>::default();

    let mut a = Poste::ouvrir(&dossier.join("a"), &trousseau_a, &images);
    let demande = Connexion { pseudo: "Premier".into(), mot_de_passe: Secret(secret) };
    let reponse = a.client.connexion(&adresse, demande);
    a.demander(reponse);
    let reponse = a.client.creer_serveur(CreationServeur {
        nom: "Les Joueurs".into(),
        image: ImageServeur::Canape,
        ambiance: Ambiance::default(),
        inviter: Vec::new(),
    });
    let serveur = a.demander(reponse).id;
    a.attendre("salons", |a| a.lire(|e| e.salons_de(serveur, false).next().is_some()));
    let general = a.lire(|e| e.salons_de(serveur, false).next().unwrap().id);
    let reponse = a
        .client
        .creer_invitation(serveur, CreationInvitation { utilisations: Some(1), duree_s: None });
    let code = a.demander(reponse).code;

    let relais = Relais::vers(&adresse);
    let mut b = Poste::ouvrir(&dossier.join("b"), &trousseau_b, &images);
    let demande = Inscription {
        invitation: Some(code),
        pseudo: "Joueur".into(),
        mot_de_passe: Secret("un mot de passe bien long".into()),
        email: None,
    };
    let reponse = b.client.inscription(&relais.adresse, demande);
    b.demander(reponse);
    b.attendre("inscription", |b| b.lire(|e| e.liaison) == Some(Liaison::EnLigne));
    let moi = b.lire(|e| e.moi);
    a.attendre("l'ami", |a| vu(a, moi).is_some());
    a.aller(Ecran::Texte(general));
    // Comme au démarrage de l'application, mais jamais les vrais jeux de ce PC.
    b.cx.update_entity(&b.etat, |e, cx| e.suivre_les_jeux(sources, cx));
    laisser(&mut a, &mut b, Duration::from_secs(1));
    let deja = relais.annonces();
    assert!(deja.len() <= 1 && deja.iter().all(|l| !l.contains("Joue")), "{deja:?}");

    // Il joue : l'autre le voit, avec la durée.
    let lance = crate::dates::maintenant();
    let partie = FauxJeu::lancer(&turbo);
    voir("jeu vu", OUVERT, &mut a, &mut b, |a| joue(a, moi).is_some());
    let jeu = joue(&a, moi).unwrap();
    assert_eq!(jeu.nom, "Turbo Colline");
    match jeu.depuis {
        Some(depuis) => assert!(!ancien && (depuis - lance).abs() < 5_000, "{depuis} {lance}"),
        None => assert!(ancien),
    }
    a.photo("jeux-1-vu-par-a", Duration::from_secs(1));
    b.aller(Ecran::Reglages(PageReglages::Confidentialite));
    b.photo("jeux-2-reglages-de-b", Duration::from_secs(1));
    // Rien de plus ne part tant que rien ne change.
    let parties = relais.annonces().len();
    laisser(&mut a, &mut b, Duration::from_secs(12));
    assert_eq!(relais.annonces().len(), parties);

    // Coupure : il disparaît, puis son jeu revient avec la même heure.
    relais.couper(true);
    let absent = |a: &Poste| vu(a, moi).is_some_and(|u| u.presence == Presence::HorsLigne);
    voir("coupure vue", Duration::from_secs(60), &mut a, &mut b, absent);
    assert_eq!(joue(&a, moi), None);
    relais.couper(false);
    voir("retour du jeu", Duration::from_secs(60), &mut a, &mut b, |a| joue(a, moi).is_some());
    assert_eq!(joue(&a, moi).unwrap(), jeu);

    // Fermé pendant une coupure : il ne revient pas.
    relais.couper(true);
    voir("coupure vue", Duration::from_secs(60), &mut a, &mut b, absent);
    drop(partie);
    laisser(&mut a, &mut b, Duration::from_secs(21));
    relais.couper(false);
    voir("retour", Duration::from_secs(60), &mut a, &mut b, |a| !absent(a));
    laisser(&mut a, &mut b, Duration::from_secs(2));
    assert_eq!(joue(&a, moi), None);

    // Invisible : rien pour les autres. Visible : le jeu revient.
    let partie = FauxJeu::lancer(&turbo);
    voir("jeu relancé", OUVERT, &mut a, &mut b, |a| joue(a, moi).is_some());
    presence(&mut b, Presence::Invisible);
    voir("invisible", Duration::from_secs(5), &mut a, &mut b, absent);
    let autre = vu(&a, moi).unwrap();
    assert_eq!((autre.activite, autre.activite_depuis), (None, None));
    presence(&mut b, Presence::EnLigne);
    voir("visible", Duration::from_secs(5), &mut a, &mut b, |a| joue(a, moi).is_some());

    // Masqué, puis montré : l'effet est immédiat.
    let immediat = Duration::from_secs(2);
    let masquer = |b: &mut Poste, oui: bool| {
        b.cx.update_entity(&b.etat, |e, cx| e.regler_jeux(|p| p.jeux[0].masque = oui, cx));
    };
    masquer(&mut b, true);
    voir("masqué", immediat, &mut a, &mut b, |a| joue(a, moi).is_none());
    masquer(&mut b, false);
    voir("montré", immediat, &mut a, &mut b, |a| joue(a, moi).is_some());

    // Réglage coupé : ça s'efface, et un autre jeu ne part pas.
    let couper = |b: &mut Poste, oui: bool| {
        b.cx.update_entity(&b.etat, |e, cx| e.regler_jeux(|p| p.montrer_jeux = !oui, cx));
    };
    couper(&mut b, true);
    voir("coupé", immediat, &mut a, &mut b, |a| joue(a, moi).is_none());
    let parties = relais.annonces().len();
    let autre_partie = FauxJeu::lancer(&secret_jeu);
    laisser(&mut a, &mut b, Duration::from_secs(12));
    assert_eq!(relais.annonces().len(), parties, "{:?}", relais.annonces());
    drop(autre_partie);

    // Fermé : il s'en va.
    couper(&mut b, false);
    voir("remis", immediat, &mut a, &mut b, |a| joue(a, moi).is_some());
    drop(partie);
    voir("jeu fermé", FERME, &mut a, &mut b, |a| joue(a, moi).is_none());

    // Sur le réseau : des noms et des heures, jamais un chemin, une liste ou l'autre jeu.
    let envoye = relais.envoye();
    assert!(envoye.contains("Joue à Turbo Colline"));
    for interdit in ["steamapps", "jeu.exe", "Inavouable", "common", "PING"] {
        assert!(!envoye.contains(interdit), "{interdit} est parti sur le réseau");
    }
    for annonce in relais.annonces() {
        println!("{annonce}");
    }
    drop((a, b));
    _ = fs::remove_dir_all(dossier);
}
