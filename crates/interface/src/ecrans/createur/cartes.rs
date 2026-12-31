//! Grilles de cartes du créateur : une image du bonhomme par choix, un nom, un seul choix.
//! Les flèches changent le choix.

use std::{rc::Rc, sync::Arc};

use gpui_kit::{
    AnyElement, App, Axis, ElementId, FontWeight, ImageSource, ObjectFit, Pixels, RenderImage,
    SharedString, Window,
    base::{Radio, RadioGroup},
    div, img,
    prelude::*,
    px,
};
use salon::Portrait;

use crate::{
    composants::{Typo as _, icone_pleine},
    jetons::{self, e},
    theme::{CouleurPad, couleurs},
};

/// Ce qu'une carte montre au-dessus de son nom.
pub(super) enum Visuel {
    Portrait(Portrait),
    /// Les trois couleurs d'une palette, la première plus large.
    Palette([gpui_kit::Hsla; 3]),
    /// La carte « Surprise ».
    Surprise,
}

type Choisir = Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub(super) struct Cartes {
    pub id: &'static str,
    pub cartes: Vec<(SharedString, Visuel)>,
    pub choisie: Option<usize>,
    pub colonnes: u8,
    pub largeur: Pixels,
    /// Hauteur de l'image ; par défaut les quatre cinquièmes de la largeur d'une carte.
    pub hauteur: Option<Pixels>,
    pub choisir: Choisir,
}

/// L'image d'un portrait. La précédente reste le temps que la nouvelle se prépare : changer une
/// couleur ne fait pas clignoter la grille.
fn portrait(
    p: Portrait,
    taille: [Pixels; 2],
    id: ElementId,
    window: &mut Window,
    cx: &mut App,
) -> Option<Arc<RenderImage>> {
    let echelle = window.scale_factor();
    let pixels = taille.map(|v| ((f32::from(v) * echelle).round() as u32).max(1));
    let gardee = window.use_keyed_state(id, cx, |_, _| None::<Arc<RenderImage>>);
    match salon::image(&p, pixels, window.current_view(), cx) {
        Some(image) => {
            gardee.update(cx, |g, _| *g = Some(image.clone()));
            Some(image)
        }
        None => gardee.read(cx).clone(),
    }
}

impl RenderOnce for Cartes {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let n = f32::from(self.colonnes);
        let ecart = e(if self.colonnes > 4 { 2.5 } else { 3. });
        // Au demi-point inférieur : un quart de point de trop renvoie la dernière carte à la ligne.
        let large = px((f32::from((self.largeur - ecart * (n - 1.)) / n) * 2. - 0.2).floor() / 2.);
        let haut = self.hauteur.unwrap_or(large * 0.8);
        // Le nom : 6 px au-dessus, 8 px dessous, une ligne de 20 px.
        let pied = px(34.);
        let total = self.cartes.len();
        let choisir = self.choisir;
        let id = self.id;
        let mut radios: Vec<AnyElement> = Vec::with_capacity(total);
        for (i, (nom, visuel)) in self.cartes.into_iter().enumerate() {
            let choisie = Some(i) == self.choisie;
            let focus = c.halo(c.b0, c.texte);
            let anneau = c.halo(c.b0, c.accent);
            let f = choisir.clone();
            let surprise = matches!(visuel, Visuel::Surprise);
            let carte = Radio::new((ElementId::from(id), i.to_string()))
                .checked(choisie)
                .accessibility_label(nom.clone())
                .set_position(i + 1, total)
                .flex()
                .flex_col()
                .flex_none()
                .w(large)
                .h(haut + pied)
                .rounded(jetons::RAYON_IMAGE)
                .bg(if surprise { CouleurPad::Lavande.couleur() } else { c.b2 })
                .taille(jetons::TEXTE_PASTILLE)
                .font_weight(FontWeight::SEMIBOLD)
                .text_center()
                .cursor_pointer()
                .text_color(if surprise {
                    c.sur_accent
                } else if choisie {
                    c.texte
                } else {
                    c.secondaire
                })
                .when(choisie, |r| r.shadow(anneau))
                .focus_visible(|s| s.shadow(focus));
            let nom_dessous = div()
                .w_full()
                .h(pied)
                .truncate()
                .pt(e(1.5))
                .px(e(1.))
                .rounded_b(jetons::RAYON_IMAGE)
                .when(choisie, |d| d.bg(c.accent).text_color(c.sur_accent))
                .child(nom.clone());
            let carte = match visuel {
                Visuel::Portrait(p) => {
                    let image = portrait(p, [large, haut], (id, i).into(), window, cx);
                    carte
                        .child(match image {
                            Some(image) => img(ImageSource::Render(image))
                                .w(large)
                                .h(haut)
                                .object_fit(ObjectFit::Cover)
                                .rounded_t(jetons::RAYON_IMAGE)
                                .into_any_element(),
                            None => div()
                                .w(large)
                                .h(haut)
                                .rounded_t(jetons::RAYON_IMAGE)
                                .bg(c.b3)
                                .into_any_element(),
                        })
                        .child(nom_dessous)
                }
                Visuel::Palette([a, b, d]) => carte
                    .child(
                        div()
                            .flex()
                            .w(large)
                            .h(haut)
                            .child(
                                div()
                                    .h_full()
                                    .w(large * (2.4 / 4.4))
                                    .rounded_tl(jetons::RAYON_IMAGE)
                                    .bg(a),
                            )
                            .child(div().h_full().flex_1().bg(b))
                            .child(div().h_full().flex_1().rounded_tr(jetons::RAYON_IMAGE).bg(d)),
                    )
                    .child(nom_dessous),
                Visuel::Surprise => carte
                    .items_center()
                    .justify_center()
                    .gap(e(1.5))
                    .child(icone_pleine("dice-five", c.sur_accent).size(e(10.)))
                    .child(nom),
            };
            radios.push(carte.on_change(move |_, _, w, cx| f(i, w, cx)).into_any_element());
        }
        RadioGroup::new(id)
            .axis(Axis::Horizontal)
            .flex()
            .flex_wrap()
            .flex_none()
            .gap(ecart)
            .children(radios)
    }
}
