//! Les trois onglets de choix. Sert au parcours et à la page Bonhomme des réglages.

use gpui_kit::{
    AnyElement, Axis, Context, ElementId, Entity, FontWeight, ImageSource, Pixels, SharedString,
    Window,
    base::{Radio, RadioGroup},
    div,
    prelude::*,
    px, rgb,
};
use protocole::{Accessoire, Bonhomme, CouleurAccessoire, CouleurCorps, CouleurJoues, Regard};

use super::{calques, exemple};
use crate::{
    composants::{CartesOption, Interrupteur, Typo as _, cerne, infobulle},
    etat::{Ecran, Etape, Etat},
    jetons::{self, e},
    theme::{couleurs, filet_interieur},
};

/// Largeur de la colonne de la maquette.
pub(super) const LARGEUR: Pixels = px(613.);

/// Le bonhomme de la personne.
pub(super) fn bonhomme(etat: &Etat) -> Bonhomme {
    etat.utilisateur(etat.moi).map_or_else(Bonhomme::default, |u| u.bonhomme)
}

/// Écrit le choix dans l'utilisateur : les avatars de toute l'application suivent.
pub(super) fn modifier(etat: &Entity<Etat>, cx: &mut gpui_kit::App, f: impl FnOnce(&mut Bonhomme)) {
    etat.update(cx, |etat, cx| {
        let moi = etat.moi;
        if let Some(u) = etat.utilisateurs.iter_mut().find(|u| u.id == moi) {
            f(&mut u.bonhomme);
            etat.envoyer_bonhomme(cx);
            cx.notify();
        }
    });
}

pub struct Choix {
    etat: Entity<Etat>,
    /// `Couleur`, `Visage` ou `Accessoires`.
    pub(super) onglet: Etape,
    pub(super) largeur: Pixels,
}

impl Choix {
    pub fn new(etat: Entity<Etat>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&etat, |_, _, cx| cx.notify()).detach();
        Self { etat, onglet: Etape::Couleur, largeur: LARGEUR }
    }

    pub(crate) fn tenir_dans(&mut self, largeur: Pixels) {
        self.largeur = largeur.min(LARGEUR);
    }

    fn onglets(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let vue = cx.entity();
        let choix = [
            (Etape::Couleur, "Couleur"),
            (Etape::Visage, "Visage"),
            (Etape::Accessoires, "Accessoires"),
        ];
        RadioGroup::new("onglets")
            .axis(Axis::Horizontal)
            .flex()
            .p(px(3.))
            .rounded(jetons::RAYON_SEGMENT)
            .bg(c.b2)
            .shadow(filet_interieur(c.filet, px(1.)))
            .children(choix.into_iter().enumerate().map(|(i, (etape, nom))| {
                let choisi = self.onglet == etape;
                let halo = c.halo(c.b1, c.texte);
                Radio::new(("onglet", i))
                    .checked(choisi)
                    .accessibility_label(nom)
                    .set_position(i + 1, 3)
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .h(px(38.))
                    .rounded(jetons::RAYON_PETIT)
                    .cursor_pointer()
                    .font_weight(if choisi { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                    .text_color(if choisi { c.texte } else { c.secondaire })
                    .when(choisi, |r| r.bg(if c.clair { c.blanc } else { c.b4 }))
                    .focus_visible(|s| s.shadow(halo))
                    .child(nom)
                    .on_change({
                        let vue = vue.clone();
                        move |_, _, _, cx| {
                            vue.update(cx, |vue, cx| {
                                vue.onglet = etape;
                                // Dans le parcours, l'écran suit l'onglet.
                                vue.etat.update(cx, |etat, cx| {
                                    if matches!(etat.ecran, Ecran::Bienvenue(_)) {
                                        etat.aller(Ecran::Bienvenue(etape), cx);
                                    }
                                });
                                cx.notify();
                            });
                        }
                    })
            }))
    }

    /// Cartes d'image, `colonnes` par ligne.
    fn cartes<T: Copy + 'static>(
        &self,
        id: &'static str,
        colonnes: u8,
        valeurs: Vec<(T, &'static str, Bonhomme)>,
        choisie: usize,
        appliquer: fn(&mut Bonhomme, T),
        cx: &mut gpui_kit::App,
    ) -> AnyElement {
        // L’écart est celui de `CartesOption`. Au demi-point inférieur : la mise en page arrondit,
        // et un quart de point de trop renvoie la dernière carte à la ligne.
        let n = f32::from(colonnes);
        let largeur =
            px((f32::from((self.largeur - e(3.5) * (n - 1.)) / n) * 2. - 0.2).floor() / 2.);
        let choix: Vec<T> = valeurs.iter().map(|(v, ..)| *v).collect();
        let images: Option<Vec<(SharedString, ImageSource)>> = valeurs
            .into_iter()
            .map(|(_, nom, b)| Some((nom.into(), ImageSource::Render(calques::vignette(&b, cx)?))))
            .collect();
        let Some(images) = images else {
            return div()
                .child("Impossible de dessiner les choix. Relance OndCord.")
                .into_any_element();
        };
        let etat = self.etat.clone();
        CartesOption::new(id, images, choisie, largeur)
            .on_change(move |i, _, cx| {
                if let Some(&v) = choix.get(i) {
                    modifier(&etat, cx, |b| appliquer(b, v));
                }
            })
            .into_any_element()
    }

    /// Rangée de pastilles rondes.
    fn pastilles<T: Copy + PartialEq + 'static>(
        &self,
        titre: &'static str,
        valeurs: &'static [T],
        nom_et_teinte: fn(T) -> (&'static str, u32),
        choisie: Option<T>,
        appliquer: fn(&mut Bonhomme, T),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<T> {
        let c = couleurs(cx);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(e(3.5))
            .mt(e(5.5))
            .child(div().w(e(18.)).font_weight(FontWeight::SEMIBOLD).child(titre))
            .child(
                RadioGroup::new(titre)
                    .axis(Axis::Horizontal)
                    .flex()
                    .flex_wrap()
                    .gap(e(3.5))
                    .children(valeurs.iter().enumerate().map(|(i, &v)| {
                        let (nom, teinte) = nom_et_teinte(v);
                        let choisi = choisie == Some(v);
                        let focus = c.halo(c.b0, c.texte);
                        let etat = self.etat.clone();
                        Radio::new((ElementId::from(titre), i.to_string()))
                            .checked(choisi)
                            .accessibility_label(nom)
                            .set_position(i + 1, valeurs.len())
                            .flex_none()
                            .size(px(34.))
                            .rounded_full()
                            .bg(rgb(teinte))
                            .cursor_pointer()
                            .relative()
                            .when(choisi, |r| r.child(cerne(px(17.), px(3.), px(3.), c.accent)))
                            .when(!choisi, |r| r.focus_visible(|s| s.shadow(focus)))
                            .tooltip(infobulle(nom))
                            .on_change(move |_, _, _, cx| modifier(&etat, cx, |b| appliquer(b, v)))
                    })),
            )
    }
}

impl Render for Choix {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let b = bonhomme(self.etat.read(cx));
        let onglets = self.onglets(cx);
        let contenu = match self.onglet {
            Etape::Visage => {
                let valeurs = Regard::TOUS
                    .iter()
                    .map(|&r| {
                        (r, exemple::regard(r), Bonhomme { regard: r, accessoire: None, ..b })
                    })
                    .collect();
                let choisie = Regard::TOUS.iter().position(|&r| r == b.regard).unwrap_or(0);
                let etat = self.etat.clone();
                vec![
                    self.cartes("regard", 4, valeurs, choisie, |b, r| b.regard = r, cx),
                    div()
                        .flex()
                        .items_center()
                        .gap(e(4.))
                        .mt(e(5.5))
                        .px(e(5.))
                        .py(px(18.))
                        .rounded(jetons::RAYON_IMAGE)
                        .bg(c.b1)
                        .child(
                            div()
                                .flex_1()
                                .child(
                                    div().font_weight(FontWeight::SEMIBOLD).child("Bouche animée"),
                                )
                                .child(
                                    div()
                                        .taille(jetons::TEXTE_SECONDAIRE)
                                        .text_color(c.secondaire)
                                        .child("Elle s'ouvre quand tu parles"),
                                ),
                        )
                        .child(
                            Interrupteur::new("bouche", "Bouche animée", b.bouche_animee)
                                .on_change(move |v, _, cx| {
                                    modifier(&etat, cx, |b| b.bouche_animee = v);
                                }),
                        )
                        .into_any_element(),
                ]
            }
            Etape::Accessoires => {
                let tous: Vec<Option<Accessoire>> = std::iter::once(None)
                    .chain(Accessoire::TOUS.iter().copied().map(Some))
                    .collect();
                let choisie = tous.iter().position(|&a| a == b.accessoire).unwrap_or(0);
                let valeurs = tous
                    .into_iter()
                    .map(|a| {
                        let vu = Bonhomme { accessoire: a, couleur_accessoire: None, ..b };
                        (a, exemple::accessoire(a), vu)
                    })
                    .collect();
                let mut contenu = vec![self.cartes(
                    "accessoire",
                    5,
                    valeurs,
                    choisie,
                    |b, a| b.accessoire = a,
                    cx,
                )];
                // Les oreilles et les antennes prennent la couleur du corps.
                if let Some(a) = b.accessoire.filter(|a| !a.suit_le_corps()) {
                    // Sans choix, la casquette est marine ; les autres gardent leur teinte.
                    let choisie = b.couleur_accessoire.or_else(|| {
                        (a == Accessoire::Casquette).then_some(CouleurAccessoire::Marine)
                    });
                    contenu.push(
                        self.pastilles(
                            "Couleur",
                            CouleurAccessoire::TOUS,
                            exemple::teinte,
                            choisie,
                            |b, v| b.couleur_accessoire = Some(v),
                            cx,
                        )
                        .into_any_element(),
                    );
                }
                contenu
            }
            _ => {
                let valeurs = CouleurCorps::TOUS
                    .iter()
                    .map(|&v| (v, exemple::corps(v), Bonhomme { corps: v, accessoire: None, ..b }))
                    .collect();
                let choisie = CouleurCorps::TOUS.iter().position(|&v| v == b.corps).unwrap_or(0);
                vec![
                    self.cartes("corps", 4, valeurs, choisie, |b, v| b.corps = v, cx),
                    self.pastilles(
                        "Joues",
                        CouleurJoues::TOUS,
                        exemple::joues,
                        Some(b.joues),
                        |b, v| b.joues = v,
                        cx,
                    )
                    .into_any_element(),
                ]
            }
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(self.largeur)
            .child(onglets)
            .child(div().h(e(5.)))
            .children(contenu)
    }
}
