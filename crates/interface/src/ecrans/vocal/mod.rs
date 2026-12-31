//! Salon vocal, vues Salon et Grille (maquettes 02, 09, 18, 19).

mod connexion;
mod exemple;
mod gestes;
mod grille;
mod menu;
mod partages;
mod piece;

pub use connexion::Connexion;
pub(crate) use menu::{avec_menu, menu_personne, menu_son};
pub use piece::ChoixPiece;
pub(crate) use piece::decrire;

use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, SharedString, Window, base::slider::SliderState,
    div, prelude::*, px, relative,
};
use protocole::{Decor, GenreSalon, IdSalon, IdUtilisateur, Presence};
use salon::{Personne, Reglages, VueSalon};

use crate::{
    appel::{GesteRecu, Mesure, Phase},
    composants::*,
    dates,
    ecrans::{
        Scene,
        discussion::{Depot, Discussion, LARGEUR_PANNEAU, panneau_de_salon},
        soundboard::{Lance, Soundboard},
    },
    etat::{Etat, Superposition, icone_salon},
    images::VueVideo,
    jetons::{self, e},
    preferences::preferences,
    theme::couleurs,
};

pub struct Vocal {
    etat: Entity<Etat>,
    salon: IdSalon,
    vue: Entity<VueSalon>,
    soundboard: Entity<Soundboard>,
    grille: bool,
    /// Ouverte à droite.
    discussion: Option<Entity<Discussion>>,
    /// Regarder les partages en grand, et ceux que j'ai refermés.
    tous: bool,
    fermes: HashSet<IdUtilisateur>,
    partages: HashMap<IdUtilisateur, Entity<VueVideo>>,
    volumes: HashMap<IdUtilisateur, Entity<SliderState>>,
    /// Les webcams de la vue Grille, abonnées tant qu'elles sont là.
    webcams: HashMap<IdUtilisateur, Entity<VueVideo>>,
    /// Le menu des gestes est ouvert.
    gestes: bool,
    dernier_geste: Option<Instant>,
}

impl Vocal {
    pub fn new(
        etat: Entity<Etat>,
        salon: IdSalon,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let decor = decor(etat.read(cx), salon);
        let nuit = nuit(cx);
        let vue = cx.new(|cx| VueSalon::new(decor, nuit, cx));
        let soundboard = cx.new(|cx| Soundboard::new(etat.clone(), window, cx));
        cx.observe(&etat, |vocal, _, cx| {
            vocal.asseoir(cx);
            cx.notify();
        })
        .detach();
        // Les bouches se referment avec le temps : la vue suit chaque lecture, même sans changement.
        cx.subscribe(&etat, |vocal, etat, _: &Mesure, cx| {
            let etat = etat.read(cx);
            let niveaux: Vec<_> =
                etat.presents_dans(vocal.salon).map(|p| (p.id, p.niveau)).collect();
            vocal.vue.update(cx, |vue, cx| {
                for (id, niveau) in niveaux {
                    vue.niveau(id, niveau, cx);
                }
            });
        })
        .detach();
        // Un son part : tout le monde y réagit, en vague.
        cx.subscribe(&soundboard, |vocal, _, ev: &Lance, cx| {
            if let Some(geste) = ev.reaction {
                vocal.vue.update(cx, |vue, cx| vue.geste(None, geste, cx));
            }
        })
        .detach();
        // Qui se met à écrire, ou s'arrête.
        let depot = Depot::de(&etat, cx);
        cx.observe(&depot, |vocal, _, cx| vocal.asseoir(cx)).detach();
        cx.subscribe(&etat, |vocal, _, ev: &GesteRecu, cx| {
            vocal.vue.update(cx, |vue, cx| vue.geste(Some(ev.par), ev.geste, cx));
        })
        .detach();
        cx.observe_keystrokes(|vocal, ev, _, cx| {
            vocal.clavier(&ev.keystroke, &ev.context_stack, cx);
        })
        .detach();
        let reel = etat.read(cx).client.is_some();
        if reel {
            // La durée de l'appel, à la minute.
            cx.spawn(async move |vue, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(60)).await;
                    if vue.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
            })
            .detach();
        }
        etat.update(cx, |etat, _| etat.discussion_vocale = None);
        let mut vocal = Self {
            etat,
            salon,
            vue,
            soundboard,
            grille: false,
            discussion: None,
            tous: false,
            fermes: HashSet::new(),
            partages: HashMap::new(),
            volumes: HashMap::new(),
            webcams: HashMap::new(),
            gestes: false,
            dernier_geste: None,
        };
        vocal.asseoir(cx);
        vocal
    }

    /// Ses messages sont lus tant qu'elle est ouverte.
    fn montrer_discussion(&mut self, vue: Option<Entity<Discussion>>, cx: &mut Context<Self>) {
        let ouverte = vue.is_some().then_some(self.salon);
        self.discussion = vue;
        self.etat.update(cx, |etat, _| etat.discussion_vocale = ouverte);
        crate::branchement::marquer_lu(&self.etat, cx);
        cx.notify();
    }

    /// Recopie les présents dans la vue Salon, qui ne redessine que ce qui change.
    fn asseoir(&mut self, cx: &mut Context<Self>) {
        let depot = Depot::de(&self.etat, cx);
        let (etat, depot) = (self.etat.read(cx), depot.read(cx));
        let decor = decor(etat, self.salon);
        let mut presents: Vec<_> = etat.presents_dans(self.salon).copied().collect();
        // Moi au milieu, sur la première place ; les autres dans l'ordre d'arrivée.
        presents.sort_by_key(|p| p.id != etat.moi);
        let personnes: Vec<_> = presents
            .iter()
            .filter_map(|p| {
                let qui = etat.utilisateur(p.id)?;
                Some(Personne {
                    id: p.id,
                    nom: etat.nom(p.id),
                    recette: qui.bonhomme,
                    micro_coupe: p.micro_coupe,
                    sourdine: p.sourdine,
                    enceinte: p.enceintes,
                    absent: qui.presence == Presence::Absent,
                    ecrit: depot.ecrit_quelque_part(p.id),
                    partage: p.partage,
                })
            })
            .collect();
        let nuit = nuit(cx);
        self.vue.update(cx, |vue, cx| {
            vue.set_decor(decor, nuit, cx);
            vue.set_personnes(personnes, cx);
            for p in presents {
                vue.niveau(p.id, p.niveau, cx);
            }
        });
    }

    fn appel(&mut self, action: ActionAppel, cx: &mut Context<Self>) {
        if action == ActionAppel::Gestes {
            self.gestes = !self.gestes;
            cx.notify();
            return;
        }
        self.etat.update(cx, |etat, cx| match action {
            ActionAppel::Micro => etat.couper_micro(cx),
            ActionAppel::Casque => etat.couper_casque(cx),
            ActionAppel::Camera => etat.basculer_camera(cx),
            ActionAppel::Partage if etat.appel.partage => etat.arreter_partage(cx),
            ActionAppel::Partage => etat.ouvrir(Superposition::LancerPartage, cx),
            ActionAppel::Soundboard => {
                etat.appel.soundboard = !etat.appel.soundboard;
                cx.notify();
            }
            ActionAppel::Raccrocher => etat.raccrocher(cx),
            ActionAppel::Gestes => {}
        });
    }

    fn entete(
        &self,
        grille: bool,
        camera: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let etat = self.etat.read(cx);
        let salon = etat.salon(self.salon);
        let nom: SharedString = salon.map_or("Salon supprimé".into(), |s| s.nom.clone().into());
        let dessin = salon.map_or("warning", icone_salon);
        let presents = etat.presents_dans(self.salon).count();
        let reel = etat.client.is_some();
        let debut = etat.presents_dans(self.salon).map(|p| p.depuis).min();
        let duree: Option<SharedString> = match (debut, presents) {
            (None, _) => None,
            (Some(debut), _) if reel => Some(format!("depuis {}", dates::duree(debut)).into()),
            (_, 1) => Some("à l'instant".into()),
            _ => Some(exemple::DUREE.into()),
        };
        let vue = cx.entity();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(e(3.))
            .h(jetons::ENTETE)
            .pl(e(6.))
            .pr(e(3.))
            .child(icone_pleine(dessin, c.accent).size(e(5.5)))
            .child(div().titre(jetons::TITRE_20).min_w_0().truncate().child(nom))
            .children(duree.map(|d| {
                div().flex_none().taille(jetons::TEXTE_SECONDAIRE).text_color(c.discret).child(d)
            }))
            .child(div().flex_1())
            .when(camera, |d| {
                d.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .text_color(c.discret)
                        .child("Grille tant qu'une webcam est allumée"),
                )
            })
            .child(div().flex_none().w(e(45.)).child(
                Segmente::new("affichage", ["Salon", "Grille"], usize::from(grille)).on_change(
                    move |choix, _, cx| {
                        vue.update(cx, |v, cx| {
                            v.grille = choix == 1;
                            cx.notify();
                        });
                    },
                ),
            ))
            .child(
                BoutonIcone::new("discussion", "chat-circle", "Discussion du salon")
                    .actif(self.discussion.is_some())
                    .on_click(cx.listener(|v, _, window, cx| {
                        let vue = match v.discussion.take() {
                            Some(_) => None,
                            None => Some(panneau_de_salon(&v.etat, v.salon, window, cx)),
                        };
                        v.montrer_discussion(vue, cx);
                    })),
            )
            .child(BoutonIcone::new("inviter", "user-plus", "Inviter").on_click(cx.listener(
                |v, _, _, cx| {
                    v.etat.update(cx, |e, cx| e.ouvrir(Superposition::Inviter, cx));
                },
            )))
    }

    /// Carte posée au milieu de la scène : salon vide, liaison perdue, personne d'autre.
    fn message(
        &self,
        titre: &'static str,
        texte: &'static str,
        bouton: Option<Bouton>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(e(2.))
            .max_w(e(90.))
            .p(e(6.))
            .rounded(jetons::RAYON_MODALE)
            .bg(c.b1)
            .text_center()
            .child(div().titre(jetons::TITRE_18).child(titre))
            .child(div().text_color(c.secondaire).child(texte))
            .children(bouton.map(|b| div().pt(e(2.)).child(b)))
    }

    fn scene(&mut self, grille: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let etat = self.etat.read(cx);
        let moi = etat.moi;
        let present = etat.presents_dans(self.salon).any(|p| p.id == moi);
        let nombre = etat.presents_dans(self.salon).count();
        let appel = etat.appel;
        let dedans = etat.vocal == Some(self.salon);
        let phase = etat.phase().filter(|_| dedans);
        let salon = self.salon;
        let rejoindre = cx.listener(move |v: &mut Self, _: &gpui_kit::ClickEvent, _, cx| {
            v.etat.update(cx, |e, cx| e.rejoindre(salon, cx));
        });

        let contenu = if grille && nombre > 0 {
            self.tuiles(window, cx).into_any_element()
        } else {
            // Le texte reste dessous tant que le décor se prépare.
            div()
                .relative()
                .size_full()
                .child(
                    centre().absolute().top_0().left_0().text_color(c.discret).child("Chargement…"),
                )
                .child(self.vue.clone())
                .into_any_element()
        };
        let carte = if let Some(phase @ (Phase::Entree | Phase::Reconnexion)) = phase {
            let (titre, texte) = match phase {
                Phase::Reconnexion => ("Connexion perdue", "Nouvel essai en cours…"),
                _ => ("Connexion au salon", "Encore un instant…"),
            };
            Some(self.message(titre, texte, None, cx).into_any_element())
        } else if dedans && !present {
            let bouton = Bouton::new("reconnecter", "Se reconnecter").principal();
            Some(
                self.message(
                    "Connexion perdue",
                    "Le salon ne répond plus. Vérifie ton réseau, puis reconnecte-toi.",
                    Some(bouton.on_click(rejoindre)),
                    cx,
                )
                .into_any_element(),
            )
        } else if nombre == 0 {
            let bouton = Bouton::new("rejoindre", "Rejoindre").principal();
            Some(
                self.message(
                    "Personne ici pour l'instant",
                    "Entre le premier, les autres suivront.",
                    Some(bouton.on_click(rejoindre)),
                    cx,
                )
                .into_any_element(),
            )
        } else {
            None
        };
        let seul = present && nombre == 1;
        let inviter = seul.then(|| {
            // Le texte d'un côté, ce qui se clique de l'autre.
            let bouton = Bouton::new("inviter-seul", "Inviter un ami").icone("user-plus");
            div()
                .flex()
                .items_center()
                .gap(e(4.))
                .pl(e(4.))
                .pr(e(2.))
                .py(e(2.))
                .rounded(jetons::RAYON_MODALE)
                .bg(c.b1)
                .child("Tu es seul ici")
                .child(bouton.principal().on_click(cx.listener(|v, _, _, cx| {
                    v.etat.update(cx, |e, cx| e.ouvrir(Superposition::Inviter, cx));
                })))
        });
        let vue = cx.entity();
        let son = self.etat.clone();
        let barre = (present || phase.is_some()).then(|| {
            BarreAppel::new(appel, move |action, _, cx| {
                vue.update(cx, |v, cx| v.appel(action, cx));
            })
            .menu(move |sortie, position, window, cx| {
                menu_son(&son, sortie, position, window, cx);
            })
        });

        let gestes = (self.gestes && barre.is_some()).then(|| self.menu_gestes(cx));
        // Le menu et la barre ensemble : un clic ailleurs ferme le menu.
        let barre = barre.map(|barre| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(e(3.))
                .when(gestes.is_some(), |d| {
                    d.on_mouse_down_out(cx.listener(|v, _, _, cx| {
                        v.gestes = false;
                        cx.notify();
                    }))
                })
                .children(gestes)
                .child(barre)
        });

        div()
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(contenu)
            .children(carte.map(|carte| centre().absolute().top_0().left_0().child(carte)))
            .children(inviter.map(|b| {
                div().absolute().top(e(4.)).left_0().w_full().flex().justify_center().child(b)
            }))
            .children(barre.map(|b| {
                div().absolute().bottom(e(4.)).left_0().w_full().flex().justify_center().child(b)
            }))
            .into_any_element()
    }

    fn panneau(
        &self,
        vue: &Entity<Discussion>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(LARGEUR_PANNEAU))
            .h_full()
            .bg(c.b1)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(jetons::ENTETE)
                    .pl(e(4.))
                    .pr(e(2.))
                    .child(div().titre(jetons::TITRE_16).flex_1().child("Discussion"))
                    .child(
                        BoutonIcone::new("fermer-discussion", "x", "Fermer la discussion")
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.montrer_discussion(None, cx);
                            })),
                    ),
            )
            .child(div().flex_1().min_h_0().child(vue.clone()))
    }
}

/// La pièce suit le thème, sauf si je l'ai voulue toujours de nuit.
fn nuit(cx: &gpui_kit::App) -> bool {
    !preferences(cx).piece_suit_theme || !couleurs(cx).clair
}

/// Bloc qui occupe son parent et centre son contenu.
fn centre() -> gpui_kit::Div {
    div().flex().items_center().justify_center().size_full()
}

fn decor(etat: &Etat, salon: IdSalon) -> Decor {
    match etat.salon(salon).map(|s| s.genre) {
        Some(GenreSalon::Vocal { decor }) => decor,
        _ => Decor::Salon,
    }
}

impl Render for Vocal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        // Le passage clair ou sombre ne change pas l'état : sans effet si le décor est le même.
        let nuit = nuit(cx);
        let decor = decor(self.etat.read(cx), self.salon);
        let reglages = {
            let choix = preferences(cx);
            let (particules, objets) = (choix.particules, choix.objets_animes);
            Reglages { particules, objets, reduites: cx.reduce_motion() }
        };
        let anime = {
            let (etat, choix) = (self.etat.read(cx), preferences(cx));
            choix.decors_animes
                && etat.fenetre_visible
                && (etat.fenetre_active || !choix.decors_en_pause)
        };
        let emet = self.etat.read(cx).appel.partage;
        self.vue.update(cx, |vue, cx| {
            vue.set_decor(decor, nuit, cx);
            vue.regler(reglages, cx);
            vue.alleger(emet, cx);
            vue.animer(anime, cx);
        });
        let etat = self.etat.read(cx);
        let camera = etat.presents_dans(self.salon).any(|p| p.camera);
        let soundboard = etat.appel.soundboard && etat.vocal == Some(self.salon);
        let grille = self.grille || camera;
        if !camera {
            self.webcams.clear();
        }
        let affiches = self.affiches(grille, cx);
        self.accorder_partages(&affiches, window, cx);
        let entete = self.entete(grille, camera, cx);
        let scene = self.scene(grille, window, cx);
        div()
            .flex()
            .size_full()
            .bg(c.b2)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(entete)
                    .child(scene)
                    .when(soundboard, |d| {
                        d.child(
                            div()
                                .id("zone-soundboard")
                                .flex_none()
                                .h(e(74.))
                                // Petite fenêtre : la scène garde au moins la moitié.
                                .max_h(relative(0.5))
                                .overflow_y_scroll()
                                .child(self.soundboard.clone()),
                        )
                    }),
            )
            .children(self.discussion.as_ref().map(|vue| self.panneau(vue, cx)))
    }
}

pub fn scenes() -> Vec<Scene> {
    let scene = |nom, clair, preparer, clics| Scene { nom, clair, preparer, clics };
    // Segment « Grille » de l'en-tête, puis bouton de discussion.
    const CLAIR: &[(f32, f32)] = &[(1285., 62.), (-880., 200.)];
    const TOUS: &[(f32, f32)] = &[(1035., 798.)];
    const GRILLE: &[(f32, f32)] = &[(1285., 62.)];
    const MENU: &[(f32, f32)] = &[(1285., 62.), (880., 200.)];
    // Bouton main de la barre d'appel.
    const MAIN: &[(f32, f32)] = &[(922., 562.)];
    // La carte de la station dans le choix de la pièce.
    const STATION: &[(f32, f32)] = &[(402., 545.)];
    // La grille, puis « Regarder » sur la tuile du partage de Nono.
    const REGARDER: &[(f32, f32)] = &[(1285., 62.), (513., 305.)];
    const DISCUSSION: &[(f32, f32)] = &[(1361., 62.)];
    vec![
        scene("02-vocal", false, exemple::canape, &[]),
        scene("19-salon-clair", true, exemple::canape, &[]),
        scene("50-vocal-toit", false, exemple::toit, &[]),
        scene("51-vocal-station", false, exemple::station, &[]),
        scene("52-vocal-lagon", false, exemple::lagon, &[]),
        scene("53-choix-piece", false, exemple::choix, STATION),
        scene("53-choix-piece-clair", true, exemple::choix, STATION),
        scene("55-gestes", false, exemple::canape, MAIN),
        scene("55-gestes-clair", true, exemple::canape, MAIN),
        scene("18-feu-nuit", false, exemple::campement, &[]),
        scene("09-feu-clair", true, exemple::campement, &[]),
        scene("vocal-grille", false, exemple::canape, GRILLE),
        scene("vocal-grille-clair", true, exemple::canape, GRILLE),
        scene("vocal-grille-menu", false, exemple::canape, MENU),
        scene("vocal-grille-dix", false, exemple::dix, GRILLE),
        scene("vocal-webcam", false, exemple::webcam, &[]),
        scene("vocal-seul", false, exemple::seul, &[]),
        scene("vocal-vide", false, exemple::vide, &[]),
        scene("vocal-perdue", false, exemple::perdue, &[]),
        scene("vocal-discussion", false, exemple::canape, DISCUSSION),
        scene("vocal-sourd", false, exemple::sourd, &[]),
        scene("31-vue-grille", false, exemple::un_partage, REGARDER),
        scene("31-vue-grille-clair", true, exemple::un_partage, REGARDER),
        scene("31-partages", false, exemple::partages, TOUS),
        scene("31-partages-clair", true, exemple::partages, TOUS),
        scene("32-qualite-connexion", false, exemple::connexion, &[]),
        scene("32-qualite-connexion-clair", true, exemple::connexion, &[]),
        scene("29-menu-micro", false, exemple::canape, &[(-214., 872.)]),
        scene("29-menu-casque", false, exemple::canape, &[(-254., 872.)]),
        // Clic droit sur Baptou dans la colonne : le bonhomme de la 3D ne se vise pas.
        scene("30-clic-droit-en-vocal", false, exemple::canape, &[(-178., 508.)]),
        scene("30-menu-personne-clair", true, exemple::canape, CLAIR),
        scene("appel-entrant", false, exemple::appel_entrant, &[]),
        scene("appel-sonne", false, exemple::appel_sonne, &[]),
        scene("appel-refuse-clair", true, exemple::appel_refuse, &[]),
    ]
}
