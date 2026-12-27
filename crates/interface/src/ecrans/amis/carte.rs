//! Carte de profil posée sur l'écran : Échap ou clic dehors la ferment.

use gpui_kit::{Context, Entity, ObjectFit, Window, div, img, prelude::*, px};
use protocole::IdUtilisateur;

use super::{
    commun::{Ton, activite, bouton, description, ecrire_a, en_commun, nom_presence, portrait},
    profil::Menu,
    relations::relations,
};
use crate::{
    composants::*,
    etat::{Ecran, Etat, PageReglages, image_serveur},
    jetons::{self, e},
    theme::couleurs,
};

pub struct CarteProfil {
    etat: Entity<Etat>,
    qui: IdUtilisateur,
    modale: Entity<EtatModale>,
    menu: Entity<Menu>,
}

impl CarteProfil {
    pub fn new(
        etat: Entity<Etat>,
        qui: IdUtilisateur,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let relations = relations(&etat, cx);
        let menu = cx.new(|_| Menu::new(etat.clone(), qui));
        let modale = cx.new(|cx| EtatModale::new(cx));
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        cx.observe(&modale, |vue: &mut Self, modale, cx| {
            if !modale.read(cx).est_ouverte() {
                vue.etat.update(cx, |e, cx| e.fermer(cx));
            }
        })
        .detach();
        cx.observe(&etat, |_, _, cx| cx.notify()).detach();
        cx.observe(&relations, |_, _, cx| cx.notify()).detach();
        Self { etat, qui, modale, menu }
    }
}

impl Render for CarteProfil {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let qui = self.qui;
        let image = portrait(&self.etat, qui, e(32.), window, cx);
        let lu = self.etat.read(cx);
        let nom = lu.nom(qui);
        let moi = lu.moi == qui;
        let presence = lu.utilisateur(qui).map_or("", |u| nom_presence(u.presence));
        let activite = activite(lu, qui);
        let texte = description(lu, qui);
        let communs: Vec<_> = en_commun(lu, qui)
            .iter()
            .filter_map(|id| lu.serveur(*id))
            .map(|s| (s.nom.clone(), image_serveur(&s.image, cx)))
            .collect();

        let etat = self.etat.clone();
        let fermer = self.modale.clone();
        let actions = if moi {
            div().flex().child(
                bouton("modifier", "Modifier mon profil", Ton::Neutre, jetons::CONTROLE_GRAND, c)
                    .flex_1()
                    .child("Modifier mon profil")
                    .on_click(move |_, _, cx| {
                        etat.update(cx, |e, cx| {
                            e.aller(Ecran::Reglages(PageReglages::Profil), cx);
                        });
                    }),
            )
        } else {
            div()
                .flex()
                .gap(e(2.))
                .child(
                    bouton("message", "Message", Ton::Accent, jetons::CONTROLE_GRAND, c)
                        .flex_1()
                        .child("Message")
                        .on_click(move |_, _, cx| ecrire_a(&etat, qui, cx)),
                )
                .child(self.menu.clone())
        };

        let contenu = div()
            .flex()
            .flex_col()
            .items_center()
            .p(e(6.))
            .child(div().absolute().top(e(3.)).right(e(3.)).child(
                BoutonIcone::new("fermer", "x", "Fermer").on_click(move |_, window, cx| {
                    fermer.update(cx, |m, cx| m.fermer(window, cx));
                }),
            ))
            .children(image.map(|image| {
                img(image).flex_none().size(e(32.)).rounded_full().object_fit(ObjectFit::Cover)
            }))
            .child(div().mt(e(3.)).titre((jetons::TITRE_28.0, e(8.))).child(nom.clone()))
            .child(div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.secondaire).child(presence))
            .when(activite.as_ref() != presence, |d| d.child(div().mt(e(2.)).child(activite)))
            .when(!texte.is_empty(), |d| d.child(div().mt(e(3.)).text_center().child(texte)))
            .when(!communs.is_empty() && !moi, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(e(1.5))
                        .w_full()
                        .mt(e(4.))
                        .pt(e(4.))
                        .border_t_1()
                        .border_color(c.filet)
                        .child(div().flex_1().text_color(c.secondaire).child("En commun"))
                        .children(communs.into_iter().enumerate().map(|(i, (nom, image))| {
                            div()
                                .id(("commun", i))
                                .tooltip(infobulle(nom))
                                .child(img(image).size(e(8.)).rounded(jetons::RAYON_LIGNE))
                        })),
                )
            })
            .child(actions.w_full().mt(px(20.)));

        modale(&self.modale, format!("Profil de {nom}"), jetons::PANNEAU_PROFIL, contenu, cx)
    }
}
