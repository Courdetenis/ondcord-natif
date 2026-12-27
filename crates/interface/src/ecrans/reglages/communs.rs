//! Lignes communes aux pages : titre, interrupteur, choix segmenté, volume.

use gpui_kit::{
    AnyElement, Context, Div, Entity, FontWeight, SharedString, base::slider::SliderState, div,
    prelude::*,
};

use super::Reglages;
use crate::{
    composants::*,
    jetons::{self, e},
    theme::couleurs,
};

/// Titre de la page, à 28 px.
pub(super) fn titre_page(texte: &'static str) -> Div {
    div().flex_1().titre(jetons::TITRE_28).child(texte)
}

pub(super) fn titre_section(texte: &'static str) -> Div {
    div().titre(jetons::TITRE_18).mb(e(2.)).child(texte)
}

/// Libellé en gras au-dessus d'un contrôle.
pub(super) fn libelle(texte: &'static str) -> Div {
    div().font_weight(FontWeight::SEMIBOLD).mb(e(2.)).child(texte)
}

pub(super) fn explication(texte: impl Into<SharedString>, cx: &Context<Reglages>) -> Div {
    div().taille(jetons::TEXTE_SECONDAIRE).text_color(couleurs(cx).secondaire).child(texte.into())
}

/// Titre et explication à gauche, contrôle à droite.
pub(super) fn ligne(
    titre: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    controle: impl IntoElement,
    cx: &Context<Reglages>,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(e(4.))
        .min_h(e(15.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().font_weight(FontWeight::SEMIBOLD).child(titre.into()))
                .child(explication(detail, cx)),
        )
        .child(controle)
}

impl Reglages {
    pub(super) fn bascule(
        &self,
        titre: &'static str,
        detail: &'static str,
        champ: fn(&mut Self) -> &mut bool,
        actif: bool,
        cx: &Context<Self>,
    ) -> Div {
        let vue = cx.entity();
        let interrupteur = Interrupteur::new(titre, titre, actif).on_change(move |v, _, cx| {
            vue.update(cx, |this, cx| {
                *champ(this) = v;
                this.garder(cx);
                cx.notify();
            });
        });
        ligne(titre, detail, interrupteur, cx)
    }

    pub(super) fn segmente<const N: usize>(
        &self,
        id: &'static str,
        choix: [&'static str; N],
        champ: fn(&mut Self) -> &mut usize,
        choisi: usize,
        cx: &Context<Self>,
    ) -> Segmente {
        let vue = cx.entity();
        Segmente::new(id, choix, choisi).on_change(move |i, _, cx| {
            vue.update(cx, |this, cx| {
                *champ(this) = i;
                this.garder(cx);
                cx.notify();
            });
        })
    }
}

/// Curseur avec son nom à gauche et sa valeur à droite.
pub(super) fn volume(
    nom: &'static str,
    etat: &Entity<SliderState>,
    cx: &Context<Reglages>,
) -> AnyElement {
    curseur(nom, etat, "%", cx)
}

pub(super) fn curseur(
    nom: &'static str,
    etat: &Entity<SliderState>,
    unite: &'static str,
    cx: &Context<Reglages>,
) -> AnyElement {
    let valeur = etat.read(cx).value().end().round();
    div()
        .flex()
        .items_center()
        .gap(e(4.))
        .h(jetons::CHAMP)
        .child(div().flex_none().w(e(37.5)).child(nom))
        .child(Curseur::new(etat, nom))
        .child(
            div()
                .flex_none()
                .w(e(11.))
                .text_right()
                .text_color(couleurs(cx).secondaire)
                .child(format!("{valeur} {unite}")),
        )
        .into_any_element()
}
