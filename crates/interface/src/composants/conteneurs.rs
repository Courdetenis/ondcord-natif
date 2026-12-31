//! Ossature des écrans : barre de titre, rail, colonne des salons, en-tête, carte vocale.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ElementId, FontWeight, Hsla, ImageSource, MouseButton,
    ObjectFit, Pixels, SharedString, Window, WindowControlArea, base::Button, div, img, prelude::*,
    px,
};

use super::{Bouton, Typo, bouton::Action, icone, logo};
use crate::{
    jetons::{self, e},
    theme::couleurs,
};

/// Barre de titre de 36 px avec les boutons de la fenêtre. La fenêtre doit demander à dessiner
/// elle-même ses décorations. Ses boutons ne sont pas des arrêts de tabulation, comme ceux des
/// systèmes : Alt+F4 et les raccourcis du bureau restent le chemin au clavier.
#[derive(IntoElement, Default)]
pub struct BarreTitre;

impl RenderOnce for BarreTitre {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let bouton = |nom: &'static str, dessin, zone: WindowControlArea| {
            // Sous Windows, le système agit seul sur ces zones : agir aussi le ferait deux fois.
            Button::new(nom)
                .accessibility_label(nom)
                .tab_stop(false)
                .w(px(46.))
                .h_full()
                .hover(|s| s.bg(if zone == WindowControlArea::Close { c.danger } else { c.b3 }))
                .window_control_area(zone)
                .child(icone(dessin, c.discret).size(e(3.5)))
                .when(!cfg!(windows), |b| {
                    b.on_click(move |_, window, _| match zone {
                        WindowControlArea::Min => window.minimize_window(),
                        WindowControlArea::Max => window.zoom_window(),
                        _ => window.remove_window(),
                    })
                })
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(e(2.))
            .w_full()
            .h(jetons::BARRE_TITRE)
            .bg(c.b0)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .gap(e(2.))
                    .h_full()
                    .pl(e(5.))
                    .when(cfg!(target_os = "macos"), |d| d.pl(px(80.)))
                    .window_control_area(WindowControlArea::Drag)
                    .when(!cfg!(windows), |d| {
                        d.on_mouse_down(MouseButton::Left, |ev, window, _| {
                            if ev.click_count == 2 {
                                window.zoom_window();
                            } else {
                                window.start_window_move();
                            }
                        })
                    })
                    .child(logo(e(4.5), if c.clair { c.accent_fort() } else { c.voix }))
                    .child(div().titre((px(14.), jetons::TEXTE.1)).child("OndCord")),
            )
            // macOS garde ses trois boutons, à gauche.
            .when(!cfg!(target_os = "macos"), |d| {
                d.child(bouton("Réduire", "minus", WindowControlArea::Min))
                    .child(bouton("Agrandir", "square", WindowControlArea::Max))
                    .child(bouton("Fermer", "x", WindowControlArea::Close))
            })
    }
}

/// Rail des serveurs, 72 px. Reçoit des [`super::PastilleServeur`] et des [`separateur_rail`].
#[derive(IntoElement, Default)]
pub struct RailServeurs {
    enfants: Vec<AnyElement>,
}

impl ParentElement for RailServeurs {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.enfants.extend(elements);
    }
}

impl RenderOnce for RailServeurs {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .id("rail")
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .gap(e(2.))
            .w(jetons::RAIL)
            .h_full()
            .pt(e(1.))
            .pb(e(2.))
            .overflow_y_scroll()
            .bg(couleurs(cx).b0)
            .children(self.enfants)
    }
}

/// Trait entre les messages privés et les serveurs.
pub fn separateur_rail(cx: &App) -> Div {
    div().flex_none().w(e(7.)).h(px(1.)).my(e(1.)).bg(couleurs(cx).filet)
}

/// Titre d'une section de la colonne : « Discussions », « Vocaux ».
#[derive(IntoElement)]
pub struct TitreSection {
    texte: SharedString,
    premier: bool,
}

impl TitreSection {
    pub fn new(texte: impl Into<SharedString>) -> Self {
        Self { texte: texte.into(), premier: false }
    }

    /// Sous l'en-tête, la marge est réduite.
    pub fn premier(mut self) -> Self {
        self.premier = true;
        self
    }
}

impl RenderOnce for TitreSection {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .flex_none()
            .px(e(3.))
            .mt(e(if self.premier { 2. } else { 5. }))
            .mb(e(1.5))
            .taille(jetons::TEXTE_SECONDAIRE)
            .font_weight(FontWeight::MEDIUM)
            .text_color(couleurs(cx).discret)
            .child(self.texte)
    }
}

/// Colonne de 248 px : en-tête, contenu qui défile, pied fixe.
#[derive(IntoElement)]
pub struct ColonneSalons {
    banniere: Option<ImageSource>,
    titre: SharedString,
    menu: Option<Action>,
    contenu: Vec<AnyElement>,
    pied: Vec<AnyElement>,
}

impl ColonneSalons {
    pub fn new(titre: impl Into<SharedString>) -> Self {
        Self {
            titre: titre.into(),
            banniere: None,
            menu: None,
            contenu: Vec::new(),
            pied: Vec::new(),
        }
    }

    pub fn banniere(mut self, image: ImageSource) -> Self {
        self.banniere = Some(image);
        self
    }

    /// Rend l'en-tête cliquable, avec son chevron.
    pub fn menu(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.menu = Some(Rc::new(f));
        self
    }

    /// Bloc ancré en bas : appel en cours, carte de la personne.
    pub fn pied(mut self, element: impl IntoElement) -> Self {
        self.pied.push(element.into_any_element());
        self
    }
}

impl ParentElement for ColonneSalons {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.contenu.extend(elements);
    }
}

impl RenderOnce for ColonneSalons {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let halo = c.halo(c.b1, c.texte);
        let illustre = self.banniere.is_some();
        let titre = div().min_w_0().truncate().map(|d| match illustre {
            // L'étiquette jaune de la bannière.
            true => d
                .titre_etroit(jetons::TITRE_20)
                .rounded(jetons::RAYON_PETIT)
                .px(e(2.5))
                .bg(c.voix)
                .text_color(c.sur_accent),
            false => d.titre(jetons::TITRE_18),
        });
        let titre = titre.child(self.titre.clone());
        let entete = match self.menu {
            Some(menu) => Button::new("menu-colonne")
                .accessibility_label(format!("Menu de {}", self.titre))
                .justify_between()
                .w_full()
                .h(e(10.))
                .pl(e(3.))
                .pr(e(2.))
                .rounded(jetons::RAYON_LIGNE)
                .cursor_pointer()
                .hover(move |s| s.bg(if illustre { c.b3.opacity(0.3) } else { c.b3 }))
                .focus_visible(|s| s.shadow(halo))
                .child(titre)
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .when(illustre, |d| d.bg(c.bulle).size(e(7.)).rounded(jetons::RAYON_PETIT))
                        .child(
                            icone("caret-down", if illustre { c.blanc } else { c.discret })
                                .size(e(4.)),
                        ),
                )
                .on_click(move |ev, w, cx| menu(ev, w, cx))
                .into_any_element(),
            None => div().w_full().px(e(3.)).child(titre).into_any_element(),
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(jetons::COLONNE_SALONS)
            .h_full()
            .px(e(2.))
            .rounded_tl(jetons::RAYON_IMAGE)
            .bg(c.b1)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(if illustre { e(25.) } else { jetons::ENTETE })
                    .when_some(self.banniere, |d, image| {
                        d.relative()
                            .overflow_hidden()
                            .rounded_tl(jetons::RAYON_IMAGE)
                            .items_end()
                            .pb(e(1.))
                            .child(
                                img(image)
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .size_full()
                                    .object_fit(ObjectFit::Cover),
                            )
                    })
                    .mx(-e(2.))
                    .px(e(2.))
                    .border_b_1()
                    .border_color(c.filet)
                    .child(entete),
            )
            .child(
                div()
                    .id("colonne")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(self.contenu),
            )
            .children(self.pied)
    }
}

/// En-tête de la zone centrale : icône, titre, actions à droite.
#[derive(IntoElement)]
pub struct EnTete {
    icone: Option<&'static str>,
    titre: SharedString,
    actions: Vec<AnyElement>,
}

impl EnTete {
    pub fn new(icone: Option<&'static str>, titre: impl Into<SharedString>) -> Self {
        Self { icone, titre: titre.into(), actions: Vec::new() }
    }
}

impl ParentElement for EnTete {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.actions.extend(elements);
    }
}

impl RenderOnce for EnTete {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(e(3.))
            .w_full()
            .h(jetons::ENTETE)
            .pl(e(6.))
            .pr(e(3.))
            .border_b_1()
            .border_color(c.filet)
            .when_some(self.icone, |d, nom| d.child(icone(nom, c.discret)))
            .child(div().titre(jetons::TITRE_20).flex_1().min_w_0().truncate().child(self.titre))
            .children(self.actions)
    }
}

/// Salon vocal occupé, dans le panneau de droite.
#[derive(IntoElement)]
pub struct CarteSalonVocal {
    id: ElementId,
    nom: SharedString,
    visuel: Option<AnyElement>,
    presents: usize,
    depuis: Option<String>,
    ouvrir: Option<Action>,
}

impl CarteSalonVocal {
    pub fn new(id: impl Into<ElementId>, nom: impl Into<SharedString>, presents: usize) -> Self {
        let nom = nom.into();
        Self { id: id.into(), nom, visuel: None, presents, depuis: None, ouvrir: None }
    }

    /// La pièce, déjà à la taille de la carte et arrondie en haut.
    pub fn visuel(mut self, image: impl IntoElement) -> Self {
        self.visuel = Some(image.into_any_element());
        self
    }

    /// Depuis quand le salon est occupé : « 1 h 12 ».
    pub fn depuis(mut self, depuis: Option<String>) -> Self {
        self.depuis = depuis;
        self
    }

    pub fn on_ouvrir(mut self, f: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> Self {
        self.ouvrir = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for CarteSalonVocal {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let visuel = match self.visuel {
            Some(visuel) => visuel,
            None => div()
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .h(e(31.))
                .child(icone("couch", c.discret).size(e(8.)))
                .into_any_element(),
        };
        let presents = match (self.presents, self.depuis) {
            (0, _) => "Personne en vocal".to_string(),
            (n, Some(depuis)) => format!("{n} en vocal, {depuis}"),
            (n, None) => format!("{n} en vocal"),
        };
        div()
            .id(self.id)
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .rounded(jetons::RAYON_IMAGE)
            .bg(c.b3)
            .child(visuel)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(e(2.))
                    .p(e(2.5))
                    .pl(e(3.5))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div().font_weight(FontWeight::SEMIBOLD).truncate().child(self.nom),
                            )
                            .child(
                                div()
                                    .taille(jetons::TEXTE_SECONDAIRE)
                                    .text_color(c.secondaire)
                                    .child(presents),
                            ),
                    )
                    .child(match self.ouvrir {
                        Some(f) => Bouton::new("ouvrir", "Ouvrir")
                            .principal()
                            .on_click(move |ev, w, cx| f(ev, w, cx)),
                        None => Bouton::new("ouvrir", "Ouvrir").principal().desactive(true),
                    }),
            )
    }
}

/// Contour rond autour d'un élément `relative` de ce rayon, détaché de `ecart`.
/// Une ombre étalée garderait le rayon de l'élément : un cercle aurait un anneau carré.
pub fn cerne(rayon: Pixels, ecart: Pixels, epaisseur: Pixels, couleur: Hsla) -> Div {
    let debord = ecart + epaisseur;
    div()
        .absolute()
        .top(-debord)
        .left(-debord)
        .right(-debord)
        .bottom(-debord)
        .rounded(rayon + debord)
        .border(epaisseur)
        .border_color(couleur)
}
