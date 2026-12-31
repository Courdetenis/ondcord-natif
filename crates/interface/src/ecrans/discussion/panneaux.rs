//! Autour de la liste : panneaux du champ d'écriture, colonne de droite, fenêtres et états.

use std::time::Duration;

use gpui_kit::{
    AnyElement, App, Context, Div, ExternalPaths, Focusable as _, FontWeight, ImageSource,
    ObjectFit, SharedString, Stateful, Window, base::Button, div, img, prelude::*, px, size,
};
use protocole::{
    Autocollant, Decor, GenreSalon, Gif, Recette,
    limites::{AUTOCOLLANTS_PAR_SERVEUR, MESSAGE_MAX},
};

use super::{
    Discussion,
    fil::{self, GIFS_RECENTS, Genre, Joint, Piece},
    gifs::Refus,
    klipy::Place,
};
use crate::{
    composants::*,
    dates,
    etat::{Superposition, statut},
    jetons::{self, e},
    preferences::preferences,
    theme::{contour, couleurs},
};

/// Ouvert au-dessus du champ d'écriture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panneau {
    Plus,
    Gif,
    Autocollant,
    Emoji,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Droite {
    Rien,
    Membres,
    Recherche,
    Epingles,
}

pub enum Fenetre {
    /// Image ou vidéo agrandie ; vrai quand la vidéo joue.
    Image(Piece, bool),
    Supprimer(i64),
}

/// État vide ou erreur, au milieu de la place donnée. Le même partout.
pub fn annonce(
    dessin: &'static str,
    titre: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    cx: &App,
) -> Div {
    let c = couleurs(cx);
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(e(2.))
        .size_full()
        .px(e(6.))
        .text_center()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(e(16.))
                .mb(e(2.))
                .rounded(jetons::RAYON_MODALE)
                .bg(c.b3)
                .child(icone(dessin, c.accent).size(e(8.))),
        )
        .child(div().titre(jetons::TITRE_20).child(titre.into()))
        .child(div().text_color(c.secondaire).child(detail.into()))
}

/// Les boutons d'une [`annonce`], toujours à la même distance de sa phrase.
pub fn actions(boutons: impl IntoIterator<Item = Bouton>) -> Div {
    div().flex().gap(e(3.)).mt(e(4.)).children(boutons)
}

/// Silhouettes immobiles : rien ne se redessine en attendant.
pub fn chargement(cx: &App) -> AnyElement {
    let c = couleurs(cx);
    let barre = move |largeur: f32| div().h(e(3.)).w(e(largeur)).rounded_full().bg(c.b3);
    div()
        .id("chargement")
        .flex()
        .flex_col()
        .justify_end()
        .gap(e(6.))
        .size_full()
        .px(e(6.))
        .pb(e(5.))
        .children([(80., 48.), (64., 92.), (96., 40.), (56., 72.)].map(|(a, b)| {
            div()
                .flex()
                .gap(e(4.))
                .child(div().flex_none().size(e(10.)).rounded_full().bg(c.b3))
                .child(div().flex().flex_col().gap(e(2.5)).child(barre(a / 3.)).child(barre(b)))
        }))
        .child(div().text_center().text_color(c.discret).child("Chargement des messages"))
        .into_any_element()
}

/// Visible seulement quand des fichiers survolent la fenêtre.
pub fn depose(salon: &SharedString, cx: &App) -> impl IntoElement + use<> {
    let c = couleurs(cx);
    div()
        .absolute()
        .top(e(2.))
        .left(e(2.))
        .right(e(2.))
        .bottom(e(2.))
        .invisible()
        .group_drag_over::<ExternalPaths>("centre", |s| s.visible())
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(e(3.))
        .rounded(jetons::RAYON_MODALE)
        .border_2()
        .border_color(c.accent)
        .bg(c.b1.opacity(0.94))
        .child(icone("upload-simple", c.accent).size(e(10.)))
        .child(div().titre(jetons::TITRE_20).child("Dépose tes fichiers"))
        .child(
            div()
                .text_color(c.secondaire)
                .child(format!("Ils attendront sous le champ de {salon}. 25 Mo maximum.")),
        )
}

/// Une vignette cliquable des panneaux.
fn vignette(
    id: (&'static str, usize),
    nom: SharedString,
    source: impl Into<Option<ImageSource>>,
    pose: ObjectFit,
    cx: &App,
) -> Button {
    let c = couleurs(cx);
    let halo = c.focus();
    Button::new(id)
        .accessibility_label(nom.clone())
        .flex()
        .items_center()
        .justify_center()
        .size(e(22.))
        .rounded(jetons::RAYON_CONTROLE)
        .bg(c.b3)
        .cursor_pointer()
        .hover(|s| s.bg(c.b4))
        .focus_visible(|s| s.shadow(halo))
        .tooltip(infobulle(nom))
        .children(source.into().map(|source| {
            div().size(e(20.)).child(ImageAnimee::new(source, jetons::RAYON_LIGNE, pose))
        }))
}

/// Une ligne de la liste des membres : qui, son nom, son activité, son statut, sa voix.
type Membre = (protocole::IdUtilisateur, String, Option<String>, Statut, (Recette, f32));

impl Discussion {
    pub(super) fn ouvrir_fenetre(
        &mut self,
        fenetre: Fenetre,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.fenetre = Some(fenetre);
        self.modale.update(cx, |m, cx| m.ouvrir(window, cx));
        cx.notify();
    }

    /// Réponse, modification, erreur et pièces en attente, au-dessus du champ.
    pub(super) fn bandeaux(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = couleurs(cx);
        let bandeau = || {
            div()
                .flex()
                .items_center()
                .gap(e(2.))
                .mx(e(6.))
                .mb(e(2.))
                .pl(e(3.))
                .pr(e(1.))
                .min_h(e(10.))
                .rounded(jetons::RAYON_CONTROLE)
                .bg(c.b1)
                .taille(jetons::TEXTE_SECONDAIRE)
        };
        let fermer = |nom: &'static str,
                      f: fn(&mut Self, &mut Window, &mut Context<Self>),
                      cx: &mut Context<Self>| {
            let vue = cx.entity();
            BoutonIcone::new(nom, "x", nom).on_click(move |_, window, cx| {
                vue.update(cx, |vue, cx| {
                    f(vue, window, cx);
                    cx.notify();
                });
            })
        };
        let mut bandeaux = Vec::new();
        if let Some(erreur) = self.erreur.clone() {
            bandeaux.push(
                bandeau()
                    .child(icone("warning-circle", c.danger))
                    .child(div().flex_1().min_w_0().child(erreur))
                    .child(fermer("Fermer l'erreur", |v, _, _| v.erreur = None, cx))
                    .into_any_element(),
            );
        }
        if self.edition.is_some() {
            let annuler = |v: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                v.edition = None;
                v.reprendre_brouillon(window, cx);
            };
            bandeaux.push(
                bandeau()
                    .child(icone("pencil-simple", c.accent))
                    .child(div().flex_1().child("Tu modifies un message. Entrée pour valider."))
                    .child(fermer("Annuler la modification", annuler, cx))
                    .into_any_element(),
            );
        }
        bandeaux
    }

    /// Dans le cadre du champ, au-dessus du texte : à qui je réponds et les pièces en attente.
    pub(super) fn dans_cadre(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let c = couleurs(cx);
        let salon = self.salon;
        let mut cadre = Vec::new();
        let cite = self.reponse.and_then(|id| {
            let auteur = self.depot.update(cx, |d, _| d.message(salon, id).map(|m| m.auteur))?;
            let etat = self.etat.read(cx);
            let couleur = etat.utilisateur(auteur).map(|u| c.pseudo(u.bonhomme.c1));
            Some((etat.nom(auteur), couleur.unwrap_or(c.texte)))
        });
        let pieces = self.depot.read(cx).fils.get(&salon).map(|f| f.pieces.clone());
        let pieces = pieces.unwrap_or_default();
        if let Some((nom, couleur)) = cite {
            let vue = cx.entity();
            cadre.push(
                div()
                    .flex()
                    .items_center()
                    .gap(e(2.))
                    .h(e(10.))
                    .pl(e(4.))
                    .pr(e(1.5))
                    .rounded_t(jetons::RAYON_IMAGE)
                    .bg(c.b4)
                    .child(icone("arrow-bend-up-left", c.texte))
                    .child(
                        div().flex().flex_1().min_w_0().gap(e(1.)).child("Réponse à").child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(couleur)
                                .child(nom),
                        ),
                    )
                    .child(BoutonIcone::new("annuler-reponse", "x", "Annuler la réponse").on_click(
                        move |_, _, cx| {
                            vue.update(cx, |vue, cx| {
                                vue.reponse = None;
                                cx.notify();
                            });
                        },
                    ))
                    .into_any_element(),
            );
        }
        if pieces.is_empty() {
            return cadre;
        }
        let cote = f32::from(e(46.)) * window.scale_factor();
        let sources: Vec<_> = self
            .depot
            .update(cx, |d, cx| pieces.iter().map(|p| d.joint(p, cote as u32, cx)).collect());
        let cartes = pieces.iter().zip(sources).enumerate().map(|(i, (piece, source))| {
            let vue = cx.entity();
            let retirer =
                BoutonIcone::new(("retirer", i), "trash", format!("Retirer {}", piece.nom))
                    .on_click(move |_, _, cx| {
                        vue.update(cx, |vue, cx| {
                            let salon = vue.salon;
                            vue.depot.update(cx, |d, cx| {
                                let pieces = &mut d.fil(salon).pieces;
                                if i < pieces.len() {
                                    pieces.remove(i);
                                }
                                cx.notify();
                            });
                            cx.notify();
                        });
                    });
            let carte = div()
                .relative()
                .flex()
                .flex_col()
                .w(e(50.))
                .h(e(36.5))
                .rounded(jetons::RAYON_IMAGE)
                .bg(c.b2);
            let carte = match source.ok().flatten() {
                Some(source) => carte
                    .p(e(2.))
                    .child(
                        img(source)
                            .w_full()
                            .h(e(26.))
                            .rounded(jetons::RAYON_LIGNE)
                            .object_fit(ObjectFit::Cover),
                    )
                    .child(
                        div()
                            .mt(e(1.5))
                            .truncate()
                            .taille(jetons::TEXTE_SECONDAIRE)
                            .child(piece.nom.clone()),
                    ),
                None => {
                    let zip = piece.nom.to_lowercase().ends_with(".zip");
                    let dessin = if zip { "file-zip" } else { "file" };
                    carte
                        .p(e(3.5))
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .child(icone_pleine(dessin, c.anneau).size(e(10.)))
                        .child(
                            div()
                                .mt_auto()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(piece.nom.clone()),
                        )
                        .child(div().text_color(c.discret).child(fil::taille(piece.octets)))
                }
            };
            carte.child(
                div()
                    .absolute()
                    .top(-e(1.5))
                    .right_0()
                    .rounded(jetons::RAYON_CONTROLE)
                    .bg(c.b1)
                    .shadow(vec![contour(c.filet, px(1.))])
                    .child(retirer),
            )
        });
        let cartes: Vec<_> = cartes.collect();
        let vue = cx.entity();
        cadre.push(
            div()
                .flex()
                .flex_wrap()
                .items_end()
                .gap(e(3.))
                .pt(e(3.5))
                .px(e(4.))
                .pb(e(1.5))
                .children(cartes)
                // En plus de la maquette : envoyer des pièces sans texte à la souris.
                .child(div().ml_auto().child(
                    Bouton::new("envoyer", "Envoyer").principal().on_click(move |_, window, cx| {
                        vue.update(cx, |vue, cx| {
                            let texte = vue.saisie.read(cx).texte(cx).trim().to_string();
                            // Comme le champ : un message trop long reste là.
                            if texte.chars().count() > MESSAGE_MAX {
                                return;
                            }
                            vue.saisie.update(cx, |s, cx| s.definir_texte("", window, cx));
                            vue.valider(texte, window, cx);
                        });
                    }),
                ))
                .into_any_element(),
        );
        cadre
    }

    pub(super) fn panneau_saisie(
        &mut self,
        panneau: Panneau,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = couleurs(cx);
        let boite = |largeur: f32| {
            let mut ombre = contour(c.ombre.opacity(0.5), px(0.));
            ombre.offset.y = e(2.);
            ombre.blur_radius = e(6.);
            div()
                .id("panneau")
                .occlude()
                .absolute()
                .bottom_full()
                .mb(e(2.))
                .flex()
                .flex_col()
                .gap(e(2.))
                .w(e(largeur))
                // Panneau étroit : le sélecteur garde ses marges.
                .max_w(gpui_kit::relative(0.96))
                .max_h(e(136.))
                .overflow_y_scroll()
                .p(e(3.))
                .rounded(jetons::RAYON_CONTROLE)
                .bg(c.pop)
                .shadow(vec![ombre, contour(c.filet, px(1.))])
        };
        let reel = self.etat.read(cx).client.is_some();
        let bord = if self.etroit { e(2.) } else { e(6.) };
        let titre = |texte: &'static str| {
            div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.discret).child(texte)
        };
        let grille = || div().flex().flex_wrap().gap(e(2.));
        let ajouter = |id: &'static str, texte: &'static str, cx: &mut Context<Self>| {
            let vue = cx.entity();
            Bouton::new(id, texte).on_click(move |_, window, cx| {
                vue.update(cx, |vue, cx| vue.choisir(panneau, window, cx));
            })
        };
        let envoi = |piece: Piece, cx: &mut Context<Self>| {
            let vue = cx.entity();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
                vue.update(cx, |vue, cx| {
                    vue.fermer_panneau(cx);
                    vue.envoyer("", vec![piece.clone()], cx);
                });
            }
        };
        match panneau {
            Panneau::Plus => {
                let choix =
                    |id: &'static str, dessin, texte: &'static str, cx: &mut Context<Self>| {
                        let vue = cx.entity();
                        let halo = c.focus();
                        Button::new(id)
                            .accessibility_label(texte)
                            .flex()
                            .justify_start()
                            .items_center()
                            .gap(e(3.))
                            .w_full()
                            .h(e(10.))
                            .px(e(3.))
                            .rounded(jetons::RAYON_LIGNE)
                            .cursor_pointer()
                            .hover(|s| s.bg(c.b3))
                            .focus_visible(|s| s.shadow(halo))
                            .child(icone(dessin, c.secondaire))
                            .child(texte)
                            .on_click(move |_, window, cx| {
                                vue.update(cx, |vue, cx| vue.choisir(Panneau::Plus, window, cx));
                            })
                    };
                boite(56.)
                    .left(e(6.))
                    .gap(e(0.5))
                    .p(e(1.5))
                    .child(choix("joindre-image", "image", "Image ou vidéo", cx))
                    .child(choix("joindre-fichier", "file", "Fichier", cx))
                    .into_any_element()
            }
            Panneau::Gif if reel => boite(118.)
                .right(bord)
                .child(self.onglets(panneau, cx))
                .child(self.recherche_gifs(window, cx))
                .child(ajouter("ajouter-gif", "Choisir un GIF sur ce PC", cx))
                .into_any_element(),
            Panneau::Gif => {
                let gifs = self.depot.read(cx).gifs.clone();
                let vignettes: Vec<_> = gifs
                    .into_iter()
                    .enumerate()
                    .filter_map(|(i, gif)| {
                        let source = gif.source.clone()?;
                        Some(
                            vignette(("gif", i), gif.nom.clone(), source, ObjectFit::Cover, cx)
                                .on_click(envoi(gif, cx)),
                        )
                    })
                    .collect();
                boite(118.)
                    .right(bord)
                    .child(self.onglets(panneau, cx))
                    .child(titre("Tes GIF récents"))
                    .child(grille().children(vignettes))
                    .child(ajouter("ajouter-gif", "Choisir un GIF sur ce PC", cx))
                    .into_any_element()
            }
            // Ceux du serveur et leur ajout, puis les fournis : l'inverse les cachait sous le pli.
            Panneau::Autocollant => {
                let serveur: Vec<AnyElement> =
                    if reel { self.autocollants_recus(window, cx) } else { Vec::new() };
                boite(118.)
                    .right(bord)
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_between()
                            .child(self.onglets(panneau, cx))
                            .children(self.creer_autocollant(cx)),
                    )
                    .children(serveur)
                    .children(self.stickers(cx))
                    .into_any_element()
            }
            Panneau::Emoji => boite(118.)
                .right(bord)
                .child(self.onglets(panneau, cx))
                .children(self.emojis(cx))
                .into_any_element(),
        }
    }

    /// Champ, puis tendances ou résultats, qui défilent sous lui.
    fn recherche_gifs(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let petit = |texte: SharedString| {
            div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.secondaire).child(texte)
        };
        if let Some(Refus::SansCle(raison)) = &self.gifs.refus {
            return div()
                // Le champ de recherche a disparu avec le focus : Échap doit encore fermer.
                .track_focus(&self.gifs.champ.focus_handle(cx))
                .flex()
                .flex_col()
                .items_center()
                .gap(e(2.))
                .px(e(4.))
                .py(e(5.))
                .text_center()
                .child(icone("gif", c.discret).size(e(8.)))
                .child(div().titre(jetons::TITRE_16).child("La recherche de GIF est éteinte"))
                .child(petit(raison.clone()))
                .into_any_element();
        }
        let vide = self.gifs.champ.read(cx).value().trim().is_empty();
        let recents = if vide { self.gifs_recents(window, cx) } else { Vec::new() };
        let trouves = self.gifs.trouves.clone();
        let vignettes: Vec<_> = trouves
            .into_iter()
            .enumerate()
            .map(|(i, gif)| self.vignette_klipy(("trouve", i), gif, window, cx))
            .collect();
        let etat: Option<SharedString> = match &self.gifs.refus {
            Some(Refus::Echec(raison)) => Some(raison.clone()),
            _ if self.gifs.en_cours() && vignettes.is_empty() => Some("Recherche…".into()),
            _ if self.gifs.en_cours() || !vignettes.is_empty() => None,
            _ => Some("Rien trouvé. Essaie un autre mot.".into()),
        };
        let rate = matches!(self.gifs.refus, Some(Refus::Echec(_)));
        let bouton = (rate || self.gifs.reste).then(|| {
            let vue = cx.entity();
            Bouton::new("suite-gifs", if rate { "Réessayer" } else { "Plus de GIF" })
                .desactive(self.gifs.en_cours())
                .on_click(move |_, _, cx| {
                    vue.update(cx, |vue, cx| vue.suite_gifs(Duration::ZERO, cx));
                })
        });
        let titre = |texte: &'static str| {
            div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.discret).child(texte)
        };
        let grille = || div().flex().flex_wrap().gap(e(2.));
        div()
            .flex()
            .flex_col()
            .gap(e(2.))
            .child(Champ::new(&self.gifs.champ).icone("magnifying-glass"))
            .child(
                div()
                    .id("gifs")
                    .flex()
                    .flex_col()
                    .gap(e(2.))
                    // Une hauteur fixe : le champ ne bouge pas pendant qu'on écrit.
                    .h(e(58.))
                    .overflow_y_scroll()
                    .when(!recents.is_empty(), |d| {
                        d.child(titre("Tes GIF récents")).child(grille().children(recents))
                    })
                    .when(vide && !vignettes.is_empty(), |d| d.child(titre("Tendances")))
                    .child(grille().children(vignettes))
                    .children(etat.map(petit))
                    .children(bouton.map(|b| div().flex().child(b))),
            )
            .into_any_element()
    }

    /// « + Créer » : un autocollant de plus pour le serveur (maquette 24). Rien en privé.
    fn creer_autocollant(&self, cx: &mut Context<Self>) -> Option<Bouton> {
        let etat = self.etat.read(cx);
        let serveur = etat.salon(self.salon)?.serveur;
        let nombre = etat.autocollants.iter().filter(|a| a.serveur == serveur).count();
        Some(
            Bouton::new("ajouter-autocollant", "Créer")
                .icone("plus")
                .desactive(nombre >= AUTOCOLLANTS_PAR_SERVEUR)
                .on_click(cx.listener(|vue, _, window, cx| {
                    vue.choisir(Panneau::Autocollant, window, cx);
                })),
        )
    }

    /// Ceux du serveur ; en privé, ceux de tous mes serveurs.
    pub(super) fn autocollants_recus(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let c = couleurs(cx);
        let etat = self.etat.read(cx);
        let serveur = etat.salon(self.salon).map(|s| s.serveur);
        let autocollants: Vec<Autocollant> = etat
            .autocollants
            .iter()
            .filter(|a| serveur.is_none_or(|s| s == a.serveur))
            .cloned()
            .collect();
        let titre = if serveur.is_some() { "Autocollants du serveur" } else { "Tes autocollants" };
        let mut contenu = vec![
            div()
                .taille(jetons::TEXTE_SECONDAIRE)
                .text_color(c.discret)
                .child(titre)
                .into_any_element(),
        ];
        let nombre = autocollants.len();
        if nombre == 0 {
            contenu.push(
                div()
                    .text_color(c.secondaire)
                    .child(if serveur.is_some() {
                        "Aucun autocollant. Ajoute un PNG, un WebP ou un GIF."
                    } else {
                        "Aucun autocollant dans tes serveurs."
                    })
                    .into_any_element(),
            );
        }
        let cote = (f32::from(e(20.)) * window.scale_factor()).ceil() as u32;
        // shortcut: toutes les vignettes sont décodées, même sous le pli ; à trier si cinquante GIF
        // lourds remplissent la mémoire réservée aux images.
        let vignettes: Vec<_> = autocollants
            .into_iter()
            .map(|a| {
                let piece = Piece::autocollant(&a.nom, &a.fichier, (a.largeur, a.hauteur));
                let source = self.depot.update(cx, |d, cx| d.joint(&piece, cote, cx));
                let (id, vue) = (("autocollant", a.id.0 as usize), cx.entity());
                vignette(id, piece.nom, source.ok().flatten(), ObjectFit::Contain, cx).on_click(
                    move |_, _, cx| {
                        vue.update(cx, |vue, cx| {
                            vue.fermer_panneau(cx);
                            let joint = Joint { autocollant: Some(a.clone()), ..Joint::default() };
                            vue.envoyer_avec("", joint, cx);
                        });
                    },
                )
            })
            .collect();
        contenu.push(div().flex().flex_wrap().gap(e(2.)).children(vignettes).into_any_element());
        contenu
    }

    fn vignette_klipy(
        &mut self,
        id: (&'static str, usize),
        gif: Gif,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Button {
        let nom: SharedString = match gif.description.trim() {
            "" => "GIF".into(),
            description => description.to_string().into(),
        };
        // Aux pixels de cet écran, pas plus : une page en montre deux douzaines.
        let cote = f32::from(e(20.)) * window.scale_factor();
        let place = self.depot.update(cx, |d, cx| d.gif(&gif.apercu, cote.ceil() as u32, cx));
        // Perdu, la case reste grise et garde sa description.
        let source = match place {
            Place::Image(image) => Some(ImageSource::Render(image)),
            Place::Attente | Place::Perdue(_) => None,
        };
        let vue = cx.entity();
        vignette(id, nom, source, ObjectFit::Cover, cx).on_click(move |_, _, cx| {
            vue.update(cx, |vue, cx| vue.envoyer_gif(gif.clone(), cx));
        })
    }

    /// Ceux de KLIPY d'abord, puis les fichiers envoyés depuis l'ouverture de l'application.
    fn gifs_recents(&mut self, window: &Window, cx: &mut Context<Self>) -> Vec<Button> {
        let mut recents = Vec::new();
        for (i, gif) in preferences(cx).gifs_recents.into_iter().enumerate() {
            recents.push(self.vignette_klipy(("recent", i), gif, window, cx));
        }
        let gifs = self.depot.read(cx).gifs.clone();
        let fichiers = gifs
            .into_iter()
            .take(GIFS_RECENTS.saturating_sub(recents.len()))
            .enumerate()
            .map(|(i, gif)| {
                let cote = f32::from(e(20.)) * window.scale_factor();
                let source = self.depot.update(cx, |d, cx| d.joint(&gif, cote as u32, cx));
                let vue = cx.entity();
                vignette(("gif", i), gif.nom.clone(), source.ok().flatten(), ObjectFit::Cover, cx)
                    .on_click(move |_, _, cx| {
                        vue.update(cx, |vue, cx| {
                            vue.fermer_panneau(cx);
                            vue.envoyer("", vec![gif.clone()], cx);
                        });
                    })
            })
            .collect::<Vec<_>>();
        recents.extend(fichiers);
        recents
    }

    pub(super) fn panneau_droit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let mut droite = self.droite(window);
        // Le champ de l'en-tête ne prend pas la place des membres.
        if droite == Droite::Recherche && self.recherche_en_entete(cx) {
            let etroite = f32::from(window.viewport_size().width) < super::LARGEUR_AVEC_MEMBRES;
            droite = if etroite { Droite::Rien } else { Droite::Membres };
        }
        let c = couleurs(cx);
        let cadre = div()
            .id("droite")
            .flex()
            .flex_col()
            .flex_none()
            // La recherche montre des extraits : plus large (maquette 33).
            .w(if droite == Droite::Recherche { e(108.) } else { jetons::PANNEAU_DROIT })
            .h_full()
            .overflow_y_scroll()
            .px(e(4.))
            .py(e(3.))
            .bg(c.b1);
        match droite {
            Droite::Rien => None,
            Droite::Membres => Some(self.membres(cadre, window, cx)),
            Droite::Recherche => Some(self.panneau_recherche(cadre, window, cx)),
            Droite::Epingles => Some(self.epingles(cadre, cx)),
        }
    }

    fn membres(
        &mut self,
        cadre: Stateful<Div>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let c = couleurs(cx);
        let carte = {
            let etat = self.etat.read(cx);
            let serveur = etat.serveur;
            let occupe =
                etat.salons_de(serveur, true).find(|s| etat.presents_dans(s.id).next().is_some());
            occupe.or_else(|| etat.salons_de(serveur, true).next()).map(|s| {
                let decor = match s.genre {
                    GenreSalon::Vocal { decor } => decor,
                    GenreSalon::Texte => Decor::Salon,
                };
                let premier = etat.presents_dans(s.id).map(|p| p.depuis).min();
                let depuis = premier.map(|depuis| match etat.client {
                    Some(_) => dates::duree(depuis),
                    None => "1 h 12".into(),
                });
                (s.id, s.nom.clone(), decor, etat.presents_dans(s.id).count(), depuis)
            })
        };
        let carte = carte.map(|(id, nom, decor, presents, depuis)| {
            let etat = self.etat.clone();
            let taille = size(jetons::PANNEAU_DROIT - e(8.), e(31.));
            let piece = salon::vignette_piece(decor, !c.clair, taille);
            div().flex_none().mb(e(5.)).child(
                CarteSalonVocal::new("salon-vocal", nom, presents)
                    .visuel(piece.rounded_t(jetons::RAYON_IMAGE))
                    .depuis(depuis)
                    .on_ouvrir(move |_, _, cx| etat.update(cx, |e, cx| e.rejoindre(id, cx))),
            )
        });

        let personnes: Vec<_> = {
            let etat = self.etat.read(cx);
            // Sans serveur, les exemples montrent tout le monde.
            etat.utilisateurs
                .iter()
                .filter(|u| etat.client.is_none() || etat.role(etat.serveur, u.id).is_some())
                .map(|u| {
                    // La voix ne se montre que sur le bonhomme, pas sur une photo.
                    let voix = etat.presents.iter().find(|p| p.id == u.id && u.photo.is_none());
                    let voix = voix.map_or(0., |p| p.niveau);
                    let parle = (u.bonhomme, voix);
                    (u.id, u.pseudo.clone(), u.activite.clone(), statut(u.presence), parle)
                })
                .collect()
        };
        let (presents, absents): (Vec<_>, Vec<_>) =
            personnes.into_iter().partition(|p| p.3 != Statut::HorsLigne);
        let mut groupe = |titre: &str, personnes: Vec<Membre>| {
            let titre = div()
                .flex_none()
                .mb(e(1.))
                .taille(jetons::TEXTE_SECONDAIRE)
                .text_color(c.discret)
                .child(format!("{titre}, {}", personnes.len()));
            let lignes: Vec<_> = personnes
                .into_iter()
                .map(|(id, nom, activite, statut, (recette, voix))| {
                    let image =
                        self.etat.update(cx, |etat, cx| etat.avatar(id, e(8.), false, window, cx));
                    let etat = self.etat.clone();
                    let halo = c.halo(c.b1, c.accent);
                    Button::new(("membre", id.0 as usize))
                        .accessibility_label(format!("Profil de {nom}"))
                        .flex()
                        .flex_none()
                        .justify_start()
                        .items_center()
                        .gap(e(3.))
                        .w_full()
                        .h(e(12.))
                        .rounded(jetons::RAYON_LIGNE)
                        .cursor_pointer()
                        .hover(|s| s.bg(c.b3))
                        .focus_visible(|s| s.shadow(halo))
                        .when(statut == Statut::HorsLigne, |d| d.opacity(0.72))
                        .child(
                            Avatar::new(e(8.), image)
                                .parle(("voix", id.0 as usize), recette, voix)
                                .statut(statut),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .line_height(a_l_echelle(e(5.)))
                                        .truncate()
                                        .child(nom),
                                )
                                .children(activite.map(|a| {
                                    div()
                                        .taille(jetons::TEXTE_SECONDAIRE)
                                        .text_color(c.secondaire)
                                        .truncate()
                                        .child(a)
                                })),
                        )
                        .on_click(move |_, _, cx| {
                            etat.update(cx, |e, cx| e.ouvrir(Superposition::Profil(id), cx));
                        })
                })
                .collect();
            (titre, lignes)
        };
        let en_ligne = groupe("En ligne", presents);
        let hors_ligne = groupe("Hors ligne", absents);
        cadre
            .children(carte)
            .child(en_ligne.0)
            .children(en_ligne.1)
            .child(hors_ligne.0.mt(e(5.)))
            .children(hors_ligne.1)
    }

    /// Les messages épinglés du salon.
    fn epingles(&mut self, cadre: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = couleurs(cx);
        let etat = self.etat.read(cx);
        let ici = self.depot.read(cx).fils.get(&self.salon);
        // Avec un serveur, la liste vient de lui : elle couvre tout l'historique.
        let reel = etat.client.is_some();
        let epingles = self.depot.read(cx).epingles.get(&self.salon).map(|e| &e.recus);
        let source: &[fil::Message] = match (reel, epingles) {
            (false, _) => ici.map_or(&[], |f| &f.messages),
            (true, Some(Some(Ok(liste)))) => liste,
            (true, _) => &[],
        };
        let trouves: Vec<_> = source
            .iter()
            .filter(|m| m.epingle)
            .map(|m| {
                let extrait = m.extrait(|id| etat.utilisateur(id).map(|u| u.pseudo.clone()));
                (m.id, m.auteur, m.jour(), m.heure.clone(), extrait)
            })
            .collect();
        let vide = trouves.is_empty().then(|| match epingles {
            _ if reel && !matches!(epingles, Some(Some(_))) => "Chargement…".into(),
            Some(Some(Err(raison))) => raison.to_string(),
            _ if self.tient_les_epingles(cx) => {
                "Rien d'épinglé ici. Survole un message pour l'épingler.".into()
            }
            _ => "Rien d'épinglé ici.".into(),
        });
        let cartes: Vec<_> = trouves
            .into_iter()
            .rev()
            .map(|(id, auteur, jour, heure, extrait)| {
                let etat = self.etat.read(cx);
                let nom = etat.nom(auteur);
                let couleur =
                    etat.utilisateur(auteur).map_or(c.discret, |u| c.pseudo(u.bonhomme.c1));
                let vue = cx.entity();
                let halo = c.halo(c.b1, c.accent);
                Button::new(("epingle", id as usize))
                    .accessibility_label(format!("{nom} : {extrait}"))
                    .flex()
                    .flex_col()
                    .flex_none()
                    .items_start()
                    .w_full()
                    .mb(e(2.))
                    .p(e(3.))
                    .rounded(jetons::RAYON_CONTROLE)
                    .bg(c.b2)
                    .cursor_pointer()
                    .hover(|s| s.bg(c.b3))
                    .focus_visible(|s| s.shadow(halo))
                    .child(
                        div()
                            .flex()
                            .gap(e(2.))
                            .items_end()
                            .child(div().titre(jetons::TEXTE).text_color(couleur).child(nom))
                            .child(
                                div()
                                    .taille(jetons::TEXTE_SECONDAIRE)
                                    .text_color(c.discret)
                                    .child(format!("{jour}, {heure}")),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .taille(jetons::TEXTE_SECONDAIRE)
                            .line_clamp(3)
                            .child(extrait),
                    )
                    .on_click(move |_, _, cx| {
                        vue.update(cx, |vue, cx| vue.aller_au_message(id, cx));
                    })
            })
            .collect();
        cadre
            .child(div().flex_none().titre(jetons::TITRE_16).mb(e(3.)).child("Messages épinglés"))
            .children(vide.map(|texte: String| {
                div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.secondaire).child(texte)
            }))
            .children(cartes)
    }

    pub(super) fn fenetre_ouverte(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let c = couleurs(cx);
        let vue = cx.entity();
        let fermer = {
            let modale = self.modale.clone();
            move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| {
                modale.update(cx, |m, cx| m.fermer(window, cx));
            }
        };
        let (nom, largeur, contenu) = match self.fenetre.as_ref()? {
            Fenetre::Supprimer(id) => {
                let id = *id;
                let fermer_apres = fermer.clone();
                let contenu = div()
                    .flex()
                    .flex_col()
                    .gap(e(3.))
                    .p(e(6.))
                    .child(div().titre(jetons::TITRE_20).child("Supprimer ce message ?"))
                    .child(div().text_color(c.secondaire).child("Personne ne pourra le relire."))
                    .child(
                        div()
                            .taille(jetons::TEXTE_SECONDAIRE)
                            .text_color(c.discret)
                            .child("Maj au clic sur « Supprimer » évite cette question."),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(e(2.))
                            .child(Bouton::new("annuler", "Annuler").on_click(fermer.clone()))
                            .child(Bouton::new("confirmer", "Supprimer").danger().on_click(
                                move |ev, window, cx| {
                                    vue.update(cx, |vue, cx| vue.supprimer(id, cx));
                                    fermer_apres(ev, window, cx);
                                },
                            )),
                    );
                ("Supprimer ce message", px(420.), contenu)
            }
            Fenetre::Image(piece, lecture) => {
                let fenetre = window.viewport_size();
                let largeur = (fenetre.width - e(40.)).min(px(1080.));
                let hauteur = fenetre.height - e(50.);
                let video = piece.genre == Genre::Video;
                let lecture = *lecture;
                let hauteur = hauteur.min(largeur * 0.5625);
                let cote = f32::from(hauteur) * window.scale_factor();
                let source = self.depot.update(cx, |d, cx| d.joint(piece, cote as u32, cx));
                let image =
                    div().flex().items_center().justify_center().w_full().h(hauteur).map(|d| {
                        match source {
                            Ok(source) => d.children(source.map(|source| {
                                ImageAnimee::new(source, px(0.), ObjectFit::Contain)
                            })),
                            Err(raison) => d.text_color(c.secondaire).child(raison),
                        }
                    });
                let contenu = div().flex().flex_col().gap(e(3.)).p(e(4.)).child(image).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(e(2.))
                        .child(div().flex_1().min_w_0().truncate().child(piece.nom.clone()))
                        .when(video, |d| {
                            // shortcut: pas encore de décodage ; le média branchera la lecture.
                            d.child(
                                Bouton::new("lire", if lecture { "Pause" } else { "Lecture" })
                                    .icone(if lecture { "pause" } else { "play" })
                                    .on_click(move |_, _, cx| {
                                        vue.update(cx, |vue, cx| {
                                            if let Some(Fenetre::Image(_, l)) = &mut vue.fenetre {
                                                *l = !*l;
                                            }
                                            cx.notify();
                                        });
                                    }),
                            )
                        })
                        .child(Bouton::new("fermer", "Fermer").on_click(fermer.clone())),
                );
                ("Vue agrandie", largeur, contenu)
            }
        };
        Some(modale(&self.modale, nom, largeur, contenu, cx).into_any_element())
    }
}
