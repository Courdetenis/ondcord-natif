//! Le code à six chiffres reçu par courriel. Sans maquette : dans le style de la 11.

use std::time::Duration;

use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, SharedString, Subscription, Task, Window,
    base::input::{InputEvent, InputState},
    div,
    prelude::*,
};
use protocole::{CodeErreur, ConfirmationCourriel, Secret};

use super::{Bienvenue, Situation, choix, commun::*, exemple, reprise};
use crate::{
    composants::Typo,
    dates,
    etat::{Ecran, Etape, Etat},
    jetons::{self, e},
    preferences::preferences,
    theme::couleurs,
};

const CHIFFRES: usize = 6;
/// Secondes avant de pouvoir redemander un code.
const DELAI: u32 = 60;
const PERDUE: &str = "La demande précédente ne peut plus être confirmée. Retape ton mot de passe \
                      pour recevoir un nouveau code.";

pub(super) struct Courriel {
    code: Entity<InputState>,
    /// Absent après une réouverture, le temps de lire le trousseau.
    jeton: Option<Secret>,
    lecture: Option<Task<()>>,
    erreur: Option<SharedString>,
    renvoye: bool,
    envoi: bool,
    /// Secondes avant un nouvel envoi.
    reste: u32,
    rebours: Option<Task<()>>,
    _abonnement: Subscription,
}

fn chiffres(saisie: &str) -> String {
    saisie.chars().filter(char::is_ascii_digit).take(CHIFFRES).collect()
}

impl Courriel {
    pub(super) fn new(
        etat: &Entity<Etat>,
        window: &mut Window,
        cx: &mut Context<Bienvenue>,
    ) -> Self {
        let exemple = etat.read(cx).client.is_none();
        let refuse = exemple && choix(cx).situation == Situation::Refuse;
        let code = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Six chiffres").default_value(match exemple {
                true => "4821",
                false => "",
            })
        });
        let _abonnement = cx.subscribe_in(
            &code,
            window,
            |vue: &mut Bienvenue, champ, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { .. } => vue.confirmer(cx),
                InputEvent::Change => {
                    let saisie = champ.read(cx).value();
                    let propre = chiffres(&saisie);
                    // Un code collé avec des espaces se corrige sans prévenir de nouveau.
                    if propre != saisie.as_ref() {
                        champ.update(cx, |champ, cx| champ.set_value(propre.clone(), window, cx));
                    }
                    vue.courriel.erreur = None;
                    if propre.len() == CHIFFRES {
                        vue.confirmer(cx);
                    }
                    cx.notify();
                }
                _ => cx.notify(),
            },
        );
        Self {
            code,
            jeton: None,
            lecture: None,
            erreur: refuse.then(|| "Ce code est faux ou a expiré.".into()),
            renvoye: false,
            envoi: false,
            reste: if exemple { 42 } else { 0 },
            rebours: None,
            _abonnement,
        }
    }

    pub(super) fn prendre_focus(&self, window: &mut Window, cx: &mut Context<Bienvenue>) {
        window.focus(&self.code.focus_handle(cx), cx);
    }
}

impl Bienvenue {
    /// Un code vient de partir.
    pub(super) fn attendre_courriel(
        &mut self,
        jeton: Secret,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        reprise::garder_jeton(Some(jeton.clone()), cx);
        self.courriel.jeton = Some(jeton);
        (self.courriel.erreur, self.courriel.envoi) = (None, false);
        self.courriel.renvoye = false;
        self.courriel.code.update(cx, |champ, cx| champ.set_value("", window, cx));
        self.decompter(cx);
        self.aller(Etape::Courriel, window, cx);
    }

    /// Après une réouverture : sans jeton encore valable, il faut redemander un code.
    pub(super) fn reprendre_courriel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let jeton = reprise::jeton_garde(cx);
        self.courriel.lecture = Some(cx.spawn_in(window, async move |vue, cx| {
            let jeton = jeton.await;
            let _ = vue.update_in(cx, |vue, window, cx| {
                let fin = preferences(cx).inscription.map_or(0, |i| i.expire_le);
                match jeton.filter(|_| fin > dates::maintenant()) {
                    Some(jeton) => vue.courriel.jeton = Some(jeton),
                    None => vue.recommencer(Some(PERDUE.into()), window, cx),
                }
                cx.notify();
            });
        }));
    }

    fn recommencer(
        &mut self,
        raison: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.courriel.jeton = None;
        self.dire_au_compte(raison);
        self.aller(Etape::Compte, window, cx);
    }

    /// Un réveil par seconde, seulement tant qu'il reste du temps à montrer.
    fn decompter(&mut self, cx: &mut Context<Self>) {
        self.courriel.reste = DELAI;
        self.courriel.rebours = Some(cx.spawn(async move |vue, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let fini = vue.update(cx, |vue, cx| {
                    vue.courriel.reste = vue.courriel.reste.saturating_sub(1);
                    cx.notify();
                    vue.courriel.reste == 0
                });
                if fini.unwrap_or(true) {
                    break;
                }
            }
        }));
    }

    fn confirmer(&mut self, cx: &mut Context<Self>) {
        let code = chiffres(&self.courriel.code.read(cx).value());
        let Some(client) = self.etat.read(cx).client.clone() else {
            let suite = Ecran::Bienvenue(Etape::Couleur);
            if code.len() == CHIFFRES {
                self.etat.update(cx, |etat, cx| etat.aller(suite, cx));
            }
            return;
        };
        let Some(jeton) = self.courriel.jeton.clone().filter(|_| !self.courriel.envoi) else {
            return;
        };
        cx.notify();
        if code.len() != CHIFFRES {
            self.courriel.erreur = Some("Le code a six chiffres.".into());
            return;
        }
        (self.courriel.envoi, self.courriel.erreur) = (true, None);
        let adresse = preferences(cx).adresse;
        let reponse = client.confirmer_inscription(&adresse, ConfirmationCourriel { jeton, code });
        cx.spawn(async move |vue, cx| {
            let reponse = reponse.await;
            // Favorable, elle reste occupée : l'état du serveur mène au bonhomme.
            let Err(echec) = reponse else { return };
            let _ = vue.update(cx, |vue, cx| {
                (vue.courriel.envoi, vue.courriel.erreur) = (false, Some(echec.message.into()));
                cx.notify();
            });
        })
        .detach();
    }

    fn renvoyer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.etat.read(cx).client.clone();
        let (Some(client), Some(jeton)) = (client, self.courriel.jeton.clone()) else { return };
        if self.courriel.reste > 0 || self.courriel.envoi {
            return;
        }
        (self.courriel.erreur, self.courriel.renvoye) = (None, false);
        self.decompter(cx);
        let reponse = client.renvoyer_courriel(&preferences(cx).adresse, jeton);
        cx.spawn_in(window, async move |vue, cx| {
            let reponse = reponse.await;
            let _ = vue.update_in(cx, |vue, window, cx| {
                match reponse {
                    Ok(()) => {
                        vue.courriel.renvoye = true;
                        // L'ancien code ne marche plus.
                        vue.courriel.code.update(cx, |c, cx| c.set_value("", window, cx));
                    }
                    Err(echec) if echec.code == Some(CodeErreur::ConfirmationRefusee) => {
                        vue.recommencer(Some(echec.message.into()), window, cx);
                    }
                    Err(echec) => {
                        // Rien n'est parti : on peut réessayer tout de suite.
                        (vue.courriel.reste, vue.courriel.rebours) = (0, None);
                        vue.courriel.erreur = Some(echec.message.into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn courriel(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let (email, fin) = match preferences(cx).inscription {
            Some(i) if self.reel => (i.email, dates::heure(i.expire_le)),
            _ => (exemple::EMAIL.into(), "21:34".into()),
        };
        let vu = &self.courriel;
        let texte = if vu.envoi { "Vérification…" } else { "Confirmer" };
        let (envoi, reste) = (vu.envoi, vu.reste);
        let erreur = vu.erreur.clone();
        let renvoye = vu.renvoye;
        let secondaire =
            |texte: String| div().text_color(c.secondaire).child(SharedString::from(texte));
        let renvoi = match reste {
            0 => lien(
                "renvoyer",
                "Rien reçu ? Regarde aussi les indésirables.",
                "Renvoyer un code",
                cx.listener(|vue, _, window, cx| vue.renvoyer(window, cx)),
                cx,
            )
            .into_any_element(),
            n => div()
                .flex()
                .justify_center()
                .mt(e(4.5))
                .child(secondaire(format!(
                    "Rien reçu ? Regarde aussi les indésirables. Nouveau code dans {n} s"
                )))
                .into_any_element(),
        };
        let formulaire =
            div()
                .flex()
                .flex_col()
                .child(titre("Regarde tes e-mails"))
                .child(
                    secondaire(format!(
                        "Un code à six chiffres est parti vers {email}. Il marche jusqu'à {fin}."
                    ))
                    .mt(e(2.))
                    .mb(e(7.))
                    .taille(TEXTE_17),
                )
                .child(etiquette("Code reçu"))
                .child(champ_etat(&self.courriel.code, None, erreur.is_some(), window, cx))
                .children(erreur.map(|m| {
                    div().mt(e(1.5)).taille(jetons::TEXTE_SECONDAIRE).child(alerte(m, cx))
                }))
                .when(renvoye, |d| {
                    d.child(
                        secondaire("Un nouveau code est parti. L'ancien ne marche plus.".into())
                            .mt(e(1.5))
                            .taille(jetons::TEXTE_SECONDAIRE),
                    )
                })
                .child(
                    grand_bouton("confirmer", texte, Genre::Principal, BOUTON_HAUT, cx)
                        .mt(e(7.))
                        .taille(TEXTE_17)
                        .disabled(envoi)
                        .when(envoi, |b| b.opacity(0.45))
                        .child(texte)
                        .on_click(cx.listener(|vue, _, _, cx| vue.confirmer(cx))),
                )
                .child(renvoi)
                .child(lien(
                    "changer",
                    "Ce n'est pas la bonne adresse ?",
                    "Corriger",
                    cx.listener(|vue, _, window, cx| vue.recommencer(None, window, cx)),
                    cx,
                ));
        deux_colonnes(image!("bienvenue/hero.jpg", Jpeg), None, true, formulaire, cx)
    }
}

#[cfg(test)]
impl Courriel {
    pub(super) fn prete(&self) -> bool {
        self.jeton.is_some()
    }

    pub(super) fn refus(&self) -> Option<SharedString> {
        self.erreur.clone()
    }

    /// Comme au clavier : `set_value` ne prévient personne.
    pub(super) fn taper(&self, texte: &str, window: &mut Window, cx: &mut gpui_kit::App) {
        self.code.update(cx, |champ, cx| {
            champ.set_value(texte.to_string(), window, cx);
            cx.emit(InputEvent::Change);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_code_colle_se_nettoie() {
        assert_eq!(chiffres(" 123 456\n"), "123456");
        assert_eq!(chiffres("code : 12-34"), "1234");
        assert_eq!(chiffres("12345678"), "123456");
    }
}
