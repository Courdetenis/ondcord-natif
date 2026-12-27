//! Ce qui ne se fait qu'après un second clic.

use client_reseau::{Client, Reponse};
use gpui_kit::{Context, Entity, SharedString, Subscription, Window, div, prelude::*, px};

use super::{
    exemple::donnees,
    operations::{supprimer_salon, supprimer_serveur},
};
use crate::{
    branchement::attendre,
    composants::*,
    etat::{Confirmer, Ecran, Etat},
    jetons::{self, e},
    theme::couleurs,
};

pub struct Confirmation {
    etat: Entity<Etat>,
    quoi: Confirmer,
    modale: Entity<EtatModale>,
    erreur: Option<SharedString>,
    occupe: bool,
    _abonnement: Subscription,
}

/// Titre, explication, bouton rouge. Sans bouton : l'action est impossible pour l'instant.
fn textes(etat: &Etat, quoi: Confirmer) -> (String, String, Option<&'static str>) {
    match quoi {
        Confirmer::Salon(id) => (
            format!("Supprimer {} ?", etat.salon(id).map_or("", |s| &s.nom)),
            "Ses messages seront perdus.".into(),
            Some("Supprimer le salon"),
        ),
        Confirmer::Categorie(id) => (
            format!(
                "Supprimer {} ?",
                etat.categories.iter().find(|c| c.id == id).map_or("", |c| &c.nom)
            ),
            "Ses salons restent, hors catégorie.".into(),
            Some("Supprimer la catégorie"),
        ),
        Confirmer::Quitter(id) => {
            let nom = etat.serveur(id).map_or("", |s| &s.nom);
            if etat.role(id, etat.moi) == Some(protocole::Role::Proprietaire) {
                (
                    format!("Tu es propriétaire de {nom}"),
                    "Donne d'abord la propriété à quelqu'un, ou supprime le serveur.".into(),
                    None,
                )
            } else {
                (
                    format!("Quitter {nom} ?"),
                    "Il te faudra une invitation pour revenir.".into(),
                    Some("Quitter"),
                )
            }
        }
        Confirmer::Exclure(_, qui) => (
            format!("Exclure {} ?", etat.nom(qui)),
            "Tous les codes d'invitation du serveur seront supprimés.".into(),
            Some("Exclure"),
        ),
        Confirmer::Bannir(_, qui) => (
            format!("Bannir {} ?", etat.nom(qui)),
            "Cette personne ne pourra plus revenir, même avec un code.".into(),
            Some("Bannir"),
        ),
        Confirmer::Proprietaire(serveur, qui) => (
            format!(
                "Donner {} à {} ?",
                etat.serveur(serveur).map_or("", |s| &s.nom),
                etat.nom(qui)
            ),
            "Tu deviendras administrateur. Seul le nouveau propriétaire pourra te la rendre."
                .into(),
            Some("Donner la propriété"),
        ),
    }
}

fn demande(client: &Client, etat: &Etat, quoi: Confirmer) -> Reponse<()> {
    match quoi {
        Confirmer::Salon(id) => client.supprimer_salon(id),
        Confirmer::Categorie(id) => client.supprimer_categorie(id),
        Confirmer::Quitter(id) => client.retirer_membre(id, etat.moi),
        Confirmer::Exclure(serveur, qui) => client.retirer_membre(serveur, qui),
        Confirmer::Bannir(serveur, qui) => client.bannir(serveur, qui, true),
        Confirmer::Proprietaire(serveur, qui) => client.donner_propriete(serveur, qui),
    }
}

/// Le même effet sur les données d'exemple.
fn appliquer(etat: &mut Etat, quoi: Confirmer) -> Result<(), &'static str> {
    use protocole::Role;
    match quoi {
        Confirmer::Salon(id) => return supprimer_salon(etat, id),
        Confirmer::Categorie(id) => {
            etat.categories.retain(|c| c.id != id);
            for salon in etat.salons.iter_mut().filter(|s| s.categorie == Some(id)) {
                salon.categorie = None;
            }
        }
        Confirmer::Quitter(id) => supprimer_serveur(etat, id),
        Confirmer::Exclure(serveur, qui) | Confirmer::Bannir(serveur, qui) => {
            etat.membres.retain(|m| m.serveur != serveur || m.utilisateur != qui);
            let ici: Vec<_> =
                etat.salons.iter().filter(|s| s.serveur == serveur).map(|s| s.id).collect();
            etat.presents.retain(|p| p.id != qui || !ici.contains(&p.salon));
        }
        Confirmer::Proprietaire(serveur, qui) => {
            let moi = etat.moi;
            for m in etat.membres.iter_mut().filter(|m| m.serveur == serveur) {
                if m.utilisateur == qui {
                    m.role = Role::Proprietaire;
                } else if m.utilisateur == moi {
                    m.role = Role::Administrateur;
                }
            }
        }
    }
    Ok(())
}

impl Confirmation {
    pub fn new(
        etat: Entity<Etat>,
        quoi: Confirmer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let modale = cx.new(|cx| EtatModale::new(cx));
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        let _abonnement = cx.observe(&modale, |vue: &mut Self, modale, cx| {
            if !modale.read(cx).est_ouverte() {
                vue.etat.update(cx, |etat, cx| etat.fermer(cx));
            }
        });
        Self { etat, quoi, modale, erreur: None, occupe: false, _abonnement }
    }

    fn confirmer(&mut self, cx: &mut Context<Self>) {
        let quoi = self.quoi;
        if let Some(client) = self.etat.read(cx).client.clone() {
            if std::mem::replace(&mut self.occupe, true) {
                return;
            }
            self.erreur = None;
            let demande = demande(&client, self.etat.read(cx), quoi);
            // L'effet revient par un événement.
            return attendre(demande, cx, |vue, reponse, cx| match reponse {
                Ok(()) => vue.etat.update(cx, |etat, cx| etat.fermer(cx)),
                Err(erreur) => (vue.occupe, vue.erreur) = (false, Some(erreur)),
            });
        }
        match quoi {
            Confirmer::Exclure(serveur, _) => donnees(serveur, cx).invitations.clear(),
            Confirmer::Bannir(serveur, qui) => {
                donnees(serveur, cx).invitations.clear();
                donnees(serveur, cx).bannis.push(qui);
            }
            _ => {}
        }
        let resultat = self.etat.update(cx, |etat, cx| {
            let resultat = appliquer(etat, quoi);
            if resultat.is_ok() {
                if let (Confirmer::Quitter(_), Ecran::ReglagesServeur(_)) = (quoi, etat.ecran) {
                    etat.aller(Ecran::Amis, cx);
                }
                etat.fermer(cx);
            }
            resultat
        });
        self.erreur = resultat.err().map(Into::into);
        cx.notify();
    }
}

impl Render for Confirmation {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let (titre, explication, action) = textes(self.etat.read(cx), self.quoi);
        let fermer = self.modale.clone();
        let contenu = div()
            .flex()
            .flex_col()
            .p(e(6.))
            .child(div().titre(jetons::TITRE_20).mb(e(2.)).child(titre.clone()))
            .child(div().text_color(c.secondaire).child(explication))
            .children(self.erreur.clone().map(|m| div().mt(e(2.)).text_color(c.erreur).child(m)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(e(2.))
                    .mt(e(6.))
                    .child(Bouton::new("annuler", "Annuler").grand().on_click(
                        move |_, window, cx| fermer.update(cx, |m, cx| m.fermer(window, cx)),
                    ))
                    .children(action.map(|action| {
                        Bouton::new("confirmer", action)
                            .danger()
                            .grand()
                            .desactive(self.occupe)
                            .on_click(cx.listener(|vue, _, _, cx| vue.confirmer(cx)))
                    })),
            );
        modale(&self.modale, titre, px(440.), contenu, cx)
    }
}
