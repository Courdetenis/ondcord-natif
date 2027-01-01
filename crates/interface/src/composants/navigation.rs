//! Pastille de serveur, ligne de salon, membre en vocal.

use std::{rc::Rc, time::Duration};

use crate::composants::mouvement;
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, ClickEvent, ElementId, FontWeight, Hsla,
    ImageSource, MouseButton, MouseDownEvent, Pixels, Point, SharedString, Window, anchored,
    base::Button, deferred, div, img, prelude::*, px,
};

use super::{Avatar, Typo, anneau, bouton::Action, icone, icone_pleine, infobulle, pastille};
use crate::{
    jetons::{self, e},
    jeu::EnCours,
    theme::{contour, couleurs, melanger},
};

/// Clic droit, à l'endroit du curseur.
type ClicDroit = Rc<dyn Fn(Point<Pixels>, &mut Window, &mut App)>;
type Bulle = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// Délai d'une infobulle (`docs/08-details.md`).
const DELAI_BULLE: Duration = Duration::from_millis(400);
/// Le rebond d'une pastille à l'arrivée d'un non lu (`docs/09-animation.md`).
const REBOND: Duration = Duration::from_millis(500);

/// Pastille du rail : image de serveur ou icône (conversations, ajout).
#[derive(IntoElement)]
pub struct PastilleServeur {
    id: ElementId,
    nom: SharedString,
    image: Option<ImageSource>,
    icone: &'static str,
    selectionnee: bool,
    non_lus: u32,
    action: Option<Action>,
    clic_droit: Option<ClicDroit>,
    bulle: Option<Bulle>,
}

impl PastilleServeur {
    pub fn new(id: impl Into<ElementId>, nom: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            nom: nom.into(),
            image: None,
            icone: "plus",
            selectionnee: false,
            non_lus: 0,
            action: None,
            clic_droit: None,
            bulle: None,
        }
    }

    pub fn on_clic_droit(
        mut self,
        f: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.clic_droit = Some(Rc::new(f));
        self
    }

    /// Carte détaillée à droite, à la place de l'infobulle du nom.
    pub fn bulle(mut self, f: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.bulle = Some(Rc::new(f));
        self
    }

    pub fn image(mut self, image: impl Into<ImageSource>) -> Self {
        self.image = Some(image.into());
        self
    }

    pub fn icone(mut self, nom: &'static str) -> Self {
        self.icone = nom;
        self
    }

    pub fn selectionnee(mut self, selectionnee: bool) -> Self {
        self.selectionnee = selectionnee;
        self
    }

    pub fn non_lus(mut self, non_lus: u32) -> Self {
        self.non_lus = non_lus;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.action = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for PastilleServeur {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let halo = c.halo(c.b0, c.texte);
        // Survolée, puis montrée après le délai.
        let survol =
            window.use_keyed_state((self.id.clone(), "bulle"), cx, |_, _| (false, false)).clone();
        let carte =
            self.bulle.as_ref().filter(|_| survol.read(cx).1).map(|dessiner| dessiner(window, cx));
        // Le halo suit la forme de la vignette.
        let rayon = if self.image.is_some() { jetons::RAYON_IMAGE } else { jetons::RAYON_CONTROLE };
        let vignette = match self.image {
            Some(source) => {
                img(source).size(e(11.)).rounded(jetons::RAYON_IMAGE).into_any_element()
            }
            None => {
                let (fond, couleur) =
                    if self.selectionnee { (c.b4, c.texte) } else { (c.b3, c.secondaire) };
                let dessin = if self.selectionnee {
                    icone_pleine(self.icone, couleur)
                } else {
                    icone(self.icone, couleur)
                };
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(e(11.))
                    .rounded(jetons::RAYON_CONTROLE)
                    .bg(fond)
                    .child(dessin.size(e(5.5)))
                    .into_any_element()
            }
        };
        let halo_survol = halo.clone();
        let id = self.id.clone();
        // Ce qui était non lu au dernier dessin, et combien de rebonds ont été joués.
        let non_lus = self.non_lus;
        let vus = window.use_keyed_state((id.clone(), "rebond"), cx, |_, _| (non_lus, 0_usize));
        let rebonds = vus.update(cx, |(avant, rebonds), _| {
            if non_lus > *avant {
                *rebonds += 1;
            }
            *avant = non_lus;
            *rebonds
        });
        // Deux sauts qui s'amortissent ; rien au premier dessin, rien au repos.
        let vignette = div().relative().child(vignette);
        let vignette = match rebonds {
            0 => vignette.into_any_element(),
            n => vignette
                .with_animation(("rebond", n), Animation::new(REBOND), |d, t| {
                    d.top(-e(2.5) * ((t * std::f32::consts::TAU).sin().abs() * (1. - t)))
                })
                .into_any_element(),
        };
        div()
            .id((self.id.clone(), "pastille"))
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .w(jetons::RAIL)
            .h(e(12.))
            .when_some(self.clic_droit, |d, f| {
                d.on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                    f(ev.position, window, cx);
                })
            })
            .when(self.bulle.is_some(), |d| {
                d.on_hover(move |dessus: &bool, _, cx| {
                    let dessus = *dessus;
                    survol.update(cx, |s, cx| {
                        *s = (dessus, false);
                        cx.notify();
                    });
                    if dessus {
                        let survol = survol.downgrade();
                        cx.spawn(async move |cx| {
                            cx.background_executor().timer(DELAI_BULLE).await;
                            _ = survol.update(cx, |s, cx| {
                                if s.0 {
                                    s.1 = true;
                                    cx.notify();
                                }
                            });
                        })
                        .detach();
                    }
                })
            })
            .children(carte.map(|carte| {
                div().absolute().left(jetons::RAIL).top_0().child(
                    deferred(anchored().snap_to_window_with_margin(e(2.)).child(carte))
                        .with_priority(1),
                )
            }))
            .child(
                Button::new(self.id)
                    .accessibility_label(self.nom.clone())
                    .size(e(11.))
                    .rounded(rayon)
                    .cursor_pointer()
                    .when(self.bulle.is_none(), |b| b.tooltip(infobulle(self.nom.clone())))
                    .hover(|s| s.shadow(halo_survol))
                    .focus_visible(|s| s.shadow(halo))
                    .when_some(self.action, |b, f| b.on_click(move |e, w, cx| f(e, w, cx)))
                    .child(vignette),
            )
            .child(mouvement::ressort(
                (id, "repere"),
                self.selectionnee,
                div().absolute().left_0().w(px(4.)).rounded_r(e(1.)).bg(c.accent),
                |d, v| d.top(e(6.) - e(3.5) * v).h(e(7.) * v.max(0.)),
            ))
            .when(self.non_lus > 0, |b| {
                b.child(
                    div()
                        .absolute()
                        .right(e(2.))
                        .bottom(-px(2.))
                        .min_w(e(5.))
                        .h(e(5.))
                        .rounded(e(2.5))
                        .bg(c.accent)
                        .text_color(c.sur_accent)
                        .text_center()
                        .taille((jetons::TEXTE_SECONDAIRE.0, e(5.)))
                        .font_weight(FontWeight::SEMIBOLD)
                        .shadow(vec![contour(c.b0, px(3.))])
                        .child(self.non_lus.to_string()),
                )
            })
    }
}

/// Ligne de la colonne des salons ou des réglages.
#[derive(IntoElement)]
pub struct LigneSalon {
    id: ElementId,
    nom: SharedString,
    icone: &'static str,
    tuile: Option<Hsla>,
    selectionnee: bool,
    vive: bool,
    muette: bool,
    non_lus: u32,
    detail: Option<String>,
    action: Option<Action>,
    clic_droit: Option<ClicDroit>,
}

impl LigneSalon {
    pub fn new(
        id: impl Into<ElementId>,
        icone: &'static str,
        nom: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            nom: nom.into(),
            icone,
            tuile: None,
            selectionnee: false,
            vive: false,
            muette: false,
            non_lus: 0,
            detail: None,
            action: None,
            clic_droit: None,
        }
    }

    /// Icône dans un carré de couleur, comme dans les réglages.
    pub fn tuile(mut self, couleur: Hsla) -> Self {
        self.tuile = Some(couleur);
        self
    }

    pub fn selectionnee(mut self, selectionnee: bool) -> Self {
        self.selectionnee = selectionnee;
        self
    }

    pub fn non_lus(mut self, non_lus: u32) -> Self {
        self.non_lus = non_lus;
        self
    }

    /// En silence : grisée, la pastille ne compte que les mentions.
    pub fn muette(mut self, muette: bool) -> Self {
        self.muette = muette;
        self
    }

    pub fn on_clic_droit(
        mut self,
        f: impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.clic_droit = Some(Rc::new(f));
        self
    }

    /// Texte discret à droite : les places d'un salon vocal occupé.
    pub fn detail(mut self, detail: Option<String>) -> Self {
        self.detail = detail;
        self
    }

    /// Mise en avant sans compteur : un salon vocal occupé.
    pub fn vive(mut self, vive: bool) -> Self {
        self.vive = vive;
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.action = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for LigneSalon {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let halo = c.halo(c.b1, c.texte);
        let vive = !self.muette && (self.vive || self.non_lus > 0);
        let marquee = self.selectionnee || vive;
        let fond_choisi = melanger(c.accent, c.b1, 0.26);
        let dessin = match self.tuile {
            Some(couleur) => div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(e(6.))
                .rounded(jetons::RAYON_PETIT)
                .bg(couleur)
                .child(icone_pleine(self.icone, c.sur_pad).size(e(4.)))
                .into_any_element(),
            None if self.selectionnee => {
                icone_pleine(self.icone, if c.clair { c.accent_fort() } else { c.accent })
                    .into_any_element()
            }
            None => icone(self.icone, if marquee { c.texte } else { c.discret }).into_any_element(),
        };
        let id = self.id.clone();
        let nom_lu: SharedString = match self.muette {
            true => format!("{}, en silence", self.nom).into(),
            false => self.nom.clone(),
        };
        Button::new(self.id)
            .accessibility_label(nom_lu)
            .selected(self.selectionnee)
            .when(self.muette && !self.selectionnee, |b| b.opacity(0.5))
            .flex_none()
            .justify_start()
            .gap(e(2.5))
            .w_full()
            .mb(px(2.))
            .taille(jetons::TEXTE)
            .h(if self.tuile.is_some() { e(9.5) } else { e(8.5) })
            .px(e(3.))
            .rounded(jetons::RAYON_LIGNE)
            .cursor_pointer()
            .text_color(if marquee { c.texte } else { c.secondaire })
            .map(|b| {
                if self.selectionnee {
                    b.bg(fond_choisi).font_weight(FontWeight::SEMIBOLD)
                } else {
                    mouvement::survol(b, id, jetons::RAYON_LIGNE, c.b3, window, cx)
                }
            })
            .when(!self.selectionnee && vive, |b| b.font_weight(FontWeight::SEMIBOLD))
            .focus_visible(|s| s.shadow(halo))
            .child(dessin)
            .child(div().flex_1().min_w_0().truncate().child(self.nom))
            .when_some(self.detail, |b, detail| {
                b.child(
                    div()
                        .flex_none()
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .font_weight(FontWeight::NORMAL)
                        .text_color(if self.selectionnee { c.secondaire } else { c.discret })
                        .child(detail),
                )
            })
            .when(self.non_lus > 0, |b| b.child(pastille(self.non_lus, c)))
            .when_some(self.action, |b, f| b.on_click(move |ev, w, cx| f(ev, w, cx)))
            .when_some(self.clic_droit, |b, f| {
                b.on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                    f(ev.position, window, cx);
                })
            })
    }
}

/// Personne présente dans un salon vocal, sous la ligne du salon.
#[derive(IntoElement)]
pub struct LigneMembreVocal {
    id: ElementId,
    nom: SharedString,
    image: Option<ImageSource>,
    niveau: f32,
    jeu: Option<EnCours>,
    icones: Vec<&'static str>,
    action: Option<Action>,
}

impl LigneMembreVocal {
    pub fn new(
        id: impl Into<ElementId>,
        nom: impl Into<SharedString>,
        image: Option<ImageSource>,
    ) -> Self {
        Self {
            id: id.into(),
            nom: nom.into(),
            image,
            niveau: 0.,
            jeu: None,
            icones: Vec::new(),
            action: None,
        }
    }

    /// Niveau de voix de 0 à 1 ; 0 : silence.
    pub fn parle(mut self, niveau: f32) -> Self {
        self.niveau = niveau;
        self
    }

    /// Une manette avant les autres icônes, le nom du jeu dans son infobulle.
    pub(crate) fn jeu(mut self, jeu: Option<EnCours>) -> Self {
        self.jeu = jeu;
        self
    }

    /// Icône d'état à droite : partage, enceintes, micro coupé.
    pub fn etat(mut self, icone: &'static str) -> Self {
        self.icones.push(icone);
        self
    }

    pub fn on_click(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.action = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for LigneMembreVocal {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let halo = c.halo(c.b1, c.texte);
        let parle = self.niveau > 0.;
        let avatar = Avatar::new(e(6.), self.image)
            .when(parle, |a| a.anneau(anneau(e(6.), self.niveau * 7., c.anneau)));
        let id = self.id.clone();
        let lu = match &self.jeu {
            Some(jeu) => format!("{}, joue à {}", self.nom, jeu.en_texte()).into(),
            None => self.nom.clone(),
        };
        let manette = self.jeu.map(|jeu| {
            div()
                .id("jeu")
                .flex_none()
                // La durée est celle du moment où l'infobulle s'ouvre.
                .tooltip(move |window, cx| {
                    infobulle(format!("Joue à {}", jeu.en_texte()))(window, cx)
                })
                .child(icone("game-controller", c.discret))
        });
        Button::new(self.id)
            .accessibility_label(lu)
            .flex_none()
            .justify_start()
            .gap(e(2.5))
            .w_full()
            .taille(jetons::TEXTE)
            .h(e(8.))
            .pl(e(10.))
            .pr(e(3.))
            .rounded(jetons::RAYON_LIGNE)
            .cursor_pointer()
            .text_color(if parle { c.texte } else { c.secondaire })
            .map(|b| mouvement::survol(b, id, jetons::RAYON_LIGNE, c.b3, window, cx))
            .focus_visible(|s| s.shadow(halo))
            .child(avatar)
            .child(div().flex_1().min_w_0().truncate().child(self.nom))
            .children(manette)
            .children(self.icones.into_iter().map(|nom| icone(nom, c.discret)))
            .when_some(self.action, |b, f| b.on_click(move |ev, w, cx| f(ev, w, cx)))
    }
}
