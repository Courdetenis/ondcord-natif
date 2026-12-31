//! Micro et casque (maquette 15), webcam (maquette 16). Avec un serveur, l'essai du micro est vrai :
//! cinq secondes de prise, réécoutées aussitôt, puis le micro se referme.

use std::time::Duration;

use gpui_kit::{
    AnyElement, AppContext as _, Context, ElementId, Entity, FontWeight, ImageSource, SharedString,
    Subscription, Task, Window,
    base::{Radio, RadioGroup},
    div, img,
    prelude::*,
    px,
};
use protocole::{Chapeau, Recette};
use salon::{Cadrage, Portrait};

use super::{Bienvenue, Choix, Situation, choisir, choix, commun::*, exemple};
use media_api::{Peripheriques, Webcam};

use crate::{
    appel::{garde, lister, options},
    composants::*,
    essai_micro::{EssaiMicro, SignalEssai, jouer_repere},
    etat::{Etape, Etat},
    images::{ApercuWebcam, lister_cameras, noms_des_cameras},
    jetons::{self, e},
    preferences::{modifier, preferences},
    theme::{contour, couleurs, filet_interieur},
};

/// Le bonhomme de la personne connectée.
fn moi(etat: &Etat) -> Recette {
    etat.utilisateur(etat.moi).map(|u| u.bonhomme).unwrap_or_default()
}

/// Le bonhomme en pied, à gauche des étapes 15 et 16.
fn grand_apercu(
    b: &Recette,
    parle: bool,
    window: &gpui_kit::Window,
    cx: &mut gpui_kit::App,
) -> ImageSource {
    let portrait = Portrait { cadrage: Cadrage::Entier, parle, ..Portrait::tete(*b) };
    salon::image(&portrait, [864, 1080], window.current_view(), cx)
        .map(ImageSource::Render)
        .unwrap_or_else(|| image!("createur/fond.png"))
}

/// Le même réglage que « Webcam » dans les réglages : éteinte tant qu'on ne dit pas le contraire.
fn couper_camera(coupee: bool, cx: &mut gpui_kit::App) {
    modifier(cx, |p| p.camera_coupee = coupee);
    cx.refresh_windows();
}

/// Un essai dure 5 secondes, avancé par pas de 100 ms.
const PAS: u8 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Essai {
    /// Rien n'a été dit.
    Attente,
    /// Une prise est là, prête à réécouter.
    Pret,
    Lecture(u8),
    Ecoute,
    Capture(u8),
}

impl Essai {
    /// Nombre de barres en couleur.
    fn barres(self) -> usize {
        let total = exemple::NIVEAUX.len();
        match self {
            Self::Attente => 0,
            Self::Pret => exemple::BARRES_LUES,
            Self::Ecoute => total,
            Self::Lecture(n) | Self::Capture(n) => total * usize::from(n) / usize::from(PAS),
        }
    }

    /// Pas suivant ; la lecture et la prise s'arrêtent d'elles-mêmes.
    fn suivant(self) -> Self {
        match self {
            Self::Lecture(n) if n >= PAS => Self::Ecoute,
            Self::Capture(n) if n >= PAS => Self::Pret,
            Self::Lecture(n) => Self::Lecture(n + 1),
            Self::Capture(n) => Self::Capture(n + 1),
            autre => autre,
        }
    }
}

pub(super) struct Appareils {
    micro: Entity<ListeDeroulante>,
    sortie: Entity<ListeDeroulante>,
    camera: Entity<ListeDeroulante>,
    peripheriques: Peripheriques,
    /// Ce que montre l'essai en arrivant.
    depart: Essai,
    essai: Essai,
    /// Le vrai micro, ouvert le temps de la prise et de la réécoute.
    prise: Option<(Entity<EssaiMicro>, Subscription)>,
    /// Ce qu'il a capté, une valeur par barre.
    niveaux: Vec<f32>,
    /// Pourquoi l'essai du micro ou de la sortie n'a pas marché.
    refus: Option<SharedString>,
    son_d_essai: bool,
    apercu: bool,
    cameras: Vec<Webcam>,
    /// La vraie caméra, allumée tant que c'est là.
    camera_allumee: Option<Entity<ApercuWebcam>>,
    minuterie: Option<Task<()>>,
    _abonnements: Vec<Subscription>,
}

impl Appareils {
    pub(super) fn new(
        etat: &Entity<Etat>,
        window: &mut Window,
        cx: &mut Context<Bienvenue>,
    ) -> Self {
        if etat.read(cx).client.is_some() {
            return Self::reels(window, cx);
        }
        let choix = choix(cx);
        let present =
            !matches!(choix.situation, Situation::Aucun | Situation::Refuse | Situation::Recherche);
        let noms = |liste: &[&'static str]| -> Vec<SharedString> {
            if present { liste.iter().map(|n| (*n).into()).collect() } else { Vec::new() }
        };
        let micros = noms(&exemple::MICROS);
        let sorties: Vec<SharedString> = exemple::SORTIES.map(Into::into).to_vec();
        let cameras = noms(&exemple::CAMERAS);
        let micro = cx.new(|cx| {
            ListeDeroulante::new("Micro", micros, Some(choix.micro), window, cx)
                .icone("microphone")
                .indication("Aucun micro détecté")
        });
        let sortie = cx.new(|cx| {
            ListeDeroulante::new("Sortie", sorties, Some(choix.sortie), window, cx)
                .icone("speaker-high")
                .action("Tester")
        });
        let camera = cx.new(|cx| {
            let liste = ListeDeroulante::new("Caméra", cameras, Some(choix.camera), window, cx)
                .icone("video-camera")
                .indication("Aucune caméra détectée");
            if present { liste.action("Voir l'aperçu") } else { liste }
        });
        let garder = |changer: fn(&mut Choix, usize)| {
            move |_: &mut Bienvenue, _, ev: &EvenementListe, cx: &mut Context<Bienvenue>| {
                if let EvenementListe::Choix(i) = *ev {
                    choisir(cx, |c| changer(c, i));
                }
            }
        };
        let _abonnements = vec![
            cx.subscribe(&micro, garder(|c, i| c.micro = i)),
            cx.subscribe(&sortie, garder(|c, i| c.sortie = i)),
            cx.subscribe(&camera, garder(|c, i| c.camera = i)),
            cx.subscribe(&sortie, |vue, _, ev: &EvenementListe, cx| {
                if *ev == EvenementListe::Action {
                    vue.tester_sortie(cx);
                }
            }),
            cx.subscribe(&camera, |vue, _, ev: &EvenementListe, cx| {
                if *ev == EvenementListe::Action {
                    vue.appareils.apercu = !vue.appareils.apercu;
                    cx.notify();
                }
            }),
        ];
        Self::avec(micro, sortie, camera, Essai::Pret, _abonnements)
    }

    fn avec(
        micro: Entity<ListeDeroulante>,
        sortie: Entity<ListeDeroulante>,
        camera: Entity<ListeDeroulante>,
        depart: Essai,
        _abonnements: Vec<Subscription>,
    ) -> Self {
        Self {
            micro,
            sortie,
            camera,
            peripheriques: Peripheriques::default(),
            depart,
            essai: depart,
            prise: None,
            niveaux: Vec::new(),
            refus: None,
            son_d_essai: false,
            apercu: false,
            cameras: Vec::new(),
            camera_allumee: None,
            minuterie: None,
            _abonnements,
        }
    }

    /// Les appareils de cet ordinateur. Le choix se garde tout de suite.
    fn reels(window: &mut Window, cx: &mut Context<Bienvenue>) -> Self {
        let mut liste = |nom: &'static str, dessin, indication: &'static str| {
            cx.new(|cx| {
                ListeDeroulante::new(nom, Vec::new(), None, window, cx)
                    .icone(dessin)
                    .indication(indication)
            })
        };
        let micro = liste("Micro", "microphone", "Aucun micro détecté");
        let sortie = liste("Sortie", "speaker-high", "Aucune sortie détectée");
        let camera = liste("Caméra", "video-camera", "Aucune caméra détectée");
        lister(cx, |vue, trouves, cx| {
            let gardees = preferences(cx);
            for (liste, appareils, garde) in [
                (&vue.appareils.micro, &trouves.micros, gardees.micro),
                (&vue.appareils.sortie, &trouves.sorties, gardees.sortie),
            ] {
                let (noms, rang) = options(appareils, garde.as_deref());
                liste.update(cx, |l, cx| l.definir(noms, rang, cx));
            }
            if !trouves.sorties.is_empty() {
                let sortie = vue.appareils.sortie.clone();
                sortie.update(cx, |l, cx| l.changer_action(Some("Tester".into()), cx));
            }
            vue.appareils.peripheriques = trouves;
        });
        let abonnements = vec![
            cx.subscribe(&micro, |vue, _, ev: &EvenementListe, cx| {
                if let EvenementListe::Choix(rang) = *ev {
                    let choisi = garde(&vue.appareils.peripheriques.micros, rang);
                    modifier(cx, |p| p.micro = choisi);
                }
            }),
            cx.subscribe(&sortie, |vue, _, ev: &EvenementListe, cx| {
                if let EvenementListe::Choix(rang) = *ev {
                    let choisie = garde(&vue.appareils.peripheriques.sorties, rang);
                    modifier(cx, |p| p.sortie = choisie);
                } else {
                    vue.tester_sortie(cx);
                }
            }),
            cx.subscribe_in(&camera, window, |vue, _, ev: &EvenementListe, window, cx| match *ev {
                EvenementListe::Choix(rang) => {
                    let choisie = vue.appareils.cameras.get(rang).map(|c| c.id.clone());
                    modifier(cx, |p| p.camera = choisie);
                    if vue.appareils.camera_allumee.is_some() {
                        vue.allumer(true, window, cx);
                    }
                }
                EvenementListe::Action => {
                    vue.allumer(vue.appareils.camera_allumee.is_none(), window, cx);
                }
            }),
        ];
        Self::avec(micro, sortie, camera, Essai::Attente, abonnements)
    }

    /// Coupe l'essai et l'aperçu en quittant l'étape.
    pub(super) fn arreter(&mut self, cx: &mut Context<Bienvenue>) {
        self.camera_allumee = None;
        self.accorder_action(cx);
        self.minuterie = None;
        self.prise = None;
        (self.essai, self.refus) = (self.depart, None);
        self.son_d_essai = false;
        self.apercu = false;
    }
}

impl Appareils {
    /// « Voir l'aperçu » n'apparaît qu'avec une caméra.
    fn accorder_action(&self, cx: &mut Context<Bienvenue>) {
        if self.cameras.is_empty() {
            return;
        }
        let texte =
            if self.camera_allumee.is_some() { "Couper l'aperçu" } else { "Voir l'aperçu" };
        self.camera.update(cx, |l, cx| l.changer_action(Some(texte.into()), cx));
    }
}

impl Bienvenue {
    pub(super) fn chercher_cameras(&self, cx: &mut Context<Self>) {
        lister_cameras(cx, |vue, trouvees, cx| {
            let (noms, rang) = noms_des_cameras(&trouvees, preferences(cx).camera.as_deref());
            vue.appareils.camera.update(cx, |l, cx| l.definir(noms, rang, cx));
            vue.appareils.cameras = trouvees;
            vue.appareils.accorder_action(cx);
        });
    }

    /// La caméra ne s'allume que sur demande.
    fn allumer(&mut self, oui: bool, window: &mut Window, cx: &mut Context<Self>) {
        // L'ancienne s'éteint d'abord : deux ouvertures se disputeraient la même caméra.
        self.appareils.camera_allumee = None;
        self.appareils.camera_allumee =
            oui.then(|| cx.new(|cx| ApercuWebcam::new(preferences(cx).camera, window, cx)));
        self.appareils.accorder_action(cx);
        cx.notify();
    }

    /// La minuterie part quand le micro répond : les premiers mots ne sont pas perdus.
    fn prendre(&mut self, cx: &mut Context<Self>) {
        let reglages = preferences(cx).audio();
        let micro = cx.new(|cx| EssaiMicro::new(reglages, cx));
        let suivi = cx.subscribe(&micro, |vue, _, signal: &SignalEssai, cx| match signal {
            SignalEssai::Niveaux(lus) => {
                let a = &mut vue.appareils;
                let Essai::Capture(_) = a.essai else { return };
                a.niveaux.resize(a.essai.barres(), lus.capte.min(1.));
                if a.minuterie.is_none() {
                    vue.lancer_essai(Essai::Capture(0), cx);
                }
            }
            SignalEssai::Echec(raison) => {
                vue.arreter_prise(Essai::Attente, cx);
                vue.appareils.refus = Some(raison.clone());
            }
        });
        let a = &mut self.appareils;
        a.prise = Some((micro, suivi));
        (a.minuterie, a.refus) = (None, None);
        a.niveaux.clear();
        a.essai = Essai::Capture(0);
        cx.notify();
    }

    fn arreter_prise(&mut self, essai: Essai, cx: &mut Context<Self>) {
        self.appareils.prise = None;
        self.appareils.minuterie = None;
        self.appareils.essai = essai;
        cx.notify();
    }

    /// Le micro n'entend que la prise : la réécoute la suit tout de suite, puis il se referme.
    fn suivre_prise(&mut self, cx: &Context<Self>) {
        let a = &mut self.appareils;
        match a.essai {
            Essai::Pret => {
                a.essai = Essai::Lecture(0);
                if let Some((micro, _)) = &a.prise {
                    micro.read(cx).reecouter();
                }
            }
            Essai::Ecoute => a.prise = None,
            _ => {}
        }
    }

    fn lancer_essai(&mut self, essai: Essai, cx: &mut Context<Self>) {
        self.appareils.essai = essai;
        self.appareils.son_d_essai = false;
        self.appareils.minuterie =
            matches!(essai, Essai::Lecture(_) | Essai::Capture(_)).then(|| {
                cx.spawn(async move |vue, cx| {
                    loop {
                        cx.background_executor().timer(Duration::from_millis(100)).await;
                        let encore = vue.update(cx, |vue, cx| {
                            vue.appareils.essai = vue.appareils.essai.suivant();
                            if vue.reel {
                                vue.suivre_prise(cx);
                            }
                            cx.notify();
                            matches!(vue.appareils.essai, Essai::Lecture(_) | Essai::Capture(_))
                        });
                        if !encore.unwrap_or(false) {
                            break;
                        }
                    }
                })
            });
        cx.notify();
    }

    fn tester_sortie(&mut self, cx: &mut Context<Self>) {
        if self.reel {
            let sortie = preferences(cx).sortie;
            let jouer = cx.background_executor().spawn(async { jouer_repere(sortie) });
            cx.spawn(async move |vue, cx| {
                let refus = jouer.await.err();
                let _ = vue.update(cx, |vue, cx| {
                    vue.appareils.refus = refus;
                    cx.notify();
                });
            })
            .detach();
            self.arreter_prise(Essai::Attente, cx);
        } else {
            self.lancer_essai(Essai::Pret, cx);
        }
        self.appareils.son_d_essai = true;
        self.appareils.minuterie = Some(cx.spawn(async move |vue, cx| {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let _ = vue.update(cx, |vue, cx| {
                vue.appareils.son_d_essai = false;
                cx.notify();
            });
        }));
    }

    /// « Retour », « Plus tard » et « Continuer ».
    fn pied_etape(
        &self,
        avant: Etape,
        apres: Etape,
        plus_tard: fn(&mut Choix),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(e(2.5))
            .mt_auto()
            .pt(e(5.))
            .child(
                grand_bouton("retour", "Retour", Genre::Nu, CHAMP_HAUT, cx)
                    .child(icone("arrow-left", c.texte))
                    .child("Retour")
                    .on_click(cx.listener(move |v, _, w, cx| v.aller(avant, w, cx))),
            )
            .child(div().flex_1())
            .child(
                grand_bouton("plus-tard", "Plus tard", Genre::Nu, CHAMP_HAUT, cx)
                    .px(e(4.))
                    .child("Plus tard")
                    .on_click(cx.listener(move |v, _, w, cx| {
                        choisir(cx, plus_tard);
                        if v.reel && avant == Etape::Micro {
                            couper_camera(true, cx);
                        }
                        v.aller(apres, w, cx);
                    })),
            )
            .child(
                grand_bouton("continuer", "Continuer", Genre::Principal, CHAMP_HAUT, cx)
                    .taille(jetons::TITRE_16)
                    .child("Continuer")
                    .on_click(cx.listener(move |v, _, w, cx| v.aller(apres, w, cx))),
            )
    }

    fn entete_etape(
        &self,
        courante: usize,
        question: &'static str,
        precision: &'static str,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(self.avancement(courante))
            .child(titre(question))
            .child(div().mt(e(1.5)).mb(e(6.)).text_color(couleurs(cx).secondaire).child(precision))
    }

    /// Pseudo posé au-dessus du bonhomme.
    fn nom_sur_image(&self, parle: bool, cx: &Context<Self>) -> AnyElement {
        let etat = self.etat.read(cx);
        div()
            .absolute()
            .top(e(15.5))
            .left_0()
            .w_full()
            .flex()
            .justify_center()
            .child(EtiquetteNom::new(etat.nom(etat.moi)).parle(parle))
            .into_any_element()
    }

    /// Recherche en cours ou accès refusé, à la place du contenu.
    fn empechement(&self, quoi: &str, cx: &Context<Self>) -> Option<AnyElement> {
        let c = couleurs(cx);
        let boite = || div().p(e(5.)).mb(e(6.)).rounded(jetons::RAYON_MODALE).bg(c.b1);
        match choix(cx).situation {
            Situation::Recherche => Some(
                boite()
                    .text_color(c.secondaire)
                    .child("Recherche des appareils…")
                    .into_any_element(),
            ),
            Situation::Refuse => Some(
                boite()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(e(3.))
                    .child(alerte(
                        format!(
                            "L'accès {quoi} est refusé. Autorise OndCord dans les réglages du \
                             système, puis réessaie."
                        ),
                        cx,
                    ))
                    .child(Bouton::new("reessayer", "Réessayer").on_click(cx.listener(
                        |v, _, w, cx| {
                            choisir(cx, |c| c.situation = Situation::Normale);
                            v.appareils = Appareils::new(&v.etat.clone(), w, cx);
                            cx.notify();
                        },
                    )))
                    .into_any_element(),
            ),
            _ => None,
        }
    }

    fn prise(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let essai = self.appareils.essai;
        let reel = self.reel;
        let absent = !reel && choix(cx).situation == Situation::Aucun;
        let lues = if absent { 0 } else { essai.barres() };
        let barres = exemple::NIVEAUX
            .iter()
            .enumerate()
            .map(|(i, niveau)| Barre {
                niveau: match reel {
                    true => self.appareils.niveaux.get(i).copied().unwrap_or(0.),
                    false if absent => 0.,
                    false => *niveau,
                },
                couleur: if i < lues { c.anneau } else { c.texte.opacity(0.19) },
            })
            // Fenêtre étroite : une barre sur deux, pour que la prise reste entière.
            .step_by(if window.viewport_size().width < px(1280.) { 2 } else { 1 })
            .collect();
        let (verdict, texte) = if absent {
            (statut("warning-circle", c.discret, "Pas de micro, pas de souci"), None)
        } else {
            match essai {
                Essai::Capture(_) => {
                    (statut("microphone", c.texte, "Parle maintenant"), Some(("Arrêter", "stop")))
                }
                Essai::Lecture(_) => {
                    (statut("play", c.texte, "Réécoute"), Some(("Arrêter", "stop")))
                }
                Essai::Attente => (
                    statut("microphone", c.discret, "Cinq secondes, puis tu te réécoutes"),
                    Some(("Faire un essai", "microphone")),
                ),
                // Presque rien capté : mauvais micro, ou coupé sur le casque.
                Essai::Ecoute if reel && self.appareils.niveaux.iter().all(|n| *n < 0.05) => (
                    statut("warning-circle", c.discret, "On ne t'entend presque pas"),
                    Some(("Refaire un essai", "microphone")),
                ),
                Essai::Ecoute => (
                    statut(
                        "check-circle",
                        c.succes,
                        if reel { "On t'entend bien" } else { "Niveau parfait" },
                    ),
                    Some(("Refaire un essai", "microphone")),
                ),
                Essai::Pret => (
                    statut("check-circle", c.succes, "Niveau parfait"),
                    Some(("Réécouter", "play")),
                ),
            }
        };
        let suite = match essai {
            Essai::Pret => Essai::Lecture(0),
            Essai::Ecoute | Essai::Attente => Essai::Capture(0),
            Essai::Lecture(_) | Essai::Capture(_) => Essai::Pret,
        };
        div()
            .flex_none()
            .px(e(5.5))
            .py(e(5.))
            .rounded(jetons::RAYON_MODALE)
            .bg(c.b1)
            .child(
                div()
                    .flex()
                    .items_center()
                    .mb(e(3.5))
                    .h(jetons::CONTROLE)
                    .child(verdict.flex_1())
                    .children(texte.map(|(texte, dessin)| {
                        div().debug_selector(|| "essai-micro".into()).child(
                            Bouton::new("essai", texte).icone(dessin).on_click(cx.listener(
                                move |v, _, _, cx| match suite {
                                    Essai::Capture(_) if v.reel => v.prendre(cx),
                                    _ if v.reel => v.arreter_prise(Essai::Attente, cx),
                                    _ => v.lancer_essai(suite, cx),
                                },
                            )),
                        )
                    })),
            )
            .child(div().overflow_hidden().child(CourbeAudio::new(barres, e(18.))))
    }

    pub(super) fn micro(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let choix = choix(cx);
        let reel = self.reel;
        let enceintes = if reel { preferences(cx).enceintes } else { choix.enceintes };
        let bloque = self.empechement("au micro", cx);
        let contenu = bloque.unwrap_or_else(|| {
            div()
                .flex()
                .flex_col()
                .child(self.prise(window, cx))
                .child(etiquette("Micro").mt(e(6.)))
                // Les listes communes font 44 px, la maquette 48 : la marge garde l'alignement.
                .child(div().pb(e(1.)).child(self.appareils.micro.clone()))
                .child(etiquette("Sortie").mt(e(5.)))
                .child(div().pb(e(1.)).child(self.appareils.sortie.clone()))
                .when(self.appareils.son_d_essai, |d| {
                    d.child(
                        div()
                            .mt(e(2.))
                            .taille(jetons::TEXTE_SECONDAIRE)
                            .text_color(c.succes)
                            .child("Son d'essai en cours…"),
                    )
                })
                .children(
                    self.appareils.refus.clone().map(|r| div().mt(e(3.)).child(alerte(r, cx))),
                )
                .into_any_element()
        });
        let formulaire = div()
            .flex()
            .flex_col()
            .flex_1()
            .child(self.entete_etape(
                1,
                "On t'entend bien ?",
                "Dis quelque chose, ton bonhomme met son casque et répète.",
                cx,
            ))
            .child(contenu)
            .child(etiquette("Tu écoutes sur").mt(e(5.)))
            .child(deux_choix(
                "ecoute",
                ["Un casque", "Des enceintes"],
                enceintes,
                c.b1,
                move |v, cx| match reel {
                    true => {
                        modifier(cx, |p| p.enceintes = v);
                        cx.refresh_windows();
                    }
                    false => choisir(cx, |c| c.enceintes = v),
                },
                cx,
            ))
            .child(
                div()
                    .mt(e(2.))
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.secondaire)
                    .child("Avec des enceintes, l'anti-écho renforcé s'active tout seul"),
            )
            .child(self.pied_etape(
                Etape::Accessoires,
                Etape::Webcam,
                |c| (c.micro, c.sortie, c.enceintes) = (0, 0, false),
                cx,
            ));
        let parle = match reel {
            true => matches!(self.appareils.essai, Essai::Lecture(_)),
            false => choix.situation == Situation::Normale,
        };
        let nom = self.nom_sur_image(parle, cx);
        // Le bonhomme met son casque et répète.
        let b = Recette { chapeau: Chapeau::Audio, ..moi(self.etat.read(cx)) };
        let image = grand_apercu(&b, parle, window, cx);
        deux_colonnes(image, Some(nom), false, formulaire, cx)
    }

    /// Les deux cartes « Mon bonhomme » et « Ma webcam ».
    fn source(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let choix = choix(cx);
        let reel = self.reel;
        let detectee = match reel {
            true => !self.appareils.cameras.is_empty(),
            false => !matches!(
                choix.situation,
                Situation::Aucun | Situation::Refuse | Situation::Recherche
            ),
        };
        let voulue = if reel { !preferences(cx).camera_coupee } else { choix.webcam };
        let webcam = voulue && detectee;
        let carte = |i: usize, nom: &'static str, precision: SharedString, dessin: AnyElement| {
            let choisie = (i == 1) == webcam;
            let halo = c.halo(c.b0, c.texte);
            Radio::new((ElementId::from("source"), i.to_string()))
                .checked(choisie)
                .disabled(i == 1 && !detectee)
                .accessibility_label(nom)
                .set_position(i + 1, 2)
                .flex()
                .items_center()
                .gap(e(3.5))
                .w_full()
                .min_h(e(16.))
                .px(e(4.5))
                .rounded(jetons::RAYON_IMAGE)
                .cursor_pointer()
                .map(|r| {
                    if choisie {
                        r.bg(c.b3).shadow(filet_interieur(c.accent, e(0.5)))
                    } else {
                        r.bg(c.b1)
                    }
                })
                .focus_visible(|s| s.shadow(halo))
                .child(div().flex_none().size(e(5.)).rounded_full().map(|d| {
                    if choisie {
                        d.bg(c.blanc).shadow(filet_interieur(c.accent, e(1.5)))
                    } else {
                        d.shadow(filet_interieur(c.discret, e(0.5)))
                    }
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(nom))
                        .child(
                            div()
                                .taille(jetons::TEXTE_SECONDAIRE)
                                .text_color(c.secondaire)
                                .child(precision),
                        ),
                )
                .child(dessin)
                .on_change(move |_, _, _, cx| match reel {
                    true => couper_camera(i == 0, cx),
                    false => choisir(cx, |c| c.webcam = i == 1),
                })
        };
        let b = moi(self.etat.read(cx));
        let apercu = salon::image(&Portrait::tete(b), [88; 2], window.current_view(), cx)
            .map(|i| img(ImageSource::Render(i)).size(e(11.)).rounded(jetons::RAYON_CONTROLE));
        let apercu = div().flex_none().size(e(11.)).children(apercu).into_any_element();
        RadioGroup::new("source")
            .flex()
            .flex_col()
            .flex_none()
            .gap(e(2.))
            .child(carte(0, "Mon bonhomme", "Il bouge et parle avec ta voix".into(), apercu))
            .child(carte(
                1,
                "Ma webcam",
                match self.appareils.cameras.first() {
                    _ if !detectee => "Aucune caméra détectée".into(),
                    Some(camera) => format!("{}, détectée", camera.nom).into(),
                    None => exemple::CAMERA_DETECTEE.into(),
                },
                icone("video-camera", c.secondaire).size(e(6.)).into_any_element(),
            ))
    }

    fn options_camera(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let choix = choix(cx);
        let ligne = |nom: &'static str,
                     precision: &'static str,
                     actif,
                     changer: fn(&mut gpui_kit::App, bool)| {
            div()
                .flex()
                .items_center()
                .gap(e(4.))
                .min_h(e(15.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(nom))
                        .child(
                            div()
                                .taille(jetons::TEXTE_SECONDAIRE)
                                .text_color(c.secondaire)
                                .child(precision),
                        ),
                )
                .child(Interrupteur::new(nom, nom, actif).on_change(move |v, _, cx| {
                    changer(cx, v);
                }))
        };
        let boite =
            div().flex_none().mt(e(5.)).px(e(5.)).py(e(1.)).rounded(jetons::RAYON_IMAGE).bg(c.b1);
        let (arrivee, accord) =
            ("Caméra coupée en arrivant", "Personne ne te voit sans ton accord");
        if self.reel {
            // Le flou de la maquette attend d'exister.
            let coupee = preferences(cx).camera_coupee;
            return boite.child(ligne(arrivee, accord, coupee, |cx, v| couper_camera(v, cx)));
        }
        boite
            .child(ligne(arrivee, accord, !choix.camera_allumee, |cx, v| {
                choisir(cx, |c| c.camera_allumee = !v);
            }))
            .child(div().h(px(1.)).bg(c.filet))
            .child(ligne(
                "Flouter l'arrière-plan",
                "Utilise un peu la carte graphique",
                choix.flou,
                |cx, v| choisir(cx, |c| c.flou = v),
            ))
    }

    /// Aperçu simulé, posé sur l'illustration : la caméra ne s'allume que sur demande.
    fn apercu(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        div()
            .absolute()
            .left(e(10.))
            .right(e(10.))
            .bottom(e(10.))
            .flex()
            .flex_col()
            .items_center()
            .gap(e(3.))
            .p(e(6.))
            .rounded(jetons::RAYON_MODALE)
            .bg(c.bulle)
            .text_color(c.sur_bulle)
            .shadow(vec![contour(c.blanc, px(2.5))])
            .child(icone("video-camera", c.sur_bulle).size(e(10.)))
            .child("Aperçu simulé de la caméra")
            .child(Bouton::new("couper-apercu", "Couper l'aperçu").on_click(cx.listener(
                |v, _, _, cx| {
                    v.appareils.apercu = false;
                    cx.notify();
                },
            )))
            .into_any_element()
    }

    pub(super) fn webcam(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let bloque = self.empechement("à la caméra", cx);
        let contenu = bloque.unwrap_or_else(|| {
            div()
                .flex()
                .flex_col()
                .child(etiquette("Caméra").mt(e(8.)))
                .child(div().pb(e(1.)).child(self.appareils.camera.clone()))
                .child(self.options_camera(cx))
                .into_any_element()
        });
        let formulaire = div()
            .flex()
            .flex_col()
            .flex_1()
            .child(self.entete_etape(
                2,
                "Avec ou sans webcam ?",
                "Tu pourras changer à chaque appel.",
                cx,
            ))
            .child(self.source(window, cx))
            .child(contenu)
            .child(self.pied_etape(
                Etape::Micro,
                Etape::Pret,
                |c| (c.webcam, c.camera_allumee, c.flou) = (false, false, false),
                cx,
            ));
        let sur_image = div()
            .absolute()
            .size_full()
            .top_0()
            .left_0()
            .child(self.nom_sur_image(false, cx))
            .when(self.appareils.apercu, |d| d.child(self.apercu(cx)))
            .children(self.appareils.camera_allumee.clone().map(|camera| {
                div().absolute().left(e(10.)).right(e(10.)).bottom(e(10.)).h(e(76.)).child(camera)
            }))
            .into_any_element();
        let image = grand_apercu(&moi(self.etat.read(cx)), false, window, cx);
        deux_colonnes(image, Some(sur_image), false, formulaire, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_essai_dure_cinq_secondes_puis_s_arrete() {
        for depart in [Essai::Capture(0), Essai::Lecture(0)] {
            let mut essai = depart;
            for _ in 0..PAS {
                essai = essai.suivant();
            }
            assert_eq!(essai.barres(), exemple::NIVEAUX.len());
            essai = essai.suivant();
            assert!(matches!(essai, Essai::Pret | Essai::Ecoute));
            assert_eq!(essai.suivant(), essai);
        }
        assert_eq!(Essai::Pret.barres(), exemple::BARRES_LUES);
    }
}
