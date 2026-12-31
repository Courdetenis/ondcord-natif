//! Interrupteur, case à cocher, sélecteur segmenté et curseur.

use std::rc::Rc;

use super::Changement;
use crate::composants::mouvement;

use gpui_kit::{
    AnyElement, App, Axis, Div, ElementId, Entity, FontWeight, Hsla, SharedString, Window,
    base::{
        Checkbox, Radio, RadioGroup, Slider, SliderIndicator, SliderThumb, SliderTrack, Switch,
        slider::SliderState,
    },
    div,
    prelude::*,
    px, relative,
};

use super::{Typo, icone};
use crate::{
    jetons::{self, e},
    theme::{Couleurs, contour, couleurs, filet_interieur},
};

#[derive(IntoElement)]
pub struct Interrupteur {
    id: ElementId,
    nom: SharedString,
    actif: bool,
    desactive: bool,
    changement: Option<Changement<bool>>,
}

impl Interrupteur {
    /// Le nom est lu par les lecteurs d'écran.
    pub fn new(id: impl Into<ElementId>, nom: impl Into<SharedString>, actif: bool) -> Self {
        Self { id: id.into(), nom: nom.into(), actif, desactive: false, changement: None }
    }

    pub fn desactive(mut self, desactive: bool) -> Self {
        self.desactive = desactive;
        self
    }

    pub fn on_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.changement = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Interrupteur {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let halo = c.focus();
        Switch::new(self.id)
            .checked(self.actif)
            .disabled(self.desactive)
            .accessibility_label(self.nom)
            .relative()
            .flex_none()
            .w(e(10.))
            .h(e(6.))
            .rounded(e(3.))
            .bg(c.b4)
            .when(!self.desactive, |s| s.cursor_pointer())
            .when(self.desactive, |s| s.opacity(0.4))
            .focus_visible(|s| s.shadow(halo))
            .child(mouvement::ressort(
                "fond",
                self.actif,
                div().absolute().inset_0().rounded(e(3.)).bg(c.accent),
                |d, v| d.opacity(v.clamp(0., 1.)),
            ))
            .child(mouvement::ressort(
                "bouton",
                self.actif,
                div().absolute().top(e(0.75)).size(e(4.5)).rounded_full().bg(c.blanc),
                |d, v| d.left(e(0.75) + e(4.) * v),
            ))
            .when_some(self.changement, |s, f| s.on_change(move |v, _, w, cx| f(v, w, cx)))
    }
}

#[derive(IntoElement)]
pub struct Case {
    id: ElementId,
    nom: SharedString,
    cochee: bool,
    contenu: Option<AnyElement>,
    changement: Option<Changement<bool>>,
}

impl Case {
    pub fn new(id: impl Into<ElementId>, nom: impl Into<SharedString>, cochee: bool) -> Self {
        Self { id: id.into(), nom: nom.into(), cochee, contenu: None, changement: None }
    }

    /// Contenu à gauche de la case : toute la ligne coche.
    pub fn ligne(mut self, contenu: impl IntoElement) -> Self {
        self.contenu = Some(contenu.into_any_element());
        self
    }

    pub fn on_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.changement = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Case {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let halo = c.focus();
        let carre = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(e(4.5))
            .rounded(px(5.))
            .map(|d| {
                if self.cochee {
                    d.bg(c.accent).child(icone("check", c.sur_accent).size(e(3.5)))
                } else {
                    d.shadow(filet_interieur(c.discret, px(1.5)))
                }
            });
        Checkbox::new(self.id)
            .checked(self.cochee)
            .accessibility_label(self.nom)
            .flex()
            .items_center()
            .gap(e(3.))
            .rounded(e(1.5))
            .cursor_pointer()
            .focus_visible(|s| s.shadow(halo))
            .when_some(self.contenu, |b, contenu| {
                b.w_full().h(jetons::CHAMP).child(div().flex_1().child(contenu))
            })
            .child(carre)
            .when_some(self.changement, |b, f| {
                b.on_change(move |etat, _, w, cx| {
                    f(etat == gpui_kit::base::CheckboxState::Checked, w, cx)
                })
            })
    }
}

/// Compte en attente : pastille d'accent.
pub(crate) fn pastille(nombre: impl ToString, c: Couleurs) -> Div {
    div()
        .flex_none()
        .min_w(e(5.))
        .px(e(1.5))
        .rounded(e(2.5))
        .text_center()
        .bg(c.accent)
        .text_color(c.sur_accent)
        .taille((px(12.), e(5.)))
        .font_weight(FontWeight::SEMIBOLD)
        .child(nombre.to_string())
}

/// Sélecteur segmenté. Les flèches changent le choix.
#[derive(IntoElement)]
pub struct Segmente {
    id: SharedString,
    choix: Vec<SharedString>,
    choisi: usize,
    onglets: bool,
    pastille: Option<(usize, usize)>,
    changement: Option<Changement<usize>>,
}

impl Segmente {
    pub fn new(
        id: impl Into<SharedString>,
        choix: impl IntoIterator<Item = impl Into<SharedString>>,
        choisi: usize,
    ) -> Self {
        Self {
            id: id.into(),
            choix: choix.into_iter().map(Into::into).collect(),
            choisi,
            onglets: false,
            pastille: None,
            changement: None,
        }
    }

    /// Sans fond commun, chaque choix à sa largeur : les onglets d'un en-tête.
    pub fn onglets(mut self) -> Self {
        self.onglets = true;
        self
    }

    /// Nombre à traiter, à côté du choix `rang`. Rien pour zéro.
    pub fn pastille(mut self, rang: usize, nombre: usize) -> Self {
        self.pastille = (nombre > 0).then_some((rang, nombre));
        self
    }

    pub fn on_change(mut self, f: impl Fn(usize, &mut Window, &mut App) + 'static) -> Self {
        self.changement = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Segmente {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let id = self.id;
        let total = self.choix.len();
        RadioGroup::new(id.clone())
            .axis(Axis::Horizontal)
            .flex()
            .map(|g| match self.onglets {
                true => g.gap(e(1.)),
                false => g
                    .p(e(0.75))
                    .rounded(jetons::RAYON_SEGMENT)
                    .bg(c.b0)
                    .shadow(filet_interieur(c.filet, px(1.))),
            })
            .children(self.choix.into_iter().enumerate().map(|(i, texte)| {
                let choisi = i == self.choisi;
                let halo = c.halo(c.b0, c.texte);
                let f = self.changement.clone();
                let nombre = self.pastille.filter(|(rang, _)| *rang == i).map(|(_, n)| n);
                Radio::new((ElementId::from(id.clone()), i.to_string()))
                    .checked(choisi)
                    .accessibility_label(texte.clone())
                    .set_position(i + 1, total)
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(e(2.))
                    .map(|r| match self.onglets {
                        true => r.h(e(8.5)).px(e(3.)).rounded(jetons::RAYON_LIGNE),
                        false => r.flex_1().h(e(7.5)).px(e(3.5)).rounded(jetons::RAYON_PETIT),
                    })
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .relative()
                    .map(|r| {
                        if choisi {
                            r.text_color(c.texte).font_weight(FontWeight::SEMIBOLD)
                        } else {
                            r.text_color(c.secondaire).font_weight(FontWeight::MEDIUM)
                        }
                    })
                    .focus_visible(|s| s.shadow(halo))
                    .child(mouvement::ressort(
                        "choisi",
                        choisi,
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(if self.onglets {
                                jetons::RAYON_LIGNE
                            } else {
                                jetons::RAYON_PETIT
                            })
                            .bg(if c.clair { c.blanc } else { c.b4 }),
                        |d, v| d.opacity(v.clamp(0., 1.)),
                    ))
                    .child(div().relative().child(texte))
                    .children(nombre.map(|n| pastille(n, c)))
                    .when_some(f, |r, f| r.on_change(move |_, _, w, cx| f(i, w, cx)))
            }))
    }
}

/// Curseur horizontal. Flèches, Début, Fin, Page haut et Page bas au clavier.
/// La valeur vit dans `SliderState` : s'y abonner pour la suivre.
#[derive(IntoElement)]
pub struct Curseur {
    etat: Entity<SliderState>,
    nom: SharedString,
    piste: Option<Hsla>,
}

impl Curseur {
    pub fn new(etat: &Entity<SliderState>, nom: impl Into<SharedString>) -> Self {
        Self { etat: etat.clone(), nom: nom.into(), piste: None }
    }

    /// Sur un fond de même teinte que la piste (le rose du mode clair).
    pub fn piste(mut self, couleur: Hsla) -> Self {
        self.piste = Some(couleur);
        self
    }
}

impl RenderOnce for Curseur {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let id = self.etat.entity_id();
        let focus = window
            .use_keyed_state(("curseur", id), cx, |_, cx| cx.focus_handle().tab_stop(true))
            .read(cx)
            .clone();
        let part = self.etat.read(cx).percentage().end;
        let visible = focus.is_focused(window) && window.last_input_was_keyboard();
        Slider::new(&self.etat)
            .accessibility_label(self.nom)
            .track_focus(&focus)
            .flex_1()
            .min_w_0()
            .child(
                SliderTrack::new(&self.etat).h(e(4.5)).w_full().relative().cursor_pointer().child(
                    SliderIndicator::new(&self.etat)
                        .absolute()
                        .top(e(1.75))
                        .left_0()
                        .w_full()
                        .h(e(1.))
                        .rounded(e(0.5))
                        .bg(self.piste.unwrap_or(c.b4))
                        .child(div().h_full().w(relative(part)).rounded(e(0.5)).bg(c.accent))
                        .child(
                            SliderThumb::new(&self.etat)
                                .absolute()
                                .top(-e(1.5))
                                .left(relative(part))
                                .ml(-e(2.))
                                .size(e(4.))
                                .rounded_full()
                                .bg(c.blanc)
                                .shadow(if visible {
                                    c.focus()
                                } else {
                                    let mut ombre = contour(c.ombre, px(0.));
                                    ombre.offset.y = px(1.);
                                    ombre.blur_radius = px(3.);
                                    vec![ombre]
                                }),
                        ),
                ),
            )
    }
}
