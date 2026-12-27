//! Un message dans la liste, avec ses actions.

use std::sync::Arc;

use crate::composants::mouvement;
use gpui_kit::{AnyElement, App, Context, ImageSource, SharedString, Window, div, prelude::*, px};
use protocole::{IdMessage, Role};

use super::{
    Discussion, Fenetre, exemple,
    fil::{self, Depot, Genre, Piece},
    klipy::Place,
};
use crate::{
    composants::{self, *},
    jetons::{self, e},
    theme::{contour, couleurs},
};

/// Grand côté d'un autocollant dans le fil.
const AUTOCOLLANT: f32 = 160.;

impl Discussion {
    pub(super) fn rangee(
        &mut self,
        rang: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rangee = self.rangee_posee(rang, window, cx);
        let maintenant = cx.background_executor().now();
        match self.arrivee {
            // Repassé à l'écran plus tard, il ne rejoue rien.
            Some((id, quand, nom))
                if self.ids.get(rang) == Some(&id)
                    && maintenant.saturating_duration_since(quand) < 2 * mouvement::OUVERTURE =>
            {
                mouvement::message(rangee, nom).into_any_element()
            }
            _ => rangee,
        }
    }

    fn rangee_posee(
        &mut self,
        rang: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = couleurs(cx);
        let salon = self.salon;
        let Some(&id) = self.ids.get(rang) else { return div().into_any_element() };
        let etat = self.etat.clone();
        let (message, jour_avant) = self.depot.update(cx, |d, cx| {
            let messages = &mut d.fil(salon).messages;
            let jour_avant = rang.checked_sub(1).map(|i| messages[i].jour());
            let etat = etat.read(cx);
            let message = messages.get_mut(rang).map(|m| {
                Depot::analyser(m, |id| etat.utilisateur(id).map(|u| u.pseudo.clone()));
                m.clone()
            });
            (message, jour_avant)
        });
        let Some(message) = message else { return div().into_any_element() };
        // Le message cité.
        let cite = message.reponse_a.map(|id| {
            let etat = self.etat.read(cx);
            self.depot
                .read(cx)
                .fils
                .get(&salon)
                .and_then(|f| f.messages.iter().find(|m| m.id == id))
                .map(|m| {
                    let nom = |id| etat.utilisateur(id).map(|u| u.pseudo.clone());
                    (Some(m.auteur), m.extrait(nom))
                })
                .unwrap_or_else(|| {
                    // Plus vieux que ce qui est chargé : cliquer y remonte.
                    let ancien = self.ids.first().is_some_and(|premier| id < *premier);
                    (None, if ancien { "Message plus ancien" } else { "Message supprimé" }.into())
                })
        });

        let auteur = message.auteur;
        let (nom, couleur, image, moi) = self.etat.update(cx, |etat, _| {
            let couleur = etat.utilisateur(auteur).map(|u| c.pseudo(u.bonhomme.corps));
            (
                etat.nom(auteur),
                couleur.unwrap_or(c.discret),
                etat.avatar(auteur, e(10.), false, window),
                etat.moi,
            )
        });

        // La place des images : la colonne moins l'avatar et les marges.
        let droite =
            if self.droite(window) == super::Droite::Rien { px(0.) } else { jetons::PANNEAU_DROIT };
        let colonne = match self.etroit {
            true => px(super::LARGEUR_PANNEAU),
            false => window.viewport_size().width - jetons::RAIL - jetons::COLONNE_SALONS - droite,
        };
        let place = f32::from(colonne - e(26.));

        let mut ligne = LigneMessage::new(
            ("message", id as usize),
            Auteur { nom: nom.clone(), couleur, image },
            message.heure.clone(),
            message.blocs.clone().unwrap_or_default(),
        )
        .moi(moi)
        .envoi(message.envoi)
        .refus(message.refus.clone())
        .modifie(message.modifie)
        .cite(message.cite);
        if let Some((qui, extrait)) = cite {
            let etat = self.etat.read(cx);
            let couleur = qui
                .and_then(|q| etat.utilisateur(q))
                .map_or(c.discret, |u| c.pseudo(u.bonhomme.corps));
            let qui: SharedString = qui.map_or("Inconnu".into(), |q| etat.nom(q));
            ligne = ligne.reponse(qui, couleur, extrait);
        }
        // Les fichiers ont leur carte sous le message ; le reste passe par le composant.
        let mut visuels = Vec::new();
        let mut fichiers = Vec::new();
        for (i, piece) in message.pieces.iter().enumerate() {
            let piece = piece.clone();
            if piece.genre == Genre::Autocollant {
                let grand = piece.largeur.max(piece.hauteur).max(1) as f32;
                let echelle = (AUTOCOLLANT / grand).min(1.);
                let taille =
                    [piece.largeur, piece.hauteur].map(|c| (c as f32 * echelle).ceil() as u32);
                let cote = taille[0].min(taille[1]) as f32 * window.scale_factor();
                let image = self.depot.update(cx, |d, cx| d.joint(&piece, cote as u32, cx));
                let (nom, taille) = (format!("Autocollant {}", piece.nom).into(), taille.into());
                ligne = ligne.piece(composants::Piece::Autocollant { image, nom, taille });
                visuels.push(piece);
                continue;
            }
            let (largeur, hauteur) = fil::ajuster(piece.largeur, piece.hauteur, place);
            let cote = largeur.min(hauteur) as f32 * window.scale_factor();
            let source = match self.depot.update(cx, |d, cx| d.joint(&piece, cote as u32, cx)) {
                Ok(Some(source)) => source,
                // Pas encore là : la place reste grise.
                Ok(None) if piece.genre == Genre::Image => {
                    ImageSource::Custom(Arc::new(|_, _| None))
                }
                Ok(None) => {
                    fichiers.push((i, piece, None));
                    continue;
                }
                // Le fichier, lui, se télécharge toujours.
                Err(raison) => {
                    fichiers.push((i, piece, Some(raison)));
                    continue;
                }
            };
            visuels.push(piece.clone());
            ligne = ligne.piece(if piece.genre == Genre::Video {
                composants::Piece::Video {
                    vignette: source,
                    largeur,
                    hauteur,
                    duree_ms: piece.duree_ms,
                }
            } else {
                composants::Piece::Image { source, nom: piece.nom.clone(), largeur, hauteur }
            });
        }
        if let Some(gif) = &message.gif {
            let taille = fil::ajuster(gif.largeur, gif.hauteur, place);
            let cote = taille.0.min(taille.1) as f32 * window.scale_factor();
            let image = self.depot.update(cx, |d, cx| d.gif(&gif.adresse, cote as u32, cx));
            let nom = match gif.description.trim() {
                "" => "GIF".into(),
                description => SharedString::new(description),
            };
            let image = match image {
                Place::Attente => Ok(None),
                Place::Image(image) => Ok(Some(ImageSource::Render(image))),
                Place::Perdue(raison) => Err(raison),
            };
            ligne = ligne.piece(composants::Piece::Gif { image, nom, taille });
        }
        for (icone, nombre, mienne) in message.reactions.clone() {
            let vue = cx.entity();
            let teinte = exemple::teinte(&icone);
            let mut reaction = Reaction::new(icone.clone(), icone.clone(), nombre, mienne)
                .on_change(move |_, _, cx| vue.update(cx, |vue, cx| vue.reagir_a(id, &icone, cx)));
            if let Some(teinte) = teinte {
                reaction = reaction.teinte(teinte);
            }
            ligne = ligne.reaction(reaction);
        }
        let vue = cx.entity();
        ligne = ligne.on_action(move |action, window, cx| {
            vue.update(cx, |vue, cx| match action {
                ActionMessage::Piece(i) => {
                    if let Some(piece) = visuels.get(i) {
                        vue.ouvrir_fenetre(Fenetre::Image(piece.clone(), false), window, cx);
                    }
                }
                ActionMessage::Reponse => {
                    if let Some(cite) = message.reponse_a {
                        vue.aller_au_message(cite, cx);
                    }
                }
                ActionMessage::Reessayer => vue.reessayer(id, cx),
                ActionMessage::Abandonner => vue.supprimer(id, cx),
            });
        });

        let cartes: Vec<AnyElement> = fichiers
            .into_iter()
            .map(|(i, piece, raison)| self.carte_fichier(id, i, piece, raison, cx))
            .collect();

        let focus = self.focus.entry(id).or_insert_with(|| cx.focus_handle()).clone();
        let montrer = self.survole == Some(id)
            || self.reagir == Some(id)
            || focus.contains_focused(window, cx);
        let actions =
            (montrer && id > 0).then(|| self.actions(id, auteur == moi, message.epingle, cx));
        let nom_lu = format!("Message de {}", self.etat.read(cx).nom(auteur));
        let jour = message.jour();
        let jour = (jour_avant.as_ref() != Some(&jour)).then(|| SeparateurDate::new(jour));
        let dernier = rang + 1 == self.ids.len();

        div()
            .flex()
            .flex_col()
            .w_full()
            .when(rang == 0, |d| d.pt(e(2.)))
            .when(dernier, |d| d.pb(e(5.)))
            .children(jour.map(|j| div().pt(e(3.)).child(j)))
            .child(
                div()
                    .id(("rangee", id as usize))
                    .role(gpui_kit::Role::ListItem)
                    .aria_label(nom_lu)
                    .relative()
                    .flex()
                    .flex_col()
                    .w_full()
                    .track_focus(&focus.tab_stop(true))
                    .when(self.surligne == Some(id), |d| d.bg(c.b3.opacity(0.6)))
                    .focus_visible(|s| s.bg(c.b3.opacity(0.4)))
                    .on_hover(cx.listener(move |vue, dessus: &bool, _, cx| {
                        if *dessus {
                            vue.survole = Some(id);
                        } else if vue.survole == Some(id) {
                            vue.survole = None;
                        }
                        cx.notify();
                    }))
                    .child(ligne)
                    .children(cartes)
                    .children(actions),
            )
            .into_any_element()
    }

    fn carte_fichier(
        &mut self,
        id: i64,
        i: usize,
        piece: Piece,
        raison: Option<SharedString>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = couleurs(cx);
        let enregistre = self.enregistres.contains(&(id, i));
        let detail = if enregistre {
            format!("{}, enregistré", fil::taille(piece.octets))
        } else {
            fil::taille(piece.octets)
        };
        let vue = cx.entity();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(e(3.))
            .ml(e(20.))
            .mr(e(6.))
            .mt(e(2.))
            .max_w(e(90.))
            .p(e(3.))
            .rounded(jetons::RAYON_CONTROLE)
            .bg(c.b3)
            .child(icone("file", c.accent).size(e(7.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .truncate()
                            .child(piece.nom.clone()),
                    )
                    .child(
                        div()
                            .taille(jetons::TEXTE_SECONDAIRE)
                            .text_color(c.secondaire)
                            .child(detail)
                            .children(raison),
                    ),
            )
            .child(
                BoutonIcone::new(
                    ("telecharger", id as usize * 100 + i),
                    if enregistre { "check" } else { "download-simple" },
                    format!("Télécharger {}", piece.nom),
                )
                .on_click(move |_, window, cx| {
                    vue.update(cx, |vue, cx| vue.telecharger(id, i, piece.clone(), window, cx));
                }),
            )
            .into_any_element()
    }

    fn telecharger(
        &mut self,
        id: i64,
        i: usize,
        piece: Piece,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dossier = std::env::home_dir().unwrap_or_default();
        let choix = cx.prompt_for_new_path(&dossier, Some(&piece.nom));
        let client = self.etat.read(cx).client.clone();
        cx.spawn_in(window, async move |vue, cx| {
            let Ok(Ok(Some(cible))) = choix.await else { return };
            let demande = client.zip(piece.fichier).map(|(c, id)| c.fichier(&id));
            let copie = async {
                let octets = match demande {
                    Some(demande) => Some(demande.await.map_err(|e| e.message)?),
                    None => None,
                };
                let ecriture = cx.background_executor().spawn(async move {
                    match (octets, piece.chemin) {
                        (Some(octets), _) => std::fs::write(cible, octets),
                        (None, Some(source)) => std::fs::copy(source, cible).map(|_| ()),
                        // Un fichier d'exemple n'a pas de contenu : rien à copier.
                        (None, None) => Ok(()),
                    }
                });
                ecriture.await.map_err(|_| {
                    "Le fichier n'a pas pu être enregistré. Choisis un autre dossier.".to_string()
                })
            };
            let copie = copie.await;
            // La vue peut avoir disparu entre-temps.
            let _ = vue.update(cx, |vue, cx| {
                match copie {
                    Ok(_) => vue.enregistres.push((id, i)),
                    Err(erreur) => vue.erreur = Some(erreur.into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// La petite barre qui apparaît au survol ou au focus clavier d'un message.
    fn actions(
        &self,
        id: i64,
        mien: bool,
        epingle: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let bouton = |cle: &'static str,
                      icone: &'static str,
                      nom: &'static str,
                      f: fn(&mut Self, i64, &mut Window, &mut Context<Self>)| {
            let vue = cx.entity();
            BoutonIcone::new(cle, icone, nom).on_click(move |_, window, cx| {
                vue.update(cx, |vue, cx| f(vue, id, window, cx));
            })
        };
        let barre = div()
            .id(("actions", id as usize))
            .absolute()
            .top(-px(4.))
            .right(e(6.))
            .flex()
            .gap(e(0.5))
            .p(e(0.5))
            .rounded(jetons::RAYON_CONTROLE)
            .bg(c.b1)
            .shadow(vec![contour(c.filet, px(1.))]);
        if self.reagir == Some(id) {
            return barre.children(exemple::REACTIONS.map(|(symbole, nom)| {
                let vue = cx.entity();
                BoutonIcone::new(symbole, symbole, nom).on_click(move |_, _, cx| {
                    vue.update(cx, |vue, cx| vue.reagir_a(id, symbole, cx));
                })
            }));
        }
        barre
            .child(bouton("reagir", "smiley", "Réagir", |vue, id, _, cx| {
                vue.reagir = Some(id);
                cx.notify();
            }))
            .child(bouton("repondre", "arrow-bend-up-left", "Répondre", Self::repondre))
            .when(mien, |d| {
                d.child(bouton("modifier", "pencil-simple", "Modifier", Self::modifier))
            })
            .when(self.tient_les_epingles(cx), |d| {
                let nom = if epingle { "Désépingler" } else { "Épingler" };
                d.child(bouton("epingler", "push-pin", nom, |vue, id, _, cx| vue.epingler(id, cx)))
            })
            .when(mien, |d| {
                d.child(bouton("supprimer", "trash", "Supprimer", |vue, id, window, cx| {
                    vue.ouvrir_fenetre(Fenetre::Supprimer(id), window, cx);
                }))
            })
    }

    fn reagir_a(&mut self, id: i64, icone: &str, cx: &mut Context<Self>) {
        let salon = self.salon;
        self.reagir = None;
        if let Some(client) = self.etat.read(cx).client.clone() {
            let mienne = self.depot.update(cx, |d, _| {
                let message = d.message(salon, id);
                message.is_some_and(|m| m.reactions.iter().any(|r| r.0 == icone && r.2))
            });
            self.demander(client.reagir(IdMessage(id), icone, !mienne), cx);
            return cx.notify();
        }
        self.depot.update(cx, |d, cx| {
            if let Some(m) = d.message(salon, id) {
                m.reagir(icone);
            }
            cx.notify();
        });
        self.liste.remeasure();
        cx.notify();
    }

    fn repondre(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        (self.reponse, self.edition) = (Some(id), None);
        window.focus(&gpui_kit::Focusable::focus_handle(&self.saisie, cx), cx);
        cx.notify();
    }

    fn modifier(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let salon = self.salon;
        let Some(texte) =
            self.depot.update(cx, |d, _| d.message(salon, id).map(|m| m.texte.clone()))
        else {
            return;
        };
        // Ce que j'écrivais revient après la modification.
        if self.edition.is_none() {
            let brouillon = self.saisie.read(cx).texte(cx).to_string();
            self.depot.update(cx, |d, _| d.fil(salon).brouillon = brouillon);
        }
        (self.edition, self.reponse) = (Some(id), None);
        let texte = self.avec_pseudos(&texte, cx);
        self.saisie.update(cx, |s, cx| s.definir_texte(&texte, window, cx));
        window.focus(&gpui_kit::Focusable::focus_handle(&self.saisie, cx), cx);
        cx.notify();
    }

    /// L'administration du serveur. Une conversation privée n'a pas d'épinglés.
    pub(super) fn tient_les_epingles(&self, cx: &App) -> bool {
        let etat = self.etat.read(cx);
        let serveur = etat.salon(self.salon).map(|s| s.serveur);
        etat.client.is_none()
            || serveur.is_some_and(|s| etat.role(s, etat.moi) >= Some(Role::Administrateur))
    }

    fn epingler(&mut self, id: i64, cx: &mut Context<Self>) {
        let salon = self.salon;
        if let Some(client) = self.etat.read(cx).client.clone() {
            let epingle = self.depot.update(cx, |d, _| d.message(salon, id).map(|m| m.epingle));
            if let Some(epingle) = epingle {
                self.demander(client.epingler(IdMessage(id), !epingle), cx);
            }
            return;
        }
        self.depot.update(cx, |d, cx| {
            if let Some(m) = d.message(salon, id) {
                m.epingle = !m.epingle;
            }
            cx.notify();
        });
        cx.notify();
    }

    pub(super) fn supprimer(&mut self, id: i64, cx: &mut Context<Self>) {
        let salon = self.salon;
        // Négatif : jamais parti, il n'existe qu'ici.
        if id > 0
            && let Some(client) = self.etat.read(cx).client.clone()
        {
            return self.demander(client.supprimer_message(IdMessage(id)), cx);
        }
        self.depot.update(cx, |d, cx| {
            d.fil(salon).messages.retain(|m| m.id != id);
            cx.notify();
        });
        self.focus.remove(&id);
        cx.notify();
    }

    fn reessayer(&mut self, id: i64, cx: &mut Context<Self>) {
        let salon = self.salon;
        let moi = self.etat.read(cx).moi;
        self.depot.update(cx, |d, cx| {
            if let Some(m) = d.message(salon, id) {
                m.envoi = fil::Envoi::EnCours;
            }
            d.expedier(salon, id, moi, cx);
            cx.notify();
        });
        self.liste.remeasure();
        self.confirmer(id, cx);
    }
}
