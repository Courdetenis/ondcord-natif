use std::rc::Rc;

use crate::composants::mouvement;
use gpui_kit::{
    AnyView, App, ClickEvent, ElementId, FontWeight, Pixels, Render, SharedString, Window,
    base::Button, div, prelude::*, px,
};

use super::{Typo, icone, icone_pleine};
use crate::{
    jetons::{self, e},
    theme::{couleurs, filet_interieur, tranche},
};

/// Ce que dit une fonction pas encore branchée au serveur ou au média.
pub(crate) const INDISPONIBLE: &str = "Pas encore disponible";

pub(crate) type Action = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Variante {
    Principal,
    Secondaire,
    Danger,
    /// Texte rouge : une sortie qui ne détruit rien.
    Sortie,
}

/// Bouton avec texte. Secondaire par défaut ; une seule action principale par zone.
#[derive(IntoElement)]
pub struct Bouton {
    id: ElementId,
    texte: SharedString,
    variante: Variante,
    grand: bool,
    icone: Option<&'static str>,
    desactive: bool,
    action: Option<Action>,
}

impl Bouton {
    pub fn new(id: impl Into<ElementId>, texte: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            texte: texte.into(),
            variante: Variante::Secondaire,
            grand: false,
            icone: None,
            desactive: false,
            action: None,
        }
    }

    pub fn principal(mut self) -> Self {
        self.variante = Variante::Principal;
        self
    }

    pub fn danger(mut self) -> Self {
        self.variante = Variante::Danger;
        self
    }

    pub fn sortie(mut self) -> Self {
        self.variante = Variante::Sortie;
        self
    }

    /// 40 px de haut au lieu de 36.
    pub fn grand(mut self) -> Self {
        self.grand = true;
        self
    }

    /// Icône pleine avant le texte.
    pub fn icone(mut self, nom: &'static str) -> Self {
        self.icone = Some(nom);
        self
    }

    pub fn desactive(mut self, desactive: bool) -> Self {
        self.desactive = desactive;
        self
    }

    pub fn on_click(
        mut self,
        action: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some(Rc::new(action));
        self
    }
}

impl RenderOnce for Bouton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let (fond, texte, interieur) = match self.variante {
            Variante::Principal => (c.accent, c.sur_accent, vec![tranche(c.accent, px(-3.))]),
            Variante::Secondaire => (c.b3, c.texte, filet_interieur(c.filet, px(1.))),
            Variante::Sortie => (c.b3, c.erreur, filet_interieur(c.filet, px(1.))),
            Variante::Danger => (c.danger, c.sur_danger, Vec::new()),
        };
        let halo = c.focus();
        Button::new(self.id)
            .accessibility_label(self.texte.clone())
            .disabled(self.desactive)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(e(2.))
            .h(if self.grand { jetons::CONTROLE_GRAND } else { jetons::CONTROLE })
            .px(e(if self.grand { 5. } else { 4. }))
            .rounded(jetons::RAYON_CONTROLE)
            .bg(fond)
            .text_color(texte)
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .shadow(interieur)
            .when(self.variante == Variante::Principal, |b| {
                b.pb(px(3.)).font_weight(FontWeight::BOLD)
            })
            .relative()
            .when(!self.desactive, |b| {
                b.cursor_pointer()
                    .hover(|s| s.opacity(0.92))
                    // S'enfonce sous le doigt.
                    .active(|s| s.top(px(1.)).opacity(0.85))
            })
            .when(self.desactive, |b| b.opacity(0.45))
            .focus_visible(|s| s.shadow(halo))
            .when_some(self.icone, |b, nom| b.child(icone_pleine(nom, texte)))
            .child(self.texte)
            .when_some(self.action, |b, action| b.on_click(move |ev, w, cx| action(ev, w, cx)))
    }
}

/// Bouton réduit à son icône. Le nom sert aux lecteurs d'écran et à l'infobulle.
#[derive(IntoElement)]
pub struct BoutonIcone {
    id: ElementId,
    icone: &'static str,
    nom: SharedString,
    actif: bool,
    /// Largeur et taille d'icône dans un champ, icône en texte discret.
    champ: Option<(Pixels, Pixels)>,
    indisponible: bool,
    action: Option<Action>,
}

impl BoutonIcone {
    pub fn new(
        id: impl Into<ElementId>,
        icone: &'static str,
        nom: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            icone,
            nom: nom.into(),
            actif: false,
            champ: None,
            indisponible: false,
            action: None,
        }
    }

    /// Élément sélectionné : fond et icône pleine.
    pub fn actif(mut self, actif: bool) -> Self {
        self.actif = actif;
        self
    }

    /// Grisé, avec « Pas encore disponible ».
    pub(crate) fn indisponible(mut self, indisponible: bool) -> Self {
        self.indisponible = indisponible;
        self
    }

    pub(crate) fn dans_champ(mut self, largeur: Pixels, icone: Pixels) -> Self {
        self.champ = Some((largeur, icone));
        self
    }

    pub fn on_click(
        mut self,
        action: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some(Rc::new(action));
        self
    }
}

impl RenderOnce for BoutonIcone {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let halo = c.focus();
        let repos = if self.champ.is_some() { c.discret } else { c.secondaire };
        let dessin =
            if self.actif { icone_pleine(self.icone, c.texte) } else { icone(self.icone, repos) };
        let (largeur, taille) = self.champ.unwrap_or((jetons::CONTROLE, jetons::ICONE));
        let id = self.id.clone();
        Button::new(self.id)
            .accessibility_label(self.nom.clone())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(largeur)
            .h(jetons::CONTROLE)
            .rounded(jetons::RAYON_LIGNE)
            .disabled(self.indisponible)
            .when(self.indisponible, |b| b.opacity(0.45))
            .when(!self.indisponible, |b| b.cursor_pointer())
            .when(self.actif, |b| b.bg(c.b3))
            .map(|b| mouvement::survol(b, id, jetons::RAYON_LIGNE, c.b3, window, cx))
            .focus_visible(|s| s.shadow(halo))
            .tooltip(infobulle(if self.indisponible { INDISPONIBLE.into() } else { self.nom }))
            .child(dessin.size(taille))
            .when_some(self.action, |b, action| b.on_click(move |ev, w, cx| action(ev, w, cx)))
    }
}

struct Infobulle(SharedString);

impl Render for Infobulle {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        super::racine(cx)
            .taille(jetons::TEXTE_SECONDAIRE)
            .px(e(2.))
            .py(e(1.))
            .rounded(jetons::RAYON_LIGNE)
            .bg(c.texte)
            .text_color(c.b0)
            .child(div().child(self.0.clone()))
    }
}

/// À passer à `.tooltip(…)`.
pub fn infobulle(
    texte: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let texte = texte.into();
    move |_, cx| cx.new(|_| Infobulle(texte.clone())).into()
}
