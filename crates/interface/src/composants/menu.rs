//! Menu commun : clic droit et boutons à chevron. Un seul ouvert à la fois par fenêtre.
//!
//! `menu::ouvrir(position, entrees, window, cx)` depuis n'importe quel écran ; l'application le
//! dessine par-dessus tout. Règles : `docs/08-details.md`.

use std::{collections::HashMap, rc::Rc, time::Duration};

use gpui_kit::{
    AnyElement, App, BoxShadow, Context, Div, Entity, FocusHandle, FontWeight, Global,
    KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Point, Render, Role, SharedString, Task,
    Window, WindowId, anchored, base::slider::SliderState, deferred, div, prelude::*, px,
};

use super::{Typo as _, icone, icone_pleine, infobulle, mouvement, racine};
use crate::{
    jetons::{self, e},
    theme::{Couleurs, contour, couleurs, filet_interieur},
};

const LARGEUR: Pixels = px(248.);
const MARGE: Pixels = px(8.);
const DELAI_SOUS_MENU: Duration = Duration::from_millis(120);

type Agir = Rc<dyn Fn(&mut Window, &mut App)>;
type Dessiner = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

#[derive(Clone)]
enum Contenu {
    Agir(Agir),
    SousMenu(Rc<Vec<Entree>>),
    Titre,
    Filet,
    Libre(Dessiner),
    Curseur(Entity<SliderState>, Dessiner),
}

/// Ce qui montre qu'une ligne est choisie.
#[derive(Clone, Copy, PartialEq)]
enum Marque {
    Aucune,
    /// Coche à droite, seulement quand c'est choisi.
    Coche(bool),
    /// Un seul choix parmi plusieurs : rond à gauche.
    Radio(bool),
    /// Interrupteur : case à droite, vide ou cochée.
    Case(bool),
    /// Une option parmi d'autres à cocher : case à gauche, comme les ronds.
    CaseDevant(bool),
}

/// Une ligne de menu. Une action interdite par le rôle ne s'ajoute pas ; une action
/// impossible pour l'instant se grise avec [`Entree::grisee`].
#[derive(Clone)]
pub struct Entree {
    texte: SharedString,
    icone: Option<&'static str>,
    /// Couleur propre de l'icône, alors dessinée pleine : la présence.
    teinte: Option<gpui_kit::Hsla>,
    raccourci: Option<SharedString>,
    marque: Marque,
    detail: Option<SharedString>,
    suite: bool,
    large: Option<Pixels>,
    danger: bool,
    raison: Option<SharedString>,
    contenu: Contenu,
}

impl Entree {
    fn nouvelle(texte: impl Into<SharedString>, contenu: Contenu) -> Self {
        Self {
            texte: texte.into(),
            icone: None,
            teinte: None,
            raccourci: None,
            marque: Marque::Aucune,
            detail: None,
            suite: false,
            large: None,
            danger: false,
            raison: None,
            contenu,
        }
    }

    pub fn action(
        texte: impl Into<SharedString>,
        agir: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self::nouvelle(texte, Contenu::Agir(Rc::new(agir)))
    }

    /// Un seul niveau : un sous-menu n'en contient pas d'autre.
    pub fn sous_menu(texte: impl Into<SharedString>, entrees: Vec<Entree>) -> Self {
        Self::nouvelle(texte, Contenu::SousMenu(Rc::new(entrees)))
    }

    pub fn titre(texte: impl Into<SharedString>) -> Self {
        Self::nouvelle(texte, Contenu::Titre)
    }

    pub fn filet() -> Self {
        Self::nouvelle("", Contenu::Filet)
    }

    /// Un curseur de volume, une rangée de réactions. Le clavier passe par-dessus.
    pub fn libre(dessiner: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        Self::nouvelle("", Contenu::Libre(Rc::new(dessiner)))
    }

    /// Haut et bas pour atteindre le réglage, gauche et droite pour le modifier.
    pub fn curseur(
        etat: Entity<SliderState>,
        dessiner: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self::nouvelle("", Contenu::Curseur(etat, Rc::new(dessiner)))
    }

    pub fn icone(mut self, nom: &'static str) -> Self {
        self.icone = Some(nom);
        self
    }

    /// Une icône pleine qui garde sa couleur, même sur la ligne choisie.
    pub fn icone_teinte(mut self, nom: &'static str, couleur: gpui_kit::Hsla) -> Self {
        (self.icone, self.teinte) = (Some(nom), Some(couleur));
        self
    }

    pub fn raccourci(mut self, touches: impl Into<SharedString>) -> Self {
        self.raccourci = Some(touches.into());
        self
    }

    pub fn coche(mut self, cochee: bool) -> Self {
        self.marque = Marque::Coche(cochee);
        self
    }

    pub fn radio(mut self, choisie: bool) -> Self {
        self.marque = Marque::Radio(choisie);
        self
    }

    pub fn case(mut self, cochee: bool) -> Self {
        self.marque = Marque::Case(cochee);
        self
    }

    pub fn case_devant(mut self, cochee: bool) -> Self {
        self.marque = Marque::CaseDevant(cochee);
        self
    }

    /// Seconde ligne, plus petite : ce que le choix permet.
    pub fn detail(mut self, texte: impl Into<SharedString>) -> Self {
        self.detail = Some(texte.into());
        self
    }

    /// Chevron : l'action ouvre un autre menu à la place de celui-ci.
    pub fn suite(mut self) -> Self {
        self.suite = true;
        self
    }

    /// Largeur du sous-menu de cette ligne.
    pub fn large(mut self, largeur: Pixels) -> Self {
        self.large = Some(largeur);
        self
    }

    /// En rouge. Toujours en dernier, après un filet.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// Grise la ligne ; `raison` s'affiche au survol.
    pub fn grisee(mut self, raison: impl Into<SharedString>) -> Self {
        self.raison = Some(raison.into());
        self
    }

    fn choisissable(&self) -> bool {
        self.raison.is_none()
            && matches!(
                self.contenu,
                Contenu::Agir(_) | Contenu::SousMenu(_) | Contenu::Curseur(..)
            )
    }
}

struct Ouvert {
    position: Point<Pixels>,
    largeur: Pixels,
    entrees: Rc<Vec<Entree>>,
    /// Ligne en couleur du menu.
    ligne: Option<usize>,
    /// Le sous-menu de `ligne` est ouvert.
    sous_ouvert: bool,
    /// Ligne en couleur du sous-menu.
    sous_ligne: Option<usize>,
    /// La souris est sur le sous-menu, qui dépasse du menu.
    sur_sous_menu: bool,
    retour: Option<FocusHandle>,
    attente: Option<Task<()>>,
}

pub struct Menu {
    focus: FocusHandle,
    ouvert: Option<Ouvert>,
    sortie: Option<(Ouvert, Task<()>)>,
}

#[derive(Default)]
struct Menus(HashMap<WindowId, Entity<Menu>>);
impl Global for Menus {}

/// Ombre et filet d'un panneau qui flotte.
pub(crate) fn ombre(c: &Couleurs) -> Vec<BoxShadow> {
    let mut ombre = contour(c.ombre.opacity(0.5), px(0.));
    ombre.offset.y = e(3.);
    ombre.blur_radius = e(8.);
    vec![ombre, contour(c.filet, px(1.))]
}

/// Rend immédiatement le focus à la vue qui avait ouvert le menu.
pub fn fermer(window: &mut Window, cx: &mut App) {
    Menu::de(window, cx).update(cx, |menu, cx| menu.fermer(window, cx));
}

pub(crate) fn est_ouvert(window: &mut Window, cx: &mut App) -> bool {
    Menu::de(window, cx).read(cx).est_ouvert()
}

/// Ouvre le menu à `position`, en général celle du clic. Remplace celui qui était ouvert.
pub fn ouvrir(position: Point<Pixels>, entrees: Vec<Entree>, window: &mut Window, cx: &mut App) {
    ouvrir_large(position, LARGEUR, entrees, window, cx);
}

/// Le même, plus large que d'habitude (menus des maquettes 21 et 36).
pub fn ouvrir_large(
    position: Point<Pixels>,
    largeur: Pixels,
    entrees: Vec<Entree>,
    window: &mut Window,
    cx: &mut App,
) {
    if entrees.is_empty() {
        return;
    }
    Menu::de(window, cx).update(cx, |menu, cx| {
        menu.sortie = None;
        let retour = match menu.ouvert.take() {
            Some(avant) => avant.retour,
            None => window.focused(cx),
        };
        menu.ouvert = Some(Ouvert {
            position,
            largeur,
            entrees: Rc::new(entrees),
            ligne: None,
            sous_ouvert: false,
            sous_ligne: None,
            sur_sous_menu: false,
            retour,
            attente: None,
        });
        window.focus(&menu.focus, cx);
        cx.notify();
    });
}

/// Rang choisissable suivant, en boucle.
fn voisin(entrees: &[Entree], de: Option<usize>, avance: bool) -> Option<usize> {
    let n = entrees.len();
    let depart = de.unwrap_or(if avance { n.saturating_sub(1) } else { 0 });
    (1..=n)
        .map(|pas| if avance { (depart + pas) % n } else { (depart + n - pas) % n })
        .find(|i| entrees[*i].choisissable())
}

/// Ligne suivante dont le texte commence par `lettre`.
fn par_lettre(entrees: &[Entree], de: Option<usize>, lettre: &str) -> Option<usize> {
    let n = entrees.len();
    let depart = de.map_or(0, |i| i + 1);
    let lettre = lettre.to_lowercase();
    (0..n).map(|pas| (depart + pas) % n).find(|i| {
        entrees[*i].choisissable() && entrees[*i].texte.to_lowercase().starts_with(&lettre)
    })
}

fn rond(marque: Marque, survol: bool, c: Couleurs) -> Option<Div> {
    let Marque::Radio(choisi) = marque else { return None };
    let bord = match (survol, choisi) {
        (true, _) => c.sur_accent,
        (false, true) => c.accent,
        (false, false) => c.discret,
    };
    let rond = div().flex_none().size(e(4.5)).rounded_full().border_color(bord);
    Some(match choisi {
        true => rond.border(px(5.5)),
        false => rond.border(px(1.5)),
    })
}

fn case(cochee: bool, survol: bool, c: Couleurs) -> Div {
    let case =
        div().flex().flex_none().items_center().justify_center().size(e(4.5)).rounded(px(5.));
    match (cochee, survol) {
        (true, false) => case.bg(c.accent).child(icone("check", c.sur_accent).size(e(3.5))),
        (true, true) => case.bg(c.sur_accent).child(icone("check", c.accent).size(e(3.5))),
        (false, false) => case.border(px(1.5)).border_color(c.discret),
        (false, true) => case.border(px(1.5)).border_color(c.sur_accent),
    }
}

impl Menu {
    /// Celui de cette fenêtre. Seule l'application le dessine.
    pub(crate) fn de(window: &Window, cx: &mut App) -> Entity<Menu> {
        let fenetre = window.window_handle().window_id();
        if !cx.has_global::<Menus>() {
            cx.on_window_closed(|cx, id| {
                cx.default_global::<Menus>().0.remove(&id);
            })
            .detach();
        }
        if let Some(menu) = cx.default_global::<Menus>().0.get(&fenetre) {
            return menu.clone();
        }
        let menu = cx.new(|cx| Menu { focus: cx.focus_handle(), ouvert: None, sortie: None });
        cx.default_global::<Menus>().0.insert(fenetre, menu.clone());
        menu
    }

    pub fn est_ouvert(&self) -> bool {
        self.ouvert.is_some()
    }

    fn fermer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mut ouvert) = self.ouvert.take() {
            if let Some(retour) = ouvert.retour.take() {
                window.focus(&retour, cx);
            }
            // Les contrôles libres possèdent leurs propres gestionnaires de clic.
            // Seules les listes dont on peut rendre une copie inerte restent visibles.
            if !cx.reduce_motion()
                && window.is_visible()
                && !ouvert
                    .entrees
                    .iter()
                    .any(|e| matches!(e.contenu, Contenu::Libre(_) | Contenu::Curseur(..)))
            {
                ouvert.attente = None;
                ouvert.sous_ouvert = false;
                let fin = cx.spawn(async move |menu, cx| {
                    cx.background_executor().timer(mouvement::FERMETURE).await;
                    _ = menu.update(cx, |menu, cx| {
                        menu.sortie = None;
                        cx.notify();
                    });
                });
                self.sortie = Some((ouvert, fin));
            }
            cx.notify();
        }
    }

    /// `sous` : la ligne est dans le sous-menu.
    fn valider(&mut self, sous: bool, rang: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entree) = self.entrees(sous).and_then(|l| l.get(rang).cloned()) else { return };
        if !entree.choisissable() {
            return;
        }
        match entree.contenu {
            Contenu::Agir(agir) => {
                self.fermer(window, cx);
                // Hors de cette mise à jour : l'action peut ouvrir une fenêtre ou un autre menu.
                window.defer(cx, move |window, cx| agir(window, cx));
            }
            Contenu::SousMenu(_) => self.ouvrir_sous_menu(rang, false, cx),
            _ => {}
        }
    }

    fn entrees(&self, sous: bool) -> Option<Rc<Vec<Entree>>> {
        let ouvert = self.ouvert.as_ref()?;
        if !sous {
            return Some(ouvert.entrees.clone());
        }
        match &ouvert.entrees.get(ouvert.ligne?)?.contenu {
            Contenu::SousMenu(entrees) if ouvert.sous_ouvert => Some(entrees.clone()),
            _ => None,
        }
    }

    fn ouvrir_sous_menu(&mut self, rang: usize, au_clavier: bool, cx: &mut Context<Self>) {
        let Some(ouvert) = &mut self.ouvert else { return };
        (ouvert.ligne, ouvert.sous_ouvert, ouvert.attente) = (Some(rang), true, None);
        ouvert.sous_ligne = None;
        if au_clavier {
            let premiere = self.entrees(true).and_then(|l| voisin(&l, None, true));
            if let Some(ouvert) = &mut self.ouvert {
                ouvert.sous_ligne = premiere;
            }
        }
        cx.notify();
    }

    fn survoler(&mut self, sous: bool, rang: usize, cx: &mut Context<Self>) {
        let Some(ouvert) = &mut self.ouvert else { return };
        if sous {
            // Arrivé dans le sous-menu : la ligne traversée en diagonale ne compte plus.
            ouvert.attente = None;
            if ouvert.sous_ligne != Some(rang) {
                ouvert.sous_ligne = Some(rang);
                cx.notify();
            }
            return;
        }
        if ouvert.ligne == Some(rang) && ouvert.attente.is_none() {
            return;
        }
        // Un sous-menu ouvert reste le temps d'y aller en diagonale ; sinon la ligne suit la souris.
        if !ouvert.sous_ouvert {
            ouvert.ligne = Some(rang);
        }
        let a_un_sous_menu = ouvert
            .entrees
            .get(rang)
            .is_some_and(|e| e.choisissable() && matches!(e.contenu, Contenu::SousMenu(_)));
        let suite = ouvert.sous_ouvert || a_un_sous_menu;
        ouvert.attente = suite.then(|| {
            cx.spawn(async move |menu, cx| {
                cx.background_executor().timer(DELAI_SOUS_MENU).await;
                _ = menu.update(cx, |menu, cx| {
                    let Some(ouvert) = &mut menu.ouvert else { return };
                    (ouvert.ligne, ouvert.sous_ligne) = (Some(rang), None);
                    ouvert.sous_ouvert = a_un_sous_menu;
                    ouvert.attente = None;
                    cx.notify();
                });
            })
        });
        cx.notify();
    }

    fn touche(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let sous = self.entrees(true).is_some()
            && self.ouvert.as_ref().is_some_and(|o| o.sous_ligne.is_some());
        let Some(entrees) = self.entrees(sous) else { return };
        let Some(ouvert) = &mut self.ouvert else { return };
        let ligne = if sous { ouvert.sous_ligne } else { ouvert.ligne };
        if matches!(ev.keystroke.key.as_str(), "left" | "right")
            && let Some(i) = ligne
            && let Contenu::Curseur(etat, _) = &entrees[i].contenu
        {
            let droite = ev.keystroke.key == "right";
            etat.update(cx, |etat, cx| {
                let pas = etat.step_value();
                let valeur = etat.value().end() + if droite { pas } else { -pas };
                etat.set_value(valeur.clamp(etat.min_value(), etat.max_value()), window, cx);
            });
            cx.notify();
            return cx.stop_propagation();
        }
        let a_un_sous_menu =
            !sous && ligne.is_some_and(|i| matches!(entrees[i].contenu, Contenu::SousMenu(_)));
        let cible = match ev.keystroke.key.as_str() {
            "down" => voisin(&entrees, ligne, true),
            "up" => voisin(&entrees, ligne, false),
            "home" => voisin(&entrees, None, true),
            "end" => voisin(&entrees, None, false),
            "right" | "enter" | "space" if a_un_sous_menu => {
                if let Some(rang) = ligne {
                    self.ouvrir_sous_menu(rang, true, cx);
                }
                return cx.stop_propagation();
            }
            "enter" | "space" => {
                if let Some(rang) = ligne {
                    self.valider(sous, rang, window, cx);
                }
                return cx.stop_propagation();
            }
            "left" | "escape" if sous => {
                (ouvert.sous_ouvert, ouvert.sous_ligne) = (false, None);
                cx.notify();
                return cx.stop_propagation();
            }
            "escape" | "tab" => {
                self.fermer(window, cx);
                return cx.stop_propagation();
            }
            autre if autre.chars().count() == 1 && !ev.keystroke.modifiers.modified() => {
                par_lettre(&entrees, ligne, autre)
            }
            _ => return,
        };
        if let Some(cible) = cible {
            ouvert.attente = None;
            if sous {
                ouvert.sous_ligne = Some(cible);
            } else {
                (ouvert.ligne, ouvert.sous_ouvert) = (Some(cible), false);
            }
            cx.notify();
        }
        cx.stop_propagation();
    }

    fn panneau(
        &self,
        sous: bool,
        entrees: &Rc<Vec<Entree>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = couleurs(cx);
        let Some(ouvert) = self.ouvert.as_ref().or_else(|| self.sortie.as_ref().map(|s| &s.0))
        else {
            return div().into_any_element();
        };
        let ligne = if sous { ouvert.sous_ligne } else { ouvert.ligne };
        // À droite s'il y a la place, sinon à gauche du menu.
        let largeur_fenetre = window.viewport_size().width;
        let principale = ouvert.largeur;
        let secondaire = ouvert
            .ligne
            .and_then(|i| ouvert.entrees.get(i))
            .and_then(|e| e.large)
            .unwrap_or(LARGEUR);
        let gauche = ouvert.position.x.min(largeur_fenetre - principale - MARGE);
        let a_droite = gauche + principale + secondaire + MARGE <= largeur_fenetre;
        let mut lignes = Vec::with_capacity(entrees.len());
        for (i, entree) in entrees.iter().enumerate() {
            let element = match &entree.contenu {
                Contenu::Filet => div().my(px(6.)).mx(px(4.)).h(px(1.)).bg(c.filet).into_any(),
                Contenu::Titre => div()
                    .px(px(10.))
                    .pt(px(8.))
                    .pb(px(4.))
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.discret)
                    .child(entree.texte.clone())
                    .into_any(),
                Contenu::Curseur(_, dessiner) => div()
                    .rounded(jetons::RAYON_PETIT)
                    .when(ligne == Some(i), |d| d.shadow(c.focus()))
                    .child(dessiner(window, cx))
                    .into_any_element(),
                Contenu::Libre(dessiner) => dessiner(window, cx),
                Contenu::Agir(_) | Contenu::SousMenu(_) => {
                    let choisie = ligne == Some(i) && entree.choisissable();
                    let sous_menu = matches!(entree.contenu, Contenu::SousMenu(_));
                    // Sous-menu ouvert : une seule ligne en accent à l'écran, celle du sous-menu.
                    let deplie = choisie && !sous && sous_menu && ouvert.sous_ouvert;
                    let vive = choisie && !deplie;
                    let (fond, texte) = match (vive, entree.danger) {
                        _ if deplie => (Some(c.b4), c.texte),
                        (true, true) => (Some(c.danger), c.sur_danger),
                        (true, false) => (Some(c.accent), c.sur_accent),
                        (false, true) => (None, c.erreur),
                        (false, false) => (None, c.texte),
                    };
                    let discret = if vive { texte } else { c.discret };
                    let dessin = match (vive, entree.danger) {
                        (false, false) => c.secondaire,
                        _ => texte,
                    };
                    let enfant = deplie.then(|| self.entrees(true)).flatten().map(|entrees| {
                        div()
                            .absolute()
                            .top(px(-6.))
                            .map(|d| {
                                if a_droite {
                                    d.left(principale - px(8.))
                                } else {
                                    d.left(-secondaire - px(4.))
                                }
                            })
                            .child(
                                anchored()
                                    .snap_to_window_with_margin(MARGE)
                                    .child(self.panneau(true, &entrees, window, cx)),
                            )
                    });
                    div()
                        .id(("entree", i))
                        .when(self.ouvert.is_some(), |d| {
                            d.role(Role::MenuItem)
                                .aria_label(entree.texte.clone())
                                .when(choisie, |d| d.aria_active_descendant())
                        })
                        .relative()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(12.))
                        .map(|d| match entree.detail {
                            None => d.h(e(8.5)),
                            Some(_) => d.py(e(2.)),
                        })
                        .font_weight(FontWeight::MEDIUM)
                        .px(px(10.))
                        .rounded(jetons::RAYON_PETIT)
                        .when_some(fond, |d, fond| d.bg(fond))
                        .text_color(texte)
                        .when(entree.raison.is_some(), |d| d.opacity(0.45))
                        .when(self.ouvert.is_some(), |d| {
                            d.when_some(entree.raison.clone(), |d, raison| {
                                d.tooltip(infobulle(raison))
                            })
                            .on_mouse_move(cx.listener(move |m, _, _, cx| {
                                cx.stop_propagation();
                                m.survoler(sous, i, cx);
                            }))
                            .on_click(cx.listener(
                                move |m, _, window, cx| {
                                    cx.stop_propagation();
                                    m.valider(sous, i, window, cx);
                                },
                            ))
                        })
                        .when_some(entree.icone, |d, nom| match entree.teinte {
                            Some(teinte) => d.child(icone_pleine(nom, teinte)),
                            None => d.child(icone(nom, dessin)),
                        })
                        .when_some(rond(entree.marque, choisie, c), |d, rond| d.child(rond))
                        .when_some(
                            match entree.marque {
                                Marque::CaseDevant(cochee) => Some(cochee),
                                _ => None,
                            },
                            |d, cochee| d.child(case(cochee, choisie, c)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().child(entree.texte.clone()))
                                .when_some(entree.detail.clone(), |d, detail| {
                                    d.child(
                                        div()
                                            .taille(jetons::TEXTE_SECONDAIRE)
                                            .font_weight(FontWeight::NORMAL)
                                            .text_color(discret)
                                            .child(detail),
                                    )
                                }),
                        )
                        .when_some(entree.raccourci.clone(), |d, touches| {
                            d.child(div().flex().flex_none().gap(e(1.5)).children(
                                touches.split(' ').map(|touche| {
                                    div()
                                        .px(e(1.75))
                                        .rounded(jetons::RAYON_PETIT)
                                        .shadow(filet_interieur(discret.opacity(0.35), px(1.)))
                                        .taille(jetons::TEXTE_SECONDAIRE)
                                        .text_color(discret)
                                        .child(touche.to_string())
                                }),
                            ))
                        })
                        .when(entree.marque == Marque::Coche(true), |d| {
                            d.child(icone("check", texte).size(e(4.)))
                        })
                        .when_some(
                            match entree.marque {
                                Marque::Case(cochee) => Some(cochee),
                                _ => None,
                            },
                            |d, cochee| d.child(case(cochee, choisie, c)),
                        )
                        .when(sous_menu || entree.suite, |d| {
                            d.child(icone("caret-right", discret).size(e(3.5)))
                        })
                        .children(enfant)
                        .into_any()
                }
            };
            lignes.push(element);
        }
        let panneau = div()
            .id(if sous { "sous-menu" } else { "menu" })
            .when(self.ouvert.is_some(), |d| d.role(Role::Menu).occlude())
            .when(sous, |d| {
                d.on_hover(cx.listener(|m, dessus: &bool, _, _| {
                    if let Some(ouvert) = &mut m.ouvert {
                        ouvert.sur_sous_menu = *dessus;
                    }
                }))
            })
            .flex()
            .flex_col()
            .w(if sous { secondaire } else { principale })
            .p(px(6.))
            .rounded(jetons::RAYON_IMAGE)
            .bg(c.fond_menu())
            .shadow(ombre(&c))
            .children(lignes);
        if self.ouvert.is_none() {
            mouvement::fermeture_menu(panneau).into_any_element()
        } else {
            mouvement::menu(panneau).into_any_element()
        }
    }
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((sortie, _)) = &self.sortie {
            if cx.reduce_motion() || !window.is_visible() {
                return div().into_any_element();
            }
            let panneau = self.panneau(false, &sortie.entrees, window, cx);
            return deferred(
                anchored()
                    .position(sortie.position)
                    .snap_to_window_with_margin(MARGE)
                    .child(racine(cx).child(panneau)),
            )
            .with_priority(usize::MAX / 2)
            .into_any_element();
        }
        let Some(ouvert) = &self.ouvert else { return div().into_any_element() };
        let (position, entrees) = (ouvert.position, ouvert.entrees.clone());
        let panneau = self.panneau(false, &entrees, window, cx);
        deferred(
            anchored().position(position).snap_to_window_with_margin(MARGE).child(
                racine(cx)
                    .track_focus(&self.focus)
                    .on_key_down(cx.listener(Self::touche))
                    .on_mouse_down_out(cx.listener(|m, ev: &MouseDownEvent, window, cx| {
                        if m.ouvert.as_ref().is_some_and(|o| o.sous_ouvert && o.sur_sous_menu) {
                            return;
                        }
                        m.fermer(window, cx);
                        // Un clic droit ailleurs ouvre directement l'autre menu.
                        if ev.button == MouseButton::Left {
                            cx.stop_propagation();
                        }
                    }))
                    .child(panneau),
            ),
        )
        // Au-dessus des fenêtres modales, qui ont leurs propres listes.
        .with_priority(usize::MAX / 2)
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_clavier_saute_ce_qui_ne_se_choisit_pas() {
        let entrees = [
            Entree::titre("Notifications"),
            Entree::action("Tout", |_, _| {}),
            Entree::filet(),
            Entree::action("Exclure", |_, _| {}).grisee("Il est déjà parti."),
            Entree::sous_menu("Déplacer", vec![Entree::action("Feu", |_, _| {})]),
        ];
        assert_eq!(voisin(&entrees, None, true), Some(1));
        assert_eq!(voisin(&entrees, Some(1), true), Some(4));
        assert_eq!(voisin(&entrees, Some(4), true), Some(1));
        assert_eq!(voisin(&entrees, None, false), Some(4));
        assert_eq!(par_lettre(&entrees, None, "D"), Some(4));
        assert_eq!(par_lettre(&entrees, None, "e"), None);
        assert_eq!(voisin(&[Entree::filet()], None, true), None);
    }

    struct Page;
    impl Render for Page {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(Menu::de(window, cx))
        }
    }

    #[gpui_kit::test]
    fn fermeture_interruptible_et_reduite(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            crate::initialiser(cx).unwrap();
            crate::preferences::reduire_animations(false, cx);
        });
        let (_, cx) = cx.add_window_view(|_, _| Page);
        let ouvrir_ici = |window: &mut Window, cx: &mut App| {
            ouvrir(
                gpui_kit::point(px(20.), px(20.)),
                vec![Entree::action("Test", |_, _| {})],
                window,
                cx,
            );
        };
        cx.update(ouvrir_ici);
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        cx.update(|window, cx| {
            let menu = Menu::de(window, cx);
            assert!(!menu.read(cx).est_ouvert());
            assert!(menu.read(cx).sortie.is_some());
            ouvrir_ici(window, cx);
            assert!(menu.read(cx).sortie.is_none());
        });
        cx.executor().advance_clock(mouvement::FERMETURE);
        cx.update(|window, cx| {
            let menu = Menu::de(window, cx);
            assert!(menu.read(cx).est_ouvert());
            crate::preferences::reduire_animations(true, cx);
            fermer(window, cx);
            assert!(menu.read(cx).sortie.is_none());
            assert!(!menu.read(cx).est_ouvert());
        });
    }

    #[gpui_kit::test]
    fn curseur_au_clavier(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let (_, cx) = cx.add_window_view(|_, _| Page);
        let curseur = cx.update(|window, cx| {
            let etat = cx.new(|_| SliderState::new().min(0.).max(10.).step(5.).default_value(5.));
            ouvrir(
                gpui_kit::point(px(20.), px(20.)),
                vec![
                    Entree::titre("Son"),
                    Entree::curseur(etat.clone(), |_, _| div().into_any_element()),
                ],
                window,
                cx,
            );
            etat
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("down right right");
        assert_eq!(curseur.read_with(cx, |c, _| c.value().end()), 10.);
        cx.simulate_keystrokes("left left left");
        assert_eq!(curseur.read_with(cx, |c, _| c.value().end()), 0.);
        cx.simulate_keystrokes("escape");
    }

    #[gpui_kit::test]
    fn cent_fenetres_ne_gardent_aucun_menu(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).unwrap());
        for _ in 0..100 {
            let (_, vue) = cx.add_window_view(|_, _| Page);
            vue.update(|window, cx| {
                ouvrir(
                    gpui_kit::point(px(20.), px(20.)),
                    vec![Entree::action("Test", |_, _| {})],
                    window,
                    cx,
                );
            });
            vue.run_until_parked();
            vue.simulate_keystrokes("escape");
            vue.update(|window, _| window.remove_window());
            cx.run_until_parked();
        }
        assert_eq!(cx.update(|cx| cx.default_global::<Menus>().0.len()), 0);
    }

    #[gpui_kit::test]
    fn sous_menu_au_clavier_et_a_la_souris(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{Modifiers, point};
        use std::cell::Cell;

        cx.update(|cx| crate::initialiser(cx).unwrap());
        let (_, cx) = cx.add_window_view(|_, _| Page);
        let choix = Rc::new(Cell::new(0));
        let ouvrir_ici = |cx: &mut gpui_kit::VisualTestContext| {
            let agir = |n| {
                let choix = choix.clone();
                move |_: &mut Window, _: &mut App| choix.set(n)
            };
            let entrees = vec![
                Entree::action("Marquer comme lu", agir(1)),
                Entree::sous_menu("Silence", vec![Entree::action("15 minutes", agir(2))]),
            ];
            cx.update(|window, cx| ouvrir(point(px(20.), px(20.)), entrees, window, cx));
            cx.run_until_parked();
        };
        let ouvert = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|window, cx| Menu::de(window, cx).read(cx).est_ouvert())
        };

        ouvrir_ici(cx);
        cx.simulate_keystrokes("down enter");
        assert_eq!((choix.get(), ouvert(cx)), (1, false));

        ouvrir_ici(cx);
        cx.simulate_keystrokes("s right enter");
        assert_eq!((choix.get(), ouvert(cx)), (2, false));

        choix.set(0);
        ouvrir_ici(cx);
        cx.simulate_keystrokes("s right escape");
        assert!(ouvert(cx));
        cx.simulate_keystrokes("escape");
        assert!(!ouvert(cx));

        // Survol de « Silence », attente, puis clic dans le sous-menu, hors du menu.
        ouvrir_ici(cx);
        cx.simulate_mouse_move(point(px(60.), px(80.)), None, Modifiers::default());
        cx.executor().advance_clock(DELAI_SOUS_MENU);
        cx.run_until_parked();
        let dedans = point(px(20.) + LARGEUR + px(40.), px(80.));
        cx.simulate_mouse_move(dedans, None, Modifiers::default());
        cx.run_until_parked();
        cx.simulate_click(dedans, Modifiers::default());
        assert_eq!((choix.get(), ouvert(cx)), (2, false));

        // Un clic ailleurs referme sans rien choisir.
        choix.set(0);
        ouvrir_ici(cx);
        cx.simulate_click(point(px(700.), px(500.)), Modifiers::default());
        assert_eq!((choix.get(), ouvert(cx)), (0, false));
    }
}
