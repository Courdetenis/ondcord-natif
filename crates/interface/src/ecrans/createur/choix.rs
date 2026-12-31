//! Les huit onglets du créateur. Sert au parcours et à la page « Mon bonhomme » des réglages.

use std::{
    hash::{BuildHasher as _, RandomState},
    rc::Rc,
};

use gpui_kit::{
    AnyElement, App, Axis, Context, ElementId, Entity, FontWeight, Hsla, Pixels, SharedString,
    Window,
    base::{Radio, RadioGroup, slider::SliderState},
    div,
    prelude::*,
    px, rgb,
};
use protocole::{
    Bouche, Chapeau, Couleur, Effet, Extra, Famille, Finition, FormeTete, Motif, Nez, Oreilles,
    REGLAGE_MAX, Recette, Sourcils, Tenue, Yeux,
};
use salon::{Cadrage, Fond, Portrait};

use super::{
    cartes::{Cartes, Visuel},
    options::{self, EFFETS, FAMILLES, PALETTES},
};
use crate::{
    composants::{Curseur, Typo as _, icone_pleine},
    etat::Etat,
    jetons::{self, e},
    theme::{Couleurs, contour, couleurs, tranche},
};

/// Largeur de la colonne de la maquette.
pub(super) const LARGEUR: Pixels = px(613.);
/// Modifications qu'« Annuler » sait défaire.
const MEMOIRE: usize = 100;

const ONGLETS: [(&str, &str); 8] = [
    ("paw-print", "Famille"),
    ("palette", "Couleurs"),
    ("cat", "Tête"),
    ("eye", "Yeux"),
    ("smiley", "Bouche"),
    ("crown", "Chapeau"),
    ("t-shirt", "Tenue"),
    ("sparkle", "Effets"),
];

/// Un réglage continu de la recette.
type Champ = fn(&mut Recette) -> &mut i8;

/// Les curseurs du visage, dans l'ordre de `Choix::curseurs`.
const CURSEURS: [(&str, Champ); 5] = [
    ("Taille des yeux", |r| &mut r.yt),
    ("Écart", |r| &mut r.ye),
    ("Hauteur", |r| &mut r.yh),
    ("Taille du nez", |r| &mut r.nt),
    ("Hauteur nez et bouche", |r| &mut r.nh),
];

/// Le bonhomme de la personne.
pub(super) fn bonhomme(etat: &Etat) -> Recette {
    etat.utilisateur(etat.moi).map_or_else(Recette::default, |u| u.bonhomme)
}

/// Écrit la recette dans l'utilisateur : les avatars de toute l'application suivent, et l'envoi au
/// serveur attend la fin des essais.
fn ecrire(etat: &Entity<Etat>, recette: Recette, cx: &mut App) {
    etat.update(cx, |etat, cx| {
        let moi = etat.moi;
        if let Some(u) = etat.utilisateurs.iter_mut().find(|u| u.id == moi) {
            u.bonhomme = recette;
            etat.envoyer_bonhomme(cx);
            cx.notify();
        }
    });
}

fn graine() -> u64 {
    RandomState::new().hash_one(0)
}

pub struct Choix {
    etat: Entity<Etat>,
    pub(super) onglet: usize,
    pub(super) largeur: Pixels,
    /// Vrai dans le parcours : les onglets restent, leur contenu défile. Dans les réglages, c'est
    /// la page qui défile.
    pub(super) defile: bool,
    historique: Vec<Recette>,
    curseurs: [Entity<SliderState>; 5],
}

impl Choix {
    pub fn new(etat: Entity<Etat>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&etat, |_, _, cx| cx.notify()).detach();
        let max = f32::from(REGLAGE_MAX) * 2.;
        let curseurs = std::array::from_fn(|i| {
            let curseur =
                cx.new(|_| SliderState::new().min(0.).max(max).step(1.).default_value(max / 2.));
            cx.observe(&curseur, move |choix: &mut Self, curseur, cx| {
                let v = curseur.read(cx).value().end().round() as i8 - REGLAGE_MAX;
                choix.changer(cx, |r| *CURSEURS[i].1(r) = v);
            })
            .detach();
            curseur
        });
        Self { etat, onglet: 0, largeur: LARGEUR, defile: false, historique: Vec::new(), curseurs }
    }

    pub(crate) fn tenir_dans(&mut self, largeur: Pixels) {
        self.largeur = largeur.min(LARGEUR);
    }

    /// Seul chemin qui change la recette : rien d'autre qu'un geste de la personne n'y passe.
    pub(super) fn changer(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Recette)) {
        let avant = bonhomme(self.etat.read(cx));
        let mut apres = avant;
        f(&mut apres);
        // Comparé avant de corriger : une recette reçue telle quelle n'est jamais réécrite seule.
        if apres == avant {
            return;
        }
        let apres = apres.corrige();
        if self.historique.len() == MEMOIRE {
            self.historique.remove(0);
        }
        self.historique.push(avant);
        ecrire(&self.etat, apres, cx);
        cx.notify();
    }

    pub(super) fn au_hasard(&mut self, cx: &mut Context<Self>) {
        self.changer(cx, |r| *r = options::au_hasard(graine()));
    }

    pub(super) fn peut_annuler(&self) -> bool {
        !self.historique.is_empty()
    }

    pub(super) fn annuler(&mut self, cx: &mut Context<Self>) {
        if let Some(avant) = self.historique.pop() {
            ecrire(&self.etat, avant, cx);
            cx.notify();
        }
    }

    fn onglets(&self, c: Couleurs, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let vue = cx.entity();
        let actuel = self.onglet;
        RadioGroup::new("onglets-createur")
            .axis(Axis::Horizontal)
            .flex()
            .flex_none()
            .w_full()
            .gap(e(1.5))
            .children(ONGLETS.iter().enumerate().map(|(i, &(icone, nom))| {
                let choisi = i == actuel;
                let texte = if choisi { c.sur_accent } else { c.secondaire };
                let halo = c.halo(c.b0, c.texte);
                let vue = vue.clone();
                Radio::new(("onglet-createur", i))
                    .checked(choisi)
                    .accessibility_label(nom)
                    .set_position(i + 1, ONGLETS.len())
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .justify_center()
                    .gap(px(5.))
                    .h(e(16.))
                    .rounded(e(3.5))
                    .bg(c.b2)
                    .when(choisi, |r| r.bg(c.accent).shadow(vec![tranche(c.accent, px(-3.))]))
                    .taille(jetons::TEXTE_ONGLET)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(texte)
                    .cursor_pointer()
                    .focus_visible(|s| s.shadow(halo))
                    .child(icone_pleine(icone, texte).size(e(5.5)))
                    .child(nom)
                    .on_change(move |_, _, _, cx| {
                        vue.update(cx, |v, cx| {
                            v.onglet = i;
                            cx.notify();
                        });
                    })
            }))
    }

    /// Une grille de portraits du bonhomme, une variante par carte.
    #[allow(clippy::too_many_arguments)]
    fn grille<T: Copy + PartialEq + 'static>(
        &self,
        id: &'static str,
        colonnes: u8,
        cadrage: Cadrage,
        valeurs: &[(T, &'static str)],
        actuelle: T,
        appliquer: fn(&mut Recette, T),
        r: Recette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let cartes = valeurs
            .iter()
            .map(|&(v, nom)| {
                let mut variante = r;
                appliquer(&mut variante, v);
                let p = Portrait {
                    cadrage,
                    effets: id == "effet",
                    ..Portrait::tete(variante.corrige())
                };
                (SharedString::from(nom), Visuel::Portrait(p))
            })
            .collect();
        let choix: Vec<T> = valeurs.iter().map(|(v, _)| *v).collect();
        let vue = cx.entity();
        Cartes {
            id,
            cartes,
            choisie: choix.iter().position(|&v| v == actuelle),
            colonnes,
            largeur: self.largeur,
            hauteur: None,
            choisir: Rc::new(move |i, _, cx| {
                if let Some(&v) = choix.get(i) {
                    vue.update(cx, |choix, cx| choix.changer(cx, |r| appliquer(r, v)));
                }
            }),
        }
        .into_any_element()
    }

    fn familles(&self, r: Recette, cx: &mut Context<Self>) -> AnyElement {
        let mut cartes: Vec<_> = FAMILLES
            .iter()
            .map(|&f| {
                let p = Portrait {
                    cadrage: Cadrage::Entier,
                    fond: Fond::Famille,
                    ..Portrait::tete(Recette::de(f))
                };
                (SharedString::from(f.nom()), Visuel::Portrait(p))
            })
            .collect();
        cartes.push(("Surprise".into(), Visuel::Surprise));
        let vue = cx.entity();
        Cartes {
            id: "famille",
            cartes,
            choisie: FAMILLES.iter().position(|&f| f == r.style),
            colonnes: 4,
            largeur: self.largeur,
            hauteur: Some(e(28.)),
            choisir: Rc::new(move |i, _, cx| {
                vue.update(cx, |choix, cx| {
                    choix.changer(cx, |r| {
                        let famille = match FAMILLES.get(i) {
                            Some(&f) => f,
                            // « Surprise » : une autre famille, tirée au sort.
                            None => {
                                let autres: Vec<_> =
                                    FAMILLES.iter().filter(|&&f| f != r.style).collect();
                                *autres[graine() as usize % autres.len()]
                            }
                        };
                        *r = options::changer_famille(*r, famille);
                    });
                });
            }),
        }
        .into_any_element()
    }

    fn palettes(&self, r: Recette, c: Couleurs, cx: &mut Context<Self>) -> AnyElement {
        let couleur = |v: Couleur| Hsla::from(rgb(v.rvb()));
        let cartes = PALETTES
            .iter()
            .map(|&(nom, p)| (SharedString::from(nom), Visuel::Palette(p.map(couleur))))
            .collect();
        let vue = cx.entity();
        let palettes = Cartes {
            id: "palette",
            cartes,
            choisie: PALETTES.iter().position(|&(_, p)| p == [r.c1, r.c2, r.c3]),
            colonnes: 4,
            largeur: self.largeur,
            hauteur: Some(e(19.)),
            choisir: Rc::new(move |i, _, cx| {
                if let Some(&(_, [c1, c2, c3])) = PALETTES.get(i) {
                    vue.update(cx, |choix, cx| {
                        choix.changer(cx, |r| (r.c1, r.c2, r.c3) = (c1, c2, c3));
                    });
                }
            }),
        };
        let corps = if r.style == Famille::Poils { "Poils" } else { "Corps" };
        div()
            .flex()
            .flex_col()
            .child(section("Palettes prêtes"))
            .child(palettes)
            .child(
                div()
                    .mt(e(2.))
                    .child(self.teintes("c1", corps, r.c1, |r, v| r.c1 = v, c, cx))
                    .child(self.teintes("c2", "Ventre", r.c2, |r, v| r.c2 = v, c, cx))
                    .child(self.teintes("c3", "Détails", r.c3, |r, v| r.c3 = v, c, cx)),
            )
            .into_any_element()
    }

    /// Ligne « Poils » de la maquette 49 : la bande des douze couleurs et son curseur.
    fn teintes(
        &self,
        id: &'static str,
        nom: &'static str,
        actuelle: Couleur,
        appliquer: fn(&mut Recette, Couleur),
        c: Couleurs,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let vue = cx.entity();
        let n = Couleur::TOUS.len();
        let bande = RadioGroup::new(id).axis(Axis::Horizontal).flex().flex_1().min_w_0().children(
            Couleur::TOUS.iter().enumerate().map(|(i, &v)| {
                let choisie = v == actuelle;
                let fond = Hsla::from(rgb(v.rvb()));
                let halo = c.halo(c.b0, c.texte);
                let vue = vue.clone();
                Radio::new((id, i))
                    .checked(choisie)
                    .accessibility_label(v.nom())
                    .set_position(i + 1, n)
                    .relative()
                    .flex_1()
                    .h(e(3.5))
                    .bg(fond)
                    .when(i == 0, |d| d.rounded_l(e(1.75)))
                    .when(i == n - 1, |d| d.rounded_r(e(1.75)))
                    .cursor_pointer()
                    .focus_visible(|s| s.shadow(halo))
                    .when(choisie, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(-e(1.25))
                                .left_1_2()
                                .ml(-e(3.))
                                .size(e(6.))
                                .rounded_full()
                                .bg(fond)
                                .shadow(vec![contour(c.blanc, px(3.))]),
                        )
                    })
                    .on_change(move |_, _, _, cx| {
                        vue.update(cx, |choix, cx| choix.changer(cx, |r| appliquer(r, v)));
                    })
            }),
        );
        div()
            .flex()
            .items_center()
            .gap(e(4.))
            .h(e(13.))
            .border_b_1()
            .border_color(c.filet)
            .child(div().w(e(18.)).font_weight(FontWeight::SEMIBOLD).child(nom))
            .child(div().flex_none().size(e(7.5)).rounded_full().bg(rgb(actuelle.rvb())))
            .child(bande)
            .child(
                div()
                    .w(e(19.))
                    .text_right()
                    .text_color(c.secondaire)
                    .child(actuelle.cle().to_uppercase()),
            )
    }

    /// Ligne « Couleur » de la maquette 57 : douze pastilles.
    fn pastilles(
        &self,
        r: Recette,
        c: Couleurs,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let vue = cx.entity();
        let n = Couleur::TOUS.len();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(e(2.5))
            .mt(e(5.))
            .child(div().w(e(18.)).font_weight(FontWeight::SEMIBOLD).child("Couleur"))
            .child(RadioGroup::new("accent").axis(Axis::Horizontal).flex().gap(e(2.5)).children(
                Couleur::TOUS.iter().enumerate().map(|(i, &v)| {
                    let choisie = v == r.c3;
                    let anneau = c.halo(c.b0, c.accent);
                    let halo = c.halo(c.b0, c.texte);
                    let vue = vue.clone();
                    Radio::new(("accent", i))
                        .checked(choisie)
                        .accessibility_label(v.nom())
                        .set_position(i + 1, n)
                        .flex_none()
                        .size(e(8.5))
                        .rounded_full()
                        .bg(rgb(v.rvb()))
                        .cursor_pointer()
                        .when(choisie, |d| d.shadow(anneau))
                        .focus_visible(|s| s.shadow(halo))
                        .on_change(move |_, _, _, cx| {
                            vue.update(cx, |choix, cx| choix.changer(cx, |r| r.c3 = v));
                        })
                }),
            ))
    }

    /// Des curseurs « nom, piste, pourcentage ».
    fn curseurs(
        &self,
        lesquels: std::ops::Range<usize>,
        r: Recette,
        c: Couleurs,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let lignes: Vec<_> = lesquels
            .map(|i| {
                let (nom, champ) = CURSEURS[i];
                let mut r = r;
                let cran = f32::from(*champ(&mut r) + REGLAGE_MAX);
                // La recette a changé ailleurs : « Au hasard », « Annuler ».
                if self.curseurs[i].read(cx).value().end() != cran {
                    self.curseurs[i].update(cx, |s, cx| s.set_value(cran, window, cx));
                }
                let pour_cent = (cran / f32::from(REGLAGE_MAX) * 50.).round();
                div()
                    .flex()
                    .items_center()
                    .gap(e(4.))
                    .h(e(11.))
                    .child(div().w(e(37.5)).child(nom))
                    .child(Curseur::new(&self.curseurs[i], nom))
                    .child(
                        div()
                            .w(e(11.))
                            .text_right()
                            .text_color(c.secondaire)
                            .child(format!("{pour_cent} %")),
                    )
            })
            .collect();
        div().flex().flex_col().flex_none().mt(e(5.)).children(lignes)
    }

    fn contenu(&self, r: Recette, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use Cadrage::{Entier, Tete};
        let c = couleurs(cx);
        macro_rules! grille {
            ($id:literal, $col:literal, $cadrage:expr, $liste:expr, $champ:ident) => {
                self.grille(
                    $id,
                    $col,
                    $cadrage,
                    &$liste.iter().map(|&v| (v, v.nom())).collect::<Vec<_>>(),
                    r.$champ,
                    |r, v| r.$champ = v,
                    r,
                    cx,
                )
            };
        }
        let titre = |t| section(t).into_any_element();
        let suite = |t| section(t).mt(e(4.5)).into_any_element();
        match self.onglet {
            0 => vec![self.familles(r, cx)],
            1 => vec![
                self.palettes(r, c, cx),
                suite("Motif"),
                grille!("motif", 5, Entier, Motif::TOUS, motif),
            ],
            2 => vec![
                titre("Forme"),
                grille!("tete", 4, Tete, FormeTete::TOUS, tete),
                suite("Oreilles"),
                grille!("oreilles", 4, Tete, Oreilles::TOUS, oreilles),
            ],
            3 => vec![
                grille!("yeux", 5, Tete, Yeux::TOUS, yeux),
                self.curseurs(0..3, r, c, window, cx).into_any_element(),
                suite("Sourcils"),
                grille!("sourcils", 5, Tete, Sourcils::TOUS, sourcils),
            ],
            4 => vec![
                grille!("bouche", 4, Tete, Bouche::TOUS, bouche),
                suite("Nez"),
                grille!("nez", 4, Tete, Nez::TOUS, nez),
                self.curseurs(3..5, r, c, window, cx).into_any_element(),
            ],
            5 => {
                // La maquette 14 dit « Casque » et « Œuf », la recette en dit plus.
                let chapeaux: Vec<_> = Chapeau::TOUS
                    .iter()
                    .map(|&v| match v {
                        Chapeau::Audio => (v, "Casque"),
                        Chapeau::Oeuf => (v, "Œuf"),
                        _ => (v, v.nom()),
                    })
                    .collect();
                vec![
                    self.grille(
                        "chapeau",
                        4,
                        Tete,
                        &chapeaux,
                        r.chapeau,
                        |r, v| r.chapeau = v,
                        r,
                        cx,
                    ),
                    suite("Sur le visage"),
                    grille!("extra", 4, Tete, Extra::TOUS, extra),
                ]
            }
            6 => vec![
                grille!("tenue", 3, Entier, Tenue::TOUS, tenue),
                self.pastilles(r, c, cx).into_any_element(),
                suite("Signature"),
                grille!("signature", 3, Entier, r.style.signatures(), sig),
            ],
            _ => vec![
                titre("Particules"),
                // Maquette 54 : des particules, « Aucune ».
                {
                    let effets: Vec<_> = EFFETS
                        .iter()
                        .map(|&v| (v, if v == Effet::Rien { "Aucune" } else { v.nom() }))
                        .collect();
                    self.grille("effet", 5, Entier, &effets, r.effet, |r, v| r.effet = v, r, cx)
                },
                suite("Finition"),
                grille!("finition", 5, Entier, Finition::TOUS, fin),
            ],
        }
    }
}

/// Titre d'un groupe de choix.
fn section(texte: &'static str) -> gpui_kit::Div {
    div().flex_none().font_weight(FontWeight::SEMIBOLD).mb(e(2.5)).child(texte)
}

impl Render for Choix {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let r = bonhomme(self.etat.read(cx));
        let onglets = self.onglets(c, cx);
        let contenu = self.contenu(r, window, cx);
        // Les anneaux de sélection débordent de 4 px : la zone qui découpe en laisse autant.
        let marge = e(1.);
        div()
            .flex()
            .flex_col()
            .w(self.largeur)
            .when(self.defile, |d| d.h_full().min_h_0())
            .child(onglets)
            .child(
                div()
                    .id(ElementId::from(("createur-onglet", self.onglet)))
                    .flex()
                    .flex_col()
                    .mt(e(5.) - marge)
                    .mx(-marge)
                    .p(marge)
                    .when(self.defile, |d| d.flex_1().min_h_0().overflow_y_scroll())
                    .children(contenu),
            )
    }
}
