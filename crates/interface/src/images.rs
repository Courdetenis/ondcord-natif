//! Les vidéos de l'appel : mon partage, ma webcam, ce que montrent les autres. Et l'aperçu de la
//! caméra hors appel.
//!
//! Une image neuve ne redessine que la vue qui la montre. Fenêtre derrière : plus d'abonnement ni de
//! décodage, le son des partages continue.

use std::{
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::Duration,
};

use futures::{
    StreamExt as _,
    channel::mpsc::{UnboundedReceiver, unbounded},
};
use gpui_kit::{
    App, Context, Entity, EventEmitter, SharedString, Task, WeakEntity, Window, div, prelude::*,
};
use media_api::{ImageVideo, MoteurAudio, Webcam};
use protocole::IdUtilisateur;
use rendu_video::Ecran;
use video::{DemandePartage, GenreVideo, MesuresVideo, SignalVideo, Videos};

use crate::{
    etat::Etat,
    jetons::{self, e},
    preferences::preferences,
    theme::couleurs,
};

/// L'écran et la caméra de cet ordinateur.
#[cfg(not(test))]
pub(crate) mod systeme {
    pub use video::{EssaiWebcam, apercu, choix_source, sources, webcams};
}

/// Un essai n'ouvre jamais l'écran ni la caméra de la personne qui le lance.
#[cfg(test)]
pub(crate) mod systeme {
    use std::sync::Mutex;

    use media_api::{
        ChoixSource, GenreSource, ImageVideo, Resultat, SourceEcran, Webcam, factice::image_test,
    };

    // Dans le bac à sable, le vrai chemin mène à un faux bureau.
    pub fn choix_source() -> ChoixSource {
        if crate::essai_reel::bac() {
            return video::choix_source();
        }
        ChoixSource::Application
    }

    pub fn sources() -> Resultat<Vec<SourceEcran>> {
        if crate::essai_reel::bac() {
            return video::sources();
        }
        let source = |i: usize| SourceEcran {
            id: i.to_string(),
            nom: format!("Fenêtre {i}"),
            genre: GenreSource::Fenetre { processus: Some(i as u32) },
        };
        Ok((1..=6).map(source).collect())
    }

    pub fn apercu(source: &str) -> Resultat<ImageVideo> {
        Ok(image_test(640, 360, source.len() as u32 * 9, 0))
    }

    pub fn webcams() -> Resultat<Vec<Webcam>> {
        Ok(["a", "b"].map(|id| Webcam { id: id.into(), nom: format!("Caméra {id}") }).into())
    }

    thread_local! {
        /// Caméras allumées par cet essai.
        pub static ALLUMEES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    impl Drop for EssaiWebcam {
        fn drop(&mut self) {
            ALLUMEES.set(ALLUMEES.get() - 1);
        }
    }

    /// Une image et plus rien ; aucune pour la caméra « b ».
    pub struct EssaiWebcam(Mutex<Option<ImageVideo>>, Option<String>);

    impl EssaiWebcam {
        pub fn demarrer(camera: Option<String>, reveil: Box<dyn Fn() + Send + Sync>) -> Self {
            ALLUMEES.set(ALLUMEES.get() + 1);
            reveil();
            match camera.as_deref() {
                Some("b") => Self(Mutex::new(None), Some("La caméra est prise.".into())),
                _ => Self(Mutex::new(Some(image_test(640, 360, 20, 0))), None),
            }
        }
        pub fn image(&self) -> Option<ImageVideo> {
            self.0.lock().unwrap().take()
        }
        pub fn erreur(&self) -> Option<String> {
            self.1.clone()
        }
    }
}

/// Vrai dès qu'une vidéo a été montrée, pour [`laisser_finir`].
static MONTREE: AtomicBool = AtomicBool::new(false);

/// À attendre entre la dernière image et la fin du programme : un fil de GPUI garde encore la carte
/// graphique, et le pilote NVIDIA plante une fois sur cinq si le programme finit avant lui.
pub(crate) fn laisser_finir(cx: &App) -> Task<()> {
    match MONTREE.load(Relaxed) {
        true => cx.background_executor().timer(Duration::from_millis(500)),
        false => Task::ready(()),
    }
}

/// Une vidéo à la fois par personne et par genre.
pub(crate) type Cle = (IdUtilisateur, GenreVideo);

/// La vidéo d'un appel. Les essais ont la leur : [`Videos`] demande un vrai salon.
pub(crate) trait Flux {
    fn partager(&self, demande: DemandePartage);
    fn arreter_partage(&self);
    fn webcam(&self, camera: Option<Option<String>>);
    fn regarder(&self, utilisateur: i64, genre: GenreVideo, visible: bool);
    fn sur_image(&self, reveil: Box<dyn Fn() + Send + Sync>);
    fn image(&self, utilisateur: i64, genre: GenreVideo) -> Option<ImageVideo>;
    fn mesures(&self) -> MesuresVideo;
}

impl Flux for Videos {
    fn partager(&self, demande: DemandePartage) {
        self.partager(demande);
    }
    fn arreter_partage(&self) {
        self.arreter_partage();
    }
    fn webcam(&self, camera: Option<Option<String>>) {
        self.webcam(camera);
    }
    fn regarder(&self, utilisateur: i64, genre: GenreVideo, visible: bool) {
        self.regarder(utilisateur, genre, visible);
    }
    fn sur_image(&self, reveil: Box<dyn Fn() + Send + Sync>) {
        self.sur_image(reveil);
    }
    fn image(&self, utilisateur: i64, genre: GenreVideo) -> Option<ImageVideo> {
        self.image(utilisateur, genre)
    }
    fn mesures(&self) -> MesuresVideo {
        self.mesures()
    }
}

/// Le vocal, et la vidéo qui passe par le même salon.
pub(crate) trait Moteur: MoteurAudio {
    /// Absent avant la connexion.
    fn videos(&self) -> Option<(Box<dyn Flux>, UnboundedReceiver<SignalVideo>)> {
        None
    }
    fn ecouter_partage(&self, _utilisateur: i64, _actif: bool) {}
    fn jouer_application(&mut self, _son: audio::SonApplication, _volume: f32) {}
}

impl Moteur for audio::Appel {
    fn videos(&self) -> Option<(Box<dyn Flux>, UnboundedReceiver<SignalVideo>)> {
        let (videos, signaux) = Videos::new(self.salon()?);
        Some((Box::new(videos), signaux))
    }
    fn ecouter_partage(&self, utilisateur: i64, actif: bool) {
        self.ecouter_partage(utilisateur, actif);
    }
    fn jouer_application(&mut self, son: audio::SonApplication, volume: f32) {
        self.jouer_application(son, volume);
    }
}

/// La vidéo de la ligne. La lâcher arrête mon partage et ma webcam.
pub(crate) struct Branchee {
    flux: Box<dyn Flux>,
    _suivis: [Task<()>; 2],
}

/// Une image neuve attend quelque part.
struct ImagePrete;

impl EventEmitter<ImagePrete> for Etat {}

impl Etat {
    /// Une fois dans le salon. Sans effet si c'est déjà fait.
    pub(crate) fn brancher_videos(&mut self, cx: &mut Context<Self>) {
        let Some(ligne) = self.ligne.as_mut().filter(|l| l.videos.is_none()) else { return };
        let Some((flux, mut signaux)) = ligne.moteur.as_ref().and_then(|m| m.videos()) else {
            return;
        };
        let (reveil, mut reveils) = unbounded();
        flux.sur_image(Box::new(move || _ = reveil.unbounded_send(())));
        let images = cx.spawn(async move |etat, cx| {
            while reveils.next().await.is_some() {
                // Plusieurs vidéos en même temps ne font qu'un tour.
                while let Ok(()) = reveils.try_recv() {}
                if etat.update(cx, |_, cx| cx.emit(ImagePrete)).is_err() {
                    return;
                }
            }
        });
        let suivi = cx.spawn(async move |etat, cx| {
            while let Some(signal) = signaux.next().await {
                if etat.update(cx, |etat, cx| etat.signal_video(signal, cx)).is_err() {
                    return;
                }
            }
        });
        ligne.videos = Some(Branchee { flux, _suivis: [images, suivi] });
        self.accorder_videos();
        // Un appel privé n'a pas d'écran pour les images : la caméra n'y démarre pas seule.
        let prive = self.conversations.iter().any(|c| Some(c.salon) == self.vocal);
        if !prive && !preferences(cx).camera_coupee {
            self.allumer_camera(cx);
        }
    }

    pub(crate) fn flux(&self) -> Option<&dyn Flux> {
        Some(&*self.ligne.as_ref()?.videos.as_ref()?.flux)
    }

    fn signal_video(&mut self, signal: SignalVideo, cx: &mut Context<Self>) {
        match signal {
            // Le serveur l'annonce aussi, avec le reste de l'état de la personne.
            SignalVideo::Publiee { .. } | SignalVideo::Retiree { .. } => return,
            SignalVideo::PartageDemarre { source: _, encodeur } => {
                if !self.appel.partage {
                    crate::sons::jouer(audio::SonApplication::Partage, cx);
                }
                if !encodeur.materiel {
                    let phrase = match &self.encodeur {
                        Some(avant) if avant.materiel => {
                            "La carte graphique n'encode plus ton partage : le processeur prend la \
                             suite, le jeu peut ralentir."
                        }
                        _ => {
                            "Ton partage est encodé par le processeur, faute de carte graphique \
                             disponible : le jeu peut ralentir."
                        }
                    };
                    self.avis = Some(phrase.into());
                }
                self.encodeur = Some(encodeur);
                self.montrer_partage(true, cx);
            }
            SignalVideo::PartageArrete(raison) => {
                self.avis = raison.map(Into::into).or(self.avis.take());
                self.encodeur = None;
                self.montrer_partage(false, cx);
            }
            SignalVideo::PartageSansSon(raison) => self.avis = Some(raison.into()),
            // Même annulée entre-temps : elle filme, jusqu'à l'arrêt qui suit.
            SignalVideo::WebcamDemarree => {
                self.appel.camera_demandee = false;
                self.montrer_camera(true, cx);
            }
            SignalVideo::WebcamArretee(raison) => {
                // L'arrêt de l'ancienne caméra n'annule pas celle qui la remplace.
                self.appel.camera_demandee &= raison.is_none() && self.appel.camera;
                self.avis = raison.map(Into::into).or(self.avis.take());
                self.montrer_camera(false, cx);
            }
        }
        cx.notify();
    }

    /// Met mon partage et ma présence à jour, et le dit aux autres.
    pub(crate) fn montrer_partage(&mut self, actif: bool, cx: &mut Context<Self>) {
        let moi = self.moi;
        self.appel.partage = actif;
        for p in self.presents.iter_mut().filter(|p| p.id == moi) {
            p.partage = actif;
        }
        self.annoncer(cx);
        cx.notify();
    }

    pub(crate) fn montrer_camera(&mut self, active: bool, cx: &mut Context<Self>) {
        let moi = self.moi;
        self.appel.camera = active;
        for p in self.presents.iter_mut().filter(|p| p.id == moi) {
            p.camera = active;
        }
        self.annoncer(cx);
        cx.notify();
    }

    /// Le partage commence quand la source est choisie et l'encodeur prêt, pas avant.
    pub(crate) fn partager(&mut self, demande: DemandePartage, cx: &mut Context<Self>) {
        match (self.flux(), &self.client) {
            (Some(flux), _) => flux.partager(demande),
            (None, None) => self.montrer_partage(true, cx),
            (None, Some(_)) => {
                self.avis = Some("Rejoins d'abord un salon vocal pour partager ton écran.".into());
                cx.notify();
            }
        }
    }

    pub(crate) fn arreter_partage(&mut self, cx: &mut Context<Self>) {
        match self.flux() {
            Some(flux) => flux.arreter_partage(),
            None => self.montrer_partage(false, cx),
        }
    }

    /// La caméra des réglages, ou la première.
    fn allumer_camera(&mut self, cx: &mut Context<Self>) {
        if let Some(flux) = self.flux() {
            flux.webcam(Some(preferences(cx).camera));
            self.appel.camera_demandee = true;
            cx.notify();
        }
    }

    /// Le bouton de la barre d'appel. Allumée, elle ne se montre que quand elle filme vraiment ; un
    /// second clic avant cela l'annule.
    pub(crate) fn basculer_camera(&mut self, cx: &mut Context<Self>) {
        match self.flux() {
            Some(flux) if self.appel.camera || self.appel.camera_demandee => {
                flux.webcam(None);
                self.appel.camera_demandee = false;
                cx.notify();
            }
            Some(_) => self.allumer_camera(cx),
            None if self.client.is_none() => self.montrer_camera(!self.appel.camera, cx),
            None => {}
        }
    }

    /// Une autre caméra vient d'être choisie.
    pub(crate) fn changer_camera(&mut self, cx: &mut Context<Self>) {
        if self.appel.camera || self.appel.camera_demandee {
            self.allumer_camera(cx);
        }
    }

    /// Reprend les abonnements : salon rejoint, fenêtre montrée ou réduite.
    pub(crate) fn accorder_videos(&self) {
        for cle in self.regards.keys() {
            self.accorder_video(*cle, true);
        }
    }

    fn accorder_video(&self, (qui, genre): Cle, regardee: bool) {
        let Some(ligne) = &self.ligne else { return };
        if let Some(videos) = &ligne.videos {
            videos.flux.regarder(qui.0, genre, regardee && self.fenetre_visible);
        }
        if let Some(moteur) = &ligne.moteur
            && genre == GenreVideo::Partage
            && qui != self.moi
        {
            // Le son continue quand la fenêtre est réduite.
            moteur.ecouter_partage(qui.0, regardee && !self.partages_muets.contains(&qui));
        }
    }

    /// Pour moi seul, jusqu'à la fin de l'appel.
    pub(crate) fn couper_partage(
        &mut self,
        qui: IdUtilisateur,
        muet: bool,
        cx: &mut Context<Self>,
    ) {
        if muet {
            self.partages_muets.insert(qui);
        } else {
            self.partages_muets.remove(&qui);
        }
        if self.regards.contains_key(&(qui, GenreVideo::Partage)) {
            self.accorder_video((qui, GenreVideo::Partage), true);
        }
        cx.notify();
    }
}

/// Une vidéo de l'appel à l'écran. Vivante : abonnée. Se prend avec [`regarder`].
pub(crate) struct VueVideo {
    etat: Entity<Etat>,
    cle: Cle,
    ecran: Ecran,
    recue: bool,
    /// Empreintes des images présentées, pour savoir qu'elles changent.
    #[cfg(test)]
    pub vues: std::collections::HashSet<u64>,
}

/// La vue de cette vidéo, la même pour tous ceux qui la montrent : une image ne se lit qu'une fois.
pub(crate) fn regarder(
    etat: &Entity<Etat>,
    cle: Cle,
    window: &mut Window,
    cx: &mut App,
) -> Entity<VueVideo> {
    if let Some(vue) = etat.read(cx).regards.get(&cle).and_then(WeakEntity::upgrade) {
        return vue;
    }
    let vue = cx.new(|cx| {
        cx.subscribe_in(etat, window, |vue: &mut VueVideo, etat, _: &ImagePrete, window, cx| {
            let (qui, genre) = vue.cle;
            if let Some(image) = etat.read(cx).flux().and_then(|f| f.image(qui.0, genre)) {
                #[cfg(test)]
                vue.vues.insert(empreinte(&image));
                vue.ecran.presenter(image, window, cx);
                MONTREE.store(true, Relaxed);
                vue.recue = true;
                cx.notify();
            }
        })
        .detach();
        cx.on_release_in(window, |vue: &mut VueVideo, window, cx| {
            vue.ecran.vider(window, cx);
            let cle = vue.cle;
            vue.etat.update(cx, |etat, _| {
                // Une autre vue a pu prendre la suite entre-temps.
                if etat.regards.get(&cle).is_some_and(|v| v.upgrade().is_none()) {
                    etat.regards.remove(&cle);
                    etat.accorder_video(cle, false);
                }
            });
        })
        .detach();
        VueVideo {
            etat: etat.clone(),
            cle,
            ecran: Ecran::default(),
            recue: false,
            #[cfg(test)]
            vues: Default::default(),
        }
    });
    etat.update(cx, |etat, _| {
        etat.regards.insert(cle, vue.downgrade());
        etat.accorder_video(cle, true);
    });
    vue
}

#[cfg(test)]
fn empreinte(image: &ImageVideo) -> u64 {
    use std::hash::{DefaultHasher, Hash as _, Hasher as _};
    let mut empreinte = DefaultHasher::new();
    if let media_api::ContenuImage::Nv12(nv12) = &image.contenu {
        nv12.y.hash(&mut empreinte);
    }
    empreinte.finish()
}

impl VueVideo {
    /// Faux tant qu'aucune image n'est arrivée.
    pub fn recue(&self) -> bool {
        self.recue
    }
}

impl Render for VueVideo {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let rayon = match self.cle.1 {
            GenreVideo::Partage => jetons::RAYON_CONTROLE,
            GenreVideo::Webcam => jetons::RAYON_IMAGE,
        };
        div().size_full().child(self.ecran.element(rayon))
    }
}

/// L'aperçu de ma caméra, hors appel. Personne d'autre ne le voit. Le lâcher l'éteint, réduire
/// la fenêtre aussi.
pub(crate) struct ApercuWebcam {
    camera: Option<String>,
    allumee: Option<Allumee>,
    ecran: Ecran,
    recue: bool,
    erreur: Option<SharedString>,
}

struct Allumee {
    essai: systeme::EssaiWebcam,
    _suivi: Task<()>,
}

impl ApercuWebcam {
    pub fn new(camera: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.on_release_in(window, |vue, window, cx| vue.ecran.vider(window, cx)).detach();
        cx.observe_window_visibility(window, |vue, visibilite, window, cx| {
            match visibilite.is_visible() {
                true if vue.allumee.is_none() => vue.allumer(window, cx),
                // Pas avant la première image : la fenêtre qui passe devant est peut-être celle où
                // le bureau demande l'accord.
                false if vue.recue => vue.eteindre(window, cx),
                _ => {}
            }
        })
        .detach();
        let mut vue =
            Self { camera, allumee: None, ecran: Ecran::default(), recue: false, erreur: None };
        vue.allumer(window, cx);
        vue
    }

    fn eteindre(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.allumee, self.recue) = (None, false);
        self.ecran.vider(window, cx);
        cx.notify();
    }

    fn allumer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (reveil, mut reveils) = unbounded();
        let reveil = Box::new(move || _ = reveil.unbounded_send(()));
        let essai = systeme::EssaiWebcam::demarrer(self.camera.clone(), reveil);
        let suivi = cx.spawn_in(window, async move |vue, cx| {
            while reveils.next().await.is_some() {
                let suite = vue.update_in(cx, |vue, window, cx| {
                    let Some(Allumee { essai, .. }) = &vue.allumee else { return };
                    let Some(image) = essai.image() else {
                        vue.erreur = essai.erreur().map(Into::into);
                        return cx.notify();
                    };
                    if !window.is_visible() {
                        return vue.eteindre(window, cx);
                    }
                    vue.ecran.presenter(image, window, cx);
                    MONTREE.store(true, Relaxed);
                    vue.recue = true;
                    cx.notify();
                });
                if suite.is_err() {
                    return;
                }
            }
        });
        self.allumee = Some(Allumee { essai, _suivi: suivi });
        self.erreur = None;
        cx.notify();
    }
}

impl Render for ApercuWebcam {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let phrase = match &self.erreur {
            Some(raison) => Some(raison.clone()),
            None if self.allumee.is_none() => {
                Some("En pause tant que la fenêtre est réduite.".into())
            }
            None => (!self.recue).then(|| "La caméra s'allume…".into()),
        };
        div()
            .flex()
            .items_center()
            .justify_center()
            .size_full()
            .rounded(jetons::RAYON_CONTROLE)
            .bg(c.b0)
            .text_center()
            .text_color(c.secondaire)
            .child(match phrase {
                Some(phrase) => div().px(e(6.)).child(phrase).into_any_element(),
                None => self.ecran.element(jetons::RAYON_CONTROLE).into_any_element(),
            })
    }
}

/// Cherche les caméras hors du fil d'affichage. Rien ne s'allume.
pub(crate) fn lister_cameras<V: 'static>(
    cx: &mut Context<V>,
    suite: impl FnOnce(&mut V, Vec<Webcam>, &mut Context<V>) + 'static,
) {
    let recherche = cx.background_executor().spawn(async { systeme::webcams() });
    cx.spawn(async move |vue, cx| {
        // Une liste illisible vaut une liste vide : l'aperçu dira pourquoi.
        let trouvees = recherche.await.unwrap_or_default();
        let _ = vue.update(cx, |vue, cx| {
            suite(vue, trouvees, cx);
            cx.notify();
        });
    })
    .detach();
}

/// Noms à proposer et rang du choix gardé : la première si elle n'est plus là.
pub(crate) fn noms_des_cameras(
    cameras: &[Webcam],
    garde: Option<&str>,
) -> (Vec<SharedString>, Option<usize>) {
    let rang = cameras.iter().position(|c| Some(c.id.as_str()) == garde).unwrap_or(0);
    let noms: Vec<_> = cameras.iter().map(|c| c.nom.clone().into()).collect();
    let rang = (!noms.is_empty()).then_some(rang);
    (noms, rang)
}

#[cfg(test)]
pub(crate) mod essais {
    use std::sync::{Arc, Mutex};

    use futures::channel::mpsc::UnboundedSender;
    use media_api::{
        Canal, NiveauxMicro, Peripheriques, ReglagesAudio, Resultat, factice::image_test,
    };

    use super::*;

    /// Ce que l'interface demande au média, et de quoi lui répondre.
    #[derive(Default)]
    pub struct Releve {
        /// « partager 1080 », « regarder 2 oui », « écouter 2 non »…
        pub ordres: Vec<String>,
        pub signaux: Option<UnboundedSender<SignalVideo>>,
        pub reveil: Option<Box<dyn Fn() + Send + Sync>>,
        pub mesures: MesuresVideo,
        pub touche: bool,
    }

    #[derive(Clone, Default)]
    pub struct Media(pub Arc<Mutex<Releve>>);

    impl Media {
        fn noter(&self, ordre: String) {
            self.0.lock().unwrap().ordres.push(ordre);
        }
        /// Les ordres reçus depuis la dernière lecture.
        pub fn ordres(&self) -> Vec<String> {
            std::mem::take(&mut self.0.lock().unwrap().ordres)
        }
        pub fn signaler(&self, signal: SignalVideo) {
            self.0.lock().unwrap().signaux.as_ref().unwrap().unbounded_send(signal).unwrap();
        }
        pub fn reveiller(&self) {
            self.0.lock().unwrap().reveil.as_ref().unwrap()();
        }
    }

    pub struct FauxFlux(Media);

    impl Drop for FauxFlux {
        fn drop(&mut self) {
            self.0.noter("fin de la vidéo".into());
        }
    }

    fn oui(vrai: bool) -> &'static str {
        if vrai { "oui" } else { "non" }
    }

    impl Flux for FauxFlux {
        fn partager(&self, d: DemandePartage) {
            self.0.noter(format!("partager {} à {}", d.hauteur, d.images_par_seconde));
        }
        fn arreter_partage(&self) {
            self.0.noter("arrêter".into());
        }
        fn webcam(&self, camera: Option<Option<String>>) {
            self.0.noter(format!("webcam {camera:?}"));
        }
        fn regarder(&self, utilisateur: i64, genre: GenreVideo, visible: bool) {
            self.0.noter(format!("regarder {utilisateur} {genre:?} {}", oui(visible)));
        }
        fn sur_image(&self, reveil: Box<dyn Fn() + Send + Sync>) {
            self.0.0.lock().unwrap().reveil = Some(reveil);
        }
        fn image(&self, _: i64, _: GenreVideo) -> Option<ImageVideo> {
            Some(image_test(64, 36, 0, 0))
        }
        fn mesures(&self) -> MesuresVideo {
            self.0.0.lock().unwrap().mesures.clone()
        }
    }

    impl MoteurAudio for Media {
        fn peripheriques(&self) -> Resultat<Peripheriques> {
            Ok(Peripheriques::default())
        }
        fn regler(&mut self, _: ReglagesAudio) -> Resultat<()> {
            Ok(())
        }
        fn couper_micro(&mut self, _: bool) {}
        fn sourdine(&mut self, _: bool) {}
        fn touche_parler(&mut self, appuyee: bool) {
            self.0.lock().unwrap().touche = appuyee;
        }
        fn volume(&mut self, _: Canal, _: f32) {}
        fn niveaux_micro(&self) -> NiveauxMicro {
            NiveauxMicro::default()
        }
        fn niveau_personne(&self, _: i64) -> f32 {
            0.
        }
        fn jouer_son(&mut self, _: Arc<[f32]>) {}
        fn jouer_son_stereo(&mut self, _: Arc<[f32]>) {}
    }

    impl Moteur for Media {
        fn videos(&self) -> Option<(Box<dyn Flux>, UnboundedReceiver<SignalVideo>)> {
            let (envoi, recus) = unbounded();
            self.0.lock().unwrap().signaux = Some(envoi);
            Some((Box::new(FauxFlux(self.clone())), recus))
        }
        fn ecouter_partage(&self, utilisateur: i64, actif: bool) {
            self.noter(format!("écouter {utilisateur} {}", oui(actif)));
        }
    }
}

#[cfg(test)]
mod tests {
    use audio::Signal;
    use gpui_kit::{TestAppContext, WindowVisibility, base::Root, test::TestWindowExt as _};
    use media_api::{GenreSource, InfosEncodeur, SourceEcran};
    use video::{MesuresEnvoi, MesuresReception};

    use super::{essais::Media, *};
    use crate::{
        application::Application,
        etat::Ecran as Page,
        exemple::{LE_CANAPE, NONO},
        faux_serveur::{FauxServeur, personne, photographier, refuser},
        preferences::modifier,
    };

    fn serveur() -> FauxServeur {
        FauxServeur::connecte(personne(1), |_, _| {
            refuser(protocole::CodeErreur::Introuvable, "Rien ici.")
        })
    }

    fn entrer(etat: &mut Etat, media: &Media, cx: &mut Context<Etat>) {
        (etat.fenetre_active, etat.fenetre_visible) = (true, true);
        etat.vocal = Some(LE_CANAPE);
        etat.ligne_d_essai(media.clone(), cx);
        etat.signal_d_essai(Signal::Connecte, cx);
    }

    fn demarre(materiel: bool) -> SignalVideo {
        SignalVideo::PartageDemarre {
            source: SourceEcran { id: "1".into(), nom: "Jeu".into(), genre: GenreSource::Ecran },
            encodeur: InfosEncodeur { nom: "Essai".into(), materiel },
        }
    }

    #[gpui_kit::test]
    fn partager_puis_regarder_et_raccrocher(cx: &mut TestAppContext) {
        let faux = serveur();
        let media = Media::default();
        cx.executor().allow_parking();
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let mut etat = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let vue = cx.new(Application::exemple);
            etat = Some(vue.read(cx).etat.clone());
            Root::new(vue, window, cx)
        });
        let etat = etat.unwrap();
        etat.update(cx, |e, cx| {
            e.client = Some(faux.client.clone());
            entrer(e, &media, cx);
        });
        cx.run_until_parked();
        // Caméra éteinte et rien de regardé tant que personne ne le demande.
        assert!(media.ordres().is_empty());

        // Mon partage n'existe qu'une fois commencé.
        let mien = |e: &Etat| {
            let present = e.presents.iter().find(|p| p.id == e.moi).unwrap();
            assert_eq!(present.partage, e.appel.partage);
            e.appel.partage
        };
        etat.update(cx, |e, cx| {
            e.partager(
                DemandePartage {
                    source: None,
                    hauteur: 1080,
                    images_par_seconde: 60,
                    debit_bits_s: 8_000_000,
                    son: None,
                    curseur: true,
                },
                cx,
            );
            assert!(!mien(e));
        });
        assert_eq!(media.ordres(), ["partager 1080 à 60"]);
        media.signaler(demarre(true));
        cx.run_until_parked();
        etat.update(cx, |e, _| assert!(mien(e) && e.avis.is_none()));
        // La carte graphique lâche : le processeur prend la suite, et ça se dit.
        media.signaler(demarre(false));
        cx.run_until_parked();
        etat.update(cx, |e, _| assert!(mien(e) && e.avis.take().unwrap().contains("processeur")));
        media.signaler(SignalVideo::PartageArrete(Some("La fenêtre a été fermée.".into())));
        cx.run_until_parked();
        etat.update(cx, |e, _| {
            assert!(!mien(e));
            assert_eq!(e.avis.take().as_deref(), Some("La fenêtre a été fermée."));
        });

        // Regarder : l'image et le son, puis l'image seule s'arrête fenêtre réduite.
        etat.update(cx, |e, cx| e.aller(Page::Partage(LE_CANAPE, NONO), cx));
        cx.run_until_parked();
        assert_eq!(media.ordres(), ["regarder 3 Partage oui", "écouter 3 oui"]);
        let recue = |cx: &gpui_kit::VisualTestContext| {
            etat.read_with(cx, |e, cx| {
                e.regards[&(NONO, GenreVideo::Partage)].upgrade().unwrap().read(cx).recue()
            })
        };
        assert!(!recue(cx));
        media.reveiller();
        cx.run_until_parked();
        assert!(recue(cx));
        for (visible, attendu) in [(false, "non"), (true, "oui")] {
            etat.update(cx, |e, _| {
                e.fenetre_visible = visible;
                e.accorder_videos();
            });
            let regard = format!("regarder 3 Partage {attendu}");
            assert_eq!(media.ordres(), [regard.as_str(), "écouter 3 oui"]);
        }

        // En petit, la même vidéo continue de salon en salon.
        etat.update(cx, |e, cx| {
            e.petit = Some((LE_CANAPE, NONO));
            e.aller(Page::Vocal(LE_CANAPE), cx);
        });
        cx.run_until_parked();
        etat.update(cx, |e, cx| e.aller(Page::Amis, cx));
        cx.run_until_parked();
        assert!(media.ordres().is_empty() && recue(cx));
        etat.update(cx, |e, cx| e.aller(Page::Partage(LE_CANAPE, NONO), cx));
        cx.run_until_parked();
        assert!(media.ordres().is_empty() && recue(cx), "agrandir ne coupe rien");
        etat.update(cx, |e, cx| e.couper_partage(NONO, true, cx));
        assert_eq!(media.ordres(), ["regarder 3 Partage oui", "écouter 3 non"]);
        etat.update(cx, |e, cx| e.aller(Page::Amis, cx));
        cx.run_until_parked();
        assert_eq!(media.ordres(), ["regarder 3 Partage non", "écouter 3 non"]);

        etat.update(cx, |e, cx| {
            e.raccrocher(cx);
            assert!(e.encodeur.is_none());
        });
        assert_eq!(media.ordres(), ["fin de la vidéo"]);
    }

    #[gpui_kit::test]
    fn l_apercu_s_eteint_avec_la_fenetre_et_avec_la_page(cx: &mut TestAppContext) {
        use crate::etat::PageReglages;
        let allumees = || systeme::ALLUMEES.get();
        let faux = serveur();
        cx.executor().allow_parking();
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let mut etat = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let vue = cx.new(Application::exemple);
            etat = Some(vue.read(cx).etat.clone());
            Root::new(vue, window, cx)
        });
        let etat = etat.unwrap();
        cx.update(|window, _| window.activate_window());
        etat.update(cx, |e, cx| {
            e.client = Some(faux.client.clone());
            e.aller(Page::Reglages(PageReglages::Webcam), cx);
        });
        cx.run_until_parked();
        assert_eq!(allumees(), 0);
        cx.update(|window, cx| window.click("apercu", cx));
        cx.run_until_parked();
        assert_eq!(allumees(), 1);
        cx.deactivate_window();
        cx.run_until_parked();
        assert_eq!(allumees(), 1, "derrière un jeu");
        cx.simulate_visibility_change(WindowVisibility::Hidden);
        cx.run_until_parked();
        assert_eq!(allumees(), 0, "réduite");
        cx.simulate_visibility_change(WindowVisibility::Visible);
        cx.run_until_parked();
        assert_eq!(allumees(), 1, "revenue");
        etat.update(cx, |e, cx| e.aller(Page::Reglages(PageReglages::Apparence), cx));
        cx.run_until_parked();
        assert_eq!(allumees(), 0, "autre page");
        etat.update(cx, |e, cx| e.aller(Page::Reglages(PageReglages::Webcam), cx));
        cx.run_until_parked();
        cx.update(|window, cx| window.click("apercu", cx));
        cx.run_until_parked();
        assert_eq!(allumees(), 1);
        etat.update(cx, |e, cx| e.aller(Page::Amis, cx));
        cx.run_until_parked();
        assert_eq!(allumees(), 0, "réglages quittés");
    }

    #[gpui_kit::test]
    fn webcam_eteinte_puis_allumee_a_la_demande(cx: &mut TestAppContext) {
        let faux = serveur();
        let media = Media::default();
        cx.executor().allow_parking();
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let mut etat = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let vue = cx.new(Application::exemple);
            etat = Some(vue.read(cx).etat.clone());
            Root::new(vue, window, cx)
        });
        let etat = etat.unwrap();
        etat.update(cx, |e, cx| {
            e.client = Some(faux.client.clone());
            e.aller(Page::Vocal(LE_CANAPE), cx);
            entrer(e, &media, cx);
        });
        cx.run_until_parked();
        assert!(media.ordres().is_empty(), "coupée en arrivant");

        etat.update(cx, |e, cx| {
            modifier(cx, |p| p.camera = Some("a".into()));
            e.basculer_camera(cx);
            assert!(!e.appel.camera, "pas avant la première image");
            assert!(e.appel.camera_demandee);
            // Un second clic pendant l'allumage l'annule.
            e.basculer_camera(cx);
            assert!(!e.appel.camera_demandee);
        });
        assert_eq!(media.ordres(), [r#"webcam Some(Some("a"))"#, "webcam None"]);
        media.signaler(SignalVideo::WebcamArretee(None));
        cx.run_until_parked();
        etat.update(cx, |e, cx| e.basculer_camera(cx));
        // Accord refusé dans la fenêtre du bureau : le bouton revient.
        media.signaler(SignalVideo::WebcamArretee(None));
        cx.run_until_parked();
        etat.update(cx, |e, cx| {
            assert!(!e.appel.camera && !e.appel.camera_demandee);
            e.basculer_camera(cx);
        });
        assert_eq!(media.ordres(), [r#"webcam Some(Some("a"))"#; 2]);
        media.signaler(SignalVideo::WebcamDemarree);
        cx.run_until_parked();
        // En changer : l'ancienne s'arrête, la nouvelle est encore attendue.
        etat.update(cx, |e, cx| {
            assert!(e.appel.camera && !e.appel.camera_demandee);
            e.changer_camera(cx);
        });
        media.signaler(SignalVideo::WebcamArretee(None));
        cx.run_until_parked();
        etat.read_with(cx, |e, _| assert!(!e.appel.camera && e.appel.camera_demandee));
        media.signaler(SignalVideo::WebcamDemarree);
        cx.run_until_parked();
        assert_eq!(
            media.ordres(),
            [
                "regarder 1 Webcam oui",
                r#"webcam Some(Some("a"))"#,
                "regarder 1 Webcam non",
                "regarder 1 Webcam oui"
            ]
        );
        etat.update(cx, |e, cx| {
            for p in e.presents.iter_mut().filter(|p| p.id == NONO) {
                p.camera = true;
            }
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(media.ordres(), ["regarder 3 Webcam oui"]);
        etat.update(cx, |e, cx| e.basculer_camera(cx));
        media.signaler(SignalVideo::WebcamArretee(Some("La caméra a été débranchée.".into())));
        cx.run_until_parked();
        etat.update(cx, |e, _| assert!(!e.appel.camera && e.avis.take().is_some()));
        assert_eq!(media.ordres(), ["webcam None", "regarder 1 Webcam non"]);
        etat.update(cx, |e, cx| e.aller(Page::Amis, cx));
        cx.run_until_parked();
        assert_eq!(media.ordres(), ["regarder 3 Webcam non"]);

        // « Caméra coupée en arrivant » décoché : elle s'allume en entrant.
        etat.update(cx, |e, cx| {
            modifier(cx, |p| p.camera_coupee = false);
            e.raccrocher(cx);
            entrer(e, &media, cx);
        });
        assert_eq!(media.ordres(), ["fin de la vidéo", r#"webcam Some(Some("a"))"#]);
    }

    #[test]
    #[ignore = "photos, à regarder"]
    fn photo_bureau() {
        use crate::etat::{Etape, PageReglages as P};
        let faux = serveur();
        let reglages = |page, touche: bool, refus: bool| {
            move |e: &mut Etat, cx: &mut Context<Etat>| {
                (e.fenetre_active, e.fenetre_visible) = (true, true);
                modifier(cx, |p| p.touche_parler = touche);
                e.touches.refus = refus.then(|| "non pris en charge : pas de portail".into());
                e.aller(Page::Reglages(page), cx);
            }
        };
        let arrivee = |etape, touche| {
            move |e: &mut Etat, cx: &mut Context<Etat>| {
                modifier(cx, |p| p.touche_parler = touche);
                e.aller(Page::Bienvenue(etape), cx);
            }
        };
        photographier(&faux, "touches", false, reglages(P::Raccourcis, true, false), &[]);
        photographier(&faux, "touches-refusees", true, reglages(P::Raccourcis, true, true), &[]);
        photographier(&faux, "voix-touche", false, reglages(P::VoixEtSon, true, false), &[]);
        photographier(
            &faux,
            "voix-test",
            true,
            reglages(P::VoixEtSon, true, true),
            &[(1330., 160.)],
        );
        photographier(&faux, "notifications", false, reglages(P::Notifications, false, false), &[]);
        photographier(
            &faux,
            "micro-ferme",
            false,
            |e, cx| {
                modifier(cx, |p| p.touche_parler = true);
                e.aller(Page::Vocal(LE_CANAPE), cx);
                entrer(e, &Media::default(), cx);
                e.touches.refus = Some("non pris en charge : pas de portail".into());
                e.appel.camera_demandee = true;
                e.dire_micro_ferme(cx);
            },
            &[],
        );
        photographier(&faux, "arrivee-micro", false, arrivee(Etape::Micro, false), &[]);
        photographier(
            &faux,
            "arrivee-prise",
            false,
            arrivee(Etape::Micro, false),
            &[(1280., 262.)],
        );
        photographier(&faux, "arrivee-pret", false, arrivee(Etape::Pret, true), &[]);
    }

    #[test]
    #[ignore = "photos, à regarder"]
    fn photo_webcam() {
        let faux = serveur();
        let reglages = |page| {
            move |e: &mut Etat, cx: &mut Context<Etat>| {
                (e.fenetre_active, e.fenetre_visible) = (true, true);
                e.aller(Page::Reglages(page), cx);
            }
        };
        use crate::etat::{Etape, PageReglages as P};
        photographier(&faux, "reglages-webcam", false, reglages(P::Webcam), &[]);
        photographier(&faux, "reglages-webcam-apercu", true, reglages(P::Webcam), &[(688., 374.)]);
        photographier(&faux, "reglages-partage", false, reglages(P::Partage), &[]);
        photographier(
            &faux,
            "reglages-performances",
            false,
            |e, cx| {
                let media = Media::default();
                entrer(e, &media, cx);
                media.0.lock().unwrap().mesures = mesures();
                e.aller(Page::Reglages(P::Performances), cx);
            },
            &[],
        );
        photographier(
            &faux,
            "arrivee-webcam",
            false,
            |e, cx| e.aller(Page::Bienvenue(Etape::Micro), cx),
            &[(1341., 847.), (1266., 456.)],
        );
        photographier(
            &faux,
            "vocal-webcam",
            false,
            |e, cx| {
                entrer(e, &Media::default(), cx);
                e.montrer_camera(true, cx);
                e.aller(Page::Vocal(LE_CANAPE), cx);
            },
            &[],
        );
    }

    fn mesures() -> MesuresVideo {
        MesuresVideo {
            partage: Some(MesuresEnvoi {
                encodeur: InfosEncodeur { nom: "NVENC".into(), materiel: true },
                largeur: 1920,
                hauteur: 1080,
                capturees_s: 60.,
                envoyees_s: 59.8,
                perdues_s: 0.,
                encodage_ms: 3.2,
                debit_bits_s: 7_800_000,
                debit_vise_bits_s: 8_000_000,
                pertes: 0.,
                aller_retour_ms: 18.4,
            }),
            webcam: None,
            receptions: vec![MesuresReception {
                utilisateur: 3,
                genre: GenreVideo::Partage,
                decodeur: "OpenH264".into(),
                largeur: 1280,
                hauteur: 720,
                decodees_s: 30.1,
                lues_s: 30.,
                decodage_ms: 2.,
                debit_bits_s: 3_100_000,
                pertes: 0.,
                gigue_ms: 1.,
                latence_ms: Some(84.),
            }],
        }
    }

    #[test]
    #[ignore = "photos, à regarder"]
    fn photo_partage() {
        let faux = serveur();
        photographier(
            &faux,
            "partage-choix",
            false,
            |e, cx| {
                entrer(e, &Media::default(), cx);
                e.ouvrir(crate::etat::Superposition::LancerPartage, cx);
            },
            &[],
        );
        photographier(
            &faux,
            "partage-petit",
            true,
            |e, cx| {
                entrer(e, &Media::default(), cx);
                e.petit = Some((LE_CANAPE, NONO));
                e.aller(Page::Amis, cx);
            },
            &[],
        );
        photographier(
            &faux,
            "partage-demarre",
            false,
            |e, cx| {
                entrer(e, &Media::default(), cx);
                e.aller(Page::Partage(LE_CANAPE, NONO), cx);
            },
            &[],
        );
    }
}
