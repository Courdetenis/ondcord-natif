//! Étapes du parcours et cartes d'option du créateur.

use std::rc::Rc;

use gpui_kit::{
    App, Axis, ElementId, FontWeight, ImageSource, Pixels, SharedString, Window,
    base::{Radio, RadioGroup},
    div, img,
    prelude::*,
    px,
};

use super::{Changement, Typo, cerne};
use crate::{
    jetons::{self, e},
    theme::couleurs,
};

/// « Bonhomme, Micro, Webcam, Prêt ». Les étapes passées et l'étape en cours sont marquées.
#[derive(IntoElement)]
pub struct Etapes {
    noms: Vec<SharedString>,
    courante: usize,
}

impl Etapes {
    pub fn new(noms: impl IntoIterator<Item = impl Into<SharedString>>, courante: usize) -> Self {
        Self { noms: noms.into_iter().map(Into::into).collect(), courante }
    }
}

impl RenderOnce for Etapes {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        div().flex().w_full().gap(e(2.)).children(self.noms.into_iter().enumerate().map(
            |(i, nom)| {
                let barre = match i.cmp(&self.courante) {
                    std::cmp::Ordering::Less => c.b4,
                    std::cmp::Ordering::Equal => c.accent,
                    std::cmp::Ordering::Greater => c.b3,
                };
                div()
                    .flex_1()
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.discret)
                    .when(i == self.courante, |d| {
                        d.text_color(c.texte).font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(div().h(e(1.5)).mb(e(2.)).rounded(e(0.75)).bg(barre))
                    .child(nom)
            },
        ))
    }
}

/// Cartes d'option : une image, un nom, un seul choix. Les flèches changent le choix.
#[derive(IntoElement)]
pub struct CartesOption {
    id: SharedString,
    cartes: Vec<(SharedString, ImageSource)>,
    choisie: usize,
    largeur: Pixels,
    changement: Option<Changement<usize>>,
}

impl CartesOption {
    pub fn new(
        id: impl Into<SharedString>,
        cartes: Vec<(SharedString, ImageSource)>,
        choisie: usize,
        largeur: Pixels,
    ) -> Self {
        Self { id: id.into(), cartes, choisie, largeur, changement: None }
    }

    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.changement = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for CartesOption {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let id = self.id;
        let total = self.cartes.len();
        let largeur = self.largeur;
        RadioGroup::new(id.clone()).axis(Axis::Horizontal).flex().flex_wrap().gap(e(3.5)).children(
            self.cartes.into_iter().enumerate().map(|(i, (nom, image))| {
                let choisie = i == self.choisie;
                // Choisie : anneau d'accent. Focus sans choix : anneau de couleur texte.
                let focus = c.halo(c.b0, c.texte);
                let f = self.changement.clone();
                Radio::new((ElementId::from(id.clone()), i.to_string()))
                    .checked(choisie)
                    .accessibility_label(nom.clone())
                    .set_position(i + 1, total)
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .w(largeur)
                    .rounded(jetons::RAYON_IMAGE)
                    .bg(c.b1)
                    .taille(jetons::TEXTE_PASTILLE)
                    .text_center()
                    .cursor_pointer()
                    .text_color(if choisie { c.texte } else { c.secondaire })
                    .when(choisie, |r| {
                        r.font_weight(FontWeight::SEMIBOLD).child(cerne(
                            jetons::RAYON_IMAGE,
                            px(3.),
                            px(3.),
                            c.accent,
                        ))
                    })
                    .when(!choisie, |r| r.focus_visible(|s| s.shadow(focus)))
                    // GPUI ne découpe pas les enfants selon les coins du parent.
                    .child(img(image).size(largeur).rounded_t(jetons::RAYON_IMAGE))
                    .child(div().w_full().truncate().pt(e(1.5)).pb(e(2.)).child(nom))
                    .when_some(f, |r, f| r.on_change(move |_, _, w, cx| f(i, w, cx)))
            }),
        )
    }
}
