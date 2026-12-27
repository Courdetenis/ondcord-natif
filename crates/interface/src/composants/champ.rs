use gpui_kit::{
    App, Entity, Focusable as _, Role, SharedString, Window,
    base::input::{Input, InputAccessibility, InputEditorStyle, InputState},
    div,
    prelude::*,
    px,
};

use super::{Typo, icone};
use crate::{
    jetons::{self, e},
    theme::{contour, couleurs, filet_interieur},
};

/// Le texte indicatif sert de nom aux lecteurs d'écran, qui ne lisent jamais un mot de passe.
pub(crate) fn nommer(etat: &mut InputState) {
    let vu = etat.presentation();
    etat.set_accessibility(
        InputAccessibility::new(Some(Role::TextInput))
            .with_label(Some(vu.placeholder().clone()))
            .with_value_exposed(!vu.is_masked()),
    );
}

/// Champ de texte sur une ligne. L'état (`InputState`) porte la valeur et le texte indicatif.
#[derive(IntoElement)]
pub struct Champ {
    etat: Entity<InputState>,
    icone: Option<&'static str>,
    erreur: Option<SharedString>,
}

impl Champ {
    pub fn new(etat: &Entity<InputState>) -> Self {
        Self { etat: etat.clone(), icone: None, erreur: None }
    }

    pub fn icone(mut self, nom: &'static str) -> Self {
        self.icone = Some(nom);
        self
    }

    /// Dit ce qui s'est passé et quoi faire.
    pub fn erreur(mut self, erreur: Option<SharedString>) -> Self {
        self.erreur = erreur;
        self
    }
}

impl RenderOnce for Champ {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        self.etat.update(cx, |etat, _| {
            nommer(etat);
            etat.set_editor_style(InputEditorStyle {
                foreground: c.texte,
                muted_foreground: c.discret,
                caret: c.accent,
                selection: c.accent.opacity(0.35),
                ..Default::default()
            });
        });
        let focus = self.etat.focus_handle(cx);
        let contour_champ = if focus.is_focused(window) {
            vec![contour(c.accent, px(2.))]
        } else if self.erreur.is_some() {
            vec![contour(c.erreur, px(2.))]
        } else {
            filet_interieur(c.filet, px(1.))
        };
        div()
            .flex()
            .flex_col()
            .gap(e(1.5))
            .child(
                div()
                    .id(("champ", self.etat.entity_id()))
                    .flex()
                    .items_center()
                    .gap(e(3.))
                    .h(jetons::CHAMP)
                    .px(e(3.5))
                    .rounded(jetons::RAYON_CONTROLE)
                    .bg(c.b3)
                    .shadow(contour_champ)
                    .cursor_text()
                    .on_click(move |_, window, cx| window.focus(&focus, cx))
                    .when_some(self.icone, |d, nom| d.child(icone(nom, c.discret)))
                    .child(div().flex_1().min_w_0().child(Input::new(&self.etat))),
            )
            .when_some(self.erreur, |d, message| {
                d.child(div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.erreur).child(message))
            })
    }
}
