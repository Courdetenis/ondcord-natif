//! Une conversation privée : la colonne, les messages, le profil. Sans maquette.

use gpui_kit::{
    Context, Entity, Focusable as _, PathPromptOptions, ScrollHandle, Window, div, prelude::*,
};
use protocole::IdUtilisateur;

use super::{
    colonne::Colonne,
    commun::{appeler, avatar},
    page::LARGEUR_PROFIL,
    profil::{Menu, panneau},
    relations::{Relations, relations},
};
use crate::{
    composants::*,
    ecrans::discussion::Discussion,
    etat::{Etat, Superposition},
    jetons::{self, e},
    theme::couleurs,
};

// Heure fixe des messages écrits dans l'exemple.
const MAINTENANT: &str = "21:05";

pub struct Prive {
    etat: Entity<Etat>,
    avec: IdUtilisateur,
    relations: Entity<Relations>,
    colonne: Entity<Colonne>,
    menu: Entity<Menu>,
    saisie: Entity<Saisie>,
    /// Les vrais messages, avec un serveur.
    discussion: Option<Entity<Discussion>>,
    defilement: ScrollHandle,
}

impl Prive {
    pub fn new(
        etat: Entity<Etat>,
        avec: IdUtilisateur,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let relations = relations(&etat, cx);
        let colonne = cx.new(|cx| Colonne::new(etat.clone(), cx));
        let menu = cx.new(|_| Menu::new(etat.clone(), avec));
        let nom = etat.read(cx).nom(avec);
        let saisie = cx.new(|cx| Saisie::new(format!("Écrire à {nom}"), window, cx));
        cx.observe(&etat, |_, _, cx| cx.notify()).detach();
        cx.observe(&relations, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&saisie, window, Self::saisie).detach();
        let salon = etat.read(cx).conversation(avec).filter(|_| etat.read(cx).client.is_some());
        let discussion = salon
            .map(|salon| cx.new(|cx| Discussion::privee(etat.clone(), salon, avec, window, cx)));
        relations.update(cx, |r, cx| r.lire(avec, cx));
        let defilement = ScrollHandle::new();
        defilement.scroll_to_bottom();
        Self { etat, avec, relations, colonne, menu, saisie, discussion, defilement }
    }

    fn envoyer(&mut self, texte: &str, apercu: &str, cx: &mut Context<Self>) {
        let avec = self.avec;
        self.relations.update(cx, |r, cx| {
            r.ecrire(avec, MAINTENANT, texte, apercu);
            cx.notify();
        });
        self.defilement.scroll_to_bottom();
    }

    fn saisie(
        &mut self,
        saisie: &Entity<Saisie>,
        evenement: &EvenementSaisie,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evenement {
            EvenementSaisie::Envoyer(texte) => self.envoyer(texte, texte, cx),
            EvenementSaisie::Joindre => {
                let choix = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: None,
                });
                cx.spawn(async move |vue, cx| {
                    // Fenêtre de choix fermée ou indisponible : rien à envoyer.
                    let Ok(Ok(Some(chemins))) = choix.await else { return };
                    let Some(nom) = chemins.first().and_then(|c| c.file_name()) else { return };
                    let texte = format!("Fichier : {}", nom.to_string_lossy());
                    // La vue a pu être fermée entre-temps.
                    let _ = vue.update(cx, |vue, cx| vue.envoyer(&texte, &texte, cx));
                })
                .detach();
            }
            // shortcut: sans sélecteur, un envoi d'exemple ; le sélecteur viendra avec les GIF.
            EvenementSaisie::Gif => self.envoyer("GIF", "Tu as envoyé un GIF", cx),
            EvenementSaisie::Autocollant => {
                self.envoyer("Autocollant", "Tu as envoyé un autocollant", cx)
            }
            EvenementSaisie::Emoji => saisie.update(cx, |s, cx| {
                let texte = format!("{}🙂", s.texte(cx));
                s.definir_texte(&texte, window, cx);
            }),
            EvenementSaisie::Ecrit => {}
        }
    }
}

impl Render for Prive {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let avec = self.avec;
        let moi = self.etat.read(cx).moi;
        let nom = self.etat.read(cx).nom(avec);
        let ami = self.etat.read(cx).amis.contains(&avec);
        let (appel, masque, messages) = {
            let r = self.relations.read(cx);
            let messages: Vec<_> = r
                .conversations
                .iter()
                .find(|conv| conv.avec == avec)
                .map(|conv| {
                    conv.messages
                        .iter()
                        .map(|m| (m.de_moi, m.heure.clone(), m.corps.clone()))
                        .collect()
                })
                .unwrap_or_default();
            (r.appel == Some(avec), r.profil_masque, messages)
        };

        let lignes: Vec<_> = messages
            .into_iter()
            .enumerate()
            .map(|(i, (de_moi, heure, corps))| {
                let qui = if de_moi { moi } else { avec };
                let corps_bonhomme = self.etat.read(cx).utilisateur(qui).map(|u| u.bonhomme.corps);
                let auteur = Auteur {
                    nom: self.etat.read(cx).nom(qui),
                    couleur: corps_bonhomme.map_or(c.texte, |corps| c.pseudo(corps)),
                    image: self.etat.update(cx, |e_, _| e_.avatar(qui, e(10.), false, window)),
                };
                LigneMessage::new(("message", i), auteur, heure, corps).moi(moi)
            })
            .collect();

        let large = window.viewport_size().width >= LARGEUR_PROFIL;
        let etat = self.etat.clone();
        let relations = self.relations.clone();
        let raccrocher = self.relations.clone();
        let appeler_etat = self.etat.clone();
        let entete = EnTete::new(Some("chat-circle"), nom.clone())
            .child(
                BoutonIcone::new("appeler", "phone", format!("Appeler {nom}"))
                    .actif(appel)
                    .indisponible(self.etat.read(cx).client.is_some())
                    .on_click(move |_, _, cx| appeler(&appeler_etat, avec, cx)),
            )
            .child(
                BoutonIcone::new("profil", "sidebar-simple", "Profil")
                    .actif(large && !masque)
                    .on_click(move |_, _, cx| {
                        if large {
                            relations.update(cx, |r, cx| {
                                r.profil_masque = !r.profil_masque;
                                cx.notify();
                            });
                        } else {
                            etat.update(cx, |e, cx| e.ouvrir(Superposition::Profil(avec), cx));
                        }
                    }),
            );

        let debut = div()
            .flex()
            .flex_col()
            .flex_none()
            .items_start()
            .gap(e(2.))
            .px(e(6.))
            .pt(e(6.))
            .child(avatar(&self.etat, avec, e(16.), None, window, cx))
            .child(div().titre(jetons::TITRE_20).child(nom.clone()))
            .child(div().text_color(c.discret).child(if lignes.is_empty() {
                format!("Dis bonjour à {nom}.")
            } else {
                format!("Début de ta conversation avec {nom}.")
            }));

        let centre = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(c.b2)
            .child(entete)
            .when(appel, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(e(3.))
                        .px(e(6.))
                        .py(e(3.))
                        .bg(c.b1)
                        .child(icone("phone-call", c.succes))
                        .child(div().flex_1().child(format!("Appel de {nom} en cours…")))
                        .child(Bouton::new("raccrocher", "Raccrocher").danger().on_click(
                            move |_, _, cx| {
                                raccrocher.update(cx, |r, cx| {
                                    r.appel = None;
                                    cx.notify();
                                });
                            },
                        )),
                )
            })
            .when_some(self.discussion.clone(), |d, discussion| {
                d.child(div().flex_1().min_h_0().child(discussion))
            })
            .when(self.discussion.is_none(), |d| {
                d.child(
                    div()
                        .id("messages")
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.defilement)
                        .pb(e(5.))
                        // Pousse les messages en bas quand ils sont peu nombreux.
                        .child(div().flex_1())
                        .child(debut)
                        .children(lignes),
                )
                .child(if ami {
                    self.saisie.clone().into_any_element()
                } else {
                    div()
                        .flex_none()
                        .px(e(6.))
                        .pb(e(6.))
                        .text_color(c.discret)
                        .child(format!("Ajoute {nom} en ami pour lui écrire."))
                        .into_any_element()
                })
            });

        let profil = (large && !masque).then(|| {
            let saisie = match &self.discussion {
                Some(discussion) => discussion.read(cx).saisie.clone(),
                None => self.saisie.clone(),
            };
            let ecrire = move |window: &mut Window, cx: &mut gpui_kit::App| {
                window.focus(&saisie.focus_handle(cx), cx);
            };
            panneau(&self.etat, &self.menu, Box::new(ecrire), window, cx)
        });
        racine(cx).flex().size_full().child(self.colonne.clone()).child(centre).children(profil)
    }
}
