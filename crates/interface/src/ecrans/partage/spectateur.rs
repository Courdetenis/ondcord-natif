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
use video::GenreVideo;

use super::{
    exemple::{self, Simulation},
    simulation,
};
use crate::ecrans::vocal::avec_menu;
use crate::{
    composants::*,
    ecrans::discussion::{actions, annonce},
    etat::{Ecran, Etat, Superposition},
    images::{VueVideo, regarder},
    jetons::{self, e},
    preferences::{modifier, preferences},
    theme::couleurs,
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
    /// Absente en exemple.
    video: Option<Entity<VueVideo>>,
    volume: Entity<SliderState>,
    muet: bool,
    plein: bool,
    recue: bool,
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
        let reel = etat.read(cx).client.is_some();
        let depart = if reel { preferences(cx).volume_du_partage(qui.0) } else { 70. };
        let muet = etat.read(cx).partages_muets.contains(&qui);
        let volume = cx.new(|_| SliderState::new().default_value(depart));
        cx.observe(&volume, move |vue: &mut Self, volume, cx| {
            let valeur = volume.read(cx).value().end();
            if reel {
                modifier(cx, |p| {
                    p.partages.insert(qui.0, valeur);
                });
                vue.etat.update(cx, |etat, cx| etat.regler_volumes(cx));
            }
            vue.rendre_muet(false, cx);
        })
        .detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let video = reel.then(|| regarder(&etat, (qui, GenreVideo::Partage), window, cx));
        if let Some(video) = &video {
            // La première image remplace « démarre ».
            cx.observe(video, |vue, video, cx| {
                if !std::mem::replace(&mut vue.recue, video.read(cx).recue()) {
                    cx.notify();
                }
            })
            .detach();
        }
        Self {
            etat,
            salon,
            qui,
            simulation: simulation(cx),
            recue: video.as_ref().is_some_and(|v| v.read(cx).recue()),
            video,
            volume,
            muet,
            plein: false,
            focus,
        }
    }

    fn flux(&self, cx: &App) -> Flux {
        let partage =
            self.etat.read(cx).presents_dans(self.salon).any(|p| p.id == self.qui && p.partage);
        match self.simulation {
            _ if !partage => Flux::Termine,
            _ if self.video.is_some() && !self.recue => Flux::Demarre,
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

    /// Le partage flotte alors au-dessus du salon, et suit la navigation.
    fn reduire(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.quitter_plein_ecran(window);
        let (salon, qui) = (self.salon, self.qui);
        self.etat.update(cx, |etat, cx| {
            etat.petit = Some((salon, qui));
            etat.aller(Ecran::Vocal(salon), cx);
        });
    }

    fn rendre_muet(&mut self, muet: bool, cx: &mut Context<Self>) {
        let qui = self.qui;
        self.muet = muet;
        self.etat.update(cx, |etat, cx| etat.couper_partage(qui, muet, cx));
        cx.notify();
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
            .focus_visible(|s| s.opacity(1.).shadow(c.halo(c.sur_pad, c.texte)))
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
                annonce(
                    "screencast",
                    format!("{nom} a arrêté de partager"),
                    "Le vocal continue.",
                    cx,
                )
                .bg(c.b2)
                .child(actions([Bouton::new("retour-fin", "Retour au salon")
                    .grand()
                    .principal()
                    .on_click(cx.listener(|vue, _, window, cx| vue.retour(window, cx)))])),
            ),
            Flux::Demarre => cadre
                .child(
                    annonce(
                        "spinner",
                        format!("Le partage de {nom} démarre"),
                        "L'image arrive dans un instant.",
                        cx,
                    )
                    .bg(c.b2),
                )
                .child(
                    haut_centre().child(retour.opacity(0.).group_hover("video", |s| s.opacity(1.))),
                ),
            Flux::Direct | Flux::Faible => cadre
                .child(match &self.video {
                    Some(video) => video.clone().into_any_element(),
                    None => incrustation(c.ombre, c.sur_pad.opacity(0.85)).into_any_element(),
                })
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
        pastille(cx)
            .absolute()
            .top(e(5.))
            .right(e(5.))
            .child(
                div()
                    .px(e(1.5))
                    .rounded(px(5.))
                    .bg(c.danger)
                    .text_color(c.sur_danger)
                    .taille((px(12.), px(18.)))
                    .child("Direct"),
            )
            .children(match &self.video {
                Some(_) => qualite(etat, self.qui),
                None if flux == Flux::Faible => Some("720p à 30".into()),
                None => Some("1080p à 60".into()),
            })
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
        let halo = c.halo(c.b0, c.texte);
        let lignes: Vec<AnyElement> = presents
            .into_iter()
            .map(|p| {
                let (nom, image): (SharedString, _) = self.etat.update(cx, |etat, cx| {
                    (etat.nom(p.id), etat.avatar(p.id, e(10.), p.niveau > 0., window, cx))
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
                    // Seules les voix qu'on entend sont nommées ; les autres au survol.
                    .map(|b| match !etroit && p.niveau > 0. {
                        true => b.child(div().font_weight(FontWeight::SEMIBOLD).child(nom.clone())),
                        false => b.tooltip(infobulle(nom.clone())),
                    })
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
                .focus_visible(|s| s.shadow(c.halo(c.b0, c.texte)))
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
            .child(avec_menu(
                simple(
                    "micro",
                    if appel.micro_coupe { "Réactiver le micro" } else { "Couper le micro" },
                    if appel.micro_coupe { "microphone-slash" } else { "microphone" },
                    teinte(appel.micro_coupe),
                )
                .on_click(agir(Etat::couper_micro)),
                &self.etat,
                false,
            ))
            .child(avec_menu(
                simple(
                    "casque",
                    if appel.casque_coupe { "Réactiver le son" } else { "Couper le son" },
                    if appel.casque_coupe { "headphones-slash" } else { "headphones" },
                    teinte(appel.casque_coupe),
                )
                .on_click(agir(Etat::couper_casque)),
                &self.etat,
                true,
            ))
            .child(
                simple(
                    "camera",
                    match (appel.camera, appel.camera_demandee) {
                        (true, _) => "Couper la caméra",
                        (_, true) => "La caméra s'allume, annuler",
                        _ => "Activer la caméra",
                    },
                    "video-camera",
                    match (appel.camera, appel.camera_demandee) {
                        (true, _) => c.accent,
                        (_, true) => c.accent.opacity(0.6),
                        _ => c.texte,
                    },
                )
                .on_click(agir(Etat::basculer_camera)),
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
                    .focus_visible(|s| s.shadow(c.halo(c.b0, c.texte)))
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
                    .on_click(cx.listener(|vue, _, _, cx| vue.rendre_muet(!vue.muet, cx))),
            )
            .child(div().flex().flex_none().w(e(30.)).child(
                Curseur::new(&self.volume, "Volume du son du jeu").piste(if c.clair {
                    c.filet
                } else {
                    c.b4
                }),
            ))
            .child(
                div()
                    .flex()
                    .child(
                        BoutonIcone::new("incruster", "sidebar-simple", "Image dans l'image")
                            .on_click(cx.listener(|vue, _, window, cx| vue.reduire(window, cx))),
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

/// Ce qui arrive vraiment, relevé à l'instant du dessin.
pub(crate) fn qualite(etat: &Etat, qui: IdUtilisateur) -> Option<SharedString> {
    let mesures = etat.flux()?.mesures();
    let recue = mesures
        .receptions
        .iter()
        .find(|r| r.utilisateur == qui.0 && r.genre == GenreVideo::Partage)
        .filter(|r| r.hauteur > 0)?;
    Some(format!("{}p à {:.0}", recue.hauteur, recue.decodees_s).into())
}

/// L'image reçue et ce que le jeu écrit dessus.
fn incrustation(ombre: Hsla, cartouche: Hsla) -> Div {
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
            div()
                .absolute()
                .top(e(5.))
                .left(e(6.))
                .px(e(4.))
                .py(e(2.))
                .rounded(jetons::RAYON_CONTROLE)
                .bg(cartouche)
                .child(
                    ombre_portee(ombre, || {
                        div()
                            .titre((e(8.), e(9.)))
                            .child(exemple::RANG)
                            .child(div().titre((jetons::TITRE_18.0, e(9.))).child(exemple::TOUR))
                    })
                    .relative(),
                ),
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
        // La maquette n'a pas la colonne des salons : la vue la recouvre.
        let colonne = if crate::ecrans::avec_colonne(self.etat.read(cx)) {
            jetons::COLONNE_SALONS
        } else {
            px(0.)
        };
        let (gauche, haut) = if self.plein {
            (colonne + jetons::RAIL, jetons::BARRE_TITRE)
        } else {
            (colonne, px(0.))
        };
        let etroit = window.viewport_size().width < e(320.);
        let video = self.video(flux, cx);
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
