//! Salon vocal, vues Salon et Grille (maquettes 02, 09, 18, 19).

mod exemple;
mod grille;

use std::collections::{HashMap, HashSet};

use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, FocusHandle, FontWeight, KeyDownEvent,
    SharedString, Window,
    base::{
        input::{InputEvent, InputState},
        slider::SliderState,
    },
    div,
    prelude::*,
    relative,
};
use protocole::{CouleurCorps, Decor, GenreSalon, IdSalon, IdUtilisateur};
use salon::{Personne, VueSalon};

use crate::{
    composants::*,
    ecrans::{Scene, soundboard::Soundboard},
    etat::{Etat, Superposition, icone_salon},
    jetons::{self, e},
    theme::couleurs,
};

/// Volume d'une personne, en pourcentage.
const VOLUME_MAX: f32 = 200.;

pub struct Vocal {
    etat: Entity<Etat>,
    salon: IdSalon,
    vue: Entity<VueSalon>,
    soundboard: Entity<Soundboard>,
    grille: bool,
    discussion: bool,
    champ: Entity<InputState>,
    messages: Vec<(IdUtilisateur, SharedString)>,
    /// Personne dont le menu est ouvert.
    menu: Option<IdUtilisateur>,
    focus_menu: FocusHandle,
    volume: Entity<SliderState>,
    // Réglages locaux, à garder dans `client-reseau` quand il existera.
    volumes: HashMap<IdUtilisateur, f32>,
    muets: HashSet<IdUtilisateur>,
}

impl Vocal {
    pub fn new(
        etat: Entity<Etat>,
        salon: IdSalon,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let decor = decor(etat.read(cx), salon);
        let nuit = !couleurs(cx).clair;
        let vue = cx.new(|cx| VueSalon::new(decor, nuit, cx));
        let soundboard = cx.new(|cx| Soundboard::new(etat.clone(), window, cx));
        let champ = cx.new(|cx| InputState::new(window, cx).placeholder("Écrire au salon"));
        let volume =
            cx.new(|_| SliderState::new().min(0.).max(VOLUME_MAX).step(5.).default_value(100.));
        cx.observe(&etat, |vocal, _, cx| {
            vocal.asseoir(cx);
            cx.notify();
        })
        .detach();
        cx.observe(&volume, |vocal, volume, cx| {
            if let Some(id) = vocal.menu {
                vocal.volumes.insert(id, volume.read(cx).value().end());
                cx.notify();
            }
        })
        .detach();
        cx.subscribe_in(&champ, window, |vocal, _, evenement, window, cx| {
            if let InputEvent::PressEnter { .. } = evenement {
                vocal.envoyer(window, cx);
            }
        })
        .detach();
        let messages = exemple::MESSAGES.map(|(id, texte)| (id, texte.into())).into();
        let mut vocal = Self {
            etat,
            salon,
            vue,
            soundboard,
            grille: false,
            discussion: false,
            champ,
            messages,
            menu: None,
            focus_menu: cx.focus_handle(),
            volume,
            volumes: HashMap::new(),
            muets: HashSet::new(),
        };
        vocal.asseoir(cx);
        vocal
    }

    /// Recopie les présents dans la vue Salon, qui ne redessine que ce qui change.
    fn asseoir(&mut self, cx: &mut Context<Self>) {
        let etat = self.etat.read(cx);
        let decor = decor(etat, self.salon);
        let mut presents: Vec<_> = etat.presents_dans(self.salon).copied().collect();
        // Moi au milieu, sur la première place ; les autres dans l'ordre d'arrivée.
        presents.sort_by_key(|p| p.id != etat.moi);
        let personnes: Vec<_> = presents
            .iter()
            .filter_map(|p| {
                Some(Personne {
                    id: p.id,
                    nom: etat.nom(p.id),
                    bonhomme: etat.utilisateur(p.id)?.bonhomme,
                    micro_coupe: p.micro_coupe,
                    enceinte: p.enceintes,
                })
            })
            .collect();
        let nuit = !couleurs(cx).clair;
        self.vue.update(cx, |vue, cx| {
            vue.set_decor(decor, nuit, cx);
            vue.set_personnes(personnes, cx);
            for p in presents {
                vue.niveau(p.id, p.niveau, cx);
            }
        });
    }

    fn envoyer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let texte = self.champ.read(cx).value();
        if texte.trim().is_empty() || texte.chars().count() > protocole::limites::MESSAGE_MAX {
            return;
        }
        let moi = self.etat.read(cx).moi;
        self.messages.push((moi, texte.trim().to_string().into()));
        self.champ.update(cx, |champ, cx| champ.set_value(String::new(), window, cx));
        cx.notify();
    }

    fn ouvrir_menu(&mut self, id: IdUtilisateur, window: &mut Window, cx: &mut Context<Self>) {
        let valeur = self.volumes.get(&id).copied().unwrap_or(100.);
        // D'abord aucun menu : la valeur posée ne doit pas s'écrire sur la personne précédente.
        self.menu = None;
        self.volume.update(cx, |v, cx| v.set_value(valeur, window, cx));
        self.menu = Some(id);
        window.focus(&self.focus_menu, cx);
        cx.notify();
    }

    fn fermer_menu(&mut self, cx: &mut Context<Self>) {
        self.menu = None;
        cx.notify();
    }

    fn appel(&mut self, action: ActionAppel, cx: &mut Context<Self>) {
        self.etat.update(cx, |etat, cx| match action {
            ActionAppel::Micro => etat.couper_micro(cx),
            ActionAppel::Casque => etat.couper_casque(cx),
            ActionAppel::Camera => {
                etat.appel.camera = !etat.appel.camera;
                let (moi, camera) = (etat.moi, etat.appel.camera);
                for p in etat.presents.iter_mut().filter(|p| p.id == moi) {
                    p.camera = camera;
                }
                cx.notify();
            }
            ActionAppel::Partage if etat.appel.partage => {
                etat.appel.partage = false;
                let moi = etat.moi;
                for p in etat.presents.iter_mut().filter(|p| p.id == moi) {
                    p.partage = false;
                }
                cx.notify();
            }
            ActionAppel::Partage => etat.ouvrir(Superposition::LancerPartage, cx),
            ActionAppel::Soundboard => {
                etat.appel.soundboard = !etat.appel.soundboard;
                cx.notify();
            }
            ActionAppel::Raccrocher => etat.raccrocher(cx),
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
        let duree = match presents {
            0 => None,
            1 => Some("à l'instant"),
            _ => Some(exemple::DUREE),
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
                            v.menu = None;
                            cx.notify();
                        });
                    },
                ),
            ))
            .child(
                BoutonIcone::new("discussion", "chat-circle", "Discussion du salon")
                    .actif(self.discussion)
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.discussion = !v.discussion;
                        cx.notify();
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
        bouton: Bouton,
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
            .child(div().pt(e(2.)).child(bouton))
    }

    fn scene(&mut self, grille: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let etat = self.etat.read(cx);
        let moi = etat.moi;
        let present = etat.presents_dans(self.salon).any(|p| p.id == moi);
        let nombre = etat.presents_dans(self.salon).count();
        let appel = etat.appel;
        let dedans = etat.vocal == Some(self.salon);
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
        let carte = if dedans && !present {
            let bouton = Bouton::new("reconnecter", "Se reconnecter").principal();
            Some(
                self.message(
                    "Connexion perdue",
                    "Le salon ne répond plus. Vérifie ton réseau, puis reconnecte-toi.",
                    bouton.on_click(rejoindre),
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
                    bouton.on_click(rejoindre),
                    cx,
                )
                .into_any_element(),
            )
        } else {
            None
        };
        let seul = present && nombre == 1;
        let inviter = seul.then(|| {
            Bouton::new("inviter-seul", "Tu es seul ici. Inviter un ami").on_click(cx.listener(
                |v, _, _, cx| {
                    v.etat.update(cx, |e, cx| e.ouvrir(Superposition::Inviter, cx));
                },
            ))
        });
        let vue = cx.entity();
        let barre = present.then(|| {
            BarreAppel::new(appel, move |action, _, cx| {
                vue.update(cx, |v, cx| v.appel(action, cx));
            })
        });
        let menu = self.menu.map(|id| self.menu_personne(id, cx).into_any_element());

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
            .children(menu)
            .into_any_element()
    }

    fn menu_personne(&self, id: IdUtilisateur, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let etat = self.etat.read(cx);
        let nom = etat.nom(id);
        let moi = etat.moi == id;
        let muet = self.muets.contains(&id);
        let volume = self.volumes.get(&id).copied().unwrap_or(100.);
        let vue = cx.entity();
        let ligne = || div().flex().items_center().gap(e(3.));
        let panneau = div()
            .id("menu-personne")
            .track_focus(&self.focus_menu)
            .on_key_down(cx.listener(|v, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    v.fermer_menu(cx);
                }
            }))
            .on_mouse_down_out(cx.listener(|v, _, _, cx| v.fermer_menu(cx)))
            .occlude()
            .flex()
            .flex_col()
            .gap(e(3.))
            .w(e(70.))
            .p(e(4.))
            .rounded(jetons::RAYON_MODALE)
            .bg(c.b1)
            .shadow(vec![crate::theme::contour(c.filet, gpui_kit::px(1.))])
            .child(
                ligne()
                    .child(div().titre(jetons::TITRE_16).flex_1().truncate().child(nom.clone()))
                    .child(
                        BoutonIcone::new("fermer-menu", "x", "Fermer")
                            .on_click(cx.listener(|v, _, _, cx| v.fermer_menu(cx))),
                    ),
            )
            .when(!moi, |d| {
                d.child(
                    div()
                        .child(
                            ligne()
                                .child(div().flex_1().text_color(c.secondaire).child("Volume"))
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(format!("{volume:.0} %")),
                                ),
                        )
                        .child(
                            ligne().child(Curseur::new(&self.volume, format!("Volume de {nom}"))),
                        ),
                )
                .child(
                    ligne().child(div().flex_1().child("Couper pour moi")).child(
                        Interrupteur::new("muet", "Couper pour moi", muet).on_change(
                            move |coupe, _, cx| {
                                vue.update(cx, |v, cx| {
                                    if coupe {
                                        v.muets.insert(id);
                                    } else {
                                        v.muets.remove(&id);
                                    }
                                    cx.notify();
                                });
                            },
                        ),
                    ),
                )
            })
            .child(Bouton::new("profil", "Voir le profil").on_click(cx.listener(
                move |v, _, _, cx| {
                    v.menu = None;
                    v.etat.update(cx, |e, cx| e.ouvrir(Superposition::Profil(id), cx));
                },
            )));
        centre().absolute().top_0().left_0().child(panneau)
    }

    fn panneau(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let mut lignes = Vec::with_capacity(self.messages.len());
        for (id, texte) in &self.messages {
            let (nom, couleur, image) = self.etat.update(cx, |etat, _| {
                let corps =
                    etat.utilisateur(*id).map(|u| u.bonhomme.corps).unwrap_or(CouleurCorps::Corail);
                (etat.nom(*id), c.pseudo(corps), etat.avatar(*id, e(7.), false, window))
            });
            lignes.push(
                div().flex().flex_none().gap(e(2.5)).child(Avatar::new(e(7.), image)).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().titre(jetons::TEXTE).text_color(couleur).child(nom))
                        .child(div().child(texte.clone())),
                ),
            );
        }
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(jetons::PANNEAU_DROIT)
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
                                v.discussion = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .id("messages")
                    .flex()
                    .flex_col()
                    .gap(e(4.))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(e(4.))
                    .when(lignes.is_empty(), |d| {
                        d.text_color(c.discret).child("Aucun message pour l'instant.")
                    })
                    .children(lignes),
            )
            .child(div().flex_none().p(e(3.)).child(Champ::new(&self.champ)))
    }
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
        let nuit = !c.clair;
        let decor = decor(self.etat.read(cx), self.salon);
        self.vue.update(cx, |vue, cx| vue.set_decor(decor, nuit, cx));
        let etat = self.etat.read(cx);
        let camera = etat.presents_dans(self.salon).any(|p| p.camera);
        let soundboard = etat.appel.soundboard && etat.vocal == Some(self.salon);
        let grille = self.grille || camera;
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
            .when(self.discussion, |d| d.child(self.panneau(window, cx)))
    }
}

pub fn scenes() -> Vec<Scene> {
    let scene = |nom, clair, preparer, clics| Scene { nom, clair, preparer, clics };
    // Segment « Grille » de l'en-tête, puis bouton de discussion.
    const GRILLE: &[(f32, f32)] = &[(1285., 62.)];
    const MENU: &[(f32, f32)] = &[(1285., 62.), (880., 200.)];
    const DISCUSSION: &[(f32, f32)] = &[(1361., 62.)];
    vec![
        scene("02-vocal", false, exemple::canape, &[]),
        scene("19-salon-clair", true, exemple::canape, &[]),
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
    ]
}
