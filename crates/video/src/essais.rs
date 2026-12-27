//! De vrais salons LiveKit, à lancer par `essai-video.sh`. La capture est une mire.

use crate::factices::{IMMOBILE, LARGEUR, LENTEUR, OUVERTES, PANNE, Panne};
use crate::*;
use livekit_token::{AccessToken, VideoGrants};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;
use tokio::runtime::Runtime;

const URL: &str = "ws://127.0.0.1:27880";

/// Un salon ouvert comme le fait la crate `audio`, avec un micro muet publié.
pub struct Personne {
    pub moteur: Runtime,
    pub salon: Arc<Room>,
    videos: Option<Videos>,
    signaux: UnboundedReceiver<SignalVideo>,
}

impl Personne {
    pub fn entrer(identite: i64) -> Self {
        let droits = VideoGrants { room_join: true, room: "essai".into(), ..Default::default() };
        let jeton = AccessToken::with_api_key("essai", "secret-d-essai-sans-valeur-0123456789")
            .with_identity(&identite.to_string())
            .with_grants(droits)
            .to_jwt()
            .unwrap();
        let moteur = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let salon = moteur.block_on(async {
            let mut options = RoomOptions::default();
            options.auto_subscribe = false;
            let voix = LocalAudioTrack::create_audio_track(
                "voix",
                livekit::webrtc::audio_source::RtcAudioSource::Native(son::source()),
            );
            let micro =
                TrackPublishOptions { source: TrackSource::Microphone, ..Default::default() };
            options.publish_tracks = vec![(LocalTrack::Audio(voix), micro)];
            let (salon, mut evenements) = Room::connect(URL, &jeton, options).await.unwrap();
            tokio::spawn(async move { while evenements.recv().await.is_some() {} });
            Arc::new(salon)
        });
        let (videos, signaux) = Videos::new(salon.clone());
        Self { moteur, salon, videos: Some(videos), signaux }
    }

    pub fn videos(&self) -> &Videos {
        self.videos.as_ref().unwrap()
    }

    pub fn attendre(&mut self, voulu: impl Fn(&SignalVideo) -> bool) -> Duration {
        let depart = Instant::now();
        loop {
            match self.signaux.try_recv() {
                Ok(signal) => {
                    println!("    {signal:?} après {} ms", depart.elapsed().as_millis());
                    if voulu(&signal) {
                        return depart.elapsed();
                    }
                }
                Err(_) => {
                    assert!(depart.elapsed().as_secs() < 10, "signal attendu jamais reçu");
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
        }
    }

    /// Temps avant la première image de cette vidéo.
    fn premiere(&self, qui: i64, genre: GenreVideo) -> (Duration, ImageVideo) {
        let depart = Instant::now();
        loop {
            if let Some(image) = self.videos().image(qui, genre) {
                return (depart.elapsed(), image);
            }
            assert!(depart.elapsed().as_secs() < 10, "aucune image");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Images par seconde lues comme le ferait l'interface.
    fn lire(&self, qui: i64, genre: GenreVideo, secondes: u64) -> f32 {
        let (depart, mut lues) = (Instant::now(), 0);
        while depart.elapsed().as_secs() < secondes {
            lues += u32::from(self.videos().image(qui, genre).is_some());
            std::thread::sleep(Duration::from_millis(2));
        }
        lues as f32 / secondes as f32
    }

    /// Partage, attend que `chez` le voie bouger, puis arrête.
    fn partager_un_tour(&mut self, chez: &mut Personne) {
        self.videos().partager(demande(30));
        self.attendre(|s| matches!(s, SignalVideo::PartageDemarre { .. }));
        chez.attendre(publiee(1, GenreVideo::Partage));
        let delai = chez.premiere(1, GenreVideo::Partage).0;
        println!("    image après {} ms", delai.as_millis());
        self.videos().arreter_partage();
        self.attendre(|s| *s == SignalVideo::PartageArrete(None));
        chez.attendre(retiree(1, GenreVideo::Partage));
    }

    fn reconnecter(&self) {
        let scenario = livekit::SimulateScenario::FullReconnect;
        self.moteur.block_on(self.salon.simulate_scenario(scenario)).unwrap();
    }

    pub fn sortir(self) {
        let _ = self.moteur.block_on(self.salon.close());
    }
}

pub fn demande(images_par_seconde: u32) -> DemandePartage {
    DemandePartage {
        source: Some("mire".into()),
        hauteur: 1080,
        images_par_seconde,
        debit_bits_s: 8_000_000,
        son: Some(ModeSon::ToutSaufOndCord),
        curseur: true,
    }
}

fn publiee(qui: i64, quoi: GenreVideo) -> impl Fn(&SignalVideo) -> bool {
    move |s| *s == SignalVideo::Publiee { utilisateur: qui, genre: quoi }
}

fn retiree(qui: i64, quoi: GenreVideo) -> impl Fn(&SignalVideo) -> bool {
    move |s| *s == SignalVideo::Retiree { utilisateur: qui, genre: quoi }
}

#[test]
#[ignore = "demande essai-video.sh"]
fn appel_filme() {
    use GenreVideo::{Partage, Webcam};
    let (mut a, mut b) = (Personne::entrer(1), Personne::entrer(2));

    println!("1. partage regardé");
    a.videos().regarder(1, Partage, true);
    a.videos().partager(demande(60));
    a.attendre(|s| matches!(s, SignalVideo::PartageDemarre { .. }));
    b.attendre(publiee(1, Partage));
    assert_eq!(b.lire(1, Partage, 1), 0.0, "rien n'est reçu avant de regarder");
    b.videos().regarder(1, Partage, true);
    let (delai, image) = b.premiere(1, Partage);
    println!("    première image {} ms après l'abonnement : {image:?}", delai.as_millis());
    b.lire(1, Partage, 3);
    let recues = b.lire(1, Partage, 5);
    println!("    {recues} i/s, {:#?}", b.videos().mesures());
    println!("    envoi {:#?}", a.videos().mesures());
    assert!(recues > 25.0);
    assert!(a.videos().image(1, Partage).is_some(), "aperçu local");

    println!("2. fenêtre redimensionnée, puis écran immobile");
    LARGEUR.store(1280, Relaxed);
    let depart = Instant::now();
    while b.premiere(1, Partage).1.largeur != 1280 {
        assert!(depart.elapsed().as_secs() < 5, "la taille ne suit pas");
    }
    println!("    nouvelle taille reçue après {} ms", depart.elapsed().as_millis());
    IMMOBILE.store(true, Relaxed);
    let immobiles = b.lire(1, Partage, 2);
    println!("    {immobiles} i/s immobile");

    println!("3. ne plus regarder, puis revenir");
    b.videos().regarder(1, Partage, false);
    assert_eq!(b.lire(1, Partage, 2), 0.0);
    assert_eq!(b.videos().mesures().receptions, []);
    b.videos().regarder(1, Partage, true);
    println!("    image de retour après {} ms", b.premiere(1, Partage).0.as_millis());
    let mut c = Personne::entrer(3);
    c.attendre(publiee(1, Partage));
    c.videos().regarder(1, Partage, true);
    println!("    image d'un nouveau venu après {} ms", c.premiere(1, Partage).0.as_millis());
    IMMOBILE.store(false, Relaxed);

    println!("4. webcam");
    a.videos().webcam(Some(None));
    a.attendre(|s| *s == SignalVideo::WebcamDemarree);
    b.attendre(publiee(1, Webcam));
    b.videos().regarder(1, Webcam, true);
    println!("    première image après {} ms", b.premiere(1, Webcam).0.as_millis());
    b.lire(1, Webcam, 2);
    println!("    {} i/s, {:#?}", b.lire(1, Webcam, 3), b.videos().mesures());
    a.videos().webcam(Some(Some("absente".into())));
    a.attendre(|s| matches!(s, SignalVideo::WebcamArretee(Some(_))));
    b.attendre(retiree(1, Webcam));
    // Une seule caméra par programme : B l'a une fois que A l'a rendue.
    b.videos().webcam(Some(None));
    b.attendre(|s| *s == SignalVideo::WebcamDemarree);

    println!("5. la fenêtre partagée se ferme");
    LARGEUR.store(0, Relaxed);
    a.attendre(|s| matches!(s, SignalVideo::PartageArrete(Some(_))));
    b.attendre(retiree(1, Partage));
    LARGEUR.store(1920, Relaxed);

    println!("6. un partage en remplace un autre, puis tout est lâché");
    a.videos().partager(demande(30));
    a.videos().partager(demande(30));
    a.attendre(|s| *s == SignalVideo::PartageArrete(None));
    a.attendre(|s| matches!(s, SignalVideo::PartageDemarre { .. }));
    b.attendre(publiee(1, Partage));
    let depart = Instant::now();
    drop(a.videos.take());
    println!("    lâché en {} µs", depart.elapsed().as_micros());
    a.attendre(|s| *s == SignalVideo::PartageArrete(None));
    while !matches!(a.signaux.try_recv(), Err(futures_channel::mpsc::TryRecvError::Closed)) {
        assert!(depart.elapsed().as_secs() < 5, "le fil ne finit pas");
    }
    println!("    tout est arrêté après {} ms", depart.elapsed().as_millis());
    b.attendre(retiree(1, Partage));
    assert_eq!(OUVERTES.load(Relaxed), 1, "seule la caméra de B reste ouverte");

    println!("7. le salon se ferme");
    let _ = b.moteur.block_on(b.salon.close());
    b.attendre(|s| matches!(s, SignalVideo::WebcamArretee(Some(_))));
    assert_eq!(OUVERTES.load(Relaxed), 0);
    a.sortir();
    c.sortir();
}

/// Le SDK bloque tous les partages suivants si une négociation est abandonnée en route.
#[test]
#[ignore = "demande essai-video.sh"]
fn partager_encore_et_encore() {
    let (mut a, mut b) = (Personne::entrer(1), Personne::entrer(2));
    b.videos().regarder(1, GenreVideo::Partage, true);
    for tour in 0..12 {
        println!("tour {tour}");
        a.partager_un_tour(&mut b);
        if tour % 2 == 1 {
            // Lâché en plein partage, puis recréé dans le même salon.
            a.videos().partager(demande(30));
            a.attendre(|s| matches!(s, SignalVideo::PartageDemarre { .. }));
            drop(a.videos.take());
            let (videos, signaux) = Videos::new(a.salon.clone());
            (a.videos, a.signaux) = (Some(videos), signaux);
        }
    }
    a.sortir();
    b.sortir();
}

#[test]
#[ignore = "demande essai-video.sh"]
fn reconnexion_complete() {
    let (mut a, mut b) = (Personne::entrer(1), Personne::entrer(2));
    b.videos().regarder(1, GenreVideo::Partage, true);
    a.videos().partager(demande(30));
    a.attendre(|s| matches!(s, SignalVideo::PartageDemarre { .. }));
    b.premiere(1, GenreVideo::Partage);
    for tour in 0..6 {
        let qui = if tour % 2 == 0 { &a } else { &b };
        qui.reconnecter();
        // Le temps que l'ancienne connexion soit remplacée.
        b.lire(1, GenreVideo::Partage, 2);
        let recues = b.lire(1, GenreVideo::Partage, 2);
        println!("tour {tour} : {recues} i/s");
        assert!(recues > 25.0);
    }
    drop(a.videos.take());
    a.attendre(|s| *s == SignalVideo::PartageArrete(None));
    b.attendre(retiree(1, GenreVideo::Partage));
    a.sortir();
    b.sortir();
}

#[test]
#[ignore = "demande essai-video.sh"]
fn encodeur_en_panne() {
    let (mut a, b) = (Personne::entrer(1), Personne::entrer(2));
    b.videos().regarder(1, GenreVideo::Partage, true);
    for panne in [Panne::AuReglage, Panne::ApresImages(0), Panne::ApresImages(60), Panne::Muet] {
        println!("{panne:?}");
        *verrou(&PANNE) = Some(panne);
        a.videos().partager(demande(30));
        a.attendre(|s| match s {
            SignalVideo::PartageDemarre { encodeur, .. } => !encodeur.materiel,
            SignalVideo::PartageArrete(fin) => panic!("partage coupé : {fin:?}"),
            _ => false,
        });
        let depart = Instant::now();
        while b.lire(1, GenreVideo::Partage, 1) < 25.0 {
            assert!(depart.elapsed().as_secs() < 5, "le logiciel ne prend pas la suite");
        }
        a.videos().arreter_partage();
        a.attendre(|s| *s == SignalVideo::PartageArrete(None));
    }
    a.sortir();
    b.sortir();
}

/// L'ancienne caméra finit d'être retirée avant que la nouvelle s'annonce, même sur un réseau lent.
#[test]
#[ignore = "demande essai-video.sh"]
fn changer_de_camera() {
    use SignalVideo::{WebcamArretee, WebcamDemarree};
    let (mut a, b) = (Personne::entrer(1), Personne::entrer(2));
    b.videos().regarder(1, GenreVideo::Webcam, true);
    LENTEUR.store(500, Relaxed);
    a.videos().webcam(Some(None));
    a.attendre(|s| *s == WebcamDemarree);
    for tour in 0..6 {
        println!("tour {tour}");
        a.videos().webcam(Some(None));
        for attendu in [WebcamArretee(None), WebcamDemarree] {
            a.attendre(|s| {
                assert_eq!(*s, attendu);
                true
            });
        }
    }
    // Trois changements sans attendre : la dernière caméra filme encore après le calme.
    let mut allumee = true;
    for _ in 0..3 {
        a.videos().webcam(Some(None));
    }
    b.lire(1, GenreVideo::Webcam, 4);
    while let Ok(signal) = a.signaux.try_recv() {
        println!("    {signal:?}");
        allumee = signal == WebcamDemarree;
    }
    assert!(allumee, "le dernier signal annonce la caméra éteinte");
    assert_eq!(OUVERTES.load(Relaxed), 1);
    assert!(b.lire(1, GenreVideo::Webcam, 2) > 25.0);
    LENTEUR.store(0, Relaxed);
    a.sortir();
    b.sortir();
}
