//! La fenêtre de la maquette 04.

use gpui_kit::{
    AnyElement, App, Context, Div, Entity, FontWeight, ObjectFit, Pixels, Window, base::Button,
    div, img, prelude::*, px, relative,
};

use super::{
    exemple::{self, Simulation, Source, Vignette},
    partager, simulation,
};
use crate::{
    composants::*,
    etat::Etat,
    jetons::{self, e},
    theme::couleurs,
};

/// Qui choisit la source à partager.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Variante {
    /// Nos vignettes d'écrans et de fenêtres.
    Vignettes,
    /// Wayland les interdit : le système montre sa propre fenêtre.
    Systeme,
}

fn variante() -> Variante {
    if cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_some() {
        Variante::Systeme
    } else {
        Variante::Vignettes
    }
}

pub struct LancerPartage {
    etat: Entity<Etat>,
    modale: Entity<EtatModale>,
    variante: Variante,
    sources: Vec<Source>,
    choisie: usize,
    logiciel: bool,
    haute: bool,
    fluide: bool,
    son: bool,
    sans_voix: bool,
}

impl LancerPartage {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let simulation = simulation(cx);
        let modale = cx.new(|cx| EtatModale::new(cx));
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        // Échap, le voile et « Annuler » ferment tous par là.
        cx.observe(&modale, |vue: &mut Self, modale, cx| {
            if !modale.read(cx).est_ouverte() {
                vue.etat.update(cx, Etat::fermer);
            }
        })
        .detach();
        cx.observe(&etat, |_, _, cx| cx.notify()).detach();
        Self {
            etat,
            modale,
            variante: match simulation {
                Some(Simulation::Systeme) => Variante::Systeme,
                Some(_) => Variante::Vignettes,
                None => variante(),
            },
            sources: if simulation == Some(Simulation::AucuneFenetre) {
                Vec::new()
            } else {
                exemple::sources()
            },
            choisie: 0,
            logiciel: simulation == Some(Simulation::EncodageLogiciel),
            haute: true,
            fluide: true,
            son: true,
            sans_voix: true,
        }
    }

    /// Débit visé, en Mb/s.
    fn debit(&self) -> u8 {
        match (self.haute, self.fluide) {
            (true, true) => 8,
            (true, false) | (false, true) => 5,
            (false, false) => 3,
        }
    }

    fn apercu(&self, hauteur: Pixels, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let cadre = || {
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(e(4.))
                .mt(e(4.))
                .h(hauteur)
                .px(e(12.))
                .rounded(jetons::RAYON_CONTROLE)
                .bg(c.b0)
                .text_center()
                .text_color(c.secondaire)
        };
        if self.variante == Variante::Systeme {
            return cadre()
                .child(icone("monitor", c.accent).size(e(16.)))
                .child(
                    div()
                        .titre(jetons::TITRE_20)
                        .text_color(c.texte)
                        .child("Choix à l'étape suivante"),
                )
                .child(
                    "Ton système te montrera sa propre fenêtre pour choisir quoi partager, \
                     juste après « Partager ».",
                )
                .into_any_element();
        }
        match self.sources.get(self.choisie).map(|s| s.vignette.clone()) {
            None => cadre()
                .child(icone("app-window", c.discret).size(e(16.)))
                .child(
                    div()
                        .titre(jetons::TITRE_20)
                        .text_color(c.texte)
                        .child("Aucune fenêtre trouvée"),
                )
                .child("Ouvre ton jeu, puis actualise.")
                .child(Bouton::new("actualiser", "Actualiser").on_click(cx.listener(
                    |vue, _, _, cx| {
                        vue.sources = exemple::sources();
                        cx.notify();
                    },
                )))
                .into_any_element(),
            Some(Vignette::Image(image)) => img(image)
                .mt(e(4.))
                .w_full()
                .h(hauteur)
                .flex_none()
                .rounded(jetons::RAYON_CONTROLE)
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            Some(Vignette::Lignes) => {
                cadre().items_start().child(lignes(e(2.), cx)).into_any_element()
            }
        }
    }

    fn vignettes(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let choix = c.halo(c.b2, c.texte);
        let focus = c.focus();
        div().flex().flex_none().gap(e(4.)).mt(e(5.)).h(e(28.)).children(
            self.sources.iter().enumerate().map(|(i, source)| {
                let choisie = i == self.choisie;
                let image = match &source.vignette {
                    Vignette::Image(image) => img(image.clone())
                        .size_full()
                        .rounded(jetons::RAYON_LIGNE)
                        .object_fit(ObjectFit::Cover)
                        .into_any_element(),
                    Vignette::Lignes => {
                        div().size_full().p(e(3.)).child(lignes(e(1.), cx)).into_any_element()
                    }
                };
                Button::new(("source", i))
                    .accessibility_label(source.nom)
                    .selected(choisie)
                    .group("source")
                    .flex()
                    .flex_col()
                    .items_stretch()
                    .justify_start()
                    .flex_1()
                    .min_w_0()
                    .rounded(jetons::RAYON_LIGNE)
                    .cursor_pointer()
                    .focus_visible(|s| s.bg(c.b3).shadow(focus.clone()))
                    .child(
                        div()
                            .flex_none()
                            .h(e(21.))
                            .rounded(jetons::RAYON_LIGNE)
                            .bg(c.b0)
                            .when(choisie, |d| d.shadow(choix.clone()))
                            .child(image),
                    )
                    .child(
                        div()
                            .mt(e(2.5))
                            .truncate()
                            .taille(jetons::TEXTE_SECONDAIRE)
                            .map(|d| {
                                if choisie {
                                    d.font_weight(FontWeight::SEMIBOLD)
                                } else {
                                    d.text_color(c.secondaire)
                                }
                            })
                            .child(source.nom),
                    )
                    .on_click(cx.listener(move |vue, _, _, cx| {
                        vue.choisie = i;
                        cx.notify();
                    }))
            }),
        )
    }

    fn reglages(&self, en_cours: bool, cx: &mut Context<Self>) -> Div {
        let c = couleurs(cx);
        let vue = cx.entity();
        let titre = |texte| div().mb(e(2.)).font_weight(FontWeight::SEMIBOLD).child(texte);
        let filet = || div().flex_none().h(px(1.)).bg(c.filet);
        let interrupteur =
            |id, nom: &'static str, detail: &'static str, actif, changer: fn(&mut Self, bool)| {
                let vue = vue.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(e(4.))
                    .min_h(e(15.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(nom))
                            .child(
                                div()
                                    .taille(jetons::TEXTE_SECONDAIRE)
                                    .text_color(c.secondaire)
                                    .child(detail),
                            ),
                    )
                    .child(Interrupteur::new(id, nom, actif).on_change(move |v, _, cx| {
                        vue.update(cx, |vue, cx| {
                            changer(vue, v);
                            cx.notify();
                        })
                    }))
            };
        let segmente =
            |id: &'static str, choix: [&'static str; 2], haut, changer: fn(&mut Self, bool)| {
                let vue = vue.clone();
                Segmente::new(id, choix, usize::from(haut)).on_change(move |i, _, cx| {
                    vue.update(cx, |vue, cx| {
                        changer(vue, i == 1);
                        cx.notify();
                    })
                })
            };
        let encodage = if self.logiciel {
            ("warning", c.voix, "Encodé par le processeur : le jeu peut ralentir".to_string())
        } else {
            let texte = format!("Encodé par la carte graphique, environ {} Mb/s", self.debit());
            ("graphics-card", c.secondaire, texte)
        };
        div()
            .flex()
            .flex_col()
            .child(titre("Définition"))
            .child(segmente("definition", ["720p", "1080p"], self.haute, |v, b| v.haute = b))
            .child(titre("Images par seconde").mt(e(5.)))
            .child(segmente("cadence", ["30", "60"], self.fluide, |v, b| v.fluide = b))
            .child(filet().mt(e(6.)).mb(e(3.)))
            .child(interrupteur("son", "Son du jeu", "Part avec l'image", self.son, |v, b| {
                v.son = b
            }))
            .child(interrupteur(
                "sans-voix",
                "Sans vos voix",
                "Personne ne s'entend en double",
                self.sans_voix,
                |v, b| v.sans_voix = b,
            ))
            .child(filet().mt(e(3.)).mb(e(5.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(e(2.5))
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.secondaire)
                    .child(icone(encodage.0, encodage.1))
                    .child(div().flex_1().min_w_0().child(encodage.2)),
            )
            .child(self.actions(en_cours).mt_auto().pt(e(6.)))
    }

    fn actions(&self, en_cours: bool) -> Div {
        let modale = self.modale.clone();
        let annuler = modale.clone();
        let etat = self.etat.clone();
        let fermer = |modale: &Entity<EtatModale>, window: &mut Window, cx: &mut App| {
            modale.update(cx, |m, cx| m.fermer(window, cx));
        };
        let principal = if en_cours {
            Bouton::new("arreter", "Arrêter le partage").danger()
        } else {
            let rien = self.variante == Variante::Vignettes && self.sources.is_empty();
            Bouton::new("partager", "Partager").principal().desactive(rien)
        };
        div()
            .flex()
            .gap(e(2.))
            .child(
                div().flex().flex_col().flex_1().child(
                    Bouton::new("annuler", "Annuler")
                        .grand()
                        .on_click(move |_, window, cx| fermer(&annuler, window, cx)),
                ),
            )
            .child(div().flex().flex_col().flex_1().child(principal.grand().on_click(
                move |_, window, cx| {
                    etat.update(cx, |etat, cx| partager(etat, !en_cours, cx));
                    fermer(&modale, window, cx);
                },
            )))
    }
}

/// Fausse fenêtre de texte : `pas` vaut 4 px en vignette, 8 px en grand.
fn lignes(pas: Pixels, cx: &App) -> Div {
    let c = couleurs(cx);
    div().w_full().children(
        [(0., 0.6), (2.5, 0.4), (5., 0.75), (0., 0.5), (2.5, 0.3)].iter().enumerate().map(
            |(i, &(retrait, largeur))| {
                div()
                    .h(pas)
                    .w(relative(largeur))
                    .ml(pas * retrait)
                    .mb(pas * 2.)
                    .rounded(pas / 2.)
                    .bg(if i % 2 == 0 { c.discret } else { c.b4 })
            },
        ),
    )
}

impl Render for LancerPartage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let fenetre = window.viewport_size();
        let largeur = e(260.).min(fenetre.width - e(8.));
        let droite = e(90.);
        // Aperçu en 16:9 dans la colonne de gauche, marges de 24 px.
        let hauteur = (largeur - droite - e(12.)) * (9. / 16.);
        let en_cours = self.etat.read(cx).appel.partage;
        let titre = if en_cours { "Tu partages ton écran" } else { "Partager ton écran" };
        // Sans vignettes, l'aperçu prend aussi leur place.
        let avec_vignettes = self.variante == Variante::Vignettes && !self.sources.is_empty();
        let apercu = self.apercu(if avec_vignettes { hauteur } else { hauteur + e(33.) }, cx);
        let vignettes = avec_vignettes.then(|| self.vignettes(cx));
        let reglages = self.reglages(en_cours, cx);
        let contenu = div()
            .id("lancer-partage")
            .flex()
            .max_h(fenetre.height - e(8.))
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .p(e(6.))
                    .child(div().flex_none().titre(jetons::TITRE_20).child(titre))
                    .child(apercu)
                    .children(vignettes),
            )
            .child(
                reglages
                    .flex_none()
                    .w(droite)
                    .p(e(6.))
                    .bg(c.b1)
                    .rounded_r(jetons::RAYON_MODALE)
                    .border_l_1()
                    .border_color(c.filet),
            );
        modale(&self.modale, titre, largeur, contenu, cx)
    }
}
