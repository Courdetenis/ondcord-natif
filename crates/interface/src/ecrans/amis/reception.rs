//! Boîte de réception (maquette 34) : mentions, salons non lus et demandes d'ami.

use gpui_kit::{
    AnyElement, App, Context, Entity, FontWeight, Render, SharedString, Window, base::Button, div,
    img, prelude::*, px,
};
use protocole::{EtatRelation, IdSalon, IdUtilisateur, Message, Recherche};

use super::{
    commun::{avatar, ecrire_a},
    exemple,
    flottante::{Clavier, flottante},
    relations::{accepter, retirer},
};
use crate::{
    composants::*,
    dates,
    etat::{Ecran, Etat, image_serveur},
    jetons::{self, e},
    markdown::analyser,
    theme::{Couleurs, couleurs},
};

#[derive(Clone, Copy, PartialEq)]
enum Onglet {
    Mentions,
    NonLus,
    PlusTard,
}

#[derive(Clone)]
struct Mention {
    salon: IdSalon,
    /// Rien en données d'exemple.
    id: Option<protocole::IdMessage>,
    auteur: IdUtilisateur,
    quand: SharedString,
    texte: String,
}

enum Chargement {
    EnCours,
    Pret(Vec<Mention>),
    Erreur(SharedString),
}

pub struct Reception {
    etat: Entity<Etat>,
    clavier: Clavier,
    onglet: Onglet,
    mentions: Chargement,
}

/// L'heure aujourd'hui, sinon le jour.
fn quand(message: &Message) -> String {
    let jour = dates::jour(message.envoye_le);
    match jour == "Aujourd'hui" {
        true => dates::heure(message.envoye_le),
        false => jour,
    }
}

impl Reception {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&etat, |_, _, cx| cx.notify()).detach();
        let (client, moi) = (etat.read(cx).client.clone(), etat.read(cx).moi);
        let mentions = match client {
            None => Chargement::Pret(
                exemple::mentions()
                    .into_iter()
                    .map(|(salon, auteur, quand, texte)| Mention {
                        salon,
                        id: None,
                        auteur,
                        quand: quand.into(),
                        texte: texte.into(),
                    })
                    .collect(),
            ),
            Some(client) => {
                let demande =
                    client.rechercher(Recherche { mentionne: Some(moi), ..Default::default() });
                cx.spawn(async move |vue, cx| {
                    let page = demande.await;
                    // La boîte a pu se fermer entre-temps.
                    let _ = vue.update(cx, |vue: &mut Self, cx| {
                        vue.mentions = match page {
                            Ok(page) => Chargement::Pret(
                                page.messages
                                    .into_iter()
                                    .rev()
                                    .map(|m| Mention {
                                        salon: m.salon,
                                        id: Some(m.id),
                                        auteur: m.auteur,
                                        quand: quand(&m).into(),
                                        texte: m.texte,
                                    })
                                    .collect(),
                            ),
                            Err(echec) => Chargement::Erreur(echec.message.into()),
                        };
                        cx.notify();
                    });
                })
                .detach();
                Chargement::EnCours
            }
        };
        let clavier = Clavier::prendre(window, cx);
        Self { etat, clavier, onglet: Onglet::Mentions, mentions }
    }

    fn fermer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clavier.rendre(window, cx);
        self.etat.update(cx, |etat, cx| etat.fermer(cx));
    }

    /// Va au salon ou à la conversation.
    fn aller(&mut self, salon: IdSalon, window: &mut Window, cx: &mut Context<Self>) {
        self.clavier.rendre(window, cx);
        let prive =
            self.etat.read(cx).conversations.iter().find(|c| c.salon == salon).map(|c| c.avec);
        match prive {
            Some(qui) => ecrire_a(&self.etat, qui, cx),
            None => self.etat.update(cx, |etat, cx| etat.aller(Ecran::Texte(salon), cx)),
        }
    }

    /// Marque le salon lu, jusqu'à `message` s'il est connu.
    fn lire(
        &mut self,
        salon: IdSalon,
        message: Option<protocole::IdMessage>,
        cx: &mut Context<Self>,
    ) {
        if let Some(client) = self.etat.read(cx).client.clone() {
            match message {
                // Sans réponse, le compteur reviendra avec le prochain état.
                Some(id) => drop(client.lire(salon, id)),
                None => {
                    let demande = client.messages(salon, None, 1);
                    cx.spawn(async move |_, _| {
                        if let Ok(page) = demande.await
                            && let Some(dernier) = page.messages.last()
                        {
                            drop(client.lire(salon, dernier.id));
                        }
                    })
                    .detach();
                }
            }
        }
        self.etat.update(cx, |etat, cx| {
            etat.definir_non_lus(salon, 0);
            etat.definir_mentions(salon, 0);
            cx.notify();
        });
        if let Chargement::Pret(mentions) = &mut self.mentions {
            mentions.retain(|m| m.salon != salon);
        }
        cx.notify();
    }

    fn tout_lire(&mut self, cx: &mut Context<Self>) {
        let salons: Vec<IdSalon> = self.etat.read(cx).non_lus.iter().map(|(s, _)| *s).collect();
        for salon in salons {
            self.lire(salon, None, cx);
        }
        self.mentions = Chargement::Pret(Vec::new());
        cx.notify();
    }

    /// L'image du serveur et le nom du salon, ou la conversation privée.
    fn lieu(&self, salon: IdSalon, c: Couleurs, cx: &App) -> (AnyElement, SharedString) {
        let etat = self.etat.read(cx);
        if let Some(s) = etat.salon(salon) {
            let serveur = etat.serveurs.iter().find(|x| x.id == s.serveur);
            let image = match serveur {
                Some(x) => img(image_serveur(&x.image, cx))
                    .size(e(5.))
                    .rounded(jetons::RAYON_PETIT)
                    .into_any_element(),
                None => icone("hash", c.discret).size(e(5.)).into_any_element(),
            };
            return (image, s.nom.clone().into());
        }
        (icone("chat-circle", c.discret).size(e(5.)).into_any_element(), "Message privé".into())
    }

    fn mention(
        &self,
        rang: usize,
        m: &Mention,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = couleurs(cx);
        let (image, lieu) = self.lieu(m.salon, c, cx);
        let etat = self.etat.read(cx);
        let (nom, moi) = (etat.nom(m.auteur), etat.moi);
        let couleur = etat.utilisateur(m.auteur).map_or(c.discret, |u| c.pseudo(u.bonhomme.c1));
        let blocs = analyser(&m.texte, |id| etat.utilisateur(id).map(|u| u.pseudo.clone()));
        let portrait = avatar(&self.etat, m.auteur, e(9.), None, window, cx);
        let (salon, id) = (m.salon, m.id);
        let halo = c.halo(c.pop, c.accent);
        let discret = || div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.discret);
        div()
            .flex()
            .flex_col()
            .gap(e(1.5))
            .py(e(2.5))
            .border_t_1()
            .border_color(c.filet)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(e(2.))
                    .child(image)
                    .child(discret().flex_1().truncate().child(lieu.clone()))
                    .child(discret().child(m.quand.clone()))
                    .child(
                        BoutonIcone::new(("lu", rang), "check", "Marquer comme lu")
                            .on_click(cx.listener(move |vue, _, _, cx| vue.lire(salon, id, cx))),
                    ),
            )
            .child(
                Button::new(("mention", rang))
                    .accessibility_label(format!("{nom} dans {lieu} : {}", m.texte))
                    .flex()
                    .items_start()
                    .gap(e(3.))
                    .w_full()
                    .rounded(jetons::RAYON_PETIT)
                    .cursor_pointer()
                    .hover(|s| s.bg(c.b3))
                    .focus_visible(|s| s.shadow(halo))
                    .child(portrait)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().titre(jetons::TEXTE).text_color(couleur).child(nom))
                            .child(corps(&blocs, Some(moi), cx)),
                    )
                    .on_click(cx.listener(move |vue, _, window, cx| vue.aller(salon, window, cx))),
            )
            .into_any_element()
    }

    fn non_lus(&self, c: Couleurs, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let salons = self.etat.read(cx).non_lus.clone();
        salons
            .into_iter()
            .enumerate()
            .map(|(rang, (salon, nombre))| {
                let (image, lieu) = self.lieu(salon, c, cx);
                let prive = self
                    .etat
                    .read(cx)
                    .conversations
                    .iter()
                    .find(|x| x.salon == salon)
                    .map(|x| x.avec);
                let lieu = prive.map_or(lieu, |qui| self.etat.read(cx).nom(qui));
                let halo = c.halo(c.pop, c.accent);
                Button::new(("non-lu", rang))
                    .accessibility_label(format!("{lieu}, {nombre} non lus"))
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(e(3.))
                    .w_full()
                    .h(jetons::CONTROLE_GRAND)
                    .px(e(2.))
                    .rounded(jetons::RAYON_LIGNE)
                    .cursor_pointer()
                    .hover(|s| s.bg(c.b3))
                    .focus_visible(|s| s.shadow(halo))
                    .child(image)
                    .child(div().flex_1().truncate().child(lieu))
                    .child(pastille(nombre, c))
                    .on_click(cx.listener(move |vue, _, window, cx| vue.aller(salon, window, cx)))
                    .into_any_element()
            })
            .collect()
    }

    fn demandes(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let etat = self.etat.read(cx);
        let recues: Vec<IdUtilisateur> = etat
            .relations
            .iter()
            .filter(|r| r.etat == EtatRelation::DemandeRecue)
            .map(|r| r.avec)
            .collect();
        let recues = match etat.client {
            Some(_) => recues,
            None => super::relations::relations(&self.etat, cx).read(cx).recues.clone(),
        };
        recues
            .into_iter()
            .map(|qui| {
                let c = couleurs(cx);
                let nom = self.etat.read(cx).nom(qui);
                let portrait = avatar(&self.etat, qui, e(9.), None, window, cx);
                let (refus, accord) = (self.etat.clone(), self.etat.clone());
                let id = qui.0 as usize;
                div()
                    .flex()
                    .items_center()
                    .gap(e(3.))
                    .py(e(3.))
                    .border_t_1()
                    .border_color(c.filet)
                    .child(portrait)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .gap(px(4.))
                            .child(div().font_weight(FontWeight::BOLD).child(nom))
                            .child(div().truncate().child("veut être ton ami")),
                    )
                    .child(
                        Bouton::new(("refuser-ami", id), "Refuser")
                            .on_click(move |_, _, cx| retirer(&refus, qui, false, cx)),
                    )
                    .child(
                        Bouton::new(("accepter-ami", id), "Accepter")
                            .principal()
                            .on_click(move |_, _, cx| accepter(&accord, qui, cx)),
                    )
                    .into_any_element()
            })
            .collect()
    }

    fn onglet(
        &self,
        onglet: Onglet,
        nom: &'static str,
        nombre: u32,
        c: Couleurs,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let choisi = self.onglet == onglet;
        let halo = c.halo(c.pop, c.accent);
        Button::new(nom)
            .accessibility_label(nom)
            .flex()
            .items_center()
            .gap(e(2.))
            .h(jetons::CONTROLE)
            .px(e(3.))
            .rounded(jetons::RAYON_CONTROLE)
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .when(choisi, |b| b.bg(c.b4))
            .when(!choisi, |b| b.text_color(c.secondaire).hover(|s| s.bg(c.b3)))
            .focus_visible(|s| s.shadow(halo))
            .child(nom)
            .when(nombre > 0, |b| b.child(pastille(nombre, c)))
            .on_click(cx.listener(move |vue, _, _, cx| {
                vue.onglet = onglet;
                cx.notify();
            }))
    }
}

impl Render for Reception {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let non_lues = self.etat.read(cx).mentions.iter().map(|(_, n)| *n).sum();
        let vide = |texte: &'static str| {
            vec![
                div().py(e(6.)).text_center().text_color(c.discret).child(texte).into_any_element(),
            ]
        };
        let lignes: Vec<AnyElement> = match self.onglet {
            Onglet::Mentions => {
                let demandes = self.demandes(window, cx);
                let mut lignes = match &self.mentions {
                    Chargement::EnCours => vide("Chargement…"),
                    Chargement::Erreur(erreur) => {
                        vec![
                            div()
                                .py(e(6.))
                                .text_color(c.erreur)
                                .child(erreur.clone())
                                .into_any_element(),
                        ]
                    }
                    Chargement::Pret(mentions) if mentions.is_empty() && demandes.is_empty() => {
                        vide("Personne ne t'a mentionné.")
                    }
                    Chargement::Pret(mentions) => mentions
                        .clone()
                        .iter()
                        .enumerate()
                        .map(|(rang, m)| self.mention(rang, m, window, cx))
                        .collect(),
                };
                lignes.extend(demandes);
                lignes
            }
            Onglet::NonLus => {
                let lignes = self.non_lus(c, cx);
                if lignes.is_empty() { vide("Tu as tout lu.") } else { lignes }
            }
            // shortcut: le protocole n'a pas de message gardé ; à remplir quand il en aura.
            Onglet::PlusTard => vide("Garder un message pour plus tard n'est pas encore possible."),
        };
        let tout_lire = Bouton::new("tout-lire", "Tout lire")
            .icone("checks")
            .desactive(self.etat.read(cx).non_lus.is_empty())
            .on_click({
                let vue = cx.entity();
                move |_, _, cx| vue.update(cx, |vue, cx| vue.tout_lire(cx))
            });
        let contenu = div()
            .flex()
            .flex_col()
            .p(e(3.5))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mb(e(3.))
                    .child(
                        div()
                            .titre(jetons::TITRE_20)
                            .font_weight(FontWeight::BOLD)
                            .child("Boîte de réception"),
                    )
                    .child(tout_lire),
            )
            .child(
                div()
                    .flex()
                    .gap(e(1.))
                    .mb(e(2.))
                    .child(self.onglet(Onglet::Mentions, "Mentions", non_lues, c, cx))
                    .child(self.onglet(Onglet::NonLus, "Non lus", 0, c, cx))
                    .child(self.onglet(Onglet::PlusTard, "Pour plus tard", 0, c, cx)),
            )
            .children(lignes);
        let haut = jetons::BARRE_TITRE + jetons::ENTETE + e(1.);
        let hauteur = window.viewport_size().height - haut - e(4.);
        let vue = cx.entity();
        flottante(
            &self.clavier,
            "Boîte de réception",
            |d| d.top(haut).right(jetons::PANNEAU_DROIT + e(4.)).w(e(120.)).max_h(hauteur),
            move |window, cx| vue.update(cx, |vue, cx| vue.fermer(window, cx)),
            contenu,
            window,
            cx,
        )
    }
}
