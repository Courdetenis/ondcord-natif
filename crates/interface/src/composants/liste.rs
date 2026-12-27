//! Liste déroulante : réglages audio, choix du micro et de la sortie.

use crate::composants::mouvement;
use gpui_kit::{
    App, Context, EventEmitter, FocusHandle, Focusable, KeyBinding, KeyDownEvent, NoAction, Render,
    Role, ScrollHandle, SharedString, Subscription, Window, base::Select, deferred, div,
    prelude::*, px,
};

use super::{Bouton, icone};
use crate::{
    jetons::{self, e},
    theme::{contour, couleurs},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvenementListe {
    /// Une autre option a été choisie.
    Choix(usize),
    /// Le bouton placé dans le champ (« Tester »).
    Action,
}

const HORS_LISTE: &str = "HorsListe";

pub(crate) fn initialiser(cx: &mut App) {
    cx.bind_keys(
        ["enter", "space"].map(|touche| KeyBinding::new(touche, NoAction {}, Some(HORS_LISTE))),
    );
}

/// Au clavier : Entrée, Espace ou une flèche ouvre ; les flèches, Début et Fin parcourent ;
/// Entrée choisit ; Échap referme.
pub struct ListeDeroulante {
    nom: SharedString,
    options: Vec<SharedString>,
    choisie: Option<usize>,
    surlignee: usize,
    ouverte: bool,
    indication: SharedString,
    icone: Option<&'static str>,
    action: Option<SharedString>,
    champ: FocusHandle,
    liste: FocusHandle,
    defilement: ScrollHandle,
    _abonnement: Subscription,
}

impl EventEmitter<EvenementListe> for ListeDeroulante {}

impl Focusable for ListeDeroulante {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.champ.clone()
    }
}

impl ListeDeroulante {
    /// `nom` est le nom accessible : « Micro », « Sortie ».
    pub fn new(
        nom: impl Into<SharedString>,
        options: Vec<SharedString>,
        choisie: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let liste = cx.focus_handle();
        // Quitter la liste, par Tab ou autrement, la referme.
        let _abonnement = cx.on_focus_out(&liste, window, |vue, _, _, cx| {
            vue.ouverte = false;
            cx.notify();
        });
        Self {
            nom: nom.into(),
            choisie: choisie.filter(|i| *i < options.len()),
            options,
            surlignee: 0,
            ouverte: false,
            indication: "Aucun appareil".into(),
            icone: None,
            action: None,
            champ: cx.focus_handle().tab_stop(true),
            liste,
            defilement: ScrollHandle::new(),
            _abonnement,
        }
    }

    pub fn icone(mut self, nom: &'static str) -> Self {
        self.icone = Some(nom);
        self
    }

    /// Bouton dans le champ, avant le chevron.
    pub fn action(mut self, texte: impl Into<SharedString>) -> Self {
        self.action = Some(texte.into());
        self
    }

    pub fn changer_action(&mut self, texte: Option<SharedString>, cx: &mut Context<Self>) {
        if self.action != texte {
            self.action = texte;
            cx.notify();
        }
    }

    /// Texte affiché quand rien n'est choisi.
    pub fn indication(mut self, texte: impl Into<SharedString>) -> Self {
        self.indication = texte.into();
        self
    }

    pub fn choisie(&self) -> Option<usize> {
        self.choisie
    }

    pub fn est_ouverte(&self) -> bool {
        self.ouverte
    }

    /// Remplace les options : un appareil branché ou débranché.
    pub fn definir(
        &mut self,
        options: Vec<SharedString>,
        choisie: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        let choisie = choisie.filter(|i| *i < options.len());
        if self.choisie == choisie && self.options == options {
            return;
        }
        self.choisie = choisie;
        self.surlignee = self.surlignee.min(options.len().saturating_sub(1));
        self.options = options;
        cx.notify();
    }

    fn surligner(&mut self, rang: usize, cx: &mut Context<Self>) {
        self.surlignee = rang.min(self.options.len().saturating_sub(1));
        self.defilement.scroll_to_item(self.surlignee);
        cx.notify();
    }

    fn basculer(&mut self, ouverte: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.ouverte = ouverte;
        if ouverte {
            self.surligner(self.choisie.unwrap_or(0), cx);
            window.focus(&self.liste, cx);
        } else if self.liste.is_focused(window) {
            window.focus(&self.champ, cx);
        }
        cx.notify();
    }

    fn valider(&mut self, rang: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.basculer(false, window, cx);
        if rang < self.options.len() && self.choisie != Some(rang) {
            self.choisie = Some(rang);
            cx.emit(EvenementListe::Choix(rang));
        }
    }
}

impl Render for ListeDeroulante {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::base::actions::{SelectDown, SelectUp};

        let c = couleurs(cx);
        let vue = cx.entity();
        let valeur = self.choisie.and_then(|i| self.options.get(i)).cloned();
        let focalise = self.champ.is_focused(window) && window.last_input_was_keyboard();

        let zone = div()
            .id("valeur")
            .flex()
            .items_center()
            .gap(e(3.))
            .size_full()
            .cursor_pointer()
            .on_click(cx.listener(|v, _, window, cx| v.basculer(!v.ouverte, window, cx)))
            .when_some(self.icone, |d, nom| d.child(icone(nom, c.discret)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(valeur.is_none(), |d| d.text_color(c.discret))
                    .child(valeur.clone().unwrap_or_else(|| self.indication.clone())),
            );

        let champ = div()
            .flex()
            .items_center()
            .gap(e(2.))
            .h(jetons::CHAMP)
            .pl(e(3.5))
            .rounded(jetons::RAYON_CONTROLE)
            .bg(c.b3)
            .when(focalise, |d| d.shadow(vec![contour(c.accent, e(0.5))]))
            .child(div().flex_1().min_w_0().h_full().child(zone))
            .when_some(self.action.clone(), |d, texte| {
                let vue = vue.clone();
                // Le contexte rend Entrée et Espace au bouton, que `Select` prendrait sinon.
                d.child(div().key_context(HORS_LISTE).child(Bouton::new("action", texte).on_click(
                    move |_, _, cx| vue.update(cx, |_, cx| cx.emit(EvenementListe::Action)),
                )))
            })
            .child(
                div()
                    .id("chevron")
                    .flex()
                    .items_center()
                    .h_full()
                    .pr(e(3.5))
                    .cursor_pointer()
                    .on_click(cx.listener(|v, _, window, cx| v.basculer(!v.ouverte, window, cx)))
                    .child(icone("caret-down", c.texte).size(e(4.))),
            );

        let options = self.options.iter().enumerate().map(|(i, option)| {
            let choisie = self.choisie == Some(i);
            div()
                .id(("option", i))
                .role(Role::ListBoxOption)
                .aria_label(option.clone())
                .aria_selected(choisie)
                .when(self.surlignee == i, |d| d.aria_active_descendant().bg(c.b4))
                .flex()
                .flex_none()
                .items_center()
                .gap(e(2.))
                .h(jetons::CONTROLE)
                .px(e(3.))
                .rounded(jetons::RAYON_LIGNE)
                .cursor_pointer()
                .on_mouse_move(cx.listener(move |v, _, _, cx| {
                    if v.surlignee != i {
                        v.surlignee = i;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |v, _, window, cx| v.valider(i, window, cx)))
                .child(div().flex_1().min_w_0().truncate().child(option.clone()))
                .when(choisie, |d| d.child(icone("check", c.accent).size(e(4.))))
        });

        // shortcut: la liste s'ouvre toujours vers le bas ; la retourner près du bord de la
        // fenêtre quand un écran en placera une tout en bas.
        let menu = div()
            .id("options")
            .track_focus(&self.liste)
            .key_context("Select")
            .on_action(cx.listener(|v, _: &SelectUp, _, cx| {
                v.surligner(v.surlignee.saturating_sub(1), cx);
            }))
            .on_action(cx.listener(|v, _: &SelectDown, _, cx| v.surligner(v.surlignee + 1, cx)))
            .on_key_down(cx.listener(|v, ev: &KeyDownEvent, _, cx| {
                match ev.keystroke.key.as_str() {
                    "home" => v.surligner(0, cx),
                    "end" => v.surligner(usize::MAX, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            // Un clic ailleurs ne fait que refermer.
            .on_mouse_down_out(cx.listener(|v, _, window, cx| {
                v.basculer(false, window, cx);
                cx.stop_propagation();
            }))
            .occlude()
            .flex()
            .flex_col()
            .gap(px(2.))
            .w_full()
            .max_h(e(80.))
            .overflow_y_scroll()
            .track_scroll(&self.defilement)
            .p(e(1.))
            .rounded(jetons::RAYON_CONTROLE)
            .bg(c.b3)
            .shadow(vec![contour(c.filet, px(1.))])
            .children(options);

        Select::new("liste")
            .open(self.ouverte)
            .focus_handle(&self.champ)
            .content_focus_handle(&self.liste)
            .accessibility_label(self.nom.clone())
            .accessibility_value(valeur.clone().unwrap_or_else(|| self.indication.clone()))
            .on_open_change({
                let vue = vue.clone();
                move |ouverte, window, cx| vue.update(cx, |v, cx| v.basculer(ouverte, window, cx))
            })
            .on_confirm({
                let vue = vue.clone();
                move |window, cx| {
                    // `Select` redonne le focus à la liste juste après ce rappel : attendre.
                    let vue = vue.clone();
                    window.defer(cx, move |window, cx| {
                        vue.update(cx, |v, cx| v.valider(v.surlignee, window, cx))
                    });
                }
            })
            .relative()
            .w_full()
            .child(champ)
            .when(self.ouverte, |d| {
                d.child(
                    div()
                        .absolute()
                        .top_full()
                        .left_0()
                        .w_full()
                        .pt(e(1.))
                        .child(deferred(mouvement::menu(menu))),
                )
            })
    }
}
