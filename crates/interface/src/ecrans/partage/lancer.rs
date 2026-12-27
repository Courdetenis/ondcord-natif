//! La fenêtre de la maquette 04.

use gpui_kit::{
    AnyElement, App, Context, Div, Entity, FontWeight, ImageSource, ObjectFit, Pixels,
    SharedString, Window, base::Button, div, img, prelude::*, px, relative,
};

use super::{
    exemple::{self, Simulation},
    simulation,
};
use crate::{
    composants::*,
    etat::Etat,
    images::systeme,
    jetons::{self, e},
    preferences::{modifier, preferences},
    theme::couleurs,
};
use media_api::{ChoixSource, GenreSource, ModeSon};
use rendu_video::Ecran;
use video::DemandePartage;

/// Vignette d'une source à partager.
pub(super) enum Vignette {
    Image(ImageSource),
    /// Fenêtre de texte, dessinée.
    Lignes,
    /// Capture de la source. Vide si le système la refuse.
    Capture(Ecran),
}

pub(super) struct Source {
    pub id: String,
    pub nom: SharedString,
    pub son: ModeSon,
    pub vignette: Vignette,
}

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

/// Nom et explication de l'interrupteur, selon le son qui partira vraiment.
pub(crate) fn texte_du_son(du_pc: bool) -> (&'static str, &'static str) {
    match du_pc {
        true => ("Son du PC", "Tout ce que tu entends, sauf OndCord"),
        false => ("Son du jeu", "Part avec l'image"),
    }
}

pub struct LancerPartage {
    etat: Entity<Etat>,
    /// Faux : données d'exemple.
    reel: bool,
    /// La liste des sources n'est pas encore là.
    cherche: bool,
    erreur: Option<SharedString>,
    modale: Entity<EtatModale>,
    variante: Variante,
    sources: Vec<Source>,
    choisie: usize,
    logiciel: bool,
    haute: bool,
    fluide: bool,
    son_du_jeu: bool,
    son_du_pc: bool,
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
        let reel = etat.read(cx).client.is_some();
        let gardees = preferences(cx);
        let mut vue = Self {
            logiciel: match reel {
                true => etat.read(cx).encodeur.as_ref().is_some_and(|e| !e.materiel),
                false => simulation == Some(Simulation::EncodageLogiciel),
            },
            etat,
            reel,
            cherche: false,
            erreur: None,
            modale,
            variante: match simulation {
                Some(Simulation::Systeme) => Variante::Systeme,
                Some(_) => Variante::Vignettes,
                None => variante(),
            },
            sources: if reel || simulation == Some(Simulation::AucuneFenetre) {
                Vec::new()
            } else {
                exemple::sources()
            },
            choisie: 0,
            haute: !reel || gardees.partage_haut,
            fluide: !reel || gardees.partage_fluide,
            son_du_jeu: !reel || gardees.partage_son,
            son_du_pc: reel && gardees.partage_son_pc,
            sans_voix: true,
        };
        cx.on_release_in(window, |vue, window, cx| vue.vider(window, cx)).detach();
        if reel {
            vue.chercher(window, cx);
        }
        vue
    }

    fn vider(&mut self, window: &mut Window, cx: &mut App) {
        for source in &mut self.sources {
            if let Vignette::Capture(ecran) = &mut source.vignette {
                ecran.vider(window, cx);
            }
        }
        self.sources.clear();
    }

    /// Liste les écrans et les fenêtres, puis leurs aperçus un par un.
    fn chercher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.reel {
            self.sources = exemple::sources();
            return cx.notify();
        }
        if std::mem::replace(&mut self.cherche, true) {
            return;
        }
        self.vider(window, cx);
        (self.choisie, self.erreur) = (0, None);
        cx.notify();
        let recherche = cx.background_executor().spawn(async {
            (systeme::choix_source(), systeme::sources().map_err(|e| e.to_string()))
        });
        cx.spawn_in(window, async move |vue, cx| {
            let (choix, trouvees) = recherche.await;
            let trouvees = trouvees.unwrap_or_else(|raison| {
                _ = vue.update(cx, |vue, _| vue.erreur = Some(raison.into()));
                Vec::new()
            });
            let ids: Vec<_> = trouvees.iter().map(|s| s.id.clone()).collect();
            let suite = vue.update(cx, |vue, cx| {
                vue.cherche = false;
                vue.variante = match choix {
                    ChoixSource::Application => Variante::Vignettes,
                    ChoixSource::Systeme => Variante::Systeme,
                };
                vue.sources = trouvees
                    .into_iter()
                    .map(|s| Source {
                        son: match s.genre {
                            GenreSource::Fenetre { processus: Some(processus) } => {
                                ModeSon::Application { processus }
                            }
                            _ => ModeSon::ToutSaufOndCord,
                        },
                        id: s.id,
                        nom: s.nom.into(),
                        vignette: Vignette::Capture(Ecran::default()),
                    })
                    .collect();
                cx.notify();
            });
            if suite.is_err() {
                return;
            }
            for id in ids {
                let cherchee = id.clone();
                let image =
                    cx.background_executor().spawn(async move { systeme::apercu(&cherchee) });
                // Fenêtre fermée entre-temps : sa vignette reste vide.
                let Ok(image) = image.await else { continue };
                let suite = vue.update_in(cx, |vue, window, cx| {
                    let source = vue.sources.iter_mut().find(|s| s.id == id);
                    if let Some(Source { vignette: Vignette::Capture(ecran), .. }) = source {
                        ecran.presenter(image, window, cx);
                        cx.notify();
                    }
                });
                if suite.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    fn source(&self) -> Option<&Source> {
        self.sources.get(self.choisie).filter(|_| self.variante == Variante::Vignettes)
    }

    /// Un écran entier, ou un choix fait par le système : le son d'un seul programme est inconnu.
    fn du_pc(&self) -> bool {
        match self.source() {
            Some(source) => source.son == ModeSon::ToutSaufOndCord,
            None => self.variante == Variante::Systeme,
        }
    }

    fn son(&mut self) -> &mut bool {
        if self.du_pc() { &mut self.son_du_pc } else { &mut self.son_du_jeu }
    }

    fn demande(&mut self) -> DemandePartage {
        let son = *self.son();
        let source = self.source();
        DemandePartage {
            source: source.map(|s| s.id.clone()),
            hauteur: if self.haute { 1080 } else { 720 },
            images_par_seconde: if self.fluide { 60 } else { 30 },
            debit_bits_s: u32::from(self.debit()) * 1_000_000,
            son: son.then(|| source.map_or(ModeSon::ToutSaufOndCord, |s| s.son)),
            curseur: true,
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
        if self.cherche {
            return cadre().child("Recherche des écrans et des fenêtres").into_any_element();
        }
        match self.sources.get(self.choisie).map(|s| &s.vignette) {
            None => cadre()
                .child(icone("app-window", c.discret).size(e(16.)))
                .child(div().titre(jetons::TITRE_20).text_color(c.texte).child(match self.erreur {
                    Some(_) => "La liste n'arrive pas",
                    None => "Aucune fenêtre trouvée",
                }))
                .child(self.erreur.clone().unwrap_or("Ouvre ton jeu, puis actualise.".into()))
                .child(
                    Bouton::new("actualiser", "Actualiser")
                        .on_click(cx.listener(|vue, _, window, cx| vue.chercher(window, cx))),
                )
                .into_any_element(),
            Some(Vignette::Image(image)) => img(image.clone())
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
            Some(Vignette::Capture(ecran)) => {
                cadre().px(e(0.)).child(ecran.element(jetons::RAYON_CONTROLE)).into_any_element()
            }
        }
    }

    fn vignettes(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let choix = c.halo(c.b2, c.accent);
        let focus = c.focus();
        let rangee = div().id("sources").flex().flex_none().gap(e(4.)).mt(e(5.)).h(e(28.));
        // Au-delà de la maquette, la rangée défile.
        // La marge rendue laisse passer le contour de la vignette choisie.
        rangee
            .when(self.sources.len() > 4, |d| {
                d.overflow_x_scroll().p(e(1.)).m(-e(1.)).mt(e(4.)).h(e(30.))
            })
            .children(self.sources.iter().enumerate().map(|(i, source)| {
                let choisie = i == self.choisie;
                let image = match &source.vignette {
                    Vignette::Image(image) => img(image.clone())
                        .size_full()
                        .rounded(jetons::RAYON_LIGNE)
                        .object_fit(ObjectFit::Cover)
                        .into_any_element(),
                    Vignette::Capture(ecran) => {
                        ecran.element(jetons::RAYON_LIGNE).into_any_element()
                    }
                    Vignette::Lignes => {
                        div().size_full().p(e(3.)).child(lignes(e(1.), cx)).into_any_element()
                    }
                };
                Button::new(("source", i))
                    .accessibility_label(source.nom.clone())
                    .selected(choisie)
                    .group("source")
                    .flex()
                    .flex_col()
                    .items_stretch()
                    .justify_start()
                    .flex_1()
                    .map(|b| match self.sources.len() > 4 {
                        true => b.min_w(e(35.)),
                        false => b.min_w_0().max_w(e(37.)),
                    })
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
                            .child(source.nom.clone()),
                    )
                    .on_click(cx.listener(move |vue, _, _, cx| {
                        vue.choisie = i;
                        cx.notify();
                    }))
            }))
    }

    fn reglages(&mut self, en_cours: bool, cx: &mut Context<Self>) -> Div {
        let c = couleurs(cx);
        let (nom_son, detail_son) = texte_du_son(self.du_pc());
        let son = *self.son();
        let vue = cx.entity();
        let titre = |texte| div().mb(e(2.)).font_weight(FontWeight::SEMIBOLD).child(texte);
        let filet = || div().flex_none().h(px(1.)).bg(c.filet);
        let interrupteur = |id,
                            nom: &'static str,
                            detail: &'static str,
                            actif,
                            fige,
                            changer: fn(&mut Self, bool)| {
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
                .child(Interrupteur::new(id, nom, actif).desactive(fige).on_change(
                    move |v, _, cx| {
                        vue.update(cx, |vue, cx| {
                            changer(vue, v);
                            cx.notify();
                        })
                    },
                ))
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
        } else if self.reel && !en_cours {
            // Le partage dira lequel a vraiment servi.
            let texte = format!("Carte graphique si possible, environ {} Mb/s", self.debit());
            ("graphics-card", c.secondaire, texte)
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
            .child(interrupteur("son", nom_son, detail_son, son, false, |v, b| *v.son() = b))
            .child(interrupteur(
                "sans-voix",
                "Sans vos voix",
                "Personne ne s'entend en double",
                self.sans_voix,
                // Les voix ne partent jamais dans un partage.
                self.reel,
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
            .child(self.actions(en_cours, cx).mt_auto().pt(e(6.)))
    }

    fn actions(&self, en_cours: bool, cx: &mut Context<Self>) -> Div {
        let modale = self.modale.clone();
        let annuler = modale.clone();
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
            .child(div().flex().flex_col().flex_1().child(principal.grand().on_click(cx.listener(
                move |vue, _, window, cx| {
                    let demande = vue.demande();
                    let (haut, fluide) = (vue.haute, vue.fluide);
                    let son = (vue.son_du_jeu, vue.son_du_pc);
                    if vue.reel && !en_cours {
                        modifier(cx, |p| {
                            (p.partage_haut, p.partage_fluide) = (haut, fluide);
                            (p.partage_son, p.partage_son_pc) = son;
                        });
                    }
                    vue.etat.update(cx, |etat, cx| match en_cours {
                        true => etat.arreter_partage(cx),
                        false => etat.partager(demande, cx),
                    });
                    fermer(&modale, window, cx);
                },
            ))))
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
        let avec_vignettes =
            !self.cherche && self.variante == Variante::Vignettes && !self.sources.is_empty();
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

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    #[gpui_kit::test]
    fn le_son_du_pc_ne_part_que_si_on_le_demande(cx: &mut TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let etat = cx.new(|_| crate::exemple::etat());
        let (vue, cx) = cx.add_window_view(|window, cx| LancerPartage::new(etat, window, cx));
        vue.update(cx, |vue, _| {
            vue.variante = Variante::Vignettes;
            assert_eq!(vue.demande().son, Some(ModeSon::Application { processus: 0 }));
            // Un écran entier, puis le choix du système : tout le PC, donc rien sans accord.
            vue.sources[0].son = ModeSon::ToutSaufOndCord;
            assert!(vue.du_pc() && vue.demande().son.is_none());
            vue.variante = Variante::Systeme;
            assert!(vue.du_pc() && vue.demande().son.is_none());
            *vue.son() = true;
            assert_eq!(vue.demande().son, Some(ModeSon::ToutSaufOndCord));
            assert!(vue.son_du_jeu, "l'autre choix ne bouge pas");
        });
    }
}
