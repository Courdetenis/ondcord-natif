//! Proposé une fois, à la première ouverture après la mise à jour : le bonhomme a été converti,
//! le refaire dans le créateur ou le garder.

use gpui_kit::{Context, Entity, Subscription, Window, div, prelude::*, px, size};

use crate::{
    composants::*,
    etat::{Ecran, Etat, PageReglages},
    jetons::{self, e},
    theme::couleurs,
};

pub struct Refaire {
    etat: Entity<Etat>,
    modale: Entity<EtatModale>,
    _abonnement: Subscription,
}

impl Refaire {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let modale = cx.new(|cx| EtatModale::new(cx));
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        // « Plus tard », Échap ou un clic à côté : répondu, on ne redemandera pas.
        let _abonnement = cx.observe(&modale, |vue: &mut Self, modale, cx| {
            if !modale.read(cx).est_ouverte() {
                vue.etat.update(cx, |etat, cx| {
                    repondu(etat, cx);
                });
            }
        });
        Self { etat, modale, _abonnement }
    }
}

/// Renvoyer le bonhomme, même inchangé, efface la marque « converti » sur le serveur.
fn repondu(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.envoyer_bonhomme(cx);
    etat.fermer(cx);
}

impl Render for Refaire {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let recette = {
            let etat = self.etat.read(cx);
            etat.utilisateur(etat.moi).map(|u| u.bonhomme).unwrap_or_default()
        };
        let (etat, fenetre) = (self.etat.clone(), self.modale.clone());
        let contenu = div()
            .flex()
            .flex_col()
            .items_center()
            .p(e(6.))
            .child(
                salon::perso(salon::Portrait::entier(recette), size(e(50.), e(56.)))
                    .rounded(jetons::RAYON_IMAGE),
            )
            .child(
                div()
                    .mt(e(5.))
                    .titre(jetons::TITRE_28)
                    .text_center()
                    .child("Ton bonhomme a fait peau neuve"),
            )
            .child(div().mt(e(2.)).text_center().text_color(c.secondaire).child(
                "Il a gardé sa couleur et son accessoire. Tu peux le refaire avec les nouvelles \
                 familles, ou le garder comme ça.",
            ))
            .child(
                div()
                    .flex()
                    .gap(e(3.))
                    .mt(e(6.))
                    .child(Bouton::new("plus-tard", "Plus tard").on_click(move |_, window, cx| {
                        fenetre.update(cx, |m, cx| m.fermer(window, cx));
                    }))
                    .child(Bouton::new("refaire", "Le refaire").principal().on_click(
                        move |_, _, cx| {
                            etat.update(cx, |etat, cx| {
                                repondu(etat, cx);
                                etat.aller(Ecran::Reglages(PageReglages::Bonhomme), cx);
                            });
                        },
                    )),
            );
        modale(&self.modale, "Ton bonhomme a fait peau neuve", px(440.), contenu, cx)
    }
}
