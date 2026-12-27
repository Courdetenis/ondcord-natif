//! Apparence (maquette 20).

use std::sync::{Arc, LazyLock};

use gpui_kit::{
    AnyElement, Context, Image, ImageFormat, ImageSource, base::Button, div, img, prelude::*, px,
};
use protocole::Ambiance;

use super::{
    Reglages,
    communs::{explication, ligne, titre_page, titre_section, volume},
};
use crate::{
    composants::*,
    jetons::{self, e},
    preferences::{modifier, reduire_animations},
    theme::{self, Mode, Theme, couleurs},
};

/// `crate::etat::png!` résout son chemin depuis le fichier appelant : trop court d'ici.
macro_rules! vignette {
    ($nom:literal) => {{
        static IMAGE: LazyLock<Arc<Image>> = LazyLock::new(|| {
            Arc::new(Image::from_bytes(
                ImageFormat::Png,
                include_bytes!(concat!("../../../../../assets/reglages/", $nom, ".png")).to_vec(),
            ))
        });
        ImageSource::Image(IMAGE.clone())
    }};
}

/// Proportion des vignettes : 317,3 × 216 points dans la maquette.
const VIGNETTE: f32 = 635. / 432.;
/// Ambiances du mode sombre. Lait fraise est celle du mode clair.
const AMBIANCES: [(Ambiance, &str); 3] = [
    (Ambiance::Cassis, "Cassis"),
    (Ambiance::Caramel, "Caramel"),
    (Ambiance::BleuNuit, "Bleu nuit"),
];

impl Reglages {
    fn carte_mode(
        &self,
        mode: Mode,
        nom: &'static str,
        detail: &'static str,
        image: ImageSource,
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
                    .child(
                        div()
                            .w_full()
                            .aspect_ratio(VIGNETTE)
                            .child(img(image).size_full().rounded(rayon)),
                    )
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

    pub(super) fn apparence(&self, cx: &Context<Self>) -> AnyElement {
        let reduit = cx.reduce_motion();
        let ambiance = Theme::global(cx).ambiance();
        let rang = AMBIANCES.iter().position(|(a, _)| *a == ambiance).unwrap_or(0);
        let vue = cx.entity();

        let decors = div()
            .flex_1()
            .min_w(e(90.))
            .child(titre_section("Décors"))
            .when(self.reel, |d| d.child(explication(INDISPONIBLE, cx)))
            .when(!self.reel, |d| {
                d.child(self.bascule(
                    "Assortir les décors au mode",
                    "Chaque lieu a sa version de jour et de nuit",
                    |v| &mut v.decors_assortis,
                    self.decors_assortis,
                    cx,
                ))
                .child(self.bascule(
                    "Animer les décors",
                    "Le feu, la guirlande et les étoiles bougent",
                    |v| &mut v.decors_animes,
                    self.decors_animes,
                    cx,
                ))
                .child(self.bascule(
                    "Pause en jeu",
                    "Tout se fige quand OndCord passe derrière",
                    |v| &mut v.pause_en_jeu,
                    self.pause_en_jeu,
                    cx,
                ))
            });
        let lecture = div()
            .flex_1()
            .min_w(e(90.))
            .child(titre_section("Lecture"))
            .when(!self.reel, |d| {
                d.child(volume("Taille du texte", &self.lecture[0], cx)).child(volume(
                    "Contraste",
                    &self.lecture[1],
                    cx,
                ))
            })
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
            ));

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
                        vignette!("clair"),
                        cx,
                    ))
                    .child(self.carte_mode(
                        Mode::Sombre,
                        "Sombre",
                        "La lampe s'allume, la nuit tombe",
                        vignette!("sombre"),
                        cx,
                    ))
                    .child(self.carte_mode(
                        Mode::Automatique,
                        "Automatique",
                        "Suit Windows ou Linux",
                        vignette!("automatique"),
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_x(e(16.))
                    .gap_y(e(8.))
                    .mt(e(9.))
                    .child(decors)
                    .child(lecture),
            )
            .child(titre_section("Ambiance").mt(e(8.)))
            .child(div().flex().child(div().w(e(100.)).child(
                Segmente::new("ambiance", AMBIANCES.map(|(_, nom)| nom), rang).on_change(
                    |i, _, cx| {
                        let mode = Theme::global(cx).mode();
                        theme::choisir(AMBIANCES[i].0, mode, cx);
                        modifier(cx, |p| p.ambiance = AMBIANCES[i].0);
                    },
                ),
            )))
            .child(explication("En mode sombre. Le mode clair reste Lait fraise", cx).mt(e(2.)))
            .into_any_element()
    }
}
