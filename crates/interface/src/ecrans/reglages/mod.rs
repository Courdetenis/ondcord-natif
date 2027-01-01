//! Réglages de l'application (maquettes 07 et 20).
//!
//! Avec un serveur, les valeurs viennent de [`crate::preferences`] et y retournent.

mod apparence;
mod communs;
mod en_jeu;
mod exemple;
mod jeux;
mod pages;
mod performances;
mod photo;
mod voix;

pub(crate) use jeux::{AjouterJeu, RenommerJeu};

use std::collections::VecDeque;

use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, KeyDownEvent, SharedString, Subscription, Task,
    Window,
    base::{input::InputState, slider::SliderState},
    div,
    prelude::*,
};

use media_api::{ChoixSource, NiveauxMicro, Peripheriques, Webcam};
use video::GenreVideo;

use crate::{
    appel::{Mesure, garde, lister, options},
    application::pied,
    bureau::ACTIONS,
    composants::*,
    ecrans::Scene,
    essai_micro::{EssaiMicro, SignalEssai},
    etat::{Ecran, Etat, PageReglages, Superposition, image_serveur},
    images::{ApercuWebcam, VueVideo, lister_cameras, noms_des_cameras, regarder, systeme},
    jetons::e,
    preferences::{modifier, preferences},
    theme::{self, CouleurPad, LECTURE, TAILLES, couleurs},
};

/// Une entrée de la colonne. La soundboard n'a pas de [`PageReglages`] : la vue s'en souvient.
type Entree = (Option<PageReglages>, &'static str, &'static str, CouleurPad);

/// Dans l'ordre de la maquette ; le second groupe est séparé par un blanc.
const PAGES: [&[Entree]; 2] = {
    use CouleurPad::{Ciel, Lavande, Menthe, Rose, Saumon, Soleil};
    use PageReglages as P;
    [
        &[
            (Some(P::Profil), "user-circle", "Profil", Ciel),
            (Some(P::Bonhomme), "cat", "Mon bonhomme", Rose),
            (Some(P::VoixEtSon), "microphone", "Voix et son", Soleil),
            (Some(P::Webcam), "video-camera", "Webcam", Lavande),
            (Some(P::Partage), "screencast", "Partage d'écran", Menthe),
            (None, "music-notes", "Soundboard", Rose),
            (Some(P::Confidentialite), "lock", "Confidentialité", Menthe),
            (Some(P::EnJeu), "game-controller", "En jeu", Saumon),
        ],
        &[
            (Some(P::Apparence), "palette", "Apparence", Saumon),
            (Some(P::Raccourcis), "keyboard", "Raccourcis", Lavande),
            (Some(P::Performances), "gauge", "Performances", Ciel),
            (Some(P::Notifications), "bell", "Notifications", Soleil),
        ],
    ]
};

enum VueCamera {
    Appel(Entity<VueVideo>),
    Essai(Entity<ApercuWebcam>),
}

impl VueCamera {
    fn en_appel(&self) -> bool {
        matches!(self, Self::Appel(_))
    }
}

pub struct Reglages {
    etat: Entity<Etat>,
    focus: FocusHandle,
    soundboard: bool,
    choix: Entity<crate::ecrans::createur::Choix>,

    /// Faux : données d'exemple.
    reel: bool,

    // Voix et son
    peripheriques: Peripheriques,
    /// Dernières lectures du micro pendant le test.
    mesures: VecDeque<NiveauxMicro>,
    micro: Entity<ListeDeroulante>,
    sortie: Entity<ListeDeroulante>,
    /// Niveau d'entrée, voix des amis, soundboard, partages d'écran.
    volumes: [Entity<SliderState>; 4],
    enceintes: usize,
    bruit: usize,
    ouverture: usize,
    gain_auto: bool,
    test: bool,
    /// Le micro ouvert pour le test hors d'un appel.
    essai: Option<(Entity<EssaiMicro>, Subscription)>,
    refus_essai: Option<SharedString>,

    // Apparence
    /// Taille du texte, contraste.
    lecture: [Entity<SliderState>; 2],
    decors_assortis: bool,
    decors_animes: bool,
    pause_en_jeu: bool,

    // Profil
    pseudo: Entity<InputState>,
    description: Entity<InputState>,
    /// Actuel, nouveau.
    mots_de_passe: [Entity<InputState>; 2],
    envoi_mot_de_passe: bool,
    recadrage: Option<photo::Recadrage>,
    avis_photo: Option<SharedString>,
    avis_profil: Option<Result<SharedString, SharedString>>,
    avis_mot_de_passe: Option<Result<SharedString, SharedString>>,

    // Webcam et partage
    camera: Entity<ListeDeroulante>,
    cameras: Vec<Webcam>,
    camera_coupee: bool,
    flou: bool,
    apercu: bool,
    /// Ma caméra pendant l'aperçu : celle de l'appel si elle y filme déjà.
    vue_camera: Option<VueCamera>,
    definition: usize,
    cadence: usize,
    encodeur: usize,
    /// Celui du jeu, ou de tout le PC quand le système choisit la source.
    son_du_partage: bool,
    son_du_pc: bool,
    sans_voix: bool,

    // Performances
    releve: performances::Releve,
    /// Une lecture par seconde, tant que la page est ouverte.
    _releve: Option<Task<()>>,

    // Raccourcis
    /// Dans l'ordre de [`crate::bureau::ACTIONS`].
    raccourcis: [Option<String>; ACTIONS.len()],
    /// Ligne en cours d'enregistrement, et l'écoute du clavier.
    enregistre: Option<(usize, Subscription)>,
    conflit: Option<SharedString>,

    // Notifications
    notifier_messages: bool,
    notifier_mentions: bool,
    notifier_arrivees: bool,
    sons: bool,
    /// Dans l'ordre de [`crate::sons::FAMILLES`].
    sons_familles: [bool; 6],
    volume_application: Entity<SliderState>,

    bloques: Vec<protocole::IdUtilisateur>,
    /// La ligne du jeu dont le menu est ouvert.
    menu_jeu: Option<usize>,

    // En jeu
    /// Faux si ce bureau ne laisse rien poser par-dessus un jeu.
    surcouche_possible: bool,
    /// Ce qui reste visible de ceux qui se taisent.
    discretion: Entity<SliderState>,
}

impl Reglages {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&etat, |vue: &mut Self, _, cx| {
            // Le bandeau de l'appel le change aussi.
            if vue.reel {
                vue.ouverture = usize::from(preferences(cx).touche_parler);
            }
            cx.notify();
        })
        .detach();
        let reel = etat.read(cx).client.is_some();
        let gardees = preferences(cx);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);

        let mut liste = |nom: &'static str, options: &[&'static str], cx: &mut Context<Self>| {
            let options = match reel {
                true => Vec::new(),
                false => options.iter().map(|o| SharedString::from(*o)).collect(),
            };
            cx.new(|cx| ListeDeroulante::new(nom, options, Some(0), window, cx))
        };
        let micro = liste("Micro", &exemple::MICROS, cx);
        let sortie = liste("Sortie", &exemple::SORTIES, cx);
        let camera = liste("Caméra", &exemple::CAMERAS, cx);

        let curseur = |valeur: f32, cx: &mut Context<Self>| {
            let s = cx.new(|_| SliderState::new().max(100.).step(1.).default_value(valeur));
            cx.observe(&s, |v: &mut Self, _, cx| {
                v.garder(cx);
                cx.notify();
            })
            .detach();
            s
        };
        let [voix, sons, partages] = gardees.volumes;
        let volumes = match reel {
            true => [gardees.niveau_micro, voix, sons, partages],
            false => [78., 82., 55., 70.],
        }
        .map(|v| curseur(v, cx));
        let volume_application = curseur(gardees.volume_application, cx);
        let [taille, contraste] = if reel { gardees.lecture } else { LECTURE };
        let taille = cx.new(|_| {
            let [min, max] = TAILLES;
            SliderState::new().min(min).max(max).step(1.).default_value(taille)
        });
        cx.observe(&taille, |v: &mut Self, _, cx| {
            v.garder(cx);
            cx.notify();
        })
        .detach();
        let lecture = [taille, curseur(contraste, cx)];
        let discretion = cx.new(|_| {
            let choisie = gardees.surcouche.discretion;
            SliderState::new().min(25.).max(100.).step(1.).default_value(choisie)
        });
        cx.observe(&discretion, |v: &mut Self, curseur, cx| {
            let valeur = curseur.read(cx).value().end();
            v.regler_surcouche(|r| r.discretion = valeur, cx);
        })
        .detach();

        let (pseudo, description) = {
            let etat = etat.read(cx);
            let moi = etat.utilisateur(etat.moi);
            moi.map(|u| (u.pseudo.clone(), u.description.clone())).unwrap_or_default()
        };
        let mut champ =
            |valeur: String, indication: &'static str, masque, cx: &mut Context<Self>| {
                let champ = cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(indication)
                        .masked(masque)
                        .default_value(valeur)
                });
                cx.observe(&champ, |_, _, cx| cx.notify()).detach();
                champ
            };
        let pseudo = champ(pseudo, "Ton pseudo", false, cx);
        let description = champ(description, "Quelques mots sur toi", false, cx);
        let mots_de_passe = [
            champ(String::new(), "Mot de passe actuel", true, cx),
            champ(String::new(), "Nouveau mot de passe", true, cx),
        ];

        if reel {
            Self::suivre_le_son(&etat, &micro, &sortie, cx);
            Self::suivre_la_camera(&camera, window, cx);
        }
        let choix = cx.new(|cx| crate::ecrans::createur::Choix::new(etat.clone(), window, cx));
        let son_du_pc = reel && systeme::choix_source() == ChoixSource::Systeme;
        Self {
            choix,
            etat,
            focus,
            soundboard: false,
            reel,
            peripheriques: Peripheriques::default(),
            mesures: VecDeque::new(),
            micro,
            sortie,
            volumes,
            enceintes: usize::from(!reel || gardees.enceintes),
            bruit: gardees.bruit.min(2),
            ouverture: usize::from(gardees.touche_parler),
            gain_auto: gardees.gain_automatique,
            test: !reel,
            essai: None,
            refus_essai: None,
            lecture,
            decors_assortis: true,
            decors_animes: !reel || gardees.decors_animes,
            pause_en_jeu: !reel || gardees.decors_en_pause,
            pseudo,
            description,
            mots_de_passe,
            envoi_mot_de_passe: false,
            recadrage: None,
            avis_photo: None,
            avis_profil: None,
            avis_mot_de_passe: None,
            camera,
            cameras: Vec::new(),
            camera_coupee: gardees.camera_coupee,
            flou: false,
            apercu: false,
            vue_camera: None,
            definition: usize::from(gardees.partage_haut),
            cadence: usize::from(gardees.partage_fluide),
            encodeur: 0,
            son_du_partage: if son_du_pc { gardees.partage_son_pc } else { gardees.partage_son },
            son_du_pc,
            releve: performances::Releve::default(),
            _releve: None,
            sans_voix: true,
            raccourcis: match reel {
                true => gardees.raccourcis,
                false => exemple::RACCOURCIS.map(|t| t.map(str::to_owned)),
            },
            enregistre: None,
            conflit: None,
            notifier_messages: gardees.notifier_messages,
            notifier_mentions: gardees.notifier_mentions,
            notifier_arrivees: gardees.notifier_arrivees,
            sons: gardees.sons,
            sons_familles: gardees.sons_familles,
            volume_application,
            bloques: exemple::BLOQUES.to_vec(),
            menu_jeu: None,
            surcouche_possible: !reel || crate::surcouche::possible(),
            discretion,
        }
    }

    fn suivre_le_son(
        etat: &Entity<Etat>,
        micro: &Entity<ListeDeroulante>,
        sortie: &Entity<ListeDeroulante>,
        cx: &mut Context<Self>,
    ) {
        lister(cx, |vue, trouves, cx| {
            let gardees = preferences(cx);
            for (liste, appareils, garde) in [
                (&vue.micro, &trouves.micros, gardees.micro),
                (&vue.sortie, &trouves.sorties, gardees.sortie),
            ] {
                let (noms, rang) = options(appareils, garde.as_deref());
                liste.update(cx, |l, cx| l.definir(noms, rang, cx));
            }
            vue.peripheriques = trouves;
        });
        cx.subscribe(micro, |vue, _, ev: &EvenementListe, cx| {
            if let EvenementListe::Choix(rang) = *ev {
                let choisi = garde(&vue.peripheriques.micros, rang);
                modifier(cx, |p| p.micro = choisi);
                vue.essai = None;
                vue.etat.update(cx, |etat, cx| etat.regler_son(cx));
            }
        })
        .detach();
        cx.subscribe(sortie, |vue, _, ev: &EvenementListe, cx| {
            if let EvenementListe::Choix(rang) = *ev {
                let choisie = garde(&vue.peripheriques.sorties, rang);
                modifier(cx, |p| p.sortie = choisie);
                vue.essai = None;
                vue.etat.update(cx, |etat, cx| etat.regler_son(cx));
            }
        })
        .detach();
        cx.subscribe(etat, |vue, etat, _: &Mesure, cx| {
            if let Some(ligne) = etat.read(cx).ligne.as_ref().filter(|_| vue.test) {
                let micro = ligne.micro;
                vue.mesurer(micro, cx);
            }
        })
        .detach();
    }

    fn mesurer(&mut self, micro: NiveauxMicro, cx: &mut Context<Self>) {
        if self.mesures.len() == exemple::BARRES {
            self.mesures.pop_front();
        }
        self.mesures.push_back(micro);
        if self.etat.read(cx).fenetre_visible {
            cx.notify();
        }
    }

    fn essayer_le_micro(&mut self, cx: &mut Context<Self>) {
        let reglages = preferences(cx).audio();
        let micro = cx.new(|cx| EssaiMicro::new(reglages, cx));
        let suivi = cx.subscribe(&micro, |vue, _, signal: &SignalEssai, cx| match signal {
            SignalEssai::Niveaux(lus) => vue.mesurer(*lus, cx),
            SignalEssai::Echec(raison) => {
                (vue.test, vue.essai) = (false, None);
                vue.refus_essai = Some(raison.clone());
                cx.notify();
            }
        });
        self.essai = Some((micro, suivi));
    }

    fn suivre_la_camera(
        camera: &Entity<ListeDeroulante>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        lister_cameras(cx, |vue, trouvees, cx| {
            let (noms, rang) = noms_des_cameras(&trouvees, preferences(cx).camera.as_deref());
            vue.camera.update(cx, |l, cx| l.definir(noms, rang, cx));
            vue.cameras = trouvees;
        });
        cx.subscribe_in(camera, window, |vue, _, ev: &EvenementListe, window, cx| {
            if let EvenementListe::Choix(rang) = *ev {
                let choisie = vue.cameras.get(rang).map(|c| c.id.clone());
                modifier(cx, |p| p.camera = choisie);
                vue.etat.update(cx, Etat::changer_camera);
                // L'aperçu repart sur la nouvelle.
                vue.vue_camera = None;
                vue.accorder_page(Some(PageReglages::Webcam), window, cx);
                cx.notify();
            }
        })
        .detach();
    }

    /// Ouvre ou referme ce qui ne tourne que sur une page.
    fn accorder_page(
        &mut self,
        page: Option<PageReglages>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.reel {
            return;
        }
        self.apercu &= page == Some(PageReglages::Webcam);
        let en_appel = self.etat.read(cx).appel.camera;
        if !self.apercu || self.vue_camera.as_ref().is_some_and(|v| v.en_appel() != en_appel) {
            self.vue_camera = None;
        }
        if self.apercu && self.vue_camera.is_none() {
            self.vue_camera = Some(match en_appel {
                true => {
                    let moi = self.etat.read(cx).moi;
                    VueCamera::Appel(regarder(&self.etat, (moi, GenreVideo::Webcam), window, cx))
                }
                false => {
                    let choisie = preferences(cx).camera;
                    VueCamera::Essai(cx.new(|cx| ApercuWebcam::new(choisie, window, cx)))
                }
            });
        }
        self.test &= page == Some(PageReglages::VoixEtSon);
        // En appel, le micro ouvert est celui de l'appel.
        match self.test && self.etat.read(cx).ligne.is_none() {
            true if self.essai.is_none() => self.essayer_le_micro(cx),
            true => {}
            false => self.essai = None,
        }
        match page == Some(PageReglages::Performances) {
            true if self._releve.is_none() => self._releve = Some(performances::relever(cx)),
            true => {}
            false => self._releve = None,
        }
    }

    /// Enregistre ce que la page vient de changer et l'applique à l'appel.
    fn garder(&mut self, cx: &mut Context<Self>) {
        if !self.reel {
            return;
        }
        let avant = preferences(cx);
        let [niveau, voix, sons, partages] =
            self.volumes.each_ref().map(|v| v.read(cx).value().end());
        let (enceintes, bruit, gain) = (self.enceintes == 1, self.bruit, self.gain_auto);
        let (touche, raccourcis) = (self.ouverture == 1, self.raccourcis.clone());
        let notifier = (self.notifier_messages, self.notifier_mentions, self.notifier_arrivees);
        let (sonner, familles) = (self.sons, self.sons_familles);
        let volume_application = self.volume_application.read(cx).value().end();
        let lecture = self.lecture.each_ref().map(|v| v.read(cx).value().end());
        let camera_coupee = self.camera_coupee;
        let decors = (self.decors_animes, self.pause_en_jeu);
        let partage = (self.definition == 1, self.cadence == 1);
        let (son, son_du_pc) = (self.son_du_partage, self.son_du_pc);
        modifier(cx, |p| {
            (p.enceintes, p.bruit, p.gain_automatique) = (enceintes, bruit, gain);
            (p.niveau_micro, p.volumes) = (niveau, [voix, sons, partages]);
            (p.touche_parler, p.raccourcis) = (touche, raccourcis);
            (p.notifier_messages, p.notifier_mentions, p.notifier_arrivees) = notifier;
            (p.sons, p.sons_familles) = (sonner, familles);
            p.volume_application = volume_application;
            p.lecture = lecture;
            p.camera_coupee = camera_coupee;
            (p.decors_animes, p.decors_en_pause) = decors;
            (p.partage_haut, p.partage_fluide) = partage;
            *(if son_du_pc { &mut p.partage_son_pc } else { &mut p.partage_son }) = son;
        });
        theme::choisir_lecture(lecture, cx);
        if volume_application != avant.volume_application {
            // Un volume se règle à l'oreille.
            crate::sons::jouer(audio::SonApplication::Message, cx);
        }
        if preferences(cx) != avant {
            // Le test reprend avec les nouveaux réglages au prochain dessin.
            self.essai = None;
            self.etat.update(cx, |etat, cx| {
                etat.regler_son(cx);
                etat.accorder_touches(cx);
                if enceintes != avant.enceintes {
                    etat.annoncer(cx);
                }
            });
        }
    }

    fn page(&self, cx: &Context<Self>) -> Option<PageReglages> {
        match self.etat.read(cx).ecran {
            _ if self.soundboard => None,
            Ecran::Reglages(page) => Some(page),
            _ => Some(PageReglages::default()),
        }
    }

    fn choisir_page(&mut self, page: Option<PageReglages>, cx: &mut Context<Self>) {
        self.soundboard = page.is_none();
        self.enregistre = None;
        self.conflit = None;
        if let Some(page) = page {
            self.etat.update(cx, |etat, cx| etat.aller(Ecran::Reglages(page), cx));
        }
        cx.notify();
    }

    fn fermer(&mut self, cx: &mut Context<Self>) {
        self.etat.update(cx, Etat::revenir);
    }

    /// Le rail des maquettes : la fenêtre ne le dessine pas sur les réglages.
    fn rail(&self, cx: &Context<Self>) -> impl IntoElement {
        let etat = self.etat.read(cx);
        let ajout = self.etat.clone();
        let prives = self.etat.clone();
        RailServeurs::default()
            .child(
                PastilleServeur::new("prives", "Messages privés")
                    .icone("chats-circle")
                    .selectionnee(true)
                    .on_click(move |_, _, cx| {
                        prives.update(cx, |etat, cx| etat.aller(Ecran::Amis, cx));
                    }),
            )
            .child(separateur_rail(cx))
            .children(etat.serveurs.iter().map(|s| {
                let non_lus = etat.salons_de(s.id, false).map(|salon| etat.non_lus(salon.id)).sum();
                let (montrer, id) = (self.etat.clone(), s.id);
                PastilleServeur::new(("serveur", s.id.0 as usize), s.nom.clone())
                    .image(image_serveur(&s.image, cx))
                    .non_lus(non_lus)
                    .on_click(move |_, _, cx| {
                        montrer.update(cx, |etat, cx| etat.montrer_serveur(id, cx));
                    })
            }))
            .child(PastilleServeur::new("ajouter", "Créer ou rejoindre un serveur").on_click(
                move |_, _, cx| {
                    ajout.update(cx, |e, cx| e.ouvrir(Superposition::CreerServeur, cx));
                },
            ))
    }

    fn colonne(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let choisie = self.page(cx);
        let vue = cx.entity();
        let mut lignes = Vec::new();
        for (groupe, entrees) in PAGES.iter().enumerate() {
            if groupe > 0 {
                lignes.push(div().flex_none().h(e(4.)).into_any_element());
            }
            for &(page, icone, nom, couleur) in *entrees {
                let vue = vue.clone();
                lignes.push(
                    LigneSalon::new(nom, icone, nom)
                        .tuile(couleur.couleur())
                        .selectionnee(page == choisie)
                        .on_click(move |_, _, cx| vue.update(cx, |v, cx| v.choisir_page(page, cx)))
                        .into_any_element(),
                );
            }
        }
        ColonneSalons::new("Réglages").children(lignes).pied(pied(&self.etat, window, cx))
    }
}

impl Render for Reglages {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use PageReglages as P;
        let c = couleurs(cx);
        let page = self.page(cx);
        self.accorder_page(page, window, cx);
        let contenu = match page {
            Some(P::Profil) => self.profil(window, cx),
            Some(P::Bonhomme) => self.bonhomme(window, cx),
            Some(P::VoixEtSon) => self.voix_et_son(cx),
            Some(P::Webcam) => self.webcam(window, cx),
            Some(P::Partage) => self.partage(cx),
            Some(P::Apparence) => self.apparence(cx),
            Some(P::Raccourcis) => self.raccourcis(cx),
            Some(P::Notifications) => self.notifications(cx),
            Some(P::Performances) => self.performances(cx),
            Some(P::Confidentialite) => self.confidentialite(window, cx),
            Some(P::EnJeu) => self.en_jeu(window, cx),
            None => self.soundboard(cx),
        };
        let vue = cx.entity();
        div()
            .flex()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|v, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    v.fermer(cx);
                }
            }))
            .child(self.rail(cx))
            .child(self.colonne(window, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .bg(c.b2)
                    .child(
                        // Un identifiant par page : chacune reprend en haut.
                        div()
                            .id(("page", page.map_or(0, |p| p as usize + 1)))
                            .size_full()
                            .overflow_y_scroll()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .w_full()
                                    .max_w(e(280.))
                                    .pt(e(7.))
                                    .pb(e(12.))
                                    .pl(e(12.))
                                    .pr(e(18.))
                                    .child(contenu),
                            ),
                    )
                    .child(
                        div().absolute().top(e(7.)).right(e(6.)).child(
                            BoutonIcone::new("fermer-reglages", "x", "Fermer les réglages (Échap)")
                                .on_click(move |_, _, cx| vue.update(cx, |v, cx| v.fermer(cx))),
                        ),
                    ),
            )
    }
}

/// Une scène sur la page donnée, rangée comme les maquettes : hors vocal, sans non-lus voisins.
macro_rules! scene {
    ($nom:literal, $clair:literal, $page:ident, $clics:expr) => {
        Scene {
            nom: $nom,
            clair: $clair,
            preparer: |etat, cx| {
                etat.vocal = None;
                etat.non_lus.retain(|(salon, _)| salon.0 == 8);
                etat.aller(Ecran::Reglages(PageReglages::$page), cx);
            },
            clics: $clics,
        }
    };
}

fn montrer_jeux(etat: &mut Etat, cx: &mut Context<Etat>) {
    crate::exemple::en_jeu(etat);
    etat.vocal = None;
    etat.non_lus.retain(|(salon, _)| salon.0 == 8);
    modifier(cx, |p| p.jeux = exemple::jeux());
    etat.jeux.ouverts = Some(vec![::jeux::Jeu {
        id: "1".into(),
        nom: "Turbo Colline".into(),
        origine: ::jeux::Origine::Steam,
        lance_le: crate::dates::maintenant() - 42 * 60_000,
    }]);
    etat.aller(Ecran::Reglages(PageReglages::Confidentialite), cx);
}

fn ajouter_un_jeu(etat: &mut Etat, cx: &mut Context<Etat>) {
    montrer_jeux(etat, cx);
    etat.ouvrir(Superposition::AjouterJeu, cx);
}

pub fn scenes() -> Vec<Scene> {
    vec![
        scene!("07-voix", false, VoixEtSon, &[]),
        scene!("07-voix-clair", true, VoixEtSon, &[]),
        scene!("07-voix-test-arrete", false, VoixEtSon, &[(1263., 172.)]),
        scene!("07-voix-micros", false, VoixEtSon, &[(812., 572.)]),
        scene!("20-apparence", false, Apparence, &[]),
        scene!("20-apparence-clair", true, Apparence, &[]),
        scene!("20-apparence-choix-clair", false, Apparence, &[(526., 232.)]),
        scene!("reglages-profil", false, Profil, &[]),
        scene!("reglages-profil-clair", true, Profil, &[]),
        scene!("reglages-profil-erreurs", false, Profil, &[(420., 460.), (468., 793.)]),
        scene!("reglages-photo", false, Profil, &[(545., 172.)]),
        scene!("reglages-photo-clair", true, Profil, &[(545., 172.)]),
        scene!("reglages-bonhomme", false, Bonhomme, &[]),
        scene!("reglages-webcam", false, Webcam, &[]),
        scene!("reglages-partage", false, Partage, &[]),
        scene!("reglages-soundboard", false, Profil, &[(196., 307.)]),
        scene!("reglages-raccourcis", false, Raccourcis, &[]),
        scene!("reglages-raccourcis-ecoute", false, Raccourcis, &[(906., 148.)]),
        scene!("reglages-notifications", false, Notifications, &[]),
        scene!("reglages-performances", false, Performances, &[]),
        scene!("reglages-confidentialite", false, Confidentialite, &[]),
        Scene {
            nom: "62-reglages-jeux",
            clair: false,
            preparer: montrer_jeux,
            clics: &[(1107., 441.), (1100., -508.)],
        },
        Scene { nom: "62-reglages-jeux-clair", clair: true, preparer: montrer_jeux, clics: &[] },
        scene!("66-reglages-en-jeu", false, EnJeu, &[]),
        scene!("66-reglages-en-jeu-clair", true, EnJeu, &[]),
        // En bas à droite, ceux qui parlent, en grand, sans les noms.
        scene!(
            "66-reglages-en-jeu-autre",
            false,
            EnJeu,
            &[(875., 450.), (1238., 236.), (1268., 320.), (1307., 590.)]
        ),
        Scene { nom: "63-ajouter-un-jeu", clair: false, preparer: ajouter_un_jeu, clics: &[] },
        Scene { nom: "63-ajouter-un-jeu-clair", clair: true, preparer: ajouter_un_jeu, clics: &[] },
        Scene {
            nom: "63-renommer-un-jeu",
            clair: false,
            preparer: |etat, cx| {
                montrer_jeux(etat, cx);
                etat.ouvrir(Superposition::RenommerJeu(1), cx);
            },
            clics: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, base::Root, test::TestWindowExt as _};

    use super::*;
    use crate::application::Application;

    #[gpui_kit::test]
    fn echap_rend_l_ecran_precedent(cx: &mut TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).expect("initialisation"));
        let mut etat = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let vue = cx.new(Application::exemple);
            etat = Some(vue.read(cx).etat.clone());
            Root::new(vue, window, cx)
        });
        let etat = etat.expect("état");
        etat.update(cx, |etat, cx| {
            etat.aller(Ecran::Amis, cx);
            etat.aller(Ecran::Reglages(PageReglages::Raccourcis), cx);
        });
        cx.run_until_parked();
        // Échap quitte les réglages et rend l'écran d'avant.
        cx.simulate_keystrokes("escape");
        assert_eq!(etat.read_with(cx, |e, _| e.ecran), Ecran::Amis);
    }

    #[gpui_kit::test]
    fn taille_et_contraste_agissent_et_se_gardent(cx: &mut TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).expect("initialisation"));
        let faux =
            crate::faux_serveur::FauxServeur::connecte(crate::faux_serveur::personne(1), |_, _| {
                crate::faux_serveur::refuser(protocole::CodeErreur::Introuvable, "Rien ici.")
            });
        cx.executor().allow_parking();
        let mut vue = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let application = cx.new(Application::exemple);
            let etat = application.read(cx).etat.clone();
            etat.update(cx, |etat, cx| {
                etat.client = Some(faux.client.clone());
                etat.aller(Ecran::Reglages(PageReglages::Apparence), cx);
            });
            vue = Some(cx.new(|cx| Reglages::new(etat, window, cx)));
            Root::new(application, window, cx)
        });
        let vue = vue.expect("vue");
        cx.run_until_parked();
        assert_eq!(cx.update(|window, _| window.rem_size()), crate::jetons::REM);
        let avant = cx.update(|_, cx| couleurs(cx).secondaire);
        vue.update_in(cx, |v, window, cx| {
            v.lecture[0].update(cx, |s, cx| s.set_value(18., window, cx));
            v.lecture[1].update(cx, |s, cx| s.set_value(100., window, cx));
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            assert_eq!(window.rem_size(), crate::jetons::REM * 1.2);
            assert_ne!(couleurs(cx).secondaire, avant);
            assert_eq!(preferences(cx).lecture, [18., 100.]);
        });
    }

    #[gpui_kit::test]
    fn photo_recadree_envoyee_puis_retiree(cx: &mut TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).expect("initialisation"));
        let mut vue = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let etat = cx.new(|_| crate::exemple::etat());
            let reglages = cx.new(|cx| Reglages::new(etat, window, cx));
            vue = Some(reglages.clone());
            Root::new(reglages, window, cx)
        });
        let vue = vue.expect("vue");
        let mienne = |v: &Reglages, cx: &gpui_kit::App| {
            let etat = v.etat.read(cx);
            etat.utilisateur(etat.moi).and_then(|u| u.photo.clone())
        };
        let image = || image::RgbaImage::from_pixel(400, 200, image::Rgba([9, 9, 9, 255]));

        // Échap abandonne : rien ne part.
        vue.update_in(cx, |v, window, cx| v.recadrer_photo(image(), window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        cx.executor().advance_clock(crate::composants::mouvement::FERMETURE);
        cx.run_until_parked();
        assert!(vue.read_with(cx, |v, cx| v.recadrage.is_none() && mienne(v, cx).is_none()));

        // Les flèches placent la photo, Tab mène à « Utiliser ».
        vue.update_in(cx, |v, window, cx| v.recadrer_photo(image(), window, cx));
        cx.run_until_parked();
        let centre = |v: &Reglages, _: &gpui_kit::App| v.recadrage.as_ref().map(|r| r.centre());
        cx.simulate_keystrokes("right");
        assert_eq!(vue.read_with(cx, centre), Some((0.525, 0.5)));
        cx.simulate_keystrokes("left left up");
        let (x, y) = vue.read_with(cx, centre).expect("cadre");
        assert!((x - 0.475).abs() < 1e-4 && y == 0.5, "la hauteur entière est prise");
        for touche in ["tab", "tab", "tab", "enter"] {
            cx.update(|window, cx| window.press(touche, cx));
            cx.run_until_parked();
        }
        cx.executor().advance_clock(crate::composants::mouvement::FERMETURE);
        cx.run_until_parked();
        let posee = vue.read_with(cx, mienne).expect("photo");
        vue.read_with(cx, |v, cx| {
            assert!(v.recadrage.is_none(), "la fenêtre se ferme");
            assert!(v.etat.read(cx).photos[&posee].is_some());
        });

        vue.update_in(cx, |v, window, cx| v.retirer_photo(window, cx));
        assert_eq!(vue.read_with(cx, mienne), None);
    }
}
