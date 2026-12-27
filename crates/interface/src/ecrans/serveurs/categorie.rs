//! Créer ou renommer une catégorie.

use gpui_kit::{
    Context, Entity, SharedString, Subscription, Window,
    base::input::{InputEvent, InputState},
    div,
    prelude::*,
    px,
};
use protocole::{Categorie, IdCategorie, limites::CATEGORIES_PAR_SERVEUR};

use super::{choix::champ_texte, operations::nom_valide};
use crate::{
    branchement::attendre,
    composants::*,
    etat::Etat,
    jetons::{self, e},
};

pub struct NomCategorie {
    etat: Entity<Etat>,
    /// `None` : on en crée une.
    id: Option<IdCategorie>,
    modale: Entity<EtatModale>,
    nom: Entity<InputState>,
    erreur: Option<SharedString>,
    occupe: bool,
    _abonnements: [Subscription; 2],
}

impl NomCategorie {
    pub fn new(
        etat: Entity<Etat>,
        id: Option<IdCategorie>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let modale = cx.new(|cx| EtatModale::new(cx));
        let nom = champ_texte("Nom de la catégorie", window, cx);
        let actuel = etat.read(cx).categories.iter().find(|c| Some(c.id) == id);
        if let Some(actuel) = actuel.map(|c| c.nom.clone()) {
            nom.update(cx, |n, cx| n.set_value(actuel, window, cx));
        }
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        window.focus(&gpui_kit::Focusable::focus_handle(&nom, cx), cx);
        let _abonnements = [
            cx.observe(&modale, |vue: &mut Self, modale, cx| {
                if !modale.read(cx).est_ouverte() {
                    vue.etat.update(cx, |etat, cx| etat.fermer(cx));
                }
            }),
            cx.subscribe(&nom, |vue, _, evenement, cx| {
                match evenement {
                    InputEvent::PressEnter { .. } => vue.valider(cx),
                    InputEvent::Change => vue.erreur = None,
                    _ => {}
                }
                cx.notify();
            }),
        ];
        Self { etat, id, modale, nom, erreur: None, occupe: false, _abonnements }
    }

    fn valider(&mut self, cx: &mut Context<Self>) {
        let nom = match nom_valide(&self.nom.read(cx).value()) {
            Ok(nom) => nom,
            Err(erreur) => {
                self.erreur = Some(erreur.into());
                return cx.notify();
            }
        };
        let serveur = self.etat.read(cx).serveur;
        let rang = self.etat.read(cx).categories.iter().filter(|c| c.serveur == serveur).count();
        if self.id.is_none() && rang >= CATEGORIES_PAR_SERVEUR {
            self.erreur = Some(format!("{CATEGORIES_PAR_SERVEUR} catégories au plus.").into());
            return cx.notify();
        }
        if let Some(client) = self.etat.read(cx).client.clone() {
            if std::mem::replace(&mut self.occupe, true) {
                return;
            }
            let fin =
                |vue: &mut Self, reponse: Result<(), SharedString>, cx: &mut Context<Self>| {
                    match reponse {
                        Ok(()) => vue.etat.update(cx, |etat, cx| etat.fermer(cx)),
                        Err(erreur) => (vue.occupe, vue.erreur) = (false, Some(erreur)),
                    }
                };
            return match self.id {
                Some(id) => attendre(client.renommer_categorie(id, nom), cx, fin),
                // La catégorie arrive par son événement.
                None => attendre(client.creer_categorie(serveur, nom), cx, move |v, r, cx| {
                    fin(v, r.map(drop), cx);
                }),
            };
        }
        let id = self.id;
        self.etat.update(cx, |etat, cx| {
            match etat.categories.iter_mut().find(|c| Some(c.id) == id) {
                Some(categorie) => categorie.nom = nom,
                None => {
                    let id = etat.categories.iter().map(|c| c.id.0).max().unwrap_or(0) + 1;
                    let categorie =
                        Categorie { id: IdCategorie(id), serveur, nom, position: rang as u32 };
                    etat.categories.push(categorie);
                }
            }
            etat.fermer(cx);
        });
    }
}

impl Render for NomCategorie {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (titre, action) = match self.id {
            Some(_) => ("Renommer la catégorie", "Renommer"),
            None => ("Nouvelle catégorie", "Créer la catégorie"),
        };
        let fermer = self.modale.clone();
        let contenu = div()
            .flex()
            .flex_col()
            .p(e(6.))
            .child(div().titre(jetons::TITRE_20).mb(e(4.)).child(titre))
            .child(Champ::new(&self.nom).erreur(self.erreur.clone()))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(e(2.))
                    .mt(e(6.))
                    .child(Bouton::new("annuler", "Annuler").grand().on_click(
                        move |_, window, cx| fermer.update(cx, |m, cx| m.fermer(window, cx)),
                    ))
                    .child(
                        Bouton::new("valider", action)
                            .principal()
                            .grand()
                            .desactive(self.occupe)
                            .on_click(cx.listener(|vue, _, _, cx| vue.valider(cx))),
                    ),
            );
        modale(&self.modale, titre, px(440.), contenu, cx)
    }
}
