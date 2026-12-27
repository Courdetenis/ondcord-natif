//! Colonne de gauche : recherche, amis, conversations privées, pied commun.

use crate::composants::mouvement;
use gpui_kit::{
    App, Context, Entity, FontWeight, Window,
    base::{
        Button,
        input::{Escape, InputEvent, InputState},
    },
    div,
    prelude::*,
};
use protocole::limites::cle_pseudo;

use super::{
    commun::avatar,
    relations::{Relations, relations},
};
use crate::{
    application::pied,
    composants::*,
    etat::{Ecran, Etat},
    jetons::{self, e},
    theme::couleurs,
};

pub(super) struct Colonne {
    etat: Entity<Etat>,
    relations: Entity<Relations>,
    /// Présent quand la recherche est ouverte.
    recherche: Option<Entity<InputState>>,
}

impl Colonne {
    pub fn new(etat: Entity<Etat>, cx: &mut Context<Self>) -> Self {
        let relations = relations(&etat, cx);
        cx.observe(&etat, |_, _, cx| cx.notify()).detach();
        cx.observe(&relations, |_, _, cx| cx.notify()).detach();
        Self { etat, relations, recherche: None }
    }

    fn chercher(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.recherche.take().is_none() {
            let champ = cx.new(|cx| InputState::new(window, cx).placeholder("Chercher"));
            cx.subscribe(&champ, |_, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    cx.notify();
                }
            })
            .detach();
            champ.update(cx, |champ, cx| champ.focus(window, cx));
            self.recherche = Some(champ);
        }
        cx.notify();
    }
}

impl Render for Colonne {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let ecran = self.etat.read(cx).ecran;
        let filtre = self
            .recherche
            .as_ref()
            .map(|r| cle_pseudo(r.read(cx).value().trim()))
            .unwrap_or_default();
        let demandes = self.relations.read(cx).recues.len() as u32;
        let conversations: Vec<_> = self
            .relations
            .read(cx)
            .conversations
            .iter()
            .map(|conv| (conv.avec, conv.apercu.clone(), conv.non_lus))
            .filter(|(avec, ..)| cle_pseudo(&self.etat.read(cx).nom(*avec)).contains(&filtre))
            .collect();

        let lignes: Vec<_> = conversations
            .into_iter()
            .map(|(avec, apercu, non_lus)| {
                let ouverte = ecran == Ecran::Prive(avec);
                // Comme la ligne « Amis » : blanche en clair.
                let choisi = if c.clair { c.blanc } else { c.b4 };
                let fond = if ouverte { choisi } else { c.b1 };
                let nom = self.etat.read(cx).nom(avec);
                let avatar = avatar(&self.etat, avec, e(9.), Some(fond), window, cx);
                let etat = self.etat.clone();
                let halo = c.halo(c.b1, c.accent);
                Button::new(("conversation", avec.0 as usize))
                    .accessibility_label(format!("Conversation avec {nom}"))
                    .selected(ouverte)
                    .flex_none()
                    .justify_start()
                    .gap(e(3.))
                    .w_full()
                    .h(e(13.))
                    .px(e(3.))
                    .rounded(jetons::RAYON_LIGNE)
                    .cursor_pointer()
                    .taille(jetons::TEXTE)
                    .map(|b| {
                        if ouverte {
                            return b.bg(choisi);
                        }
                        let id = ("conversation", avec.0 as usize).into();
                        mouvement::survol(b, id, jetons::RAYON_LIGNE, c.b3, window, cx)
                    })
                    .focus_visible(|s| s.shadow(halo))
                    .child(avatar)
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
                            .child(
                                div()
                                    .taille(jetons::TEXTE_SECONDAIRE)
                                    .truncate()
                                    .map(|d| {
                                        if non_lus > 0 {
                                            d.font_weight(FontWeight::SEMIBOLD)
                                        } else {
                                            d.text_color(c.secondaire)
                                        }
                                    })
                                    .child(apercu),
                            ),
                    )
                    .when(non_lus > 0, |b| {
                        b.child(
                            div()
                                .taille(jetons::TEXTE_SECONDAIRE)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(non_lus.to_string()),
                        )
                    })
                    .on_click(move |_, _, cx: &mut App| {
                        etat.update(cx, |e, cx| e.aller(Ecran::Prive(avec), cx));
                    })
            })
            .collect();
        let aucune = lignes.is_empty();

        let etat = self.etat.clone();
        let vue = cx.entity();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(jetons::COLONNE_SALONS)
            .h_full()
            .px(e(2.))
            .pb(e(2.))
            .rounded_tl(jetons::RAYON_CONTROLE)
            .bg(c.b1)
            .on_action(cx.listener(|v, _: &Escape, _, cx| {
                v.recherche = None;
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .h(jetons::ENTETE)
                    .pl(e(3.))
                    .pr(e(2.))
                    .child(div().titre(jetons::TITRE_18).child("Messages"))
                    .child(
                        BoutonIcone::new(
                            "chercher",
                            "magnifying-glass",
                            "Chercher une conversation",
                        )
                        .actif(self.recherche.is_some())
                        .on_click(move |_, window, cx| {
                            vue.update(cx, |v, cx| v.chercher(window, cx));
                        }),
                    ),
            )
            .children(
                self.recherche.as_ref().map(|r| div().flex_none().pb(e(2.)).child(Champ::new(r))),
            )
            .child(
                LigneSalon::new("amis", "users", "Amis")
                    .selectionnee(ecran == Ecran::Amis)
                    .non_lus(demandes)
                    .on_click(move |_, _, cx| etat.update(cx, |e, cx| e.aller(Ecran::Amis, cx))),
            )
            .child(TitreSection::new("Conversations"))
            .child(
                div()
                    .id("conversations")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(lignes)
                    .when(aucune, |d| {
                        d.child(
                            div()
                                .px(e(3.))
                                .taille(jetons::TEXTE_SECONDAIRE)
                                .text_color(c.discret)
                                .child(if filtre.is_empty() {
                                    "Aucune conversation."
                                } else {
                                    "Aucune conversation à ce nom."
                                }),
                        )
                    }),
            )
            .child(pied(&self.etat, window, cx))
    }
}
