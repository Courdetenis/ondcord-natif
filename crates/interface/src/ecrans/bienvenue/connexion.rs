//! Connexion, sans maquette : dans le style de la 11.

use std::time::Duration;

use gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, Focusable as _, SharedString, Subscription,
    Task, Window,
    base::input::{InputEvent, InputState},
    div,
    prelude::*,
};
use protocole::{CodeErreur, Secret, limites::mot_de_passe_valide};

use super::{Situation, choix, commun::*, exemple, version};
use crate::{
    composants::{BoutonIcone, Typo},
    etat::{Ecran, Etape, Etat},
    jetons::{self, e},
    preferences::{modifier, preferences},
    theme::couleurs,
};

const INJOIGNABLE: &str = "Serveur injoignable. Vérifie l'adresse et ta connexion, puis réessaie.";
const REFUSE: &str = "Pseudo ou mot de passe faux. Vérifie-les, puis réessaie.";
const VIDES: &str = "Remplis les trois champs.";
const EXPIREE: &str = "Cette invitation a expiré. Demande un nouveau lien à un ami.";

/// Le champ à revoir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Faux {
    Adresse,
    Identifiants,
    Aucun,
}

type Refus = (SharedString, Faux);

pub struct Connexion {
    etat: Entity<Etat>,
    serveur: Entity<InputState>,
    pseudo: Entity<InputState>,
    mot_de_passe: Entity<InputState>,
    visible: bool,
    erreur: Option<Refus>,
    envoi: Option<Task<()>>,
    occupe: bool,
    focus: FocusHandle,
    _abonnements: Vec<Subscription>,
}

/// Sans serveur : seuls l'adresse d'exemple et les comptes d'exemple répondent.
fn refus(serveur: &str, pseudo: &str, mot_de_passe: &str, etat: &Etat) -> Option<Refus> {
    if serveur.trim().is_empty() || pseudo.is_empty() || mot_de_passe.is_empty() {
        Some((VIDES.into(), Faux::Aucun))
    } else if serveur.trim() != exemple::SERVEUR {
        Some((INJOIGNABLE.into(), Faux::Adresse))
    } else if !mot_de_passe_valide(mot_de_passe)
        || !etat.utilisateurs.iter().any(|u| u.pseudo == pseudo)
    {
        Some((REFUSE.into(), Faux::Identifiants))
    } else {
        None
    }
}

impl Connexion {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let situation = choix(cx).situation;
        let reel = etat.read(cx).client.is_some();
        let (serveur, pseudo, secret) = match situation {
            _ if reel => (preferences(cx).adresse, "", ""),
            Situation::Vide => (String::new(), "", ""),
            _ => (exemple::SERVEUR.into(), exemple::PSEUDO, exemple::MOT_DE_PASSE),
        };
        let vide = serveur.is_empty();
        let mut champ = |indication: &'static str, valeur: String, masque: bool| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(indication)
                    .default_value(valeur)
                    .masked(masque)
            })
        };
        let serveur = champ("Adresse donnée par tes amis", serveur, false);
        let pseudo = champ("Ton pseudo", pseudo.into(), false);
        let mot_de_passe = champ("Ton mot de passe", secret.into(), true);
        let _abonnements = [&serveur, &pseudo, &mot_de_passe]
            .into_iter()
            .map(|champ| {
                cx.subscribe_in(champ, window, |vue: &mut Self, _, ev: &InputEvent, window, cx| {
                    match ev {
                        InputEvent::PressEnter { .. } => vue.connecter(window, cx),
                        InputEvent::Change => vue.erreur = None,
                        _ => {}
                    }
                    cx.notify();
                })
            })
            .collect();
        let premier = match vide {
            true => &serveur,
            false if reel => &pseudo,
            false => &mot_de_passe,
        };
        window.focus(&premier.focus_handle(cx), cx);
        Self {
            etat,
            serveur,
            pseudo,
            mot_de_passe,
            visible: false,
            erreur: match situation {
                Situation::Injoignable => Some((INJOIGNABLE.into(), Faux::Adresse)),
                Situation::Refuse => Some((REFUSE.into(), Faux::Identifiants)),
                Situation::InvitationExpiree => Some((EXPIREE.into(), Faux::Aucun)),
                _ => None,
            },
            envoi: None,
            occupe: situation == Situation::Envoi,
            focus: cx.focus_handle(),
            _abonnements,
        }
    }

    /// Reste occupé après une réponse favorable : l'état du serveur change d'écran.
    fn connecter_au_serveur(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(client) = self.etat.read(cx).client.clone() else { return };
        let adresse = self.serveur.read(cx).value().trim().to_string();
        let pseudo = self.pseudo.read(cx).value().trim().to_string();
        let secret = self.mot_de_passe.read(cx).value().to_string();
        if adresse.is_empty() || pseudo.is_empty() || secret.is_empty() {
            self.erreur = Some((VIDES.into(), Faux::Aucun));
            return cx.notify();
        }
        (self.occupe, self.erreur) = (true, None);
        self.etat.update(cx, |etat, _| etat.avis = None);
        let demande = protocole::Connexion { pseudo, mot_de_passe: Secret(secret) };
        let reponse = client.connexion(&adresse, demande);
        cx.spawn_in(window, async move |vue, cx| {
            let reponse = reponse.await;
            if reponse.is_ok() {
                let _ = cx.update(|_, cx| modifier(cx, |p| p.adresse = adresse));
            }
            // La vue a disparu si l'état est arrivé avant la réponse.
            let _ = vue.update_in(cx, |vue, window, cx| {
                match reponse {
                    Ok(()) => {
                        vue.mot_de_passe.update(cx, |champ, cx| champ.set_value("", window, cx));
                    }
                    Err(echec) => {
                        version::noter(&vue.etat, echec.code, cx);
                        let faux = match echec.code {
                            None => Faux::Adresse,
                            Some(CodeErreur::IdentifiantsRefuses) => Faux::Identifiants,
                            Some(_) => Faux::Aucun,
                        };
                        (vue.occupe, vue.erreur) = (false, Some((echec.message.into(), faux)));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn connecter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.occupe {
            return;
        }
        if self.etat.read(cx).client.is_some() {
            return self.connecter_au_serveur(window, cx);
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
        let champ_faux = self.erreur.as_ref().map(|(_, champ)| *champ);
        let faux = champ_faux == Some(Faux::Identifiants);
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
            .child(champ_etat(&self.serveur, None, champ_faux == Some(Faux::Adresse), window, cx))
            .child(etiquette("Pseudo").mt(e(5.)))
            .child(champ_etat(&self.pseudo, None, faux, window, cx))
            .child(etiquette("Mot de passe").mt(e(5.)))
            .child(champ_etat(&self.mot_de_passe, Some(oeil.into_any_element()), faux, window, cx))
            .children(self.erreur.clone().map(|(m, _)| div().mt(e(4.)).child(alerte(m, cx))))
            .child(
                grand_bouton("connecter", libelle, Genre::Principal, BOUTON_HAUT, cx)
                    .mt(e(7.))
                    .taille(TEXTE_17)
                    .disabled(self.occupe)
                    .when(self.occupe, |b| b.opacity(0.45))
                    .child(libelle)
                    .on_click(cx.listener(|vue, _, window, cx| vue.connecter(window, cx))),
            )
            .child(lien(
                "invitation",
                "Pas encore de compte ?",
                "Créer un compte",
                move |_, window, cx| {
                    window.blur(cx);
                    etat.update(cx, |etat, cx| etat.aller(Ecran::Bienvenue(Etape::Compte), cx));
                },
                cx,
            ));
        div().track_focus(&self.focus).size_full().child(deux_colonnes(
            image!("bienvenue/hero.jpg", Jpeg),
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
        let champ = |serveur, pseudo, secret| refus(serveur, pseudo, secret, &etat).map(|r| r.1);
        assert_eq!(champ("ailleurs.fr", "Alexis", exemple::MOT_DE_PASSE), Some(Faux::Adresse));
        assert_eq!(champ(ok, "Personne", exemple::MOT_DE_PASSE), Some(Faux::Identifiants));
        assert_eq!(champ(ok, "Alexis", "court"), Some(Faux::Identifiants));
        assert!(refus("", "", "", &etat).is_some());
    }
}
