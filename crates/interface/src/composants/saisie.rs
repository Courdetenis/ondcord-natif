//! Champ d'écriture d'un salon : plusieurs lignes, Entrée envoie, Maj+Entrée va à la ligne.

use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, Render, Role,
    SharedString, Subscription, Window,
    base::input::{
        IndentInline, InputAccessibility, InputEditorStyle, InputEvent, OutdentInline, Textarea,
        TextareaState,
    },
    div,
    prelude::*,
};
use protocole::limites::MESSAGE_MAX;

use super::{BoutonIcone, Typo};
use crate::{
    jetons::{self, e},
    theme::{contour, couleurs},
};

/// À partir de là, le compteur de caractères s'affiche.
const COMPTEUR_DES: usize = MESSAGE_MAX - 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvenementSaisie {
    /// Texte non vide, d'au plus `MESSAGE_MAX` caractères. Le champ est déjà vidé.
    Envoyer(String),
    /// Le texte vient de changer : à signaler aux autres, sans le faire à chaque frappe.
    Ecrit,
    Joindre,
    Gif,
    Autocollant,
    Emoji,
}

pub struct Saisie {
    etat: Entity<TextareaState>,
    ecrivent: Vec<SharedString>,
    longueur: usize,
    _abonnement: Subscription,
}

impl EventEmitter<EvenementSaisie> for Saisie {}

impl Focusable for Saisie {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.etat.focus_handle(cx)
    }
}

impl Saisie {
    pub fn new(
        indication: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let indication = indication.into();
        let etat = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(indication)
                .auto_grow(1, 8)
                .submit_on_enter(true)
        });
        let _abonnement =
            cx.subscribe_in(&etat, window, |saisie, etat, evenement, window, cx| match evenement {
                InputEvent::PressEnter { shift: false, .. } => saisie.envoyer(window, cx),
                InputEvent::Change => {
                    saisie.longueur = etat.read(cx).value().chars().count();
                    if saisie.longueur > 0 {
                        cx.emit(EvenementSaisie::Ecrit);
                    }
                    cx.notify();
                }
                InputEvent::Focus | InputEvent::Blur => cx.notify(),
                InputEvent::PressEnter { .. } => {}
            });
        Self { etat, ecrivent: Vec::new(), longueur: 0, _abonnement }
    }

    /// Le texte en cours, pour le garder en changeant de salon.
    pub fn texte(&self, cx: &App) -> SharedString {
        self.etat.read(cx).value()
    }

    pub fn definir_texte(&mut self, texte: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.longueur = texte.chars().count();
        self.etat.update(cx, |etat, cx| etat.set_value(texte.to_string(), window, cx));
        cx.notify();
    }

    /// Les personnes en train d'écrire.
    pub fn ecrivent(&mut self, noms: Vec<SharedString>, cx: &mut Context<Self>) {
        if self.ecrivent != noms {
            self.ecrivent = noms;
            cx.notify();
        }
    }

    fn envoyer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let valeur = self.etat.read(cx).value();
        // Un message trop long reste dans le champ : rien n'est coupé en silence.
        if valeur.trim().is_empty() || valeur.chars().count() > MESSAGE_MAX {
            return;
        }
        let texte = valeur.trim_start_matches('\n').trim_end().to_string();
        self.definir_texte("", window, cx);
        cx.emit(EvenementSaisie::Envoyer(texte));
    }

    fn outil(
        &self,
        icone: &'static str,
        nom: &'static str,
        evenement: EvenementSaisie,
        cx: &mut Context<Self>,
    ) -> BoutonIcone {
        let vue = cx.entity();
        BoutonIcone::new(nom, icone, nom).on_click(move |_, _, cx| {
            vue.update(cx, |_, cx| cx.emit(evenement.clone()));
        })
    }
}

/// « Zélie écrit », « Zélie et Nono écrivent ».
fn phrase_ecriture(noms: &[SharedString]) -> Option<String> {
    match noms {
        [] => None,
        [un] => Some(format!("{un} écrit")),
        [un, deux] => Some(format!("{un} et {deux} écrivent")),
        _ => Some("Plusieurs personnes écrivent".into()),
    }
}

impl Render for Saisie {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        self.etat.update(cx, |etat, _| {
            let vu = etat.presentation();
            etat.set_accessibility(
                InputAccessibility::new(Some(Role::MultilineTextInput))
                    .with_label(Some(vu.placeholder().clone())),
            );
            etat.set_editor_style(InputEditorStyle {
                foreground: c.texte,
                muted_foreground: c.discret,
                caret: c.accent,
                selection: c.accent.opacity(0.35),
                ..Default::default()
            });
        });
        let focus = self.etat.focus_handle(cx);
        let focalise = focus.is_focused(window);
        let trop = self.longueur > MESSAGE_MAX;

        let boite = div()
            .id("saisie")
            .flex()
            .items_end()
            .gap(e(1.))
            .w_full()
            .px(e(1.5))
            .rounded(jetons::RAYON_CONTROLE)
            .bg(c.b3)
            .cursor_text()
            .when(focalise, |d| d.shadow(vec![contour(c.accent, e(0.5))]))
            .on_click(move |_, window, cx| window.focus(&focus, cx))
            // Tab déplace le focus au lieu d'indenter : on ne reste pas coincé dans le champ.
            .capture_action(|_: &IndentInline, window, cx| {
                window.focus_next(cx);
                cx.stop_propagation();
            })
            .capture_action(|_: &OutdentInline, window, cx| {
                window.focus_prev(cx);
                cx.stop_propagation();
            })
            .child(
                div().py(e(1.5)).child(
                    self.outil("plus", "Joindre un fichier", EvenementSaisie::Joindre, cx)
                        .dans_champ(e(9.), e(5.)),
                ),
            )
            .child(div().flex_1().min_w_0().py(e(3.25)).child(Textarea::new(&self.etat)))
            .child(
                div().flex().py(e(1.5)).children(
                    [
                        ("gif", "Envoyer un GIF", EvenementSaisie::Gif),
                        ("sticker", "Envoyer un autocollant", EvenementSaisie::Autocollant),
                        ("smiley", "Insérer un émoji", EvenementSaisie::Emoji),
                    ]
                    .map(|(icone, nom, evenement)| {
                        self.outil(icone, nom, evenement, cx).dans_champ(e(7.5), jetons::ICONE)
                    }),
                ),
            );

        div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .px(e(6.))
            .pb(e(6.))
            .child(boite)
            .child(
                // Toujours en place, pour que rien ne saute quand quelqu'un écrit.
                div()
                    .absolute()
                    .left(e(10.))
                    .right(e(6.))
                    .bottom(e(0.75))
                    .flex()
                    .justify_between()
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.discret)
                    .child(phrase_ecriture(&self.ecrivent).unwrap_or_default())
                    .when(self.longueur > COMPTEUR_DES, |d| {
                        d.child(
                            div()
                                .when(trop, |d| d.text_color(c.erreur))
                                .child(format!("{} / {MESSAGE_MAX}", self.longueur)),
                        )
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qui_ecrit() {
        let noms = ["Zélie", "Nono", "Kiwi"].map(SharedString::from);
        assert_eq!(phrase_ecriture(&noms[..0]), None);
        assert_eq!(phrase_ecriture(&noms[..1]).as_deref(), Some("Zélie écrit"));
        assert_eq!(phrase_ecriture(&noms[..2]).as_deref(), Some("Zélie et Nono écrivent"));
        assert_eq!(phrase_ecriture(&noms).as_deref(), Some("Plusieurs personnes écrivent"));
    }
}
