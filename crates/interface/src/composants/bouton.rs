use std::{rc::Rc, time::Duration};

use crate::composants::mouvement;
use gpui_kit::{
    Animation, AnimationExt as _, AnyView, App, ClickEvent, ElementId, FontWeight, Hsla, Pixels,
    Render, SharedString, Window, base::Button, div, prelude::*, px,
};

use super::{Typo, icone, icone_pleine};
use crate::{
    jetons::{self, e},
    theme::{contour, couleurs, eclaircir, filet_interieur, relief},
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
    /// Et vrai si elle est pleine.
    icone: Option<(&'static str, bool)>,
    desactive: bool,
    attente: bool,
    en_fenetre: bool,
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
            attente: false,
            en_fenetre: false,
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
        self.icone = Some((nom, true));
        self
    }

    /// La même, au trait.
    pub(crate) fn icone_fine(mut self, nom: &'static str) -> Self {
        self.icone = Some((nom, false));
        self
    }

    pub fn desactive(mut self, desactive: bool) -> Self {
        self.desactive = desactive;
        self
    }

    /// Travail en cours : une petite onde devant le texte, et plus de clic.
    pub fn attente(mut self, attente: bool) -> Self {
        self.attente = attente;
        self
    }

    /// Dans une fenêtre ou un menu, un bouton secondaire monte d'un ton, en `b4`.
    pub fn en_fenetre(mut self) -> Self {
        self.en_fenetre = true;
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
            Variante::Principal => (c.accent, c.sur_accent, relief(c.accent)),
            Variante::Secondaire => (c.b3, c.texte, filet_interieur(c.filet, px(1.))),
            Variante::Sortie => (c.b3, c.erreur, filet_interieur(c.filet, px(1.))),
            Variante::Danger => (c.danger, c.sur_danger, relief(c.danger)),
        };
        let fond = match self.variante {
            Variante::Secondaire | Variante::Sortie if self.en_fenetre => c.b4,
            _ => fond,
        };
        let survol = match self.variante {
            Variante::Principal => eclaircir(c.accent, 1.1),
            Variante::Secondaire | Variante::Sortie if self.en_fenetre => eclaircir(c.b4, 1.1),
            Variante::Secondaire | Variante::Sortie => c.b4,
            Variante::Danger => c.danger_survol,
        };
        let plein = matches!(self.variante, Variante::Principal | Variante::Danger);
        let inerte = self.desactive || self.attente;
        let halo = c.focus();
        Button::new(self.id)
            .accessibility_label(self.texte.clone())
            .disabled(inerte)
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
            .when(plein, |b| b.pb(px(2.)).font_weight(FontWeight::BOLD))
            .relative()
            .when(!inerte, |b| {
                b.cursor_pointer()
                    .hover(move |s| s.bg(survol))
                    // S'enfonce sous le doigt.
                    .active(|s| s.top(px(1.)).opacity(0.85))
            })
            .when(self.desactive, |b| b.opacity(0.4))
            .focus_visible(|s| s.shadow(halo))
            .when(self.attente, |b| b.child(onde_d_attente(texte)))
            .when_some(self.icone.filter(|_| !self.attente), |b, (nom, pleine)| {
                b.child(if pleine { icone_pleine(nom, texte) } else { icone(nom, texte) })
            })
            .child(self.texte)
            .when_some(self.action, |b, action| b.on_click(move |ev, w, cx| action(ev, w, cx)))
    }
}

/// Cinq barres qui battent, comme sur la planche des états. Figées si les animations sont
/// réduites, et rien ne se dessine fenêtre cachée.
fn onde_d_attente(couleur: Hsla) -> impl IntoElement {
    div().flex().flex_none().items_center().gap(px(2.)).h(px(14.)).children((0..5_u32).map(
        move |i| {
            div().w(px(2.)).rounded(px(1.)).bg(couleur).h(px(8.)).with_animation(
                ("attente", i),
                Animation::new(Duration::from_millis(900)).repeat(),
                move |d, t| {
                    let phase = (t + f32::from(i as u8) * 0.17) * std::f32::consts::TAU;
                    d.h(px(9. + 5. * phase.sin()))
                },
            )
        },
    ))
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
            .when(self.indisponible, |b| b.opacity(0.4))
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
        let mut ombre = contour(c.ombre, px(0.));
        ombre.offset.y = e(2.);
        ombre.blur_radius = e(5.);
        super::racine(cx)
            .taille(jetons::TEXTE_PASTILLE)
            .font_weight(FontWeight::SEMIBOLD)
            .px(e(2.5))
            .py(e(1.25))
            .rounded(jetons::RAYON_LIGNE)
            .bg(c.texte)
            .text_color(if c.clair { c.blanc } else { c.bulle })
            .shadow(vec![ombre])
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
