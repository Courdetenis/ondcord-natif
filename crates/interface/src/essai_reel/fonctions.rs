//! Les sept fonctions entre deux applications, A et B, dans le même salon vocal.
//!
//! Le bac à sable de `capture-linux/essai.sh` tient lieu de machine : faux bureau, vrai portail, D-Bus
//! et PipeWire privés. Tout le reste est vrai.

use std::{
    collections::HashSet, f32::consts::TAU, fs, path::PathBuf, process::Stdio, time::Instant,
};

use gpui_kit::{ElementId, WindowVisibility, test::TestWindowExt as _};
use protocole::{
    CodeErreur, Gif, IdMessage, IdSalon, IdUtilisateur, ModificationProfil, PageGifs, Presence,
};
use video::GenreVideo;

use super::*;
use crate::{
    composants::ActionAppel,
    ecrans::discussion::FauxKlipy,
    etat::PageReglages,
    preferences::{Preferences, modifier},
};

/// Vrai dans le bac à sable, seul endroit où un essai touche au bureau, à l'écran et à la caméra.
pub(crate) fn bac() -> bool {
    env::var("XDG_RUNTIME_DIR").is_ok_and(|d| d.ends_with("-ondcord-bac"))
}

fn dans_le_bac(nom: &str) -> PathBuf {
    assert!(bac(), "à lancer par essai-reel.sh");
    PathBuf::from(env::var("XDG_RUNTIME_DIR").unwrap()).join(nom)
}

/// Arrêté avec cette valeur.
struct Programme(Child);

impl Programme {
    fn lancer(programme: &str, arguments: &[&str]) -> Self {
        let lance = Command::new(programme).args(arguments).stdout(Stdio::null()).spawn();
        Self(lance.unwrap_or_else(|e| panic!("{programme} : {e}")))
    }
}

impl Drop for Programme {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Personne<'a> {
    etat: Entity<Etat>,
    cx: &'a mut VisualTestContext,
    moi: IdUtilisateur,
}

impl Personne<'_> {
    fn lire<T>(&mut self, lire: impl FnOnce(&Etat) -> T) -> T {
        self.etat.read_with(self.cx, |e, _| lire(e))
    }

    fn aller(&mut self, ecran: Ecran) {
        self.etat.update(self.cx, |e, cx| e.aller(ecran, cx));
        self.cx.run_until_parked();
    }

    fn cliquer(&mut self, id: impl Into<ElementId>) {
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.click(id, cx));
        self.cx.run_until_parked();
    }

    fn montre(&mut self, id: impl Into<ElementId>) -> bool {
        self.cx.run_until_parked();
        self.cx.update(|window, cx| {
            window.render_frame(cx);
            window.try_find(id).is_some_and(|trouve| trouve.visible())
        })
    }

    fn appel(&mut self, action: ActionAppel) {
        self.cliquer(("appel", action as usize));
    }

    fn regler(&mut self, changer: impl FnOnce(&mut Preferences)) {
        self.cx.update(|_, cx| modifier(cx, changer));
    }

    fn client(&mut self) -> Client {
        self.lire(|e| e.client.clone().unwrap())
    }

    /// Répond à la fenêtre de choix de fichier, qui doit être ouverte.
    fn choisir(&mut self, fichier: PathBuf) {
        assert!(self.cx.did_prompt_for_paths(), "aucun choix de fichier");
        self.cx.simulate_path_prompt_response(|_| Some(vec![fichier]));
    }

    /// Images différentes reçues de cette vidéo depuis qu'on la regarde.
    fn images(&mut self, qui: IdUtilisateur, genre: GenreVideo) -> usize {
        let vue = self.lire(|e| e.regards.get(&(qui, genre)).and_then(|v| v.upgrade()));
        vue.map_or(0, |vue| vue.read_with(self.cx, |v, _| v.vues.len()))
    }

    /// Vidéos que cette application décode en ce moment.
    fn decodees(&mut self) -> usize {
        self.lire(|e| e.flux().map_or(0, |f| f.mesures().receptions.len()))
    }

    fn vocal(&mut self) -> bool {
        self.lire(|e| e.phase() == Some(Phase::Dedans))
    }
}

struct Banc<'a> {
    a: Personne<'a>,
    b: Personne<'a>,
    general: IdSalon,
    salon: IdSalon,
    dossier: PathBuf,
    // Le micro de A est une boucle : ce qu'on joue vers `a-bouche` en sort.
    _programmes: Vec<Programme>,
    _serveur: Serveur,
}

impl<'a> Banc<'a> {
    fn new(cx_a: &'a mut TestAppContext, cx_b: &'a mut TestAppContext) -> Self {
        let adresse = env::var("ONDCORD_ESSAI").expect("ONDCORD_ESSAI");
        let secret = env::var("ONDCORD_ESSAI_SECRET").expect("ONDCORD_ESSAI_SECRET");
        let dossier = dans_le_bac("essai");
        fs::create_dir_all(&dossier).unwrap();
        for nom in ["a-sortie", "b-sortie"] {
            let proprietes = format!(
                "{{ factory.name = support.null-audio-sink, node.name = {nom}, \
                 media.class = Audio/Sink, object.linger = true, audio.position = [ FL FR ], \
                 priority.session = 1, monitor.channel-volumes = true }}"
            );
            let cree = Command::new("pw-cli")
                .args(["create-node", "adapter", &proprietes])
                .stdout(Stdio::null())
                .status();
            assert!(cree.unwrap().success());
        }
        let micro = Programme::lancer(
            "pw-loopback",
            &[
                "-c",
                "2",
                "-i",
                "node.name=a-bouche media.class=Audio/Sink priority.session=1",
                "-o",
                "node.name=a-micro media.class=Audio/Source priority.session=1",
            ],
        );

        let serveur = Serveur::lancer();
        let (a, cx_a) = ouvrir(&dossier.join("a"), &Arc::default(), cx_a);
        taper(cx_a, &[&adresse, "Premier", &secret]);
        attendre("connexion", &a, cx_a, |e| e.ecran == Ecran::Accueil);
        a.update(cx_a, |e, cx| e.ouvrir(Superposition::CreerServeur, cx));
        taper(cx_a, &["Les Essais"]);
        attendre("serveur", &a, cx_a, |e| matches!(e.ecran, Ecran::Texte(_)));
        let (id, client) = a.read_with(cx_a, |e, _| (e.serveur, e.client.clone().unwrap()));
        let demande = protocole::CreationInvitation { utilisations: Some(1), duree_s: None };
        let invitation = client.creer_invitation(id, demande);
        let code = cx_a.foreground_executor().block_test(invitation).unwrap().code;
        let (b, cx_b) = ouvrir(&dossier.join("b"), &Arc::default(), cx_b);
        b.update(cx_b, |e, cx| e.aller(Ecran::Bienvenue(Etape::Compte), cx));
        taper(cx_b, &[&adresse, &code, "Second", "", "un mot de passe bien long"]);
        attendre("inscription", &b, cx_b, |e| e.ecran == Ecran::Bienvenue(Etape::Couleur));
        attendre("arrivée", &a, cx_a, |e| e.membres.len() == 2);

        let (general, salon) = a.read_with(cx_a, |e, _| {
            let premier = |vocal| e.salons_de(id, vocal).next().unwrap().id;
            (premier(false), premier(true))
        });
        let (moi_a, moi_b) = (a.read_with(cx_a, |e, _| e.moi), b.read_with(cx_b, |e, _| e.moi));
        let mut banc = Self {
            a: Personne { etat: a, cx: cx_a, moi: moi_a },
            b: Personne { etat: b, cx: cx_b, moi: moi_b },
            general,
            salon,
            dossier,
            _programmes: vec![micro],
            _serveur: serveur,
        };
        for (personne, nom) in [(&mut banc.a, "a"), (&mut banc.b, "b")] {
            personne.regler(|p| {
                p.micro = Some("a-micro".into());
                p.sortie = Some(format!("{nom}-sortie"));
                // Le signal d'essai n'est pas une voix : la réduction de bruit l'effacerait.
                p.bruit = 0;
            });
            personne.cx.update(|window, _| window.activate_window());
        }
        // Un seul micro existe ; celui de B reste coupé.
        banc.b.etat.update(banc.b.cx, |e, cx| e.couper_micro(cx));
        banc.b.aller(Ecran::Vocal(salon));
        banc.a.aller(Ecran::Vocal(salon));
        banc
    }

    /// B d'abord : le faux bureau joue les touches de la dernière application arrivée.
    fn en_vocal(&mut self) {
        let salon = self.salon;
        for qui in ["b", "a"] {
            let personne = if qui == "a" { &mut self.a } else { &mut self.b };
            personne.etat.update(personne.cx, |e, cx| e.rejoindre(salon, cx));
            self.jusqu_a(qui, 15, |banc| match qui {
                "a" => banc.a.vocal(),
                _ => banc.b.vocal(),
            });
        }
        self.jusqu_a("présences", 10, |banc| banc.b.lire(|e| e.presents_dans(salon).count() == 2));
    }

    /// Quitte comme l'application : le décodeur NVIDIA plante si le programme finit avant lui.
    fn finir(mut self) {
        for p in [&mut self.a, &mut self.b] {
            let etat = p.etat.clone();
            p.cx.update(|_, cx| raccrocher_et_attendre(&etat, cx)).detach();
        }
        self.pendant(1000);
    }

    /// Fait vivre les deux applications un instant.
    fn tourner(&mut self) {
        self.a.cx.run_until_parked();
        self.b.cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(10));
        self.a.cx.executor().advance_clock(Duration::from_millis(10));
    }

    fn pendant(&mut self, millisecondes: u64) {
        let depart = Instant::now();
        while depart.elapsed() < Duration::from_millis(millisecondes) {
            self.tourner();
        }
    }

    #[track_caller]
    fn jusqu_a(&mut self, quoi: &str, secondes: u64, mut vrai: impl FnMut(&mut Self) -> bool) {
        let depart = Instant::now();
        loop {
            self.tourner();
            if vrai(self) {
                println!("  {quoi} : {:.1} s", depart.elapsed().as_secs_f32());
                return;
            }
            if depart.elapsed() > Duration::from_secs(secondes) {
                let avis = [self.a.lire(|e| e.avis.clone()), self.b.lire(|e| e.avis.clone())];
                panic!("{quoi} : rien au bout de {secondes} s, avis {avis:?}");
            }
        }
    }

    /// Des images qui changent, arrivées à partir de maintenant.
    #[track_caller]
    fn images_neuves(&mut self, quoi: &str, genre: GenreVideo) {
        let qui = self.a.moi;
        let avant = self.b.images(qui, genre);
        self.jusqu_a(quoi, 15, |banc| banc.b.images(qui, genre) >= avant + 20);
    }

    /// Une note et ses harmoniques, qui bat comme des syllabes.
    fn son(&self, nom: &str, secondes: u32) -> PathBuf {
        let echantillons = (0..secondes * 48_000).map(|i| {
            let t = i as f32 / 48_000.;
            let note: f32 = (1..6).map(|h| (t * 220. * h as f32 * TAU).sin() / h as f32).sum();
            (note * (0.6 + 0.4 * (t * 4. * TAU).sin()) * 5000.) as i16
        });
        let donnees: Vec<u8> = echantillons.flat_map(i16::to_le_bytes).collect();
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + donnees.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        wav.extend(48_000u32.to_le_bytes());
        wav.extend(96_000u32.to_le_bytes());
        wav.extend(b"\x02\0\x10\0data");
        wav.extend((donnees.len() as u32).to_le_bytes());
        wav.extend(donnees);
        let chemin = self.dossier.join(nom);
        fs::write(&chemin, wav).unwrap();
        chemin
    }

    fn jouer(&self, cible: &str) -> Programme {
        let son = self.son("minute.wav", 60);
        Programme::lancer("pw-play", &["--target", cible, son.to_str().unwrap()])
    }

    /// Ce que B entend pendant une seconde, en dBFS.
    fn entendu(&mut self) -> f32 {
        let chemin = self.dossier.join("entendu.raw");
        let mut ecoute = Command::new("timeout")
            .args(["--signal=INT", "1.2", "pw-record", "--raw", "--target", "b-sortie"])
            .args(["-P", "{ stream.capture.sink = true }", "--rate", "48000", "--channels", "1"])
            .args(["--format", "s16"])
            .arg(&chemin)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        while ecoute.try_wait().unwrap().is_none() {
            self.tourner();
        }
        let octets = fs::read(&chemin).unwrap_or_default();
        let carres = octets
            .as_chunks::<2>()
            .0
            .iter()
            .map(|o| (f32::from(i16::from_le_bytes(*o)) / 32768.).powi(2));
        let nombre = carres.len().max(1) as f32;
        10. * (carres.sum::<f32>() / nombre).max(1e-12).log10()
    }

    #[track_caller]
    fn doit_entendre(&mut self, quoi: &str, oui: bool) {
        let mut niveau = self.entendu();
        // Un son qui part ou s'arrête met un instant à traverser.
        for _ in 0..4 {
            if (niveau > AUDIBLE) == oui {
                break;
            }
            niveau = self.entendu();
        }
        println!("  {quoi} : {niveau:.0} dBFS");
        assert_eq!(niveau > AUDIBLE, oui, "{quoi} : {niveau:.0} dBFS");
    }

    /// Ordre donné au faux bureau, attendu jusqu'à ce qu'il l'exécute.
    fn bureau(&mut self, ordre: &str) {
        let fichier = dans_le_bac("bureau");
        fs::write(&fichier, ordre).unwrap();
        self.jusqu_a(ordre, 5, |_| !fichier.exists());
        self.pendant(100);
    }
}

const AUDIBLE: f32 = -50.;

/// Les liens de PipeWire qui partent de ce nœud.
fn liens(noeud: &str) -> usize {
    let sortie = Command::new("pw-link").arg("--links").output().unwrap();
    let depart = format!("|<- {noeud}:");
    String::from_utf8_lossy(&sortie.stdout).lines().filter(|l| l.contains(&depart)).count()
}

#[gpui_kit::test]
#[ignore = "demande essai-reel.sh"]
fn photo(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    let mut banc = Banc::new(cx_a, cx_b);
    let qui = banc.a.moi;
    let recue = |banc: &mut Banc| {
        banc.b.lire(|e| {
            let photo = e.utilisateur(qui)?.photo.clone()?;
            e.photos.get(&photo)?.is_some().then_some(photo)
        })
    };
    let fichier = banc.dossier.join("moi.png");
    image::RgbaImage::from_fn(640, 400, |x, y| image::Rgba([x as u8, y as u8, 90, 255]))
        .save(&fichier)
        .unwrap();
    banc.a.aller(Ecran::Reglages(PageReglages::Profil));
    banc.a.cliquer("photo");
    banc.a.choisir(fichier);
    banc.jusqu_a("recadrage", 5, |banc| banc.a.montre("valider-photo"));
    banc.a.cliquer("valider-photo");
    banc.jusqu_a("B voit la photo de A", 10, |banc| recue(banc).is_some());
    // La fenêtre finit de s'effacer : d'ici là, elle retient les clics.
    banc.pendant(200);
    banc.a.cliquer("bonhomme");
    banc.jusqu_a("B revoit le bonhomme", 10, |banc| {
        banc.b.lire(|e| e.utilisateur(qui).is_some_and(|u| u.photo.is_none()))
    });
    assert!(banc.b.lire(|e| e.photos.is_empty()), "la photo retirée reste en mémoire");
}

#[gpui_kit::test]
#[ignore = "demande essai-reel.sh"]
fn soundboard(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    let mut banc = Banc::new(cx_a, cx_b);
    banc.en_vocal();
    banc.doit_entendre("silence avant", false);
    let fichier = banc.son("klaxon.wav", 4);
    banc.a.appel(ActionAppel::Soundboard);
    banc.a.cliquer("premier-son");
    // Au clavier : « Fermer », puis la zone de dépôt.
    for touche in ["tab", "tab", "enter"] {
        banc.a.cx.update(|window, cx| window.press(touche, cx));
        banc.a.cx.run_until_parked();
    }
    banc.a.choisir(fichier);
    banc.jusqu_a("son prêt", 10, |banc| {
        banc.a.cx.simulate_keystrokes("enter");
        banc.a.lire(|e| e.sons.len() == 1)
    });
    banc.jusqu_a("B voit le son", 5, |banc| banc.b.lire(|e| e.sons.len() == 1));
    let id = banc.b.lire(|e| e.sons[0].id);
    let joues = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let notes = joues.clone();
    let etat = banc.b.etat.clone();
    banc.b.cx.update(|_, cx| {
        cx.subscribe(&etat, move |_, joue: &crate::appel::SonJoue, _| {
            notes.borrow_mut().push((joue.son, joue.par));
        })
        .detach();
    });
    // La fenêtre finit de s'effacer : d'ici là, elle retient les clics.
    banc.pendant(200);
    banc.a.cliquer(("pad", id.0 as usize));
    banc.jusqu_a("B lit « A joue »", 5, |_| !joues.borrow().is_empty());
    assert_eq!(*joues.borrow(), [(id, banc.a.moi)]);
    banc.doit_entendre("le son chez B", true);
    banc.pendant(4000);
    banc.doit_entendre("silence après", false);
    banc.finir();
}

fn partager(banc: &mut Banc) {
    let (salon, qui) = (banc.salon, banc.a.moi);
    banc.a.appel(ActionAppel::Partage);
    banc.jusqu_a("fenêtre de partage", 5, |banc| banc.a.montre("partager"));
    // Le temps d'apprendre que le bureau choisit lui-même.
    banc.pendant(500);
    banc.a.cliquer("partager");
    banc.jusqu_a("partage annoncé", 15, |banc| {
        banc.b.lire(|e| e.presents_dans(salon).any(|p| p.id == qui && p.partage))
    });
    banc.b.aller(Ecran::Partage(salon, qui));
    banc.images_neuves("B voit l'écran bouger", GenreVideo::Partage);
}

fn arreter(banc: &mut Banc) {
    let (salon, qui) = (banc.salon, banc.a.moi);
    banc.a.appel(ActionAppel::Partage);
    banc.jusqu_a("partage arrêté", 5, |banc| {
        banc.b.lire(|e| !e.presents_dans(salon).any(|p| p.id == qui && p.partage))
    });
}

#[gpui_kit::test]
#[ignore = "demande essai-reel.sh"]
fn partage(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    let mut banc = Banc::new(cx_a, cx_b);
    let mire = env::var("ONDCORD_MIRE").expect("ONDCORD_MIRE");
    // Un écran 1440p qui bouge, offert par PipeWire pendant une minute.
    let mut commande = Command::new(mire);
    commande.args(["essais::bureau_a_part", "--exact", "--ignored"]).env("ONDCORD_BUREAU", "1");
    let _mire = Programme(commande.stdout(Stdio::null()).spawn().unwrap());
    banc.jusqu_a("mire", 10, |_| dans_le_bac("bureau").exists());
    banc.a.regler(|p| (p.partage_son_pc, p.partage_haut, p.partage_fluide) = (true, false, false));
    banc.en_vocal();
    let (salon, qui) = (banc.salon, banc.a.moi);
    let musique = banc.jouer("ondcord-essai-sortie");
    partager(&mut banc);
    banc.doit_entendre("le son du PC de A chez B", true);

    // Fenêtre de B derrière un jeu ou sur un second écran : l'image et la voix restent.
    banc.b.cx.deactivate_window();
    banc.images_neuves("l'image continue derrière", GenreVideo::Partage);
    assert!(banc.b.lire(|e| !e.fenetre_active && e.fenetre_visible));

    // Réduite : plus rien ne se décode, le son continue.
    banc.b.cx.simulate_visibility_change(WindowVisibility::Hidden);
    banc.jusqu_a("décodage arrêté", 5, |banc| banc.b.decodees() == 0);
    let avant = banc.b.images(qui, GenreVideo::Partage);
    banc.doit_entendre("le son, fenêtre réduite", true);
    assert_eq!(banc.b.images(qui, GenreVideo::Partage), avant);
    banc.b.cx.simulate_visibility_change(WindowVisibility::Visible);
    banc.images_neuves("l'image revient", GenreVideo::Partage);

    // Réduit, puis arrêté par A : B se retrouve au salon, sans rien de plus.
    banc.b.cliquer("incruster");
    assert_eq!(banc.b.lire(|e| (e.ecran, e.petit)), (Ecran::Vocal(salon), Some((salon, qui))));
    banc.images_neuves("le petit lecteur bouge", GenreVideo::Partage);
    arreter(&mut banc);
    banc.jusqu_a("petit lecteur fermé", 5, |banc| banc.b.lire(|e| e.petit.is_none()));
    assert_eq!(banc.b.lire(|e| e.ecran), Ecran::Vocal(salon));
    banc.doit_entendre("plus de son", false);

    partager(&mut banc);
    arreter(&mut banc);
    banc.jusqu_a("fin affichée", 5, |banc| banc.b.montre("retour-fin"));
    banc.b.cliquer("retour-fin");
    assert_eq!(banc.b.lire(|e| e.ecran), Ecran::Vocal(salon));
    drop(musique);
    banc.finir();
}

#[gpui_kit::test]
#[ignore = "demande essai-reel.sh"]
fn webcam(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    let mut banc = Banc::new(cx_a, cx_b);
    let _camera = Programme::lancer(
        "gst-launch-1.0",
        &[
            "-q",
            "videotestsrc",
            "is-live=true",
            "pattern=ball",
            "!",
            "video/x-raw,format=YUY2,width=1280,height=720,framerate=30/1",
            "!",
            "pipewiresink",
            "mode=provide",
            "client-name=webcam",
            "stream-properties=p,media.class=Video/Source,media.role=Camera,node.name=webcam,\
             node.description=Webcam",
        ],
    );
    banc.pendant(1500);
    banc.en_vocal();
    let (salon, qui) = (banc.salon, banc.a.moi);
    let filme = move |banc: &mut Banc| {
        banc.b.lire(|e| e.presents_dans(salon).any(|p| p.id == qui && p.camera))
    };
    assert_eq!(liens("webcam"), 0, "éteinte en arrivant");
    banc.a.appel(ActionAppel::Camera);
    banc.jusqu_a("B sait que A filme", 15, filme);
    // La grille s'ouvre seule : ses vidéos ne s'abonnent que là.
    banc.images_neuves("B voit A bouger dans la grille", GenreVideo::Webcam);
    assert!(liens("webcam") > 0, "elle filme");
    assert!(banc.b.montre(("tuile", qui.0 as usize)));

    banc.a.appel(ActionAppel::Camera);
    banc.jusqu_a("caméra éteinte chez B", 5, |banc| !filme(banc));
    banc.jusqu_a("caméra rendue", 5, |_| liens("webcam") == 0);

    banc.a.appel(ActionAppel::Camera);
    banc.jusqu_a("rallumée", 15, filme);
    banc.images_neuves("B la revoit", GenreVideo::Webcam);
    banc.a.appel(ActionAppel::Raccrocher);
    banc.jusqu_a("A parti", 5, |banc| banc.b.lire(|e| e.presents_dans(salon).count() == 1));
    banc.jusqu_a("caméra rendue en partant", 5, |_| liens("webcam") == 0);
    banc.finir();
}

#[gpui_kit::test]
#[ignore = "demande essai-reel.sh"]
fn touche(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    let mut banc = Banc::new(cx_a, cx_b);
    banc.a.regler(|p| p.touche_parler = true);
    banc.en_vocal();
    let salon = banc.salon;
    let demandes = dans_le_bac("raccourcis");
    // B aussi tient ce micro, pour rien : le sien est coupé.
    let ouverts = liens("a-micro");
    banc.jusqu_a("touches demandées au portail", 10, |_| {
        fs::read_to_string(&demandes).is_ok_and(|d| d.contains("parler|"))
    });
    let _voix = banc.jouer("a-bouche");
    banc.doit_entendre("touche levée", false);
    banc.bureau("Activated parler");
    banc.doit_entendre("touche tenue", true);
    banc.bureau("Deactivated parler");
    banc.doit_entendre("touche relâchée", false);

    // Partir touche tenue : rien ne reste ouvert, ni ne se rouvre en revenant.
    banc.bureau("Activated parler");
    banc.doit_entendre("tenue de nouveau", true);
    banc.a.appel(ActionAppel::Raccrocher);
    banc.jusqu_a("micro rendu", 5, |_| liens("a-micro") * 2 == ouverts);
    banc.doit_entendre("après le départ", false);
    banc.a.etat.update(banc.a.cx, |e, cx| e.rejoindre(salon, cx));
    banc.jusqu_a("de retour", 15, |banc| banc.a.vocal());
    banc.doit_entendre("de retour, sans rien tenir", false);
    banc.bureau("Deactivated parler");
    banc.bureau("Activated parler");
    banc.doit_entendre("la touche marche encore", true);
    banc.finir();
}

#[gpui_kit::test]
#[ignore = "demande essai-reel.sh"]
fn notifications(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    let mut banc = Banc::new(cx_a, cx_b);
    let (general, a, b) = (banc.general, banc.a.moi, banc.b.moi);
    let (client_a, client_b) = (banc.a.client(), banc.b.client());
    let bulles = || -> Vec<String> {
        let lues = fs::read_to_string(dans_le_bac("notifications")).unwrap_or_default();
        lues.lines().map(str::to_owned).collect()
    };
    drop(client_b.demander_ami("Premier"));
    banc.jusqu_a("demande d'ami", 5, |banc| banc.a.lire(|e| !e.relations.is_empty()));
    drop(client_a.accepter_ami(b));
    banc.jusqu_a("amis", 5, |banc| banc.b.lire(|e| e.amis == [a]));
    drop(client_b.conversation(a));
    banc.jusqu_a("conversation", 5, |banc| banc.a.lire(|e| e.conversation(b).is_some()));
    let prive = banc.a.lire(|e| e.conversation(b).unwrap());
    let envoyer = |salon, texte: &str| {
        let envoi = protocole::EnvoiMessage {
            cle: texte.into(),
            texte: texte.into(),
            reponse_a: None,
            pieces_jointes: Vec::new(),
            gif: None,
            autocollant: None,
        };
        drop(client_b.envoyer_message(salon, envoi));
    };
    let mention = format!("viens <@{}>", a.0);

    // Ailleurs dans l'application : le message privé et la mention, pas le reste.
    envoyer(general, "sans mention");
    envoyer(prive, "coucou");
    banc.jusqu_a("message privé notifié", 5, |_| bulles().len() == 1);
    envoyer(general, &mention);
    banc.jusqu_a("mention notifiée", 5, |_| bulles().len() == 2);
    let vues = bulles();
    println!("  {vues:?}");
    assert!(vues[0].starts_with("affiche|1|OndCord|") && vues[0].ends_with("|Second|coucou"));
    assert!(vues[1].ends_with("|Second dans #général|viens @Premier"));

    // Lu : la bulle disparaît. Sous les yeux : pas de nouvelle.
    banc.a.aller(Ecran::Prive(b));
    banc.jusqu_a("bulle retirée", 5, |_| bulles().iter().any(|l| l == "ferme|1"));
    let avant = bulles().len();
    envoyer(prive, "sous les yeux");
    banc.jusqu_a("reçu", 5, |banc| textes(&banc.a.etat, banc.a.cx, prive).len() == 2);
    banc.pendant(500);
    assert_eq!(bulles().len(), avant, "{:?}", bulles());
    // Le même salon, fenêtre derrière : elle prévient.
    banc.a.cx.deactivate_window();
    envoyer(prive, "fenêtre derrière");
    banc.jusqu_a("fenêtre derrière", 5, |_| bulles().len() == avant + 1);

    // Un clic ramène la fenêtre sur le bon salon.
    envoyer(general, &format!("reviens <@{}>", a.0));
    banc.jusqu_a("mention derrière", 5, |_| bulles().len() == avant + 2);
    let numero = bulles()[avant + 1].split('|').nth(1).unwrap().to_owned();
    assert!(!banc.a.lire(|e| e.fenetre_active));
    banc.bureau(&format!("cliquer {numero}"));
    banc.jusqu_a("clic suivi", 5, |banc| {
        banc.a.lire(|e| e.ecran == Ecran::Texte(general) && e.fenetre_active)
    });
    banc.a.aller(Ecran::Prive(b));

    let presence = Some(Presence::NePasDeranger);
    drop(client_a.modifier_profil(ModificationProfil { presence, ..Default::default() }));
    banc.jusqu_a("ne pas déranger", 5, |banc| {
        banc.a.lire(|e| e.utilisateur(a).unwrap().presence == Presence::NePasDeranger)
    });
    let avant = bulles().len();
    envoyer(prive, "chut");
    // Une autre clé que la première : le serveur ne range pas deux fois le même message.
    envoyer(general, &format!("chut <@{}>", a.0));
    banc.jusqu_a("compté sans bruit", 5, |banc| banc.a.lire(|e| e.non_lus(general) >= 1));
    banc.pendant(500);
    assert_eq!(bulles().len(), avant, "{:?}", bulles());
}

#[gpui_kit::test]
#[ignore = "demande essai-reel.sh"]
fn gif(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    let mut banc = Banc::new(cx_a, cx_b);
    let general = banc.general;
    // Le serveur n'a pas de clé : il le dit, et l'application n'offre rien à choisir.
    let demande = banc.a.client().gifs("", 1);
    let refus = banc.a.cx.foreground_executor().block_test(demande).unwrap_err();
    println!("  sans clé : {}", refus.message);
    assert_eq!(refus.code, Some(CodeErreur::PasDisponible));
    banc.a.aller(Ecran::Texte(general));
    banc.b.aller(Ecran::Texte(general));
    banc.a.cliquer("Envoyer un GIF");
    banc.pendant(1000);
    assert!(!banc.a.montre(("trouve", 0usize)));
    banc.a.cx.simulate_keystrokes("escape");

    // Le faux KLIPY à la place du vrai ; le message, lui, passe par le vrai serveur.
    let danse = include_bytes!("../../../../assets/discussion/gif-danse.gif");
    let choisi = Gif {
        adresse: "https://static.klipy.com/danse.gif".into(),
        apercu: "https://static.klipy.com/danse-petit.gif".into(),
        description: "Une danse".into(),
        largeur: 220,
        hauteur: 160,
    };
    let demandees = Arc::new(std::sync::Mutex::new(HashSet::new()));
    for (personne, nom) in [(&mut banc.a, "A"), (&mut banc.b, "B")] {
        let (page, demandees) = (choisi.clone(), demandees.clone());
        let faux = FauxKlipy {
            pages: Arc::new(move |_, _| {
                Ok(PageGifs { gifs: vec![page.clone()], reste_apres: false })
            }),
            images: Arc::new(move |adresse| {
                demandees.lock().unwrap().insert(format!("{nom} {adresse}"));
                Ok(danse.to_vec())
            }),
        };
        personne.cx.update(|_, cx| cx.set_global(faux));
    }
    banc.a.cliquer("Envoyer un GIF");
    banc.jusqu_a("tendances", 5, |banc| banc.a.montre(("trouve", 0usize)));
    banc.a.cliquer(("trouve", 0usize));
    let etat = banc.b.etat.clone();
    banc.jusqu_a("B affiche le GIF", 10, |banc| {
        banc.b.cx.update(|window, cx| {
            window.render_frame(cx);
            let depot = Depot::de(&etat, cx);
            let recu = depot.read(cx).fils.get(&general).and_then(|f| f.messages.last());
            recu.is_some_and(|m| m.gif.as_ref() == Some(&choisi))
                && depot.update(cx, |d, cx| d.gif_affiche(&choisi.adresse, cx))
        })
    });
    assert!(demandees.lock().unwrap().contains("B https://static.klipy.com/danse.gif"));
}

#[gpui_kit::test]
#[ignore = "demande essai-reel.sh"]
fn autocollants(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    let mut banc = Banc::new(cx_a, cx_b);
    let (general, serveur) = (banc.general, banc.a.lire(|e| e.serveur));
    let images = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/discussion");
    banc.a.aller(Ecran::Texte(general));
    banc.b.aller(Ecran::Texte(general));

    // B, simple membre, en ajoute deux depuis le panneau ; A les reçoit.
    for (nombre, image) in ["autocollant-joie.png", "gif-danse.gif"].iter().enumerate() {
        if nombre == 0 {
            banc.b.cliquer("Envoyer un autocollant");
        }
        banc.jusqu_a("bouton d'ajout", 5, |banc| banc.b.montre("ajouter-autocollant"));
        banc.b.cliquer("ajouter-autocollant");
        banc.b.choisir(images.join(image));
        banc.jusqu_a("ajouté", 10, |banc| banc.a.lire(|e| e.autocollants.len() == nombre + 1));
    }
    let colles = banc.a.lire(|e| e.autocollants.clone());
    assert_eq!(colles[1].nom, "gif-danse");

    // A envoie l'animé ; B l'affiche, décodé depuis le serveur.
    banc.a.cliquer("Envoyer un autocollant");
    let vignette = ("autocollant", colles[1].id.0 as usize);
    banc.jusqu_a("vignette", 5, |banc| banc.a.montre(vignette));
    banc.a.cliquer(vignette);
    let etat = banc.b.etat.clone();
    let affiche = move |banc: &mut Banc| {
        banc.b.cx.update(|window, cx| {
            window.render_frame(cx);
            let depot = Depot::de(&etat, cx);
            let recu = depot.read(cx).fils.get(&general).and_then(|f| f.messages.last().cloned());
            let piece = recu.and_then(|m| m.pieces.first().cloned());
            piece.is_some_and(|p| {
                p.nom == "gif-danse"
                    && depot.update(cx, |d, cx| matches!(d.joint(&p, 160, cx), Ok(Some(_))))
            })
        })
    };
    banc.jusqu_a("B affiche l'autocollant", 10, &affiche);

    // A, propriétaire, le supprime : plus dans le panneau, toujours dans le fil.
    banc.a.aller(Ecran::ReglagesServeur(serveur));
    banc.a.cliquer("Autocollants");
    let cle = colles[1].id.0 as usize;
    banc.jusqu_a("page des autocollants", 5, |banc| banc.a.montre(("collant", cle)));
    banc.a.cliquer(("collant", cle));
    banc.a.cliquer(("oui-collant", cle));
    banc.jusqu_a("supprimé", 5, |banc| banc.b.lire(|e| e.autocollants.len() == 1));
    banc.jusqu_a("toujours dans le fil", 5, &affiche);
}

#[gpui_kit::test]
#[ignore = "demande essai-reel.sh"]
fn epingles(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    let mut banc = Banc::new(cx_a, cx_b);
    let general = banc.general;
    banc.a.aller(Ecran::Texte(general));
    banc.b.aller(Ecran::Texte(general));
    ecrire(banc.b.cx, "le code du portail");
    banc.jusqu_a("reçu", 5, |banc| textes(&banc.a.etat, banc.a.cx, general).len() == 1);
    let id = banc.a.cx.update(|_, cx| {
        let depot = Depot::de(&banc.a.etat, cx);
        depot.read(cx).fils[&general].messages[0].id
    });
    // B regarde la liste, vide, avant qu'A n'épingle.
    banc.b.cliquer("Messages épinglés");
    banc.pendant(300);
    let carte = ("epingle", id as usize);
    assert!(!banc.b.montre(carte));
    drop(banc.a.client().epingler(IdMessage(id), true));
    banc.jusqu_a("épinglé chez B", 5, |banc| banc.b.montre(carte));
    // Ouverte après coup, la liste vient du serveur.
    banc.a.cliquer("Messages épinglés");
    banc.jusqu_a("liste chez A", 5, |banc| banc.a.montre(carte));
    drop(banc.a.client().epingler(IdMessage(id), false));
    banc.jusqu_a("retiré partout", 5, |banc| !banc.a.montre(carte) && !banc.b.montre(carte));
}
