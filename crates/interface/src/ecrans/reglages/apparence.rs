//! Apparence (maquette 20).

use gpui_kit::{
    AnyElement, Context, Div, FontWeight, base::Button, div, prelude::*, px, relative, size,
};
use protocole::{Ambiance, Decor};

use super::{
    Reglages,
    communs::{curseur, explication, ligne, titre_page, titre_section},
};
use crate::{
    composants::*,
    jetons::{self, e},
    preferences::{modifier, reduire_animations},
    theme::{self, Couleurs, Mode, Theme, couleurs, filet_interieur},
};

/// La pièce du salon avec ses habitués, de jour ou de nuit.
fn salon_en_vignette(nuit: bool) -> Div {
    let piece = salon::vignette_piece(Decor::Salon, nuit, size(px(320.), px(178.)));
    div().size_full().child(piece.size_full().rounded(e(4.)))
}

/// « Automatique » : le jour à gauche, la nuit à droite.
fn jour_et_nuit() -> Div {
    let nuit = salon_en_vignette(true).absolute().right_0().top_0().w(relative(2.));
    let moitie = div().absolute().right_0().top_0().h_full().w(relative(0.5)).overflow_hidden();
    salon_en_vignette(false).relative().child(moitie.child(nuit))
}

/// Proportion des vignettes : 320 × 178 points dans la maquette.
const VIGNETTE: f32 = 320. / 178.;
/// Ambiances du mode sombre. Lait fraise est celle du mode clair.
const AMBIANCES: [(Ambiance, &str, &str); 4] = [
    (Ambiance::Reglisse, "Réglisse", "Par défaut"),
    (Ambiance::Cassis, "Cassis", "Prune profond"),
    (Ambiance::Caramel, "Caramel", "Brun chaud"),
    (Ambiance::BleuNuit, "Bleu nuit", "Marine"),
];

impl Reglages {
    fn carte_mode(
        &self,
        mode: Mode,
        nom: &'static str,
        detail: &'static str,
        image: Div,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let choisi = Theme::global(cx).mode() == mode;
        let rayon = e(4.);
        let halo = c.halo(c.b2, c.texte);
        div()
            .flex_1()
            .min_w_0()
            .child(
                Button::new(nom)
                    .accessibility_label(nom)
                    .selected(choisi)
                    .relative()
                    .w_full()
                    .rounded(rayon)
                    .cursor_pointer()
                    .when(choisi, |b| b.child(cerne(rayon, px(4.), px(3.), c.accent)))
                    .focus_visible(|s| s.shadow(halo))
                    .child(div().w_full().aspect_ratio(VIGNETTE).child(image))
                    .when(choisi, |b| {
                        b.child(
                            div()
                                .absolute()
                                .right(e(3.))
                                .top(e(3.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(e(8.))
                                .rounded_full()
                                .bg(c.accent)
                                .child(icone("check", c.sur_accent)),
                        )
                    })
                    .on_click(move |_, _, cx| {
                        let ambiance = Theme::global(cx).ambiance();
                        theme::choisir(ambiance, mode, cx);
                        modifier(cx, |p| p.mode = mode);
                    }),
            )
            .child(div().titre(jetons::TITRE_18).mt(e(4.)).child(nom))
            .child(explication(detail, cx).mt(px(2.)))
    }

    /// Une ambiance avec son aperçu : panneau, deux lignes de texte et un bouton.
    fn carte_ambiance(
        &self,
        (ambiance, nom, detail): (Ambiance, &'static str, &'static str),
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let a = Couleurs::resoudre(ambiance, false);
        let choisie = Theme::global(cx).ambiance() == ambiance;
        let halo = c.halo(c.b2, c.texte);
        let trait_ = |part: f32| div().h(e(2.)).w(relative(part)).rounded(e(1.)).bg(a.b4);
        Button::new(nom)
            .accessibility_label(nom)
            .selected(choisie)
            .flex()
            .flex_col()
            .items_stretch()
            .flex_1()
            .min_w(e(34.))
            .p(e(1.))
            .rounded(jetons::RAYON_IMAGE)
            .shadow(match choisie {
                true => filet_interieur(c.accent, px(2.)),
                false => filet_interieur(c.filet, px(1.)),
            })
            .cursor_pointer()
            .focus_visible(|s| s.shadow(halo))
            .child(
                div()
                    .flex()
                    .h(e(19.))
                    .rounded(jetons::RAYON_SEGMENT)
                    .overflow_hidden()
                    .bg(a.b2)
                    .child(div().flex_none().w(e(4.5)).h_full().bg(a.b0))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .p(e(3.))
                            .gap(px(7.))
                            .child(trait_(0.62))
                            .child(trait_(0.88))
                            .child(div().mt_auto().w(e(11.)).h(e(4.)).rounded(px(5.)).bg(a.accent)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .px(e(2.))
                    .pt(e(2.))
                    .pb(px(6.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_weight(FontWeight::SEMIBOLD).truncate().child(nom))
                            .child(
                                div()
                                    .taille(jetons::TEXTE_SECONDAIRE)
                                    .text_color(c.discret)
                                    .truncate()
                                    .child(detail),
                            ),
                    )
                    .when(choisie, |d| d.child(icone_pleine("check-circle", c.accent).size(e(5.)))),
            )
            .on_click(move |_, _, cx| {
                let mode = Theme::global(cx).mode();
                theme::choisir(ambiance, mode, cx);
                modifier(cx, |p| p.ambiance = ambiance);
            })
    }

    pub(super) fn apparence(&self, cx: &Context<Self>) -> AnyElement {
        let reduit = cx.reduce_motion();
        let vue = cx.entity();

        let decors = div()
            .flex_1()
            .min_w(e(90.))
            .child(titre_section("Décors"))
            // Le salon suit toujours le mode : rien à choisir pour l'instant.
            .when(!self.reel, |d| {
                d.child(self.bascule(
                    "Assortir les décors au mode",
                    "Chaque lieu a sa version de jour et de nuit",
                    |v| &mut v.decors_assortis,
                    self.decors_assortis,
                    cx,
                ))
            })
            .child(self.bascule(
                "Animer les décors",
                "Le feu, la guirlande et les étoiles bougent",
                |v| &mut v.decors_animes,
                self.decors_animes,
                cx,
            ))
            .child(self.bascule(
                "Pause en jeu",
                "Le décor se fige quand une autre fenêtre est devant",
                |v| &mut v.pause_en_jeu,
                self.pause_en_jeu,
                cx,
            ));
        let lecture = div()
            .flex_1()
            .min_w(e(90.))
            .child(titre_section("Lecture"))
            .child(ligne(
                "Réduire les animations",
                "Garde l'onde de la voix, coupe le reste",
                Interrupteur::new("reduire", "Réduire les animations", reduit).on_change(
                    move |v, _, cx| {
                        reduire_animations(v, cx);
                        modifier(cx, |p| p.animations_reduites = Some(v));
                        vue.update(cx, |_, cx| cx.notify());
                    },
                ),
                cx,
            ))
            .child(curseur("Taille du texte", &self.lecture[0], "px", cx))
            .child(curseur("Contraste", &self.lecture[1], "%", cx));

        div()
            .flex()
            .flex_col()
            .child(div().flex().mb(e(6.)).child(titre_page("Apparence")))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(e(6.))
                    .child(self.carte_mode(
                        Mode::Clair,
                        "Clair",
                        "Le salon en plein jour",
                        salon_en_vignette(false),
                        cx,
                    ))
                    .child(self.carte_mode(
                        Mode::Sombre,
                        "Sombre",
                        "La lampe s'allume, la nuit tombe",
                        salon_en_vignette(true),
                        cx,
                    ))
                    .child(self.carte_mode(
                        Mode::Automatique,
                        "Automatique",
                        if cfg!(target_os = "macos") {
                            "Suit macOS"
                        } else {
                            if cfg!(target_os = "macos") {
                                "Suit macOS"
                            } else {
                                "Suit Windows ou Linux"
                            }
                        },
                        jour_et_nuit(),
                        cx,
                    )),
            )
            .child(titre_section("Couleur du mode sombre").mt(e(7.)).mb(e(3.)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(e(4.))
                    .children(AMBIANCES.map(|a| self.carte_ambiance(a, cx))),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_x(e(16.))
                    .gap_y(e(8.))
                    .mt(e(7.))
                    .child(decors)
                    .child(lecture),
            )
            .into_any_element()
    }
}
