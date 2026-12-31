//! Étiquette de nom, pad, réaction, barre d'appel et courbe audio.

use std::{rc::Rc, time::Duration};

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, BoxShadow, Context, ElementId, Entity,
    FontWeight, Hsla, MouseButton, Pixels, Point, SharedString, Window,
    base::{Button, Toggle},
    canvas, div, fill, point,
    prelude::*,
    px, rgb, size,
};

use super::{
    Avatar, Bouton, BoutonIcone, Changement, Typo, a_l_echelle, bouton::Action, cerne, icone,
    icone_pleine, infobulle,
};
use crate::{
    appel::Issue,
    etat::Etat,
    jetons::{self, e},
    theme::{CouleurPad, contour, couleurs, filet_interieur, melanger, tranche},
};

/// Nom posé sur le décor, au-dessus d'un bonhomme.
#[derive(IntoElement)]
pub struct EtiquetteNom {
    nom: SharedString,
    parle: bool,
    icone: Option<&'static str>,
}

impl EtiquetteNom {
    pub fn new(nom: impl Into<SharedString>) -> Self {
        Self { nom: nom.into(), parle: false, icone: None }
    }

    pub fn parle(mut self, parle: bool) -> Self {
        self.parle = parle;
        self
    }

    /// Micro coupé, sur enceintes.
    pub fn icone(mut self, nom: &'static str) -> Self {
        self.icone = Some(nom);
        self
    }
}

impl RenderOnce for EtiquetteNom {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let (fond, texte) =
            if self.parle { (c.voix, c.sur_accent) } else { (c.bulle, c.sur_bulle) };
        div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(e(2.))
            .h(e(7.5))
            .px(e(2.5))
            .rounded(jetons::RAYON_SEGMENT)
            .bg(fond)
            .text_color(texte)
            .taille(jetons::TEXTE_PASTILLE)
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .child(cerne(px(9.), px(0.), px(2.), c.blanc))
            .child(self.nom)
            .when(self.parle, |d| {
                let barres = [0.5, 0.9, 0.65, 1.].map(|n| Barre { niveau: n, couleur: texte });
                d.child(CourbeAudio::new(barres.to_vec(), e(3.5)))
            })
            .when_some(self.icone, |d, nom| d.child(icone_pleine(nom, texte).size(e(4.))))
    }
}

/// Pad de la soundboard.
#[derive(IntoElement)]
pub struct Pad {
    id: ElementId,
    nom: SharedString,
    icone: &'static str,
    couleur: CouleurPad,
    joue: bool,
    action: Option<Action>,
}

impl Pad {
    pub fn new(
        id: impl Into<ElementId>,
        nom: impl Into<SharedString>,
        icone: &'static str,
        couleur: CouleurPad,
    ) -> Self {
        Self { id: id.into(), nom: nom.into(), icone, couleur, joue: false, action: None }
    }

    pub fn joue(mut self, joue: bool) -> Self {
        self.joue = joue;
        self
    }

    pub fn on_click(
        mut self,
        f: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Pad {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let fond = self.couleur.couleur();
        let joue = self.joue;
        let anneau = if c.clair { c.texte } else { c.blanc };
        let animation = (self.id.clone(), "lecture");
        let bouton = Button::new(self.id)
            .accessibility_label(self.nom.clone())
            .selected(self.joue)
            .justify_start()
            .gap(e(2.5))
            .h(e(13.))
            .px(e(3.))
            .rounded(jetons::RAYON_CONTROLE)
            .bg(fond)
            .text_color(c.sur_pad)
            .font_weight(FontWeight::BOLD)
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(|s| s.opacity(0.92))
            .focus_visible(move |s| s.shadow(c.focus()))
            .child(icone_pleine(self.icone, c.sur_pad).flex_none().size(px(21.)))
            // L'interligne d'un bouton couperait le bas des « g ».
            .child(
                div()
                    .min_w_0()
                    .line_height(a_l_echelle(jetons::TEXTE.1))
                    .truncate()
                    .child(self.nom),
            )
            .when_some(self.action, |b, f| b.on_click(move |ev, w, cx| f(ev, w, cx)));
        if !joue {
            return bouton.pb(px(4.)).shadow(vec![tranche(fond, px(-4.))]).into_any_element();
        }
        // Une onde part du pad tant que le son joue. Animations réduites : l'anneau reste seul.
        // Une bordure : l'ombre de GPUI remplirait aussi l'intérieur du pad.
        let onde = div().absolute().border_2().with_animation(
            "onde",
            Animation::new(Duration::from_millis(900)).repeat(),
            move |d, t| {
                let ecart = px(5. + 9. * t);
                d.top(-ecart)
                    .bottom(-ecart)
                    .left(-ecart)
                    .right(-ecart)
                    .rounded(jetons::RAYON_CONTROLE + ecart)
                    .border_color(anneau.opacity(0.6 * (1. - t)))
            },
        );
        bouton
            .relative()
            .child(onde)
            .with_animation(animation, Animation::new(Duration::from_millis(240)), move |b, t| {
                let pression = (t * 3.).min(1.);
                b.pb(px(4. * (1. - pression))).shadow(vec![
                    tranche(fond, px(7. * pression - 4.)),
                    contour(anneau.opacity(1. - t), px(5. + 10. * t)),
                    contour(anneau, px(5.)),
                    contour(c.b2, px(2.)),
                ])
            })
            .into_any_element()
    }
}

/// Réaction sous un message.
#[derive(IntoElement)]
pub struct Reaction {
    id: ElementId,
    /// Nom d'une icône, ou un émoji.
    symbole: SharedString,
    teinte: Option<Hsla>,
    nombre: u32,
    mienne: bool,
    changement: Option<Changement<bool>>,
}

impl Reaction {
    pub fn new(
        id: impl Into<ElementId>,
        symbole: impl Into<SharedString>,
        nombre: u32,
        mienne: bool,
    ) -> Self {
        Self {
            id: id.into(),
            symbole: symbole.into(),
            teinte: None,
            nombre,
            mienne,
            changement: None,
        }
    }

    /// Couleur de l'icône (le feu, la coupe).
    pub fn teinte(mut self, teinte: Hsla) -> Self {
        self.teinte = Some(teinte);
        self
    }

    pub fn on_change(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.changement = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Reaction {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let halo = c.focus();
        Toggle::new(self.id)
            .pressed(self.mienne)
            .accessibility_label(format!("{}, {}", self.symbole, self.nombre))
            .flex()
            .flex_none()
            .items_center()
            .gap(e(1.5))
            .h(e(7.))
            .px(e(2.25))
            .rounded(jetons::RAYON_LIGNE)
            .bg(if self.mienne { melanger(c.accent, c.b2, 0.20) } else { c.b3 })
            .text_color(if self.mienne { c.texte } else { c.secondaire })
            .taille(jetons::TEXTE_PASTILLE)
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .when(self.mienne, |t| t.shadow(filet_interieur(c.accent.opacity(0.65), px(1.))))
            .focus_visible(|s| s.shadow(halo))
            .map(|t| {
                if self.symbole.is_ascii() {
                    let teinte = self.teinte.unwrap_or(c.accent);
                    t.child(icone_pleine(&self.symbole, teinte).size(e(4.)))
                } else {
                    t.child(self.symbole)
                }
            })
            .child(self.nombre.to_string())
            .when_some(self.changement, |t, f| t.on_change(move |v, _, w, cx| f(v, w, cx)))
    }
}

/// Ce que la barre d'appel affiche.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EtatAppel {
    pub micro_coupe: bool,
    pub casque_coupe: bool,
    pub camera: bool,
    /// Elle s'allume, ou le bureau demande l'accord : personne ne voit encore rien.
    pub camera_demandee: bool,
    pub partage: bool,
    pub soundboard: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionAppel {
    Micro,
    Casque,
    Camera,
    Partage,
    Soundboard,
    Raccrocher,
    Gestes,
}

/// Barre d'appel flottante.
#[derive(IntoElement)]
pub struct BarreAppel {
    etat: EtatAppel,
    action: Changement<ActionAppel>,
    menu: Option<MenuSon>,
}

/// Menu du micro, ou du casque si vrai.
type MenuSon = Rc<dyn Fn(bool, Point<Pixels>, &mut Window, &mut App)>;

impl BarreAppel {
    pub fn new(
        etat: EtatAppel,
        action: impl Fn(ActionAppel, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self { etat, action: Rc::new(action), menu: None }
    }

    /// Clic droit, touche Menu ou Maj+F10 sur le micro et le casque.
    pub fn menu(
        mut self,
        f: impl Fn(bool, Point<Pixels>, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.menu = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for BarreAppel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let s = self.etat;
        let bouton = |quoi: ActionAppel, nom: &'static str, dessin: &'static str, actif, coupe| {
            let halo = c.halo(c.bulle, c.blanc);
            let raccroche = quoi == ActionAppel::Raccrocher;
            let couleur = if raccroche {
                c.sur_danger
            } else if actif {
                c.accent
            } else if coupe {
                rgb(0xFF8F95).into()
            } else {
                c.sur_bulle
            };
            let image = if actif || raccroche {
                icone_pleine(dessin, couleur)
            } else {
                icone(dessin, couleur)
            };
            let action = self.action.clone();
            // Le nom change avec l'état ; l'identifiant non, sinon le clavier perd le bouton.
            Button::new(("appel", quoi as usize))
                .accessibility_label(nom)
                .selected(actif)
                .flex()
                .items_center()
                .justify_center()
                .w(e(if raccroche { 14. } else { 11. }))
                .h(e(10.))
                .rounded(e(2.25))
                .cursor_pointer()
                .map(|b| {
                    if raccroche {
                        b.bg(c.danger).hover(|s| s.opacity(0.92))
                    } else if actif {
                        b.bg(c.blanc.opacity(0.14))
                    } else if quoi == ActionAppel::Camera && s.camera_demandee {
                        b.bg(c.accent.opacity(0.4))
                    } else {
                        b.hover(|s| s.bg(c.blanc.opacity(0.1)))
                    }
                })
                .focus_visible(|s| s.shadow(halo))
                .tooltip(infobulle(nom))
                .on_click(move |_, w, cx| action(quoi, w, cx))
                .child(image.size(e(5.)))
                .into_any_element()
        };
        let avec_menu = |sortie: bool, enfant: AnyElement| {
            let (souris, clavier) = (self.menu.clone(), self.menu.clone());
            div()
                .flex_none()
                .on_mouse_down(MouseButton::Right, move |ev, w, cx| {
                    if let Some(f) = &souris {
                        f(sortie, ev.position, w, cx);
                    }
                })
                .on_key_down(move |ev, w, cx| {
                    let t = &ev.keystroke;
                    if let Some(f) = &clavier
                        && (t.key == "menu" || t.key == "f10" && t.modifiers.shift)
                    {
                        f(sortie, w.mouse_position(), w, cx);
                    }
                })
                .child(enfant)
        };
        let mut ombre: BoxShadow = contour(c.ombre.opacity(0.33), px(0.));
        ombre.offset.y = e(2.);
        ombre.blur_radius = e(6.);
        div()
            .relative()
            .flex()
            .flex_none()
            .gap(e(1.))
            .p(e(1.5))
            .rounded(jetons::RAYON_IMAGE)
            .bg(c.bulle)
            .shadow(vec![ombre])
            .child(cerne(jetons::RAYON_MODALE, px(0.), px(1.), c.blanc.opacity(0.15)))
            .child(avec_menu(
                false,
                bouton(
                    ActionAppel::Micro,
                    if s.micro_coupe { "Réactiver le micro" } else { "Couper le micro" },
                    if s.micro_coupe { "microphone-slash" } else { "microphone" },
                    false,
                    s.micro_coupe,
                ),
            ))
            .child(avec_menu(
                true,
                bouton(
                    ActionAppel::Casque,
                    if s.casque_coupe { "Réactiver le son" } else { "Couper le son" },
                    if s.casque_coupe { "headphones-slash" } else { "headphones" },
                    false,
                    s.casque_coupe,
                ),
            ))
            .child(bouton(
                ActionAppel::Camera,
                match (s.camera, s.camera_demandee) {
                    (true, _) => "Couper la caméra",
                    (_, true) => "La caméra s'allume, annuler",
                    _ => "Activer la caméra",
                },
                "video-camera",
                s.camera,
                false,
            ))
            .child(bouton(ActionAppel::Partage, "Partager l'écran", "screencast", s.partage, false))
            .child(bouton(ActionAppel::Gestes, "Gestes", "hand-waving", false, false))
            .child(bouton(
                ActionAppel::Soundboard,
                "Soundboard",
                "music-notes",
                s.soundboard,
                false,
            ))
            .child(bouton(ActionAppel::Raccrocher, "Raccrocher", "phone-disconnect", false, false))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Barre {
    /// De 0 à 1.
    pub niveau: f32,
    pub couleur: Hsla,
}

/// Courbe audio : barres de 3 px tous les 5 px, centrées. Un niveau nul donne un point.
#[derive(IntoElement)]
pub struct CourbeAudio {
    barres: Vec<Barre>,
    hauteur: Pixels,
}

impl CourbeAudio {
    pub fn new(barres: Vec<Barre>, hauteur: Pixels) -> Self {
        Self { barres, hauteur }
    }
}

impl RenderOnce for CourbeAudio {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (pas, large) = (px(5.), px(3.));
        let largeur = pas * self.barres.len() as f32;
        canvas(
            |_, _, _| (),
            move |boite, _, window, _| {
                for (i, barre) in self.barres.iter().enumerate() {
                    let h = (boite.size.height * barre.niveau.clamp(0., 1.)).max(large);
                    let origine = point(
                        boite.origin.x + pas * i as f32,
                        boite.origin.y + (boite.size.height - h) / 2.,
                    );
                    let quad = fill(gpui_kit::Bounds::new(origine, size(large, h)), barre.couleur)
                        .corner_radii(large / 2.);
                    window.paint_quad(quad);
                }
            },
        )
        .flex_none()
        .w(largeur)
        .h(self.hauteur)
    }
}

/// Appel privé, entrant ou en cours : sous la barre de titre, sur tous les écrans.
pub(crate) fn bandeau_appel(
    etat: &Entity<Etat>,
    window: &mut Window,
    cx: &mut App,
) -> Option<impl IntoElement + use<>> {
    let c = couleurs(cx);
    let lu = etat.read(cx);
    let entrant = lu.sonnerie.as_ref().map(|s| s.par);
    let (qui, issue) = match (entrant, &lu.appel_prive) {
        (Some(par), _) => (par, None),
        (None, Some(a)) => (a.avec, Some(a.issue)),
        _ => return None,
    };
    let nom = lu.nom(qui);
    let (micro, casque) = (lu.appel.micro_coupe, lu.appel.casque_coupe);
    let texte = match issue {
        None => format!("{nom} t'appelle"),
        Some(Issue::Sonne) => format!("Appel de {nom}, ça sonne…"),
        Some(Issue::EnCours) => format!("En appel avec {nom}"),
        Some(Issue::Refuse) => format!("{nom} a refusé l'appel"),
        Some(Issue::SansReponse) => format!("{nom} n'a pas répondu"),
    };
    let image = etat.update(cx, |etat, cx| etat.avatar(qui, e(8.), false, window, cx));
    let agir = |f: fn(&mut Etat, &mut Context<Etat>)| {
        let etat = etat.clone();
        move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| etat.update(cx, f)
    };
    let boutons: Vec<AnyElement> = match issue {
        None => vec![
            Bouton::new("accepter", "Accepter")
                .icone("phone")
                .principal()
                .on_click(agir(Etat::accepter_appel))
                .into_any_element(),
            Bouton::new("refuser", "Refuser")
                .danger()
                .on_click(agir(Etat::refuser_appel))
                .into_any_element(),
        ],
        Some(Issue::Sonne | Issue::EnCours) => vec![
            BoutonIcone::new(
                "micro-prive",
                if micro { "microphone-slash" } else { "microphone" },
                if micro { "Rouvrir le micro" } else { "Couper le micro" },
            )
            .on_click(agir(Etat::couper_micro))
            .into_any_element(),
            BoutonIcone::new(
                "casque-prive",
                if casque { "headphones-slash" } else { "headphones" },
                if casque { "Réactiver le son" } else { "Couper le son" },
            )
            .on_click(agir(Etat::couper_casque))
            .into_any_element(),
            Bouton::new("raccrocher-prive", "Raccrocher")
                .danger()
                .on_click(agir(Etat::finir_appel_prive))
                .into_any_element(),
        ],
        _ => vec![
            Bouton::new("rappeler", "Rappeler")
                .on_click({
                    let etat = etat.clone();
                    move |_, _, cx| etat.update(cx, |etat, cx| etat.appeler_ami(qui, cx))
                })
                .into_any_element(),
            BoutonIcone::new("fermer-appel", "x", "Fermer")
                .on_click(agir(Etat::finir_appel_prive))
                .into_any_element(),
        ],
    };
    Some(
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(e(3.))
            .px(e(4.))
            .py(e(2.))
            .bg(c.b1)
            .text_color(c.texte)
            .child(Avatar::new(e(8.), image))
            .child(div().flex_1().min_w_0().truncate().child(texte))
            .children(boutons),
    )
}
