//! Création du compte (maquette 11).

use std::time::Duration;

use client_reseau::Client;
use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, FontWeight, SharedString, Subscription, Task,
    Window,
    base::input::{InputEvent, InputState},
    div, img,
    prelude::*,
};
use protocole::{
    ApercuInvitation, CodeErreur, Inscription, Secret,
    limites::{MOT_DE_PASSE_MIN, cle_pseudo, mot_de_passe_valide, pseudo_valide},
};

use super::{Bienvenue, InscriptionEnCours, Situation, choix, commun::*, exemple, version};
use crate::{
    composants::{Avatar, BoutonIcone, Typo, icone_pleine},
    etat::{Ecran, Etape, Etat, image_serveur},
    jetons::{self, e},
    preferences::{modifier, preferences},
    theme::couleurs,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pseudo {
    Vide,
    Verification,
    Libre,
    Pris,
    Invalide,
    /// Rien à redire ici, et le serveur n'a pas répondu.
    Inconnu,
}

pub(super) struct Compte {
    /// Adresse du serveur et code d'invitation, demandés seulement avec un vrai serveur.
    adresse: Entity<InputState>,
    code: Entity<InputState>,
    /// Le serveur envoie du courriel ; absent tant qu'il n'a pas répondu.
    par_courriel: Option<bool>,
    options: Option<Task<()>>,
    apercu: Option<Result<ApercuInvitation, SharedString>>,
    recherche: Option<Task<()>>,
    erreur: Option<SharedString>,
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
    /// Champ qui prend le clavier en arrivant.
    premier: Entity<InputState>,
    _abonnements: Vec<Subscription>,
}

impl Compte {
    pub(super) fn new(
        etat: &Entity<Etat>,
        window: &mut Window,
        cx: &mut Context<Bienvenue>,
    ) -> Self {
        let situation = choix(cx).situation;
        let reel = etat.read(cx).client.is_some();
        let (pseudo, email, secret) = match situation {
            _ if reel => ("", "", ""),
            Situation::Vide => ("", "", ""),
            Situation::PseudoPris => ("Zelie", exemple::EMAIL, "court"),
            _ => (exemple::PSEUDO, exemple::EMAIL, exemple::MOT_DE_PASSE),
        };
        let mut champ =
            |indication: &'static str, valeur: &str, masque: bool, cx: &mut Context<Bienvenue>| {
                cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(indication)
                        .default_value(valeur.to_string())
                        .masked(masque)
                })
            };
        let gardee = if reel {
            preferences(cx).inscription.unwrap_or_default()
        } else {
            InscriptionEnCours { pseudo: pseudo.into(), email: email.into(), ..Default::default() }
        };
        let connue = match gardee.adresse.is_empty() {
            true => preferences(cx).adresse,
            false => gardee.adresse,
        };
        let adresse = champ("Donnée par ton ami", &connue, false, cx);
        let code = champ("Donné par ton ami", &gardee.invitation, false, cx);
        let pseudo = champ("Ton pseudo", &gardee.pseudo, false, cx);
        let email = champ("Ton adresse e-mail", &gardee.email, false, cx);
        let mot_de_passe = champ("10 caractères au moins", secret, true, cx);
        let _abonnements = [&adresse, &code, &pseudo, &email, &mot_de_passe]
            .into_iter()
            .map(|champ| {
                cx.subscribe_in(champ, window, |vue, champ, ev: &InputEvent, window, cx| {
                    if matches!(ev, InputEvent::Change) && *champ != vue.compte.mot_de_passe {
                        vue.retenir(cx);
                    }
                    match ev {
                        InputEvent::PressEnter { .. } => vue.creer(window, cx),
                        InputEvent::Change if *champ == vue.compte.pseudo => vue.verifier(cx),
                        InputEvent::Change if *champ == vue.compte.adresse => {
                            vue.chercher_serveur(cx);
                        }
                        InputEvent::Change if *champ == vue.compte.code => {
                            vue.chercher_invitation(cx);
                        }
                        _ => cx.notify(),
                    }
                })
            })
            .collect();
        let etat_pseudo = juger(&pseudo.read(cx).value(), etat.read(cx));
        let essaye = situation == Situation::PseudoPris;
        Self {
            premier: match (reel, connue.is_empty()) {
                (false, _) => pseudo.clone(),
                (true, true) => adresse.clone(),
                (true, false) if pseudo.read(cx).value().is_empty() => code.clone(),
                (true, false) => mot_de_passe.clone(),
            },
            adresse,
            code,
            par_courriel: (situation == Situation::SansInvitation).then_some(true),
            options: None,
            apercu: None,
            recherche: None,
            erreur: None,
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
        window.focus(&self.premier.focus_handle(cx), cx);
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

/// « 8 membres, 4 en vocal en ce moment ».
fn foule(membres: u32, en_vocal: u32) -> String {
    let membres = format!("{membres} membre{}", if membres > 1 { "s" } else { "" });
    match en_vocal {
        0 => membres,
        n => format!("{membres}, {n} en vocal en ce moment"),
    }
}

/// Le serveur ne reçoit pas de code vide.
fn code_ou_rien(code: &str) -> Option<&str> {
    (!code.is_empty()).then_some(code)
}

/// Vide, ou quelque chose de part et d'autre d'un `@`.
fn email_accepte(email: &str) -> bool {
    email.is_empty() || email.split_once('@').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
}

impl Bienvenue {
    /// Garde les champs pour une réouverture. Jamais le mot de passe.
    fn retenir(&self, cx: &mut Context<Self>) {
        if !self.reel {
            return;
        }
        let (adresse, invitation) = self.invitation(cx);
        let pseudo = self.compte.pseudo.read(cx).value().to_string();
        let email = self.compte.email.read(cx).value().trim().to_string();
        modifier(cx, |p| {
            let gardee = p.inscription.get_or_insert_default();
            *gardee =
                InscriptionEnCours { adresse, invitation, pseudo, email, ..std::mem::take(gardee) };
        });
    }

    pub(super) fn dire_au_compte(&mut self, message: Option<SharedString>) {
        (self.compte.envoi, self.compte.erreur) = (false, message);
    }

    /// Demande au serveur s'il envoie du courriel, puis ce que vaut l'invitation.
    pub(super) fn chercher_serveur(&mut self, cx: &mut Context<Self>) {
        self.compte.par_courriel = None;
        self.chercher_invitation(cx);
        let Some(client) = self.etat.read(cx).client.clone() else { return };
        let (adresse, _) = self.invitation(cx);
        self.compte.options = (!adresse.is_empty()).then(|| {
            cx.spawn(async move |vue, cx| {
                cx.background_executor().timer(Duration::from_millis(400)).await;
                // Un échec se dit à l'envoi : pendant la frappe, l'adresse est souvent incomplète.
                let Ok(options) = client.options_inscription(&adresse).await else { return };
                let _ = vue.update(cx, |vue, cx| {
                    vue.compte.par_courriel = Some(options.courriel);
                    vue.verifier(cx);
                });
            })
        });
    }

    /// Montre qui invite dès que l'adresse et le code sont là.
    fn chercher_invitation(&mut self, cx: &mut Context<Self>) {
        (self.compte.apercu, self.compte.erreur) = (None, None);
        cx.notify();
        let Some(client) = self.etat.read(cx).client.clone() else { return };
        let (adresse, code) = self.invitation(cx);
        if adresse.is_empty() || code.is_empty() {
            self.compte.recherche = None;
            return;
        }
        // Remplacer la tâche abandonne la recherche précédente.
        self.compte.recherche = Some(cx.spawn(async move |vue, cx| {
            cx.background_executor().timer(Duration::from_millis(400)).await;
            let reponse = client.apercu_invitation(&adresse, &code).await;
            let _ = vue.update(cx, |vue, cx| {
                vue.compte.apercu = Some(reponse.map_err(|echec| echec.message.into()));
                if !vue.compte.pseudo.read(cx).value().is_empty() {
                    vue.verifier(cx);
                }
                cx.notify();
            });
        }));
    }

    fn invitation(&self, cx: &Context<Self>) -> (String, String) {
        let lu = |champ: &Entity<InputState>| champ.read(cx).value().trim().to_string();
        (lu(&self.compte.adresse), lu(&self.compte.code))
    }

    /// Demande au serveur si le pseudo est pris. Sans invitation valable, il ne répond pas.
    fn verifier_au_serveur(&mut self, client: Client, cx: &mut Context<Self>) {
        let pseudo = self.compte.pseudo.read(cx).value().to_string();
        let (adresse, code) = self.invitation(cx);
        self.compte.etat_pseudo = match juger(&pseudo, self.etat.read(cx)) {
            Pseudo::Libre
                if self.compte.par_courriel == Some(true)
                    || matches!(self.compte.apercu, Some(Ok(_))) =>
            {
                Pseudo::Verification
            }
            Pseudo::Libre => Pseudo::Inconnu,
            autre => autre,
        };
        cx.notify();
        self.compte.verification = (self.compte.etat_pseudo == Pseudo::Verification).then(|| {
            cx.spawn(async move |vue, cx| {
                cx.background_executor().timer(Duration::from_millis(300)).await;
                let reponse = client.pseudo_libre(&adresse, &pseudo, code_ou_rien(&code)).await;
                let _ = vue.update(cx, |vue, cx| {
                    vue.compte.etat_pseudo = match reponse {
                        Ok(r) if r.libre => Pseudo::Libre,
                        Ok(_) => Pseudo::Pris,
                        Err(_) => Pseudo::Inconnu,
                    };
                    cx.notify();
                });
            })
        });
    }

    /// L'envoi attend de savoir ce que ce serveur demande.
    fn demander_puis_inscrire(
        &mut self,
        client: Client,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (adresse, _) = self.invitation(cx);
        (self.compte.envoi, self.compte.erreur, self.compte.options) = (true, None, None);
        let reponse = client.options_inscription(&adresse);
        cx.spawn_in(window, async move |vue, cx| {
            let reponse = reponse.await;
            let _ = vue.update_in(cx, |vue, window, cx| {
                vue.compte.envoi = false;
                match reponse {
                    Ok(options) => {
                        vue.compte.par_courriel = Some(options.courriel);
                        vue.inscrire(client, window, cx);
                    }
                    Err(echec) => vue.compte.erreur = Some(echec.message.into()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn inscrire(&mut self, client: Client, window: &mut Window, cx: &mut Context<Self>) {
        let pseudo = self.compte.pseudo.read(cx).value().to_string();
        let juge = juger(&pseudo, self.etat.read(cx));
        if juge != Pseudo::Libre {
            self.compte.etat_pseudo = juge;
        }
        cx.notify();
        let secret = self.compte.mot_de_passe.read(cx).value().to_string();
        let email = self.compte.email.read(cx).value().trim().to_string();
        let (adresse, code) = self.invitation(cx);
        if juge != Pseudo::Libre || !mot_de_passe_valide(&secret) || !email_accepte(&email) {
            return;
        }
        if adresse.is_empty() {
            self.compte.erreur = Some("Remplis l'adresse du serveur.".into());
            return;
        }
        let Some(par_courriel) = self.compte.par_courriel else {
            return self.demander_puis_inscrire(client, window, cx);
        };
        if par_courriel && email.is_empty() {
            return;
        }
        if !par_courriel && code.is_empty() {
            self.compte.erreur =
                Some("Ce serveur demande un code d'invitation. Demande le tien à un ami.".into());
            return;
        }
        (self.compte.envoi, self.compte.erreur) = (true, None);
        self.etat.update(cx, |etat, _| etat.avis = None);
        let demande = Inscription {
            invitation: (!code.is_empty()).then_some(code),
            pseudo,
            mot_de_passe: Secret(secret),
            email: (!email.is_empty()).then_some(email),
        };
        let reponse = client.inscription(&adresse, demande);
        cx.spawn_in(window, async move |vue, cx| {
            let reponse = reponse.await;
            if let Ok(attendue) = &reponse {
                let fin = attendue.as_ref().map_or(0, |a| a.expire_le);
                let _ = cx.update(|_, cx| {
                    modifier(cx, |p| {
                        p.adresse = adresse;
                        p.inscription.get_or_insert_default().expire_le = fin;
                    });
                });
            }
            // La vue a disparu si l'état est arrivé avant la réponse.
            let _ = vue.update_in(cx, |vue, window, cx| {
                match reponse {
                    // Reste occupé : l'état du serveur mène au bonhomme.
                    Ok(attendue) => {
                        vue.compte
                            .mot_de_passe
                            .update(cx, |champ, cx| champ.set_value("", window, cx));
                        if let Some(attendue) = attendue {
                            (vue.compte.envoi, vue.compte.essaye) = (false, false);
                            vue.attendre_courriel(attendue.jeton, window, cx);
                        }
                    }
                    Err(echec) => {
                        vue.compte.envoi = false;
                        version::noter(&vue.etat, echec.code, cx);
                        match echec.code {
                            Some(CodeErreur::PseudoPris) => vue.compte.etat_pseudo = Pseudo::Pris,
                            Some(CodeErreur::InvitationInvalide) => {
                                vue.compte.apercu = Some(Err(echec.message.into()));
                            }
                            _ => vue.compte.erreur = Some(echec.message.into()),
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Attend une courte pause dans la frappe, comme le fera la demande au serveur.
    fn verifier(&mut self, cx: &mut Context<Self>) {
        if let Some(client) = self.etat.read(cx).client.clone() {
            return self.verifier_au_serveur(client, cx);
        }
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

    pub(super) fn creer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.compte.envoi {
            return;
        }
        self.compte.essaye = true;
        if let Some(client) = self.etat.read(cx).client.clone() {
            return self.inscrire(client, window, cx);
        }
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
        let reel = self.reel;
        let hote = match &self.compte.apercu {
            _ if !reel && choix(cx).situation == Situation::SansInvitation => None,
            _ if !reel => Some((
                self.etat.update(cx, |etat, cx| {
                    etat.avatar(crate::exemple::ZELIE, e(11.), false, window, cx)
                }),
                SharedString::from(exemple::INVITATION.0),
                SharedString::from(exemple::INVITATION.1),
                image!("serveurs/obj-couch.png"),
            )),
            Some(Ok(a)) => {
                let bonhomme = a.bonhomme;
                Some((
                    self.etat.update(cx, |etat, cx| {
                        etat.avatar_de(&bonhomme, e(11.), false, window, cx)
                    }),
                    format!("{} t'invite dans {}", a.par, a.serveur).into(),
                    foule(a.membres, a.en_vocal).into(),
                    image_serveur(&a.image, cx),
                ))
            }
            _ => None,
        };
        let refusee = self.compte.apercu.as_ref().and_then(|a| a.as_ref().err()).cloned();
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
            Pseudo::Vide | Pseudo::Inconnu => None,
            Pseudo::Verification => Some(discret("Vérification…").into_any_element()),
            Pseudo::Libre => Some(verdict("check-circle", c.succes, "Libre")),
            Pseudo::Pris => Some(verdict("warning-circle", c.erreur, "Déjà pris")),
            Pseudo::Invalide => Some(verdict("warning-circle", c.erreur, "Invalide")),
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
        let par_courriel = self.compte.par_courriel == Some(true);
        let email = self.compte.email.read(cx).value();
        let erreur_email = match (par_courriel, email.is_empty()) {
            _ if !essaye => None,
            (true, true) => Some("Ton adresse est demandée : tu y recevras un code."),
            _ => (!email_accepte(&email)).then_some("Adresse incomplète. Corrige-la."),
        };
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

        let invitation = hote.map(|(avatar, qui, detail, image)| {
            div()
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
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(qui))
                        .child(
                            div()
                                .taille(jetons::TEXTE_SECONDAIRE)
                                .text_color(c.secondaire)
                                .child(detail),
                        ),
                )
                .child(img(image).size(e(11.)).rounded(jetons::RAYON_CONTROLE))
        });
        let sans_code = choix(cx).situation == Situation::SansInvitation;
        let acces = (reel || sans_code).then(|| {
            let faux = refusee.is_some();
            div()
                .flex()
                .items_end()
                .gap(e(4.))
                .mb(e(5.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(etiquette("Adresse du serveur"))
                        .child(champ_etat(&self.compte.adresse, None, faux, window, cx)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(etiquette(match par_courriel {
                            true => "Code d'invitation (facultatif)",
                            false => "Code d'invitation",
                        }))
                        .child(champ_etat(&self.compte.code, None, faux, window, cx)),
                )
        });

        let sous = |message: Option<SharedString>, cx: &Context<Self>| {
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
            .children(acces)
            .children(refusee.map(|m| div().mb(e(5.)).child(alerte(m, cx))))
            .children(invitation)
            .child(etiquette("Pseudo"))
            .child(champ_etat(&self.compte.pseudo, suffixe, erreur_pseudo.is_some(), window, cx))
            .children(sous(erreur_pseudo.map(Into::into), cx))
            .child(
                etiquette(match reel && !par_courriel {
                    true => "E-mail (facultatif)",
                    false => "E-mail",
                })
                .mt(e(5.)),
            )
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
            .children(self.compte.erreur.clone().map(|m| div().mt(e(4.)).child(alerte(m, cx))))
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
        deux_colonnes(image!("bienvenue/hero.jpg", Jpeg), None, true, formulaire, cx)
    }
}

#[cfg(test)]
impl Compte {
    pub(super) fn remplir(
        &self,
        pseudo: &str,
        email: &str,
        secret: &str,
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) {
        for (champ, texte) in
            [(&self.pseudo, pseudo), (&self.email, email), (&self.mot_de_passe, secret)]
        {
            champ.update(cx, |champ, cx| {
                champ.set_value(texte.to_string(), window, cx);
                cx.emit(InputEvent::Change);
            });
        }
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
