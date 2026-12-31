//! Un message dans la liste, avec ses actions.

use std::sync::Arc;

use crate::composants::mouvement;
use client_reseau::Liaison;
use gpui_kit::{AnyElement, App, Context, ImageSource, SharedString, Window, div, prelude::*, px};
use protocole::{IdMessage, Role};

use super::{
    Discussion, Fenetre,
    fil::{self, Depot, Genre, Piece},
    klipy::Place,
};
use crate::{
    composants::{self, *},
    dates,
    jetons::{self, e},
    theme::couleurs,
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
        let premier_nouveau = self.premier_nouveau;
        let (message, jour_avant, suite) = self.depot.update(cx, |d, cx| {
            let messages = &mut d.fil(salon).messages;
            let jour_avant = rang.checked_sub(1).map(|i| messages[i].jour());
            let suite = rang
                .checked_sub(1)
                .and_then(|i| messages.get(i).zip(messages.get(rang)))
                .is_some_and(|(avant, ici)| ici.suit(avant) && premier_nouveau != Some(ici.id));
            let etat = etat.read(cx);
            let message = messages.get_mut(rang).map(|m| {
                Depot::analyser(m, |id| etat.utilisateur(id).map(|u| u.pseudo.clone()));
                m.clone()
            });
            (message, jour_avant, suite)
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
        let coupe = self.etat.read(cx).liaison == Some(Liaison::Reconnexion);
        let (nom, couleur, image, moi) = self.etat.update(cx, |etat, cx| {
            let couleur = etat.utilisateur(auteur).map(|u| c.pseudo(u.bonhomme.c1));
            (
                etat.nom(auteur),
                couleur.unwrap_or(c.discret),
                etat.avatar(auteur, e(10.), false, window, cx),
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
            match message.jour().as_ref() {
                "Hier" => format!("Hier, {}", message.heure).into(),
                _ => message.heure.clone(),
            },
            message.blocs.clone().unwrap_or_default(),
        )
        .moi(moi)
        .envoi(match message.attend_le_reseau() && coupe {
            true => fil::Envoi::Attente,
            false => message.envoi,
        })
        .refus(message.refus.clone())
        .modifie(message.modifie)
        .cite(message.cite)
        .groupe(suite)
        .revele(self.reveles.contains(&id));
        if message.modifie && message.modifie_le != 0 {
            let quand = message.modifie_le;
            let (jour, heure) = (dates::jour(quand), dates::heure(quand));
            ligne = ligne.modifie_le(format!("Modifié : {jour} à {heure}"));
        }
        if let Some((qui, extrait)) = cite {
            let etat = self.etat.read(cx);
            let couleur = qui
                .and_then(|q| etat.utilisateur(q))
                .map_or(c.discret, |u| c.pseudo(u.bonhomme.c1));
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
        let focus = self.focus.entry(id).or_insert_with(|| cx.focus_handle()).clone();
        let montrer = self.survole == Some(id)
            || self.reagir == Some(id)
            || focus.contains_focused(window, cx);
        for (i, reaction) in message.reactions.iter().enumerate() {
            let qui = message.qui.get(&reaction.0).cloned().unwrap_or_default();
            ligne = ligne.reaction(self.pastille(id, i, reaction.clone(), qui, window, cx));
        }
        // Le « + » ne se montre que sur la rangée visée (maquettes 01 et 46).
        if montrer && !message.reactions.is_empty() && id > 0 {
            // Plus haut que les pastilles : sans cette boîte, la rangée bougerait au survol.
            let ajout = self.ajouter_reaction(id, cx);
            ligne = ligne.reaction(div().flex().items_center().h(e(7.)).child(ajout));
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
                ActionMessage::Reveler => {
                    vue.reveles.insert(id);
                    vue.liste.remeasure();
                    cx.notify();
                }
            });
        });

        let cartes: Vec<AnyElement> = fichiers
            .into_iter()
            .map(|(i, piece, raison)| self.carte_fichier(id, i, piece, raison, cx))
            .collect();

        let actions = (montrer && id > 0).then(|| self.actions(id, cx));
        let nouveaux = (self.premier_nouveau == Some(id)).then(|| {
            div()
                .flex()
                .items_center()
                .mt(e(3.))
                .px(e(6.))
                .child(div().flex_1().h(px(2.)).bg(c.accent))
                .child(
                    div()
                        .px(e(2.))
                        .rounded(jetons::RAYON_LIGNE)
                        .bg(c.accent)
                        .text_color(c.sur_accent)
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                        .child("Nouveaux"),
                )
        });
        let ici = focus.clone();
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
            .children(nouveaux)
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
                    .when(montrer, |d| d.bg(c.b3.opacity(0.35)))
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
                    .on_key_down(cx.listener(
                        move |vue, ev: &gpui_kit::KeyDownEvent, window, cx| {
                            // Seulement le message lui-même, pas un de ses boutons.
                            if ici.is_focused(window)
                                && vue.touche_message(id, &ev.keystroke, window, cx)
                            {
                                cx.stop_propagation();
                            }
                        },
                    ))
                    .on_mouse_down(
                        gpui_kit::MouseButton::Right,
                        cx.listener(move |vue, ev: &gpui_kit::MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            vue.ouvrir_menu(id, ev.position, window, cx);
                        }),
                    )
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

    pub(super) fn telecharger(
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

    pub(super) fn repondre(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        (self.reponse, self.edition) = (Some(id), None);
        window.focus(&gpui_kit::Focusable::focus_handle(&self.saisie, cx), cx);
        cx.notify();
    }

    pub(super) fn modifier(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(super) fn epingler(&mut self, id: i64, cx: &mut Context<Self>) {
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

    pub(super) fn reessayer(&mut self, id: i64, cx: &mut Context<Self>) {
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
