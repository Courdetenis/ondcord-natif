//! Les vidéos de l'appel : mon partage, ma webcam, ce que montrent les autres.
//!
//! Une image neuve ne redessine que la vue qui la montre. Fenêtre derrière : plus d'abonnement ni de
//! décodage, le son des partages continue.

use futures::{
    StreamExt as _,
    channel::mpsc::{UnboundedReceiver, unbounded},
};
use gpui_kit::{App, Context, Entity, EventEmitter, Task, WeakEntity, Window, div, prelude::*};
use media_api::{ImageVideo, MoteurAudio};
use protocole::IdUtilisateur;
use rendu_video::Ecran;
use video::{DemandePartage, GenreVideo, MesuresVideo, SignalVideo, Videos};

use crate::{etat::Etat, jetons, preferences::preferences};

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
}

impl Moteur for audio::Appel {
    fn videos(&self) -> Option<(Box<dyn Flux>, UnboundedReceiver<SignalVideo>)> {
        let (videos, signaux) = Videos::new(self.salon()?);
        Some((Box::new(videos), signaux))
    }
    fn ecouter_partage(&self, utilisateur: i64, actif: bool) {
        self.ecouter_partage(utilisateur, actif);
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
        if !preferences(cx).camera_coupee {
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
            SignalVideo::WebcamDemarree => self.montrer_camera(true, cx),
            SignalVideo::WebcamArretee(raison) => {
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
    fn allumer_camera(&self, cx: &App) {
        if let Some(flux) = self.flux() {
            flux.webcam(Some(preferences(cx).camera));
        }
    }

    /// Le bouton de la barre d'appel. Allumée, elle ne se montre que quand elle filme vraiment.
    pub(crate) fn basculer_camera(&mut self, cx: &mut Context<Self>) {
        match self.flux() {
            Some(flux) if self.appel.camera => flux.webcam(None),
            Some(_) => self.allumer_camera(cx),
            None if self.client.is_none() => self.montrer_camera(!self.appel.camera, cx),
            None => {}
        }
    }

    /// Reprend les abonnements : salon rejoint, fenêtre passée devant ou derrière.
    pub(crate) fn accorder_videos(&self) {
        for cle in self.regards.keys() {
            self.accorder_video(*cle, true);
        }
    }

    fn accorder_video(&self, (qui, genre): Cle, regardee: bool) {
        let Some(ligne) = &self.ligne else { return };
        if let Some(videos) = &ligne.videos {
            videos.flux.regarder(qui.0, genre, regardee && self.fenetre_active);
        }
        if let Some(moteur) = &ligne.moteur
            && genre == GenreVideo::Partage
            && qui != self.moi
        {
            // Le son continue quand la fenêtre passe derrière.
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
                vue.ecran.presenter(image, window, cx);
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
        VueVideo { etat: etat.clone(), cle, ecran: Ecran::default(), recue: false }
    });
    etat.update(cx, |etat, _| {
        etat.regards.insert(cle, vue.downgrade());
        etat.accorder_video(cle, true);
    });
    vue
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
    use gpui_kit::{TestAppContext, base::Root};
    use media_api::{GenreSource, InfosEncodeur, SourceEcran};

    use super::{essais::Media, *};
    use crate::{
        application::Application,
        etat::Ecran as Page,
        exemple::{LE_CANAPE, NONO},
        faux_serveur::{FauxServeur, personne, photographier, refuser},
    };

    fn serveur() -> FauxServeur {
        FauxServeur::connecte(personne(1), |_, _| {
            refuser(protocole::CodeErreur::Introuvable, "Rien ici.")
        })
    }

    fn entrer(etat: &mut Etat, media: &Media, cx: &mut Context<Etat>) {
        etat.fenetre_active = true;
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

        // Regarder : l'image et le son, puis l'image seule s'arrête derrière une autre fenêtre.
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
        for (devant, attendu) in [(false, "non"), (true, "oui")] {
            etat.update(cx, |e, _| {
                e.fenetre_active = devant;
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
