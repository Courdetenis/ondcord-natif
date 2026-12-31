//! Ce que les écrans d'arrivée ajoutent aux composants communs : leurs contrôles sont plus hauts.

use gpui_kit::{
    AnyElement, App, Axis, ClickEvent, ElementId, Entity, Focusable as _, FontWeight, ImageSource,
    ObjectFit, PathBuilder, Pixels, SharedString, Window,
    base::{
        Button, Radio, RadioGroup,
        input::{Input, InputEditorStyle, InputState},
    },
    canvas, div, img, point,
    prelude::*,
    px, relative,
};

use crate::{
    composants::{Typo, icone, icone_pleine},
    jetons::{self, e},
    theme::{contour, couleurs, filet_interieur},
};

/// Texte de 17 px des sous-titres et des grands boutons.
pub(super) const TEXTE_17: (Pixels, Pixels) = (px(17.), px(26.));
/// Hauteur d'un champ sur ces écrans.
pub(super) const CHAMP_HAUT: Pixels = px(48.);
pub(super) const BOUTON_HAUT: Pixels = px(52.);
/// Largeur du formulaire dans la fenêtre de la maquette.
const FORMULAIRE: Pixels = px(613.);
/// Part de la largeur prise par l'illustration : 691 sur 1440.
const ART: f32 = 691. / 1440.;

/// Illustration à gauche, coin haut droit arrondi, et le formulaire qui défile à droite.
pub(super) fn deux_colonnes<F: IntoElement, I: Into<Option<ImageSource>>>(
    image: I,
    sur_image: Option<AnyElement>,
    centre: bool,
    formulaire: F,
    cx: &App,
) -> impl IntoElement + use<F, I> {
    let c = couleurs(cx);
    let fond = c.b0;
    let rayon = e(6.);
    // GPUI n'arrondit pas une image recadrée : le coin est recouvert par le fond.
    let coin = canvas(
        |_, _, _| (),
        move |boite, _, window, _| {
            let (g, d, h) = (boite.left(), boite.right(), boite.top());
            let mut chemin = PathBuilder::fill();
            chemin.move_to(point(g, h));
            chemin.line_to(point(d, h));
            chemin.line_to(point(d, boite.bottom()));
            chemin.arc_to(point(rayon, rayon), px(0.), false, false, point(g, h));
            if let Ok(chemin) = chemin.build() {
                window.paint_path(chemin, fond);
            }
        },
    )
    .absolute()
    .top_0()
    .right_0()
    .size(rayon);
    div()
        .flex()
        .size_full()
        .bg(fond)
        .child(
            div()
                .relative()
                .flex_none()
                .w(relative(ART))
                .h_full()
                .overflow_hidden()
                .bg(c.b1)
                .children(image.into().map(|i| img(i).size_full().object_fit(ObjectFit::Cover)))
                .children(sur_image)
                .child(coin),
        )
        .child(
            div().id("formulaire").flex_1().min_w_0().h_full().overflow_y_scroll().child(
                div()
                    .flex()
                    .flex_col()
                    .min_h_full()
                    .pt(e(8.))
                    .pb(e(10.))
                    .pl(e(16.))
                    .pr(e(18.))
                    .when(centre, |d| d.justify_center())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w_full()
                            .max_w(FORMULAIRE)
                            .when(!centre, |d| d.flex_1())
                            .child(formulaire),
                    ),
            ),
        )
}

pub(super) fn titre(texte: impl Into<SharedString>) -> impl IntoElement {
    div().titre_etroit(jetons::TITRE_44).child(texte.into())
}

pub(super) fn etiquette(texte: &'static str) -> gpui_kit::Div {
    div().font_weight(FontWeight::SEMIBOLD).mb(e(2.)).child(texte)
}

pub(super) fn champ_etat(
    etat: &Entity<InputState>,
    suffixe: Option<AnyElement>,
    erreur: bool,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let c = couleurs(cx);
    etat.update(cx, |etat, _| {
        crate::composants::nommer(etat);
        etat.set_editor_style(InputEditorStyle {
            foreground: c.texte,
            muted_foreground: c.discret,
            caret: c.accent,
            selection: c.accent.opacity(0.35),
            ..Default::default()
        });
    });
    let focus = etat.focus_handle(cx);
    let halo = if focus.is_focused(window) {
        vec![contour(c.accent, e(0.5))]
    } else if erreur {
        vec![contour(c.erreur, e(0.5))]
    } else {
        filet_interieur(c.filet, px(1.))
    };
    div()
        .id(("champ", etat.entity_id()))
        .flex()
        .flex_none()
        .items_center()
        .gap(e(3.))
        .h(CHAMP_HAUT)
        .px(e(3.5))
        .rounded(jetons::RAYON_CONTROLE)
        .bg(c.b3)
        .shadow(halo)
        .cursor_text()
        .on_click(move |_, window, cx| window.focus(&focus, cx))
        .child(div().flex_1().min_w_0().child(Input::new(etat)))
        .children(suffixe)
}

/// Phrase sous un champ ou au-dessus du bouton : ce qui s'est passé et quoi faire.
pub(super) fn alerte(texte: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    let c = couleurs(cx);
    div()
        .flex()
        .w_full()
        .items_center()
        .gap(e(2.))
        .child(icone("warning-circle", c.danger))
        .child(div().flex_1().min_w_0().child(texte.into()))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Genre {
    Principal,
    /// Texte seul : « Retour », « Plus tard ».
    Nu,
}

/// Bouton de 48 ou 52 px des écrans d'arrivée.
pub(super) fn grand_bouton(
    id: &'static str,
    texte: &'static str,
    genre: Genre,
    hauteur: Pixels,
    cx: &App,
) -> Button {
    let c = couleurs(cx);
    let halo = c.halo(c.b0, c.accent);
    Button::new(id)
        .accessibility_label(texte)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(e(2.))
        .h(hauteur)
        .rounded(jetons::RAYON_CONTROLE)
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .cursor_pointer()
        .focus_visible(|s| s.shadow(halo))
        .map(|b| match genre {
            Genre::Principal => {
                b.px(e(7.)).bg(c.accent).text_color(c.sur_accent).hover(|s| s.opacity(0.92))
            }
            Genre::Nu => b.text_color(c.texte).hover(|s| s.bg(c.b2)),
        })
}

/// Phrase et lien : « Déjà inscrit ? Se connecter ».
pub(super) fn lien(
    id: &'static str,
    avant: &'static str,
    texte: &'static str,
    action: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let c = couleurs(cx);
    let halo = c.halo(c.b0, c.accent);
    div()
        .flex()
        .justify_center()
        .gap(e(1.))
        .mt(e(4.5))
        .child(div().text_color(c.secondaire).child(avant))
        .child(
            Button::new(id)
                .accessibility_label(texte)
                .rounded(e(1.))
                .font_weight(FontWeight::SEMIBOLD)
                // Le rose ne se lit pas sur le fond clair.
                .text_color(if c.clair { c.texte } else { c.accent })
                .cursor_pointer()
                .focus_visible(|s| s.shadow(halo))
                .child(texte)
                .on_click(action),
        )
}

/// Deux choix de 40 px de haut. Les flèches changent le choix.
pub(super) fn deux_choix(
    id: &'static str,
    textes: [&'static str; 2],
    second: bool,
    fond: gpui_kit::Hsla,
    changer: impl Fn(bool, &mut App) + Clone + 'static,
    cx: &App,
) -> impl IntoElement {
    let c = couleurs(cx);
    RadioGroup::new(id)
        .axis(Axis::Horizontal)
        .flex()
        .w_full()
        .p(e(0.75))
        .rounded(jetons::RAYON_SEGMENT)
        .bg(fond)
        .children(textes.into_iter().enumerate().map(|(i, texte)| {
            let choisi = (i == 1) == second;
            let changer = changer.clone();
            let halo = c.halo(fond, c.texte);
            Radio::new((ElementId::from(id), i.to_string()))
                .checked(choisi)
                .accessibility_label(texte)
                .set_position(i + 1, 2)
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .h(e(10.))
                .px(e(3.5))
                .rounded(jetons::RAYON_PETIT)
                .whitespace_nowrap()
                .cursor_pointer()
                .map(|r| {
                    if choisi {
                        r.bg(if c.clair { c.blanc } else { c.b4 })
                            .text_color(c.texte)
                            .font_weight(FontWeight::SEMIBOLD)
                    } else {
                        r.text_color(c.secondaire).font_weight(FontWeight::MEDIUM)
                    }
                })
                .focus_visible(|s| s.shadow(halo))
                .child(texte)
                .on_change(move |_, _, _, cx| changer(i == 1, cx))
        }))
}

/// Ligne « icône pleine et texte coloré » d'un état.
pub(super) fn statut(
    nom_icone: &str,
    couleur: gpui_kit::Hsla,
    texte: impl Into<SharedString>,
) -> gpui_kit::Div {
    div()
        .flex()
        .items_center()
        .gap(e(2.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(couleur)
        .child(icone_pleine(nom_icone, couleur))
        .child(texte.into())
}
