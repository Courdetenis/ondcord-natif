//! Deux applications entières contre un vrai serveur et un vrai LiveKit, avec leurs images. La voix
//! est un son fabriqué : aucun micro ne s'ouvre et rien ne s'entend, sur les trois systèmes.
//!
//! Se lance par `crates/interface/essai-a-deux.sh`.

mod jeux;

use std::{
    cell::RefCell,
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use audio::Signal;
use client_reseau::{Client, Liaison, Reponse};
use futures::StreamExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Entity, HeadlessAppContext, MouseButton, MouseDownEvent,
    MouseUpEvent, PlatformInput, base::Root, point, px, size,
};
use livekit::{
    options::TrackPublishOptions,
    prelude::*,
    webrtc::{
        audio_frame::AudioFrame,
        audio_source::{AudioSourceOptions, native::NativeAudioSource},
        audio_stream::native::NativeAudioStream,
    },
};
use media_api::{Canal, MoteurAudio, NiveauxMicro, Peripheriques, ReglagesAudio, Resultat};
use protocole::{
    AccesVocal, AjoutSon, Ambiance, Chapeau, Connexion, Couleur, CouleurPad, CreationInvitation,
    CreationServeur, Decor, Effet, EnvoiMessage, Famille, Geste, IdSalon, IdUtilisateur,
    ImageServeur, Inscription, MessageClient, ModificationProfil, ModificationSalon, Recette,
    Secret,
};

use crate::{
    appel::{GesteRecu, Phase, SonJoue},
    application::Application,
    etat::{Ecran, Etat, Superposition},
    faux_serveur::EnMemoire,
    images::Moteur,
    ressources::Ressources,
    surcouche::essais::{jouer, niveau_montre},
};

/// Le salon LiveKit tenu par un faux micro. Mêmes pistes que la vraie voix.
struct Voix {
    parle: Arc<AtomicBool>,
    niveaux: Arc<Mutex<HashMap<i64, f32>>>,
    salon: Arc<Room>,
    fil: tokio::runtime::Handle,
}

impl Voix {
    async fn entrer(acces: AccesVocal) -> Self {
        let (salon, mut evenements) =
            Room::connect(&acces.url, &acces.jeton.0, RoomOptions::default()).await.unwrap();
        let salon = Arc::new(salon);
        let niveaux = Arc::<Mutex<HashMap<i64, f32>>>::default();
        let recus = niveaux.clone();
        tokio::spawn(async move {
            while let Some(evenement) = evenements.recv().await {
                let RoomEvent::TrackSubscribed {
                    track: RemoteTrack::Audio(piste),
                    participant,
                    ..
                } = evenement
                else {
                    continue;
                };
                let (qui, recus) =
                    (participant.identity().as_str().parse().unwrap(), recus.clone());
                tokio::spawn(async move {
                    let mut flux = NativeAudioStream::new(piste.rtc_track(), 48_000, 1);
                    while let Some(trame) = flux.next().await {
                        let n = trame.data.len().max(1) as f32;
                        let carres: f32 =
                            trame.data.iter().map(|v| (f32::from(*v) / 32_768.).powi(2)).sum();
                        recus.lock().unwrap().insert(qui, ((carres / n).sqrt() * 3.).min(1.));
                    }
                });
            }
        });
        let source = NativeAudioSource::new(AudioSourceOptions::default(), 48_000, 1, 100);
        let piste =
            LocalAudioTrack::create_audio_track("voix", RtcAudioSource::Native(source.clone()));
        let options = TrackPublishOptions { source: TrackSource::Microphone, ..Default::default() };
        salon.local_participant().publish_track(LocalTrack::Audio(piste), options).await.unwrap();
        let parle = Arc::<AtomicBool>::default();
        let bouche = parle.clone();
        tokio::spawn(async move {
            // Un la grave coupé en syllabes.
            for bloc in 0u64.. {
                let fort = if bouche.load(Relaxed) && bloc % 30 < 22 { 9_000. } else { 0. };
                let onde = |i: u64| (((bloc * 480 + i) as f64 * 0.0288).sin() * fort) as i16;
                let trame = AudioFrame {
                    data: (0..480).map(onde).collect::<Vec<_>>().into(),
                    sample_rate: 48_000,
                    num_channels: 1,
                    samples_per_channel: 480,
                };
                if source.capture_frame(&trame).await.is_err() {
                    return;
                }
            }
        });
        Self { parle, niveaux, salon, fil: tokio::runtime::Handle::current() }
    }
}

impl Drop for Voix {
    /// Raccroche comme le vrai moteur : le serveur l'apprend tout de suite.
    fn drop(&mut self) {
        let salon = self.salon.clone();
        self.fil.spawn(async move { salon.close().await });
    }
}

impl MoteurAudio for Voix {
    fn peripheriques(&self) -> Resultat<Peripheriques> {
        Ok(Peripheriques::default())
    }
    fn regler(&mut self, _: ReglagesAudio) -> Resultat<()> {
        Ok(())
    }
    fn couper_micro(&mut self, _: bool) {}
    fn sourdine(&mut self, _: bool) {}
    fn touche_parler(&mut self, _: bool) {}
    fn volume(&mut self, _: Canal, _: f32) {}
    fn niveaux_micro(&self) -> NiveauxMicro {
        let parle = self.parle.load(Relaxed);
        let envoye = if parle { 0.6 } else { 0. };
        NiveauxMicro { capte: envoye, envoye, parle }
    }
    fn niveau_personne(&self, qui: i64) -> f32 {
        self.niveaux.lock().unwrap().get(&qui).copied().unwrap_or(0.)
    }
    fn jouer_son(&mut self, _: Arc<[f32]>) {}
    fn jouer_son_stereo(&mut self, _: Arc<[f32]>) {}
}

impl Moteur for Voix {}

/// Une application, sa fenêtre et ce qu'elle a reçu.
struct Poste {
    cx: HeadlessAppContext,
    fenetre: AnyWindowHandle,
    etat: Entity<Etat>,
    client: Client,
    gestes: Rc<RefCell<Vec<(IdUtilisateur, Geste)>>>,
    sons: Rc<RefCell<usize>>,
    images: PathBuf,
}

#[cfg(windows)]
fn rendu() -> gpui_kit::Result<Option<Box<dyn gpui_kit::PlatformHeadlessRenderer>>> {
    Ok(Some(Box::new(gpui_renderer_wgpu::WgpuHeadlessRenderer::new()?)))
}
#[cfg(windows)]
fn textes() -> Arc<dyn gpui_kit::PlatformTextSystem> {
    Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("Figtree"))
}
#[cfg(not(windows))]
use gpui_kit::platform::current_headless_renderer as rendu;
#[cfg(not(windows))]
fn textes() -> Arc<dyn gpui_kit::PlatformTextSystem> {
    gpui_kit::platform::current_platform(true).text_system()
}

impl Poste {
    fn ouvrir(dossier: &Path, trousseau: &Arc<EnMemoire>, images: &Path) -> Self {
        let mut cx = HeadlessAppContext::with_platform(textes(), Arc::new(Ressources), rendu);
        // Les réponses arrivent d'un autre fil.
        cx.allow_parking();
        cx.update(|cx| {
            crate::initialiser(cx).unwrap();
            crate::preferences::modifier(cx, |p| p.sons = false);
        });
        let (client, nouvelles) =
            Client::demarrer_avec(dossier.join("cache"), trousseau.clone()).unwrap();
        let mut etat = None;
        let (recu, vers) = (client.clone(), &mut etat);
        let fenetre = cx
            .open_window(size(px(1440.), px(900.)), |window, cx| {
                let vue = cx.new(|cx| Application::reelle(recu, nouvelles, window, cx));
                *vers = Some(vue.read(cx).etat.clone());
                cx.new(|cx| Root::new(vue, window, cx))
            })
            .unwrap()
            .into();
        let etat: Entity<Etat> = etat.unwrap();
        let gestes = Rc::<RefCell<Vec<_>>>::default();
        let sons = Rc::<RefCell<usize>>::default();
        cx.update(|cx| {
            let g = gestes.clone();
            cx.subscribe(&etat, move |_, e: &GesteRecu, _| g.borrow_mut().push((e.par, e.geste)))
                .detach();
            let s = sons.clone();
            cx.subscribe(&etat, move |_, _: &SonJoue, _| *s.borrow_mut() += 1).detach();
        });
        Self { cx, fenetre, etat, client, gestes, sons, images: images.into() }
    }
    fn lire<T>(&self, lire: impl FnOnce(&Etat) -> T) -> T {
        self.cx.read_entity(&self.etat, |e, _| lire(e))
    }
    fn demander<T: Send + 'static>(&mut self, reponse: Reponse<T>) -> T {
        self.cx.foreground_executor().block_test(reponse).unwrap()
    }
    fn tourner(&mut self, pas: Duration) {
        self.cx.run_until_parked();
        std::thread::sleep(pas);
        self.cx.advance_clock(pas);
    }
    #[track_caller]
    fn attendre(&mut self, quoi: &str, vrai: impl Fn(&Self) -> bool) -> Duration {
        let debut = Instant::now();
        while debut.elapsed() < Duration::from_secs(10) {
            self.cx.run_until_parked();
            if vrai(self) {
                return debut.elapsed();
            }
            self.tourner(Duration::from_millis(5));
        }
        panic!("{quoi} : rien au bout de dix secondes, {:?}", self.lire(|e| e.avis.clone()));
    }
    fn dessiner(&mut self) {
        self.cx.run_until_parked();
        self.cx
            .update_window(self.fenetre, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
        self.tourner(Duration::from_millis(40));
    }
    /// Laisse la vue vivre `duree`, puis l'enregistre.
    fn photo(&mut self, nom: &str, duree: Duration) {
        let debut = Instant::now();
        while debut.elapsed() < duree {
            self.dessiner();
        }
        let image = self.cx.capture_screenshot(self.fenetre).unwrap();
        image.save(self.images.join(format!("{nom}.png"))).unwrap();
    }
    fn aller(&mut self, ecran: Ecran) {
        self.cx.update_entity(&self.etat, |e, cx| {
            e.superposition = None;
            e.aller(ecran, cx);
        });
    }
    fn cliquer(&mut self, x: f32, y: f32) {
        let position = point(px(x), px(y));
        self.dessiner();
        self.cx
            .update_window(self.fenetre, |_, window, cx| {
                let (button, click_count) = (MouseButton::Left, 1);
                window.dispatch_event(
                    PlatformInput::MouseDown(MouseDownEvent {
                        button,
                        position,
                        click_count,
                        ..Default::default()
                    }),
                    cx,
                );
                window.dispatch_event(
                    PlatformInput::MouseUp(MouseUpEvent {
                        button,
                        position,
                        click_count,
                        ..Default::default()
                    }),
                    cx,
                );
            })
            .unwrap();
    }
    /// Par le même chemin que l'application, avec le faux micro à la place du vrai.
    fn en_vocal(&mut self, salon: IdSalon, tokio: &tokio::runtime::Runtime) -> Arc<AtomicBool> {
        let acces = self.client.acces_vocal(salon);
        let acces = self.demander(acces);
        let voix = tokio.block_on(Voix::entrer(acces));
        let parle = voix.parle.clone();
        self.cx.update_entity(&self.etat, |e, cx| {
            e.vocal = Some(salon);
            e.ligne_d_essai(voix, cx);
            e.signal_d_essai(Signal::Connecte, cx);
            assert_eq!(e.phase(), Some(Phase::Dedans));
            e.aller(Ecran::Vocal(salon), cx);
        });
        parle
    }
}

fn recette(p: &Poste, qui: IdUtilisateur) -> Option<Recette> {
    p.lire(|e| e.utilisateur(qui).map(|u| u.bonhomme))
}

#[test]
#[ignore = "demande essai-a-deux.sh"]
fn a_deux() {
    let adresse = env::var("ONDCORD_ESSAI").expect("ONDCORD_ESSAI");
    let secret = env::var("ONDCORD_ESSAI_SECRET").expect("ONDCORD_ESSAI_SECRET");
    let images = PathBuf::from(env::var("ONDCORD_IMAGES").expect("ONDCORD_IMAGES"));
    fs::create_dir_all(&images).unwrap();
    let dossier = env::temp_dir().join(format!("ondcord-a-deux-{}", std::process::id()));
    let (trousseau_a, trousseau_b) = <(Arc<EnMemoire>, Arc<EnMemoire>)>::default();
    let tokio = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();

    // Un serveur, puis un ami qui s'inscrit et fait son bonhomme.
    let mut a = Poste::ouvrir(&dossier.join("a"), &trousseau_a, &images);
    let demande = Connexion { pseudo: "Premier".into(), mot_de_passe: Secret(secret) };
    let reponse = a.client.connexion(&adresse, demande);
    a.demander(reponse);
    a.attendre("connexion", |a| a.lire(|e| e.liaison) == Some(Liaison::EnLigne));
    let demande = CreationServeur {
        nom: "Les Essais".into(),
        image: ImageServeur::Canape,
        ambiance: Ambiance::default(),
        inviter: Vec::new(),
    };
    let reponse = a.client.creer_serveur(demande);
    let serveur = a.demander(reponse).id;
    a.attendre("salons", |a| a.lire(|e| e.salons_de(serveur, true).next().is_some()));
    let (general, vocal) = a.lire(|e| {
        let premier = |vocal| e.salons_de(serveur, vocal).next().unwrap().id;
        (premier(false), premier(true))
    });
    let reponse = a
        .client
        .creer_invitation(serveur, CreationInvitation { utilisations: Some(1), duree_s: None });
    let code = a.demander(reponse).code;
    let mut b = Poste::ouvrir(&dossier.join("b"), &trousseau_b, &images);
    let demande = Inscription {
        invitation: Some(code),
        pseudo: "Second".into(),
        mot_de_passe: Secret("un mot de passe bien long".into()),
        email: None,
    };
    let reponse = b.client.inscription(&adresse, demande);
    b.demander(reponse);
    b.attendre("inscription", |b| b.lire(|e| e.liaison) == Some(Liaison::EnLigne));
    let (moi_a, moi_b) = (a.lire(|e| e.moi), b.lire(|e| e.moi));
    let voulue = Recette {
        c1: Couleur::Violet,
        chapeau: Chapeau::Couronne,
        effet: Effet::Coeurs,
        ..Recette::de(Famille::Poils)
    };
    let demande = ModificationProfil {
        pseudo: None,
        description: None,
        bonhomme: Some(voulue),
        presence: None,
        presence_jusqu_a: None,
        statut: None,
    };
    let reponse = b.client.modifier_profil(demande);
    b.demander(reponse);
    a.attendre("bonhomme de l'ami", |a| recette(a, moi_b) == Some(voulue));
    b.attendre("mon bonhomme", |b| recette(b, moi_b) == Some(voulue));

    // Un message, et sa réaction une fois tous deux en vocal.
    a.aller(Ecran::Texte(general));
    b.aller(Ecran::Texte(general));
    b.dessiner();
    let envoi = EnvoiMessage {
        cle: "essai-a-deux".into(),
        texte: "Je suis là !".into(),
        reponse_a: None,
        pieces_jointes: Vec::new(),
        gif: None,
        autocollant: None,
    };
    let reponse = b.client.envoyer_message(general, envoi);
    let message = b.demander(reponse).id;
    a.photo("1-liste-et-message-vus-par-a", Duration::from_secs(1));
    a.cx.update_entity(&a.etat, |e, cx| e.ouvrir(Superposition::Profil(moi_b), cx));
    a.photo("2-profil-vu-par-a", Duration::from_secs(1));

    let _bouche_a = a.en_vocal(vocal, &tokio);
    b.attendre("entrée du premier", |b| b.lire(|e| e.presents_dans(vocal).count()) == 1);
    let bouche_b = b.en_vocal(vocal, &tokio);
    let deux = |p: &Poste| p.lire(|e| e.presents_dans(vocal).count()) == 2;
    a.attendre("présence de l'ami", deux);
    b.attendre("présence de l'ami", deux);
    a.photo("3-vocal-vu-par-a", Duration::from_secs(2));

    // L'un parle : l'autre l'entend, et son bonhomme le voit.
    bouche_b.store(true, Relaxed);
    let niveau =
        |p: &Poste| p.lire(|e| e.presents_dans(vocal).find(|p| p.id == moi_b).map(|p| p.niveau));
    let voix = a.attendre("voix", |a| niveau(a) > Some(0.1));
    println!("voix reçue en {voix:?}, niveau {:?}", niveau(&a));
    a.photo("4-second-parle-vu-par-a", Duration::from_millis(1500));
    bouche_b.store(false, Relaxed);
    a.attendre("silence", |a| niveau(a) == Some(0.));

    // Il joue, fenêtre réduite : sa surcouche montre le bon bonhomme, et lui seul.
    let gardien = a.cx.update(|cx| jouer(&a.etat, cx));
    let montre = |p: &Poste, qui| p.cx.read_entity(&gardien, |g, cx| niveau_montre(g, qui, cx));
    a.attendre("surcouche", |a| montre(a, moi_b) == Some(0.) && montre(a, moi_a) == Some(0.));
    bouche_b.store(true, Relaxed);
    let voix = a.attendre("voix en jeu", |a| montre(a, moi_b) > Some(0.1));
    assert_eq!(montre(&a, moi_a), Some(0.));
    println!("voix vue par-dessus le jeu en {voix:?}");
    bouche_b.store(false, Relaxed);
    a.attendre("silence en jeu", |a| montre(a, moi_b) == Some(0.));
    drop(gardien);
    a.cx.update_entity(&a.etat, |e, _| e.fenetre_visible = true);

    // Cinq coucous, un par seconde au plus.
    let mut delais = Vec::new();
    for _ in 0..5 {
        std::thread::sleep(Duration::from_millis(1100));
        a.gestes.borrow_mut().clear();
        b.client.signaler(MessageClient::Geste { geste: Geste::Salut });
        delais.push(a.attendre("coucou", |a| !a.gestes.borrow().is_empty()));
        assert_eq!(*a.gestes.borrow(), [(moi_b, Geste::Salut)]);
    }
    println!("coucous reçus en {delais:?}");
    assert!(delais.iter().all(|d| *d < Duration::from_millis(200)), "{delais:?}");
    a.photo("5-coucou-vu-par-a", Duration::from_millis(3500));
    b.client.signaler(MessageClient::Geste { geste: Geste::Salut });
    a.gestes.borrow_mut().clear();
    a.attendre("dernier coucou", |a| !a.gestes.borrow().is_empty());
    a.photo("5-coucou-vu-par-a", Duration::from_millis(350));

    // Une réaction sur son message : l'auteur la vit chez les deux.
    a.gestes.borrow_mut().clear();
    let reponse = a.client.reagir(message, "heart", true);
    a.demander(reponse);
    for p in [&mut a, &mut b] {
        p.attendre("réaction", |p| p.gestes.borrow().last() == Some(&(moi_b, Geste::Coeur)));
    }

    // Un son : tout le monde danse, des deux côtés.
    let son = AjoutSon {
        nom: "Essai".into(),
        icone: "star".into(),
        couleur: CouleurPad::Ciel,
        debut_ms: 0,
        fin_ms: 400,
        volume: 1.,
        reaction: Some(Geste::Danse),
    };
    let octets = fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../serveur/essais/son.ogg"));
    let reponse = a.client.ajouter_son(serveur, son, octets.unwrap());
    let son = a.demander(reponse).id;
    b.attendre("son ajouté", |b| b.lire(|e| e.sons.iter().any(|s| s.id == son)));
    b.client.signaler(MessageClient::JouerSon { son });
    a.attendre("son joué", |a| *a.sons.borrow() == 1);
    a.photo("6-danse-vue-par-a", Duration::from_millis(700));
    b.attendre("son joué", |b| *b.sons.borrow() == 1);

    // La pièce change pour les deux.
    let demande =
        ModificationSalon { nom: None, decor: Some(Decor::Lagon), places: None, reserve_a: None };
    let reponse = a.client.modifier_salon(vocal, demande);
    a.demander(reponse);
    let lagon = |p: &Poste| {
        let genre = p.lire(|e| e.salon(vocal).map(|s| s.genre));
        genre == Some(protocole::GenreSalon::Vocal { decor: Decor::Lagon })
    };
    a.attendre("lagon", lagon);
    b.attendre("lagon", lagon);
    a.photo("7-lagon-vu-par-a", Duration::from_secs(2));
    b.photo("8-lagon-vu-par-b", Duration::from_secs(2));
    // Le bouton « Grille » de l'en-tête.
    a.cliquer(1374. - 88., 58.);
    a.photo("9-grille-vue-par-a", Duration::from_secs(1));

    // Il se change en plein appel, puis s'en va.
    let voulue = Recette { chapeau: Chapeau::Rien, ..voulue };
    let demande = ModificationProfil {
        pseudo: None,
        description: None,
        bonhomme: Some(voulue),
        presence: None,
        presence_jusqu_a: None,
        statut: None,
    };
    let reponse = b.client.modifier_profil(demande);
    b.demander(reponse);
    a.attendre("nouvelle tenue", |a| recette(a, moi_b) == Some(voulue));
    b.cx.update_entity(&b.etat, |e, _| e.quitter_ligne());
    a.attendre("départ", |a| a.lire(|e| e.presents_dans(vocal).count()) == 1);

    // Fermer, rouvrir : la session, le serveur, les messages et les bonshommes sont là.
    drop((a, b));
    let mut a = Poste::ouvrir(&dossier.join("a"), &trousseau_a, &images);
    a.attendre("retour", |a| a.lire(|e| e.liaison) == Some(Liaison::EnLigne));
    assert_eq!(a.lire(|e| e.moi), moi_a);
    assert_eq!(recette(&a, moi_b), Some(voulue));
    assert!(lagon(&a) && a.lire(|e| e.sons.iter().any(|s| s.id == son)));
    a.aller(Ecran::Texte(general));
    a.photo("10-apres-relance", Duration::from_secs(1));
    drop(a);
    _ = fs::remove_dir_all(dossier);
}
