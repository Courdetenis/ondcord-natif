//! La vue de la maquette 05.

use gpui_kit::{
    AnyElement, App, Context, Div, Entity, FocusHandle, FontWeight, Hsla, ObjectFit, Pixels,
    SharedString, Stateful, Window,
    base::{Button, slider::SliderState},
    div, img,
    prelude::*,
    px,
};
use protocole::{IdSalon, IdUtilisateur};

use super::{
    exemple::{self, Simulation},
    simulation,
};
use crate::{
    composants::*,
    etat::{Ecran, Etat, Superposition},
    jetons::{self, e},
    theme::{couleurs, melanger},
};

/// Ce que le flux permet de montrer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flux {
    Direct,
    Demarre,
    Faible,
    Termine,
}

pub struct Spectateur {
    etat: Entity<Etat>,
    salon: IdSalon,
    qui: IdUtilisateur,
    simulation: Option<Simulation>,
    volume: Entity<SliderState>,
    muet: bool,
    /// Image dans l'image.
    incruste: bool,
    plein: bool,
    focus: FocusHandle,
}

impl Spectateur {
    pub fn new(
        etat: Entity<Etat>,
        salon: IdSalon,
        qui: IdUtilisateur,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&etat, |_, _, cx| cx.notify()).detach();
        let volume = cx.new(|_| SliderState::new().default_value(70.));
        cx.observe(&volume, |vue: &mut Self, _, cx| {
            vue.muet = false;
            cx.notify();
        })
        .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            etat,
            salon,
            qui,
            simulation: simulation(cx),
            volume,
            muet: false,
            incruste: false,
            plein: false,
            focus,
        }
    }

    fn flux(&self, cx: &App) -> Flux {
        let partage =
            self.etat.read(cx).presents_dans(self.salon).any(|p| p.id == self.qui && p.partage);
        match self.simulation {
            _ if !partage => Flux::Termine,
            Some(Simulation::Demarre) => Flux::Demarre,
            Some(Simulation::ConnexionFaible) => Flux::Faible,
            _ => Flux::Direct,
        }
    }

    fn retour(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.quitter_plein_ecran(window);
        let salon = self.salon;
        self.etat.update(cx, |e, cx| e.aller(Ecran::Vocal(salon), cx));
    }

    fn plein_ecran(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.plein = !self.plein;
        window.toggle_fullscreen();
        cx.notify();
    }

    fn quitter_plein_ecran(&mut self, window: &mut Window) {
        if self.plein {
            self.plein = false;
            window.toggle_fullscreen();
        }
    }

    fn video(&self, flux: Flux, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = couleurs(cx);
        let nom = self.etat.read(cx).nom(self.qui);
        let cadre =
            div().id("video").group("video").relative().flex_1().min_h_0().overflow_hidden();
        let message = |dessin, titre: String, detail: &'static str| {
            div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(e(4.))
                .bg(c.b2)
                .child(icone(dessin, c.discret).size(e(16.)))
                .child(div().titre(jetons::TITRE_20).child(titre))
                .child(div().text_color(c.secondaire).child(detail))
        };
        // Toujours atteignable au clavier, visible au survol seulement : la maquette ne l'a pas.
        let retour = Button::new("retour-salon")
            .accessibility_label("Retour au salon")
            .flex()
            .items_center()
            .gap(e(2.))
            .h(e(9.))
            .px(e(3.5))
            .rounded(jetons::RAYON_LIGNE)
            .bg(c.sur_pad)
            .text_color(c.sur_bulle)
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .focus_visible(|s| s.opacity(1.).shadow(c.halo(c.sur_pad, c.accent)))
            .child(icone("arrow-left", c.sur_bulle))
            .child("Retour au salon")
            .on_click(cx.listener(|vue, _, window, cx| vue.retour(window, cx)));
        let haut_centre = || {
            div()
                .absolute()
                .top(e(5.))
                .left_0()
                .right_0()
                .flex()
                .flex_col()
                .items_center()
                .gap(e(2.))
        };
        match flux {
            Flux::Termine => cadre.child(
                message("screencast", format!("{nom} a arrêté de partager"), "Le vocal continue.")
                    .child(
                        Bouton::new("retour-fin", "Retour au salon")
                            .principal()
                            .on_click(cx.listener(|vue, _, window, cx| vue.retour(window, cx))),
                    ),
            ),
            Flux::Demarre => cadre
                .child(message(
                    "spinner",
                    format!("Le partage de {nom} démarre"),
                    "L'image arrive dans un instant.",
                ))
                .child(
                    haut_centre().child(retour.opacity(0.).group_hover("video", |s| s.opacity(1.))),
                ),
            Flux::Direct | Flux::Faible => cadre
                .child(incrustation(c.ombre))
                .child(
                    haut_centre()
                        .child(retour.opacity(0.).group_hover("video", |s| s.opacity(1.)))
                        .when(flux == Flux::Faible, |d| {
                            d.child(
                                pastille(cx)
                                    .child(icone("wifi-slash", c.voix))
                                    .child("Connexion faible, la qualité baisse"),
                            )
                        }),
                )
                .child(self.direct(flux, cx)),
        }
    }

    /// Pastille « Direct » : qualité et nombre de spectateurs.
    fn direct(&self, flux: Flux, cx: &App) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let etat = self.etat.read(cx);
        let spectateurs = etat.presents_dans(self.salon).filter(|p| p.id != self.qui).count();
        let rouge = melanger(c.danger, c.blanc, 0.7);
        pastille(cx)
            .absolute()
            .top(e(5.))
            .right(e(5.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(e(1.5))
                    .text_color(rouge)
                    .child(icone_pleine("broadcast", rouge))
                    .child("Direct"),
            )
            .child(if flux == Flux::Faible { "720p à 30" } else { "1080p à 60" })
            .child(
                div()
                    .id("spectateurs")
                    .flex()
                    .items_center()
                    .gap(e(1.5))
                    .tooltip(infobulle(format!("{spectateurs} spectateurs")))
                    .child(icone("eye", c.sur_bulle))
                    .child(spectateurs.to_string()),
            )
    }

    fn personnes(
        &self,
        etroit: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let mut presents: Vec<_> = self.etat.read(cx).presents_dans(self.salon).copied().collect();
        presents.sort_by_key(|p| p.id != self.qui);
        let halo = c.halo(c.b0, c.accent);
        let lignes: Vec<AnyElement> = presents
            .into_iter()
            .map(|p| {
                let (nom, image): (SharedString, _) = self.etat.update(cx, |etat, _| {
                    (etat.nom(p.id), etat.avatar(p.id, e(10.), p.niveau > 0., window))
                });
                let etat = self.etat.clone();
                Button::new(("personne", p.id.0 as usize))
                    .accessibility_label(nom.clone())
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(e(2.5))
                    .rounded(e(5.))
                    .cursor_pointer()
                    .focus_visible(|s| s.shadow(halo.clone()))
                    .child(Avatar::new(e(10.), image).anneau(anneau(
                        e(10.),
                        p.niveau * 7.,
                        c.anneau,
                    )))
                    .when(!etroit, |b| {
                        b.child(
                            div()
                                .map(|d| {
                                    if p.niveau > 0. {
                                        d.font_weight(FontWeight::SEMIBOLD)
                                    } else {
                                        d.text_color(c.secondaire)
                                    }
                                })
                                .child(nom.clone()),
                        )
                    })
                    .when(etroit, |b| b.tooltip(infobulle(nom.clone())))
                    .on_click(move |_, _, cx| {
                        etat.update(cx, |e, cx| e.ouvrir(Superposition::Profil(p.id), cx));
                    })
                    .into_any_element()
            })
            .collect();
        // La marge intérieure laisse la place de l'anneau, que le défilement couperait.
        div()
            .id("personnes")
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(e(5.))
            .h_full()
            .px(e(2.))
            .overflow_x_scroll()
            .children(lignes)
    }

    fn barre(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let appel = self.etat.read(cx).appel;
        let bouton = |id: &'static str, nom: &'static str, largeur: Pixels| {
            Button::new(id)
                .accessibility_label(nom)
                .flex()
                .items_center()
                .justify_center()
                .w(largeur)
                .h(e(10.))
                .rounded(e(2.25))
                .cursor_pointer()
                .tooltip(infobulle(nom))
        };
        let simple = |id, nom, dessin, couleur| {
            bouton(id, nom, e(11.))
                .hover(|s| s.bg(c.b3))
                .focus_visible(|s| s.shadow(c.halo(c.b0, c.accent)))
                .child(icone(dessin, couleur).size(e(5.)))
        };
        let agir = |f: fn(&mut Etat, &mut Context<Etat>)| {
            let etat = self.etat.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| etat.update(cx, f)
        };
        let teinte = |coupe| if coupe { c.danger } else { c.texte };
        let salon = self.salon;
        let etat = self.etat.clone();
        div()
            .flex()
            .flex_none()
            .gap(e(1.))
            .p(e(1.5))
            .child(
                simple(
                    "micro",
                    if appel.micro_coupe { "Réactiver le micro" } else { "Couper le micro" },
                    if appel.micro_coupe { "microphone-slash" } else { "microphone" },
                    teinte(appel.micro_coupe),
                )
                .on_click(agir(Etat::couper_micro)),
            )
            .child(
                simple(
                    "casque",
                    if appel.casque_coupe { "Réactiver le son" } else { "Couper le son" },
                    "headphones",
                    teinte(appel.casque_coupe),
                )
                .on_click(agir(Etat::couper_casque)),
            )
            .child(
                simple(
                    "camera",
                    if appel.camera { "Couper la caméra" } else { "Activer la caméra" },
                    "video-camera",
                    if appel.camera { c.accent } else { c.texte },
                )
                .on_click(agir(|etat, cx| {
                    etat.appel.camera = !etat.appel.camera;
                    let (moi, camera) = (etat.moi, etat.appel.camera);
                    for p in etat.presents.iter_mut().filter(|p| p.id == moi) {
                        p.camera = camera;
                    }
                    cx.notify();
                })),
            )
            // La soundboard vit dans le salon : on y retourne, ouverte.
            .child(simple("soundboard", "Soundboard", "music-notes", c.texte).on_click(
                cx.listener(move |vue, _, window, cx| {
                    vue.quitter_plein_ecran(window);
                    etat.update(cx, |e, cx| {
                        e.appel.soundboard = true;
                        e.aller(Ecran::Vocal(salon), cx);
                    });
                }),
            ))
            .child(
                bouton("raccrocher", "Raccrocher", e(14.))
                    .bg(c.danger)
                    .hover(|s| s.opacity(0.92))
                    .focus_visible(|s| s.shadow(c.halo(c.b0, c.texte)))
                    .child(icone_pleine("phone-disconnect", c.sur_danger).size(e(5.)))
                    .on_click(cx.listener(|vue, _, window, cx| {
                        vue.quitter_plein_ecran(window);
                        vue.etat.update(cx, Etat::raccrocher);
                    })),
            )
    }

    /// Volume du partage, image dans l'image, plein écran.
    fn commandes(&self, etroit: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let muet = self.muet;
        div()
            .flex()
            .flex_1()
            .flex_shrink_0()
            .items_center()
            .justify_end()
            .gap(e(3.))
            .when(!etroit, |d| d.child(div().text_color(c.secondaire).child("Son du jeu")))
            .child(
                Button::new("muet")
                    .accessibility_label(if muet {
                        "Remettre le son du jeu"
                    } else {
                        "Couper le son du jeu"
                    })
                    .rounded(jetons::RAYON_LIGNE)
                    .cursor_pointer()
                    .focus_visible(|s| s.shadow(c.halo(c.b0, c.accent)))
                    .tooltip(infobulle(if muet {
                        "Remettre le son du jeu"
                    } else {
                        "Couper le son du jeu"
                    }))
                    .child(if muet {
                        icone("speaker-slash", c.danger)
                    } else {
                        icone("speaker-high", c.texte)
                    })
                    .on_click(cx.listener(|vue, _, _, cx| {
                        vue.muet = !vue.muet;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .w(e(30.))
                    .child(Curseur::new(&self.volume, "Volume du son du jeu")),
            )
            .child(
                div()
                    .flex()
                    .child(
                        BoutonIcone::new("incruster", "sidebar-simple", "Image dans l'image")
                            .actif(self.incruste)
                            .on_click(cx.listener(|vue, _, window, cx| {
                                vue.quitter_plein_ecran(window);
                                vue.incruste = !vue.incruste;
                                cx.notify();
                            })),
                    )
                    .child(
                        BoutonIcone::new(
                            "plein-ecran",
                            if self.plein { "arrows-in" } else { "corners-out" },
                            if self.plein { "Quitter le plein écran" } else { "Plein écran" },
                        )
                        .on_click(cx.listener(|vue, _, window, cx| vue.plein_ecran(window, cx))),
                    ),
            )
    }
}

/// L'image reçue et ce que le jeu écrit dessus.
fn incrustation(ombre: Hsla) -> Div {
    div()
        .size_full()
        .relative()
        .child(
            img(exemple::image_du_jeu())
                .size_full()
                .rounded_tl(jetons::RAYON_CONTROLE)
                .object_fit(ObjectFit::Cover),
        )
        .child(
            ombre_portee(ombre, || {
                div()
                    .titre((e(8.), e(9.)))
                    .child(exemple::RANG)
                    .child(div().titre((jetons::TITRE_18.0, e(9.))).child(exemple::TOUR))
            })
            .top(e(7.))
            .left(e(8.)),
        )
        .child(
            ombre_portee(ombre, || div().titre((e(12.), e(12.))).child(exemple::VITESSE))
                .bottom(e(7.))
                .right(e(9.)),
        )
}

/// GPUI n'ombre pas le texte : une copie sombre décalée d'un point.
fn ombre_portee(ombre: Hsla, texte: impl Fn() -> Div) -> Div {
    div()
        .absolute()
        .child(
            div()
                .absolute()
                .top(px(1.))
                .left(px(1.))
                .whitespace_nowrap()
                .text_color(ombre)
                .child(texte()),
        )
        .child(texte().whitespace_nowrap().text_color(gpui_kit::white()))
}

/// Cartouche sombre posé sur la vidéo, identique en clair.
fn pastille(cx: &App) -> Div {
    let c = couleurs(cx);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(e(3.))
        .h(e(9.))
        .px(e(3.5))
        .rounded(jetons::RAYON_LIGNE)
        .bg(c.sur_pad)
        .text_color(c.sur_bulle)
        .font_weight(FontWeight::SEMIBOLD)
}

impl Render for Spectateur {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let flux = self.flux(cx);
        let ecran = self.etat.read(cx).ecran;
        // La maquette n'a pas la colonne des salons : la vue la recouvre.
        let colonne =
            if crate::ecrans::avec_colonne(ecran) { jetons::COLONNE_SALONS } else { px(0.) };
        let (gauche, haut) = if self.plein {
            (colonne + jetons::RAIL, jetons::BARRE_TITRE)
        } else {
            (colonne, px(0.))
        };
        let etroit = window.viewport_size().width < e(320.);
        let video = self.video(flux, cx);
        let video = if self.incruste {
            div()
                .relative()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .text_color(c.secondaire)
                .child("Le partage est en petit, en bas à droite.")
                .child(
                    div()
                        .absolute()
                        .right(e(5.))
                        .bottom(e(2.))
                        .flex()
                        .flex_col()
                        .w(e(100.))
                        .h(e(56.))
                        .child(incrustation_ou(flux, video)),
                )
                .into_any_element()
        } else {
            video.into_any_element()
        };
        let personnes = self.personnes(etroit, window, cx);
        let barre = self.barre(cx);
        let commandes = self.commandes(etroit, cx);
        div().relative().size_full().child(
            div()
                .id("spectateur")
                .track_focus(&self.focus)
                .on_key_down(cx.listener(|vue, ev: &gpui_kit::KeyDownEvent, window, cx| {
                    if ev.keystroke.key == "escape" {
                        if vue.plein {
                            vue.plein_ecran(window, cx);
                        } else {
                            vue.retour(window, cx);
                        }
                    }
                }))
                .occlude()
                .absolute()
                .top(-haut)
                .left(-gauche)
                .right_0()
                .bottom_0()
                .flex()
                .flex_col()
                .bg(c.b0)
                .child(video)
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(e(2.))
                        .h(e(23.75))
                        .pl(e(4.))
                        .pr(e(5.))
                        .child(personnes)
                        .child(barre)
                        .child(commandes),
                ),
        )
    }
}

/// En petit, seule l'image reste : les messages gardent leur cadre.
fn incrustation_ou(flux: Flux, video: Stateful<Div>) -> AnyElement {
    match flux {
        Flux::Direct | Flux::Faible => img(exemple::image_du_jeu())
            .size_full()
            .rounded(jetons::RAYON_CONTROLE)
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        Flux::Demarre | Flux::Termine => video.into_any_element(),
    }
}
