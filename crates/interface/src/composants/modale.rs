//! Fenêtre modale : focus retenu à l'intérieur, Échap ou clic sur le voile pour fermer.

use std::time::Instant;

use gpui_kit::{
    App, BoxShadow, Entity, FocusHandle, IntoElement, KeyBinding, NoAction, Pixels, SharedString,
    Window,
    base::{Dialog, DialogBackdrop, DialogPopup},
    div,
    prelude::*,
    px,
};

use super::mouvement;
use crate::{
    jetons::{self, e},
    theme::{contour, couleurs},
};

const CONTEXTE: &str = "Modale";

/// `Dialog` lie Entrée à « confirmer », ce qui prive de la touche le bouton qui a le focus :
/// ce contexte plus profond la lui rend.
pub(crate) fn initialiser(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("enter", NoAction {}, Some(CONTEXTE))]);
}

/// Ouverture et focus d'une fenêtre modale.
pub struct EtatModale {
    focus: FocusHandle,
    retour: Option<FocusHandle>,
    ouverte: bool,
    /// Début de l'ouverture, pour son mouvement.
    debut: Option<Instant>,
}

impl EtatModale {
    pub fn new(cx: &mut App) -> Self {
        Self { focus: cx.focus_handle(), retour: None, ouverte: false, debut: None }
    }

    pub fn est_ouverte(&self) -> bool {
        self.ouverte
    }

    pub fn ouvrir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.ouverte {
            self.ouverte = true;
            self.debut = Some(cx.background_executor().now());
            self.retour = window.focused(cx);
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    /// Rend le focus à l'élément d'où la fenêtre a été ouverte.
    pub fn fermer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ouverte {
            self.ouverte = false;
            if let Some(retour) = self.retour.take() {
                window.focus(&retour, cx);
            }
            cx.notify();
        }
    }
}

/// À placer n'importe où dans la vue ; ne rend rien tant que la fenêtre est fermée.
pub fn modale(
    etat: &Entity<EtatModale>,
    nom: impl Into<SharedString>,
    largeur: Pixels,
    contenu: impl IntoElement,
    cx: &mut App,
) -> impl IntoElement {
    let c = couleurs(cx);
    let (ouverte, focus, debut) = {
        let etat = etat.read(cx);
        (etat.ouverte, etat.focus.clone(), etat.debut)
    };
    if !ouverte {
        return div().into_any_element();
    }
    let t = debut.map_or(1., |debut| mouvement::avancee(debut, cx));
    let mut ombre: BoxShadow = contour(c.ombre.opacity(0.5), px(0.));
    ombre.offset.y = e(6.);
    ombre.blur_radius = e(12.);
    let etat = etat.clone();
    Dialog::new(cx)
        .focus_handle(focus)
        .accessibility_label(nom)
        // Entrée ne ferme rien toute seule : les boutons de la fenêtre agissent.
        .on_ok(|_, _, _| false)
        .on_close(move |_, window, cx| etat.update(cx, |etat, cx| etat.fermer(window, cx)))
        .backdrop(DialogBackdrop::new().size_full().bg(c.voile).opacity(t))
        .popup(
            DialogPopup::new()
                .relative()
                .top(px(16. * (1. - t)))
                .opacity(t)
                .w(largeur)
                .rounded(jetons::RAYON_MODALE)
                .bg(c.b2)
                .shadow(vec![ombre, contour(c.filet, px(1.))])
                .child(mouvement::battement())
                .child(super::racine(cx).key_context(CONTEXTE).child(contenu)),
        )
        .into_any_element()
}
