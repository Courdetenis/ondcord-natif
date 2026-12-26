//! Création du compte (maquette 11).

use std::time::Duration;

use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, FontWeight, Subscription, Task, Window,
    base::input::{InputEvent, InputState},
    div, img,
    prelude::*,
};
use protocole::limites::{MOT_DE_PASSE_MIN, cle_pseudo, mot_de_passe_valide, pseudo_valide};

use super::{Bienvenue, Situation, choix, commun::*, exemple};
use crate::{
    composants::{Avatar, BoutonIcone, Typo, icone_pleine},
    etat::{Ecran, Etape, Etat},
    jetons::{self, e},
    theme::couleurs,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pseudo {
    Vide,
    Verification,
    Libre,
    Pris,
    Invalide,
}

pub(super) struct Compte {
    pseudo: Entity<InputState>,
    email: Entity<InputState>,
    mot_de_passe: Entity<InputState>,
    etat_pseudo: Pseudo,
    visible: bool,
    /// Vrai après un essai d'envoi : les erreurs des champs s'affichent.
    essaye: bool,
    envoi: bool,
    verification: Option<Task<()>>,
    attente: Option<Task<()>>,
    _abonnements: Vec<Subscription>,
}

impl Compte {
    pub(super) fn new(
        etat: &Entity<Etat>,
        window: &mut Window,
        cx: &mut Context<Bienvenue>,
    ) -> Self {
        let situation = choix(cx).situation;
        let (pseudo, email, secret) = match situation {
            Situation::Vide => ("", "", ""),
            Situation::PseudoPris => ("Zelie", exemple::EMAIL, "court"),
            _ => (exemple::PSEUDO, exemple::EMAIL, exemple::MOT_DE_PASSE),
        };
        let mut champ = |indication: &'static str,
                         valeur: &'static str,
                         masque: bool,
                         cx: &mut Context<Bienvenue>| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(indication)
                    .default_value(valeur)
                    .masked(masque)
            })
        };
        let pseudo = champ("Ton pseudo", pseudo, false, cx);
        let email = champ("Facultatif", email, false, cx);
        let mot_de_passe = champ("10 caractères au moins", secret, true, cx);
        let _abonnements = [&pseudo, &email, &mot_de_passe]
            .into_iter()
            .map(|champ| {
                cx.subscribe_in(champ, window, |vue, champ, ev: &InputEvent, window, cx| match ev {
                    InputEvent::PressEnter { .. } => vue.creer(window, cx),
                    InputEvent::Change if *champ == vue.compte.pseudo => vue.verifier(cx),
                    _ => cx.notify(),
                })
            })
            .collect();
        let etat_pseudo = juger(&pseudo.read(cx).value(), etat.read(cx));
        let essaye = situation == Situation::PseudoPris;
        Self {
            pseudo,
            email,
            mot_de_passe,
            etat_pseudo,
            visible: false,
            essaye,
            envoi: situation == Situation::Envoi,
            verification: None,
            attente: None,
            _abonnements,
        }
    }

    pub(super) fn prendre_focus(&self, window: &mut Window, cx: &mut Context<Bienvenue>) {
        window.focus(&self.pseudo.focus_handle(cx), cx);
    }
}

/// Ce que vaut un pseudo. Sans serveur, les comptes d'exemple disent qui est pris.
fn juger(pseudo: &str, etat: &Etat) -> Pseudo {
    if pseudo.is_empty() {
        Pseudo::Vide
    } else if !pseudo_valide(pseudo) {
        Pseudo::Invalide
    } else if etat
        .utilisateurs
        .iter()
        .any(|u| u.id != etat.moi && cle_pseudo(&u.pseudo) == cle_pseudo(pseudo))
    {
        Pseudo::Pris
    } else {
        Pseudo::Libre
    }
}

/// Vide, ou quelque chose de part et d'autre d'un `@`.
fn email_accepte(email: &str) -> bool {
    email.is_empty() || email.split_once('@').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
}

impl Bienvenue {
    /// Attend une courte pause dans la frappe, comme le fera la demande au serveur.
    fn verifier(&mut self, cx: &mut Context<Self>) {
        self.compte.etat_pseudo = Pseudo::Verification;
        self.compte.verification = Some(cx.spawn(async move |vue, cx| {
            cx.background_executor().timer(Duration::from_millis(300)).await;
            // La vue peut avoir disparu : rien à faire alors.
            let _ = vue.update(cx, |vue, cx| {
                let pseudo = vue.compte.pseudo.read(cx).value();
                vue.compte.etat_pseudo = juger(&pseudo, vue.etat.read(cx));
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn creer(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.compte.envoi {
            return;
        }
        self.compte.essaye = true;
        let pseudo = self.compte.pseudo.read(cx).value().to_string();
        self.compte.etat_pseudo = juger(&pseudo, self.etat.read(cx));
        cx.notify();
        if self.compte.etat_pseudo != Pseudo::Libre
            || !mot_de_passe_valide(&self.compte.mot_de_passe.read(cx).value())
            || !email_accepte(&self.compte.email.read(cx).value())
            || choix(cx).situation == Situation::InvitationExpiree
        {
            return;
        }
        self.compte.envoi = true;
        self.compte.attente = Some(cx.spawn(async move |vue, cx| {
            cx.background_executor().timer(Duration::from_millis(600)).await;
            let _ = vue.update(cx, |vue, cx| {
                vue.compte.envoi = false;
                vue.etat.update(cx, |etat, cx| {
                    let moi = etat.moi;
                    if let Some(u) = etat.utilisateurs.iter_mut().find(|u| u.id == moi) {
                        u.pseudo = pseudo;
                    }
                    etat.aller(Ecran::Bienvenue(Etape::Couleur), cx);
                });
            });
        }));
    }

    pub(super) fn compte(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let avatar = self
            .etat
            .update(cx, |etat, _| etat.avatar(crate::exemple::ZELIE, e(11.), false, window));
        let etat_pseudo = self.compte.etat_pseudo;
        let discret = |texte: &'static str| {
            div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.discret).child(texte)
        };
        let verdict = |nom: &str, couleur, texte: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(e(1.5))
                .taille(jetons::TEXTE_SECONDAIRE)
                .text_color(couleur)
                .child(icone_pleine(nom, couleur))
                .child(texte)
                .into_any_element()
        };
        let suffixe = match etat_pseudo {
            Pseudo::Vide => None,
            Pseudo::Verification => Some(discret("Vérification…").into_any_element()),
            Pseudo::Libre => Some(verdict("check-circle", c.succes, "Libre")),
            Pseudo::Pris => Some(verdict("warning-circle", c.danger, "Déjà pris")),
            Pseudo::Invalide => Some(verdict("warning-circle", c.danger, "Invalide")),
        };
        let essaye = self.compte.essaye;
        let erreur_pseudo = match etat_pseudo {
            Pseudo::Pris => Some("Ce pseudo est pris. Choisis-en un autre."),
            Pseudo::Invalide => Some("2 à 24 caractères : lettres, chiffres, point, tiret."),
            Pseudo::Vide if essaye => Some("Choisis un pseudo."),
            _ => None,
        };
        let secret = self.compte.mot_de_passe.read(cx).value();
        let erreur_secret = (essaye && !mot_de_passe_valide(&secret))
            .then(|| format!("Il faut {MOT_DE_PASSE_MIN} caractères au moins."));
        let erreur_email = (essaye && !email_accepte(&self.compte.email.read(cx).value()))
            .then_some("Adresse incomplète. Corrige-la ou efface-la.");
        let visible = self.compte.visible;
        let vue = cx.entity();
        let oeil = BoutonIcone::new(
            "voir",
            if visible { "eye-slash" } else { "eye" },
            if visible { "Masquer le mot de passe" } else { "Afficher le mot de passe" },
        )
        .dans_champ(e(4.5), jetons::ICONE)
        .on_click(move |_, window, cx| {
            vue.update(cx, |vue, cx| {
                vue.compte.visible = !vue.compte.visible;
                let masque = !vue.compte.visible;
                vue.compte.mot_de_passe.update(cx, |m, cx| m.set_masked(masque, window, cx));
                cx.notify();
            });
        });

        let invitation = div()
            .flex()
            .items_center()
            .gap(e(3.5))
            .px(e(4.))
            .py(e(3.5))
            .mb(e(6.))
            .rounded(jetons::RAYON_IMAGE)
            .bg(c.b2)
            .child(Avatar::new(e(11.), avatar))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(exemple::INVITATION.0))
                    .child(
                        div()
                            .taille(jetons::TEXTE_SECONDAIRE)
                            .text_color(c.secondaire)
                            .child(exemple::INVITATION.1),
                    ),
            )
            .child(img(image!("serveurs/canape.png")).size(e(11.)).rounded(jetons::RAYON_CONTROLE));

        let sous = |message: Option<gpui_kit::SharedString>, cx: &Context<Self>| {
            message.map(|m| div().mt(e(1.5)).taille(jetons::TEXTE_SECONDAIRE).child(alerte(m, cx)))
        };
        let formulaire = div()
            .flex()
            .flex_col()
            .child(titre("Bienvenue sur OndCord"))
            .child(
                div()
                    .mt(e(2.))
                    .mb(e(7.))
                    .taille(TEXTE_17)
                    .text_color(c.secondaire)
                    .child("Crée ton compte, puis fabrique ton bonhomme."),
            )
            .child(invitation)
            .child(etiquette("Pseudo"))
            .child(champ_etat(&self.compte.pseudo, suffixe, erreur_pseudo.is_some(), window, cx))
            .children(sous(erreur_pseudo.map(Into::into), cx))
            .child(etiquette("E-mail").mt(e(5.)))
            .child(champ_etat(&self.compte.email, None, erreur_email.is_some(), window, cx))
            .children(sous(erreur_email.map(Into::into), cx))
            .child(etiquette("Mot de passe").mt(e(5.)))
            .child(champ_etat(
                &self.compte.mot_de_passe,
                Some(oeil.into_any_element()),
                erreur_secret.is_some(),
                window,
                cx,
            ))
            .children(sous(erreur_secret.map(Into::into), cx))
            .when(choix(cx).situation == Situation::InvitationExpiree, |d| {
                d.child(div().mt(e(4.)).child(alerte(
                    "Cette invitation a expiré. Demande un nouveau lien à Zélie.",
                    cx,
                )))
            })
            .child(
                grand_bouton(
                    "creer",
                    if self.compte.envoi { "Création…" } else { "Créer mon compte" },
                    Genre::Principal,
                    BOUTON_HAUT,
                    cx,
                )
                .mt(e(7.))
                .taille(TEXTE_17)
                .disabled(self.compte.envoi)
                .when(self.compte.envoi, |b| b.opacity(0.45))
                .child(if self.compte.envoi { "Création…" } else { "Créer mon compte" })
                .on_click(cx.listener(|vue, _, window, cx| vue.creer(window, cx))),
            )
            .child({
                let etat = self.etat.clone();
                lien(
                    "se-connecter",
                    "Déjà inscrit ?",
                    "Se connecter",
                    move |_, window, cx| {
                        window.blur(cx);
                        etat.update(cx, |etat, cx| etat.aller(Ecran::Connexion, cx));
                    },
                    cx,
                )
            });
        deux_colonnes(image!("bienvenue/hero.png"), None, true, formulaire, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pseudo_et_email() {
        let etat = crate::exemple::etat();
        assert_eq!(juger("", &etat), Pseudo::Vide);
        assert_eq!(juger("a b", &etat), Pseudo::Invalide);
        assert_eq!(juger("zelie", &etat), Pseudo::Pris);
        assert_eq!(juger("Alexis", &etat), Pseudo::Libre);
        assert!(email_accepte("") && email_accepte("a@b.fr"));
        assert!(!email_accepte("a@") && !email_accepte("abc"));
    }
}
