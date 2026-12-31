//! Créer un serveur (maquette 08), ou en rejoindre un avec un code.

use gpui_kit::{
    Context, Div, Entity, FontWeight, SharedString, Subscription, Window,
    base::{
        Button,
        input::{InputEvent, InputState},
    },
    div, img,
    prelude::*,
    px,
};
use protocole::{Ambiance, ApercuInvitation, CreationServeur, IdUtilisateur, Membre, Role};

use super::{
    choix::{ImageChoisie, ambiances, champ_texte, image, images},
    exemple::apercu,
    invitation::PREFIXE_LIEN,
    operations::{ajouter_serveur, envoyer_image, nom_valide},
};
use crate::{
    branchement::attendre,
    composants::*,
    etat::{Ecran, Etat},
    jetons::{self, e},
    preferences::preferences,
    theme::{self, Mode, couleurs},
};

pub struct CreerServeur {
    etat: Entity<Etat>,
    modale: Entity<EtatModale>,
    rejoindre: bool,
    nom: Entity<InputState>,
    code: Entity<InputState>,
    image: ImageChoisie,
    ambiance: Ambiance,
    invites: Vec<IdUtilisateur>,
    erreur: Option<SharedString>,
    apercu: Option<ApercuInvitation>,
    occupe: bool,
    _abonnements: [Subscription; 3],
}

/// L'ambiance essayée change toute l'application le temps du choix.
fn essayer(ambiance: Ambiance, cx: &mut gpui_kit::App) {
    let mode = if ambiance == Ambiance::LaitFraise { Mode::Clair } else { Mode::Sombre };
    theme::choisir(theme::Theme::global(cx).ambiance(), mode, cx);
    theme::pour_serveur(Some(ambiance), cx);
}

impl CreerServeur {
    pub fn new(
        etat: Entity<Etat>,
        rejoindre: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let modale = cx.new(|cx| EtatModale::new(cx));
        let nom = champ_texte("Nom du serveur", window, cx);
        let code = champ_texte("Code d'invitation", window, cx);
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        let premier = if rejoindre { &code } else { &nom };
        window.focus(&gpui_kit::Focusable::focus_handle(premier, cx), cx);
        // En mode clair, rien ne change tant qu'aucune ambiance n'est choisie.
        let (avant, mode) = (theme::Theme::global(cx).ambiance(), theme::Theme::global(cx).mode());
        cx.on_release(move |vue: &mut Self, cx| {
            theme::choisir(avant, mode, cx);
            crate::application::accorder(&vue.etat, cx);
        })
        .detach();
        if !couleurs(cx).clair {
            essayer(Ambiance::Caramel, cx);
        }
        let _abonnements = [
            cx.observe(&modale, |vue, modale, cx| {
                if !modale.read(cx).est_ouverte() {
                    vue.etat.update(cx, |etat, cx| etat.fermer(cx));
                }
            }),
            cx.subscribe(&nom, |vue, _, evenement, cx| match evenement {
                InputEvent::PressEnter { .. } => vue.creer(cx),
                InputEvent::Change => {
                    vue.erreur = None;
                    cx.notify();
                }
                _ => cx.notify(),
            }),
            cx.subscribe(&code, |vue, _, evenement, cx| match evenement {
                InputEvent::PressEnter { .. } => vue.valider_code(cx),
                InputEvent::Change => {
                    (vue.erreur, vue.apercu) = (None, None);
                    cx.notify();
                }
                _ => cx.notify(),
            }),
        ];
        Self {
            etat,
            modale,
            rejoindre,
            nom,
            code,
            image: ImageChoisie::new(protocole::ImageServeur::Fromage),
            ambiance: Ambiance::Caramel,
            invites: Vec::new(),
            erreur: None,
            apercu: None,
            occupe: false,
            _abonnements,
        }
    }

    fn creer(&mut self, cx: &mut Context<Self>) {
        let nom = match nom_valide(&self.nom.read(cx).value()) {
            Ok(nom) => nom,
            Err(erreur) => {
                self.erreur = Some(erreur.into());
                return cx.notify();
            }
        };
        let (image, ambiance) = (self.image.image.clone(), self.ambiance);
        if let Some(client) = self.etat.read(cx).client.clone() {
            if std::mem::replace(&mut self.occupe, true) {
                return;
            }
            self.erreur = None;
            let (envoyee, inviter) = (self.image.envoyee.clone(), self.invites.clone());
            let demande = async move {
                let image = envoyer_image(&client, image, envoyee).await?;
                client.creer_serveur(CreationServeur { nom, image, ambiance, inviter }).await
            };
            cx.notify();
            return attendre(Box::pin(demande), cx, Self::arriver);
        }
        let salon = self.etat.update(cx, |etat, _| {
            let (serveur, salon) = ajouter_serveur(etat, nom, image, ambiance, Role::Proprietaire);
            etat.membres.extend(self.invites.iter().map(|id| Membre {
                serveur,
                utilisateur: *id,
                role: Role::Membre,
                arrive_le: 0,
            }));
            salon
        });
        self.etat.update(cx, |etat, cx| etat.aller(Ecran::Texte(salon), cx));
    }

    fn arriver(
        &mut self,
        reponse: Result<protocole::Serveur, SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.occupe = false;
        match reponse {
            Ok(serveur) => self.etat.update(cx, |etat, cx| etat.arriver(serveur, cx)),
            Err(erreur) => self.erreur = Some(erreur),
        }
    }

    /// Premier appui : l'aperçu de l'invitation. Second : on entre.
    fn suivre_code(&mut self, client: client_reseau::Client, cx: &mut Context<Self>) {
        let code = self.code_saisi(cx);
        if code.is_empty() || std::mem::replace(&mut self.occupe, true) {
            return;
        }
        self.erreur = None;
        cx.notify();
        if self.apercu.is_some() {
            return attendre(client.rejoindre(&code), cx, Self::arriver);
        }
        let demande = client.apercu_invitation(&preferences(cx).adresse, &code);
        attendre(demande, cx, move |vue, reponse, cx| {
            vue.occupe = false;
            // Le code a pu changer pendant l'attente.
            if vue.code_saisi(cx) == code {
                match reponse {
                    Ok(apercu) => vue.apercu = Some(apercu),
                    Err(erreur) => vue.erreur = Some(erreur),
                }
            }
        });
    }

    /// Le code seul, même si on a collé le lien entier.
    fn code_saisi(&self, cx: &Context<Self>) -> String {
        let saisi = self.code.read(cx).value();
        let saisi = saisi.trim();
        saisi.strip_prefix(PREFIXE_LIEN).unwrap_or(saisi).to_string()
    }

    fn valider_code(&mut self, cx: &mut Context<Self>) {
        if let Some(client) = self.etat.read(cx).client.clone() {
            return self.suivre_code(client, cx);
        }
        // Deuxième validation d'un aperçu : on rejoint.
        if let Some(a) = self.apercu.take() {
            let existant = self.etat.read(cx).serveurs.iter().find(|s| s.nom == a.serveur);
            if existant.is_some() {
                self.erreur = Some("Tu es déjà dans ce serveur.".into());
                return cx.notify();
            }
            let (_, salon) = self.etat.update(cx, |etat, _| {
                ajouter_serveur(etat, a.serveur, a.image, Ambiance::Caramel, Role::Membre)
            });
            self.etat.update(cx, |etat, cx| etat.aller(Ecran::Texte(salon), cx));
            return;
        }
        match apercu(&self.code_saisi(cx)) {
            Ok(a) => (self.apercu, self.erreur) = (Some(a), None),
            Err(refus) => self.erreur = Some(refus.message().into()),
        }
        cx.notify();
    }

    fn onglet(&self, texte: &'static str, rejoindre: bool, cx: &mut Context<Self>) -> Button {
        let c = couleurs(cx);
        let choisi = self.rejoindre == rejoindre;
        Button::new(texte)
            .accessibility_label(texte)
            .selected(choisi)
            .taille(jetons::TEXTE_SECONDAIRE)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if choisi { c.texte } else { c.discret })
            .px(e(2.))
            .py(e(1.))
            .rounded(jetons::RAYON_LIGNE)
            .cursor_pointer()
            .when(choisi, |b| b.bg(c.b3))
            .focus_visible(|s| s.shadow(c.focus()))
            .child(texte)
            .on_click(cx.listener(move |vue, _, window, cx| {
                (vue.rejoindre, vue.erreur) = (rejoindre, None);
                let champ = if rejoindre { &vue.code } else { &vue.nom };
                window.focus(&gpui_kit::Focusable::focus_handle(champ, cx), cx);
                cx.notify();
            }))
    }

    fn formulaire(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let libelle = |texte: &'static str, haut: f32, bas: f32| {
            div().flex_none().mt(e(haut)).mb(e(bas)).font_weight(FontWeight::SEMIBOLD).child(texte)
        };
        let amis = self.etat.read(cx).amis.clone();
        let mut lignes = Vec::new();
        for id in amis {
            let (nom, avatar) = self
                .etat
                .update(cx, |etat, cx| (etat.nom(id), etat.avatar(id, e(8.), false, window, cx)));
            let vue = cx.entity();
            lignes.push(
                Case::new(("ami", id.0 as usize), nom.clone(), self.invites.contains(&id))
                    .ligne(
                        div()
                            .flex()
                            .items_center()
                            .gap(e(3.))
                            .child(Avatar::new(e(8.), avatar))
                            .child(nom),
                    )
                    .on_change(move |coche, _, cx| {
                        vue.update(cx, |vue, cx| {
                            vue.invites.retain(|i| *i != id);
                            if coche {
                                vue.invites.push(id);
                            }
                            cx.notify();
                        });
                    }),
            );
        }
        let liste = if lignes.is_empty() {
            div()
                .flex_none()
                .text_color(couleurs(cx).discret)
                .child("Pas encore d'amis à inviter.")
                .into_any_element()
        } else {
            // Trois lignes, comme la maquette ; la suite défile.
            div()
                .id("amis")
                .flex()
                .flex_col()
                .min_h(jetons::CHAMP)
                .max_h(jetons::CHAMP * 3.)
                .overflow_y_scroll()
                .children(lignes.into_iter().map(|l| div().flex_none().child(l)))
                .into_any_element()
        };
        let erreur = self.erreur.clone().or_else(|| self.image.erreur.clone());
        div()
            .flex()
            .flex_col()
            .child(libelle("Nom", 6., 2.))
            .child(Champ::new(&self.nom).erreur(erreur))
            .child(libelle("Image", 6., 3.))
            .child(images(
                &self.image,
                |v: &mut Self, image, cx| {
                    v.image = image;
                    cx.notify();
                },
                cx,
            ))
            .child(libelle("Ambiance", 5., 2.5))
            .child(ambiances(
                self.ambiance,
                |v: &mut Self, ambiance, _, cx| {
                    v.ambiance = ambiance;
                    essayer(ambiance, cx);
                    cx.notify();
                },
                cx,
            ))
            .child(libelle("Inviter", 5., 1.))
            .child(liste)
    }

    fn saisie_code(&self, cx: &mut Context<Self>) -> Div {
        let c = couleurs(cx);
        div()
            .flex()
            .flex_col()
            .child(div().mt(e(6.)).mb(e(2.)).font_weight(FontWeight::SEMIBOLD).child("Code"))
            .child(Champ::new(&self.code).icone("key").erreur(self.erreur.clone()))
            .child(
                div()
                    .mt(e(2.))
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.discret)
                    .child("Un ami déjà membre te le donne depuis « Inviter »."),
            )
    }

    /// Le grand visuel de droite, et ce qu'on est en train de créer.
    fn visuel(&self, cx: &mut Context<Self>) -> Div {
        let c = couleurs(cx);
        let (image, titre, detail): (_, SharedString, String) = if self.rejoindre {
            match &self.apercu {
                Some(a) => (
                    ImageChoisie::new(a.image.clone()),
                    a.serveur.clone().into(),
                    format!(
                        "Invitation de {} : {} membres, {} en vocal",
                        a.par, a.membres, a.en_vocal
                    ),
                ),
                None => (
                    ImageChoisie::new(protocole::ImageServeur::Canape),
                    "Rejoins tes amis".into(),
                    "Le serveur s'affiche ici avant d'entrer".into(),
                ),
            }
        } else {
            let nom = self.nom.read(cx).value();
            let titre = if nom.trim().is_empty() { "Ton serveur".into() } else { nom };
            let membres = match self.invites.len() + 1 {
                1 => "Toi".to_string(),
                n => format!("{n} membres"),
            };
            (
                ImageChoisie {
                    image: self.image.image.clone(),
                    envoyee: self.image.envoyee.clone(),
                    erreur: None,
                },
                titre,
                format!("{membres}, un salon et un vocal pour commencer"),
            )
        };
        // Le fromage a son grand rendu ; les autres images restent à leur taille.
        let fromage = image.image == protocole::ImageServeur::Fromage;
        let texte = if fromage { c.sur_accent } else { c.texte };
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .justify_center()
            .w(px(400.))
            .h_full()
            .overflow_hidden()
            .rounded_r(jetons::RAYON_MODALE)
            .bg(c.b1)
            .child(if fromage {
                img(image!("fromage-grand"))
                    .absolute()
                    .top_0()
                    .left_0()
                    .w(px(400.))
                    .h(px(700.))
                    .rounded_r(jetons::RAYON_MODALE)
                    .into_any_element()
            } else {
                img(image.source(cx)).size(e(60.)).rounded(jetons::RAYON_MODALE).into_any_element()
            })
            .child(
                div()
                    .absolute()
                    .left(e(7.))
                    .right(e(7.))
                    .bottom(e(8.))
                    .text_color(texte)
                    .child(div().titre((jetons::TITRE_36.0, e(10.))).child(titre))
                    .child(div().mt(e(2.)).font_weight(FontWeight::MEDIUM).child(detail)),
            )
    }
}

impl Render for CreerServeur {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let haut = px(700.).min(window.viewport_size().height - e(10.));
        let largeur = px(960.).min(window.viewport_size().width - e(8.));
        let corps = if self.rejoindre { self.saisie_code(cx) } else { self.formulaire(window, cx) };
        let action = match (self.rejoindre, &self.apercu) {
            (false, _) => "Créer le serveur",
            (true, None) => "Voir l'invitation",
            (true, Some(_)) => "Rejoindre",
        };
        let fermer = self.modale.clone();
        let gauche = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .p(e(8.))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .child(div().titre(jetons::TITRE_28).child(if self.rejoindre {
                        "Rejoindre un serveur"
                    } else {
                        "Nouveau serveur"
                    }))
                    .when(!self.rejoindre, |d| d.child(self.onglet("J'ai un code", true, cx)))
                    .when(self.rejoindre, |d| d.child(self.onglet("Créer le mien", false, cx))),
            )
            .child(
                div()
                    .id("corps")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .m(-px(6.))
                    .overflow_y_scroll()
                    .child(
                        // La marge garde les anneaux de focus entiers.
                        corps.flex_none().p(px(6.)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .gap(e(2.))
                    .pt(e(3.))
                    .child(Bouton::new("annuler", "Annuler").grand().on_click(
                        move |_, window, cx| fermer.update(cx, |m, cx| m.fermer(window, cx)),
                    ))
                    .child(
                        Bouton::new("valider", action)
                            .principal()
                            .grand()
                            .desactive(self.occupe)
                            .on_click(cx.listener(|vue, _, _, cx| {
                                if vue.rejoindre { vue.valider_code(cx) } else { vue.creer(cx) }
                            })),
                    ),
            );
        let contenu = div().flex().w_full().h(haut).child(gauche).child(self.visuel(cx));
        modale(&self.modale, "Nouveau serveur", largeur, contenu, cx)
    }
}
