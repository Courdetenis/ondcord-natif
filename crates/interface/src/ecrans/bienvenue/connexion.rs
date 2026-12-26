//! Connexion, sans maquette : dans le style de la 11.

use std::time::Duration;

use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, Focusable as _, Subscription, Task, Window,
    base::input::{InputEvent, InputState},
    div,
    prelude::*,
};
use protocole::limites::mot_de_passe_valide;

use super::{Situation, choix, commun::*, exemple};
use crate::{
    composants::{BoutonIcone, Typo},
    etat::{Ecran, Etape, Etat},
    jetons::{self, e},
    theme::couleurs,
};

const INJOIGNABLE: &str = "Serveur injoignable. Vérifie l'adresse et ta connexion, puis réessaie.";
const REFUSE: &str = "Pseudo ou mot de passe faux. Vérifie-les, puis réessaie.";
const EXPIREE: &str = "Cette invitation a expiré. Demande un nouveau lien à un ami.";

pub struct Connexion {
    etat: Entity<Etat>,
    serveur: Entity<InputState>,
    pseudo: Entity<InputState>,
    mot_de_passe: Entity<InputState>,
    visible: bool,
    erreur: Option<&'static str>,
    envoi: Option<Task<()>>,
    occupe: bool,
    focus: FocusHandle,
    _abonnements: Vec<Subscription>,
}

/// Sans serveur : seuls l'adresse d'exemple et les comptes d'exemple répondent.
fn refus(serveur: &str, pseudo: &str, mot_de_passe: &str, etat: &Etat) -> Option<&'static str> {
    if serveur.trim().is_empty() || pseudo.is_empty() || mot_de_passe.is_empty() {
        Some("Remplis les trois champs.")
    } else if serveur.trim() != exemple::SERVEUR {
        Some(INJOIGNABLE)
    } else if !mot_de_passe_valide(mot_de_passe)
        || !etat.utilisateurs.iter().any(|u| u.pseudo == pseudo)
    {
        Some(REFUSE)
    } else {
        None
    }
}

impl Connexion {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let situation = choix(cx).situation;
        let (serveur, pseudo, secret) = match situation {
            Situation::Vide => ("", "", ""),
            _ => (exemple::SERVEUR, exemple::PSEUDO, exemple::MOT_DE_PASSE),
        };
        let mut champ = |indication: &'static str, valeur: &'static str, masque: bool| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(indication)
                    .default_value(valeur)
                    .masked(masque)
            })
        };
        let serveur = champ("Adresse donnée par tes amis", serveur, false);
        let pseudo = champ("Ton pseudo", pseudo, false);
        let mot_de_passe = champ("Ton mot de passe", secret, true);
        let _abonnements = [&serveur, &pseudo, &mot_de_passe]
            .into_iter()
            .map(|champ| {
                cx.subscribe(champ, |vue: &mut Self, _, ev: &InputEvent, cx| {
                    match ev {
                        InputEvent::PressEnter { .. } => vue.connecter(cx),
                        InputEvent::Change => vue.erreur = None,
                        _ => {}
                    }
                    cx.notify();
                })
            })
            .collect();
        let premier = if situation == Situation::Vide { &serveur } else { &mot_de_passe };
        window.focus(&premier.focus_handle(cx), cx);
        Self {
            etat,
            serveur,
            pseudo,
            mot_de_passe,
            visible: false,
            erreur: match situation {
                Situation::Injoignable => Some(INJOIGNABLE),
                Situation::Refuse => Some(REFUSE),
                Situation::InvitationExpiree => Some(EXPIREE),
                _ => None,
            },
            envoi: None,
            occupe: situation == Situation::Envoi,
            focus: cx.focus_handle(),
            _abonnements,
        }
    }

    fn connecter(&mut self, cx: &mut Context<Self>) {
        if self.occupe {
            return;
        }
        self.occupe = true;
        self.erreur = None;
        self.envoi = Some(cx.spawn(async move |vue, cx| {
            cx.background_executor().timer(Duration::from_millis(600)).await;
            let _ = vue.update(cx, |vue, cx| {
                vue.occupe = false;
                vue.erreur = refus(
                    &vue.serveur.read(cx).value(),
                    &vue.pseudo.read(cx).value(),
                    &vue.mot_de_passe.read(cx).value(),
                    vue.etat.read(cx),
                );
                if vue.erreur.is_none() {
                    vue.etat.update(cx, |etat, cx| {
                        let salon = etat.salons_de(etat.serveur, false).next().map(|s| s.id);
                        etat.aller(salon.map_or(Ecran::Amis, Ecran::Texte), cx);
                    });
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl Render for Connexion {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let visible = self.visible;
        let vue = cx.entity();
        let oeil = BoutonIcone::new(
            "voir",
            if visible { "eye-slash" } else { "eye" },
            if visible { "Masquer le mot de passe" } else { "Afficher le mot de passe" },
        )
        .dans_champ(e(4.5), jetons::ICONE)
        .on_click(move |_, window, cx| {
            vue.update(cx, |vue, cx| {
                vue.visible = !vue.visible;
                let masque = !vue.visible;
                vue.mot_de_passe.update(cx, |m, cx| m.set_masked(masque, window, cx));
                cx.notify();
            });
        });
        let libelle = if self.occupe { "Connexion…" } else { "Se connecter" };
        let etat = self.etat.clone();
        let faux = self.erreur == Some(REFUSE);
        let formulaire = div()
            .flex()
            .flex_col()
            .child(titre("Content de te revoir"))
            .child(
                div()
                    .mt(e(2.))
                    .mb(e(7.))
                    .taille(TEXTE_17)
                    .text_color(c.secondaire)
                    .child("Tes amis t'attendent."),
            )
            .child(etiquette("Adresse du serveur"))
            .child(champ_etat(&self.serveur, None, self.erreur == Some(INJOIGNABLE), window, cx))
            .child(etiquette("Pseudo").mt(e(5.)))
            .child(champ_etat(&self.pseudo, None, faux, window, cx))
            .child(etiquette("Mot de passe").mt(e(5.)))
            .child(champ_etat(&self.mot_de_passe, Some(oeil.into_any_element()), faux, window, cx))
            .children(self.erreur.map(|m| div().mt(e(4.)).child(alerte(m, cx))))
            .child(
                grand_bouton("connecter", libelle, Genre::Principal, BOUTON_HAUT, cx)
                    .mt(e(7.))
                    .taille(TEXTE_17)
                    .disabled(self.occupe)
                    .when(self.occupe, |b| b.opacity(0.45))
                    .child(libelle)
                    .on_click(cx.listener(|vue, _, _, cx| vue.connecter(cx))),
            )
            .child(lien(
                "invitation",
                "Pas encore de compte ?",
                "J'ai une invitation",
                move |_, window, cx| {
                    window.blur(cx);
                    etat.update(cx, |etat, cx| etat.aller(Ecran::Bienvenue(Etape::Compte), cx));
                },
                cx,
            ));
        div().track_focus(&self.focus).size_full().child(deux_colonnes(
            image!("bienvenue/hero.png"),
            None,
            true,
            formulaire,
            cx,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_refus_dit_quoi_faire() {
        let etat = crate::exemple::etat();
        let ok = exemple::SERVEUR;
        assert_eq!(refus(ok, "Alexis", exemple::MOT_DE_PASSE, &etat), None);
        assert_eq!(refus("ailleurs.fr", "Alexis", exemple::MOT_DE_PASSE, &etat), Some(INJOIGNABLE));
        assert_eq!(refus(ok, "Personne", exemple::MOT_DE_PASSE, &etat), Some(REFUSE));
        assert_eq!(refus(ok, "Alexis", "court", &etat), Some(REFUSE));
        assert!(refus("", "", "", &etat).is_some());
    }
}
