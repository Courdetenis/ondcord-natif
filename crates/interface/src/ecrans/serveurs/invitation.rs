//! Inviter des amis : code, durée, nombre d'utilisations.

use client_reseau::{Client, Echec};
use gpui_kit::{
    ClipboardItem, Context, Entity, FontWeight, SharedString, Subscription, Window, div,
    prelude::*, px,
};
use protocole::{CreationInvitation, EnvoiMessage, IdServeur, IdUtilisateur, Membre, Role};

use super::{
    exemple::{Invitation, donnees},
    operations::nouveau_code,
};
use crate::{
    branchement::attendre,
    composants::*,
    ecrans::discussion::cle,
    etat::Etat,
    jetons::{self, e},
    theme::couleurs,
};

const DUREES: [(&str, &str, Option<u64>); 4] = [
    ("30 min", "expire dans 30 minutes", Some(1800)),
    ("1 jour", "expire dans 1 jour", Some(86_400)),
    ("7 jours", "expire dans 7 jours", Some(604_800)),
    ("Jamais", "n'expire pas", None),
];
const UTILISATIONS: [(&str, Option<u32>); 3] =
    [("1", Some(1)), ("10", Some(10)), ("Sans limite", None)];

pub struct Inviter {
    etat: Entity<Etat>,
    serveur: IdServeur,
    modale: Entity<EtatModale>,
    code: SharedString,
    duree: usize,
    utilisations: usize,
    copie: bool,
    occupe: bool,
    erreur: Option<SharedString>,
    /// Amis qui ont reçu un code en message privé.
    invites: Vec<IdUtilisateur>,
    _abonnement: Subscription,
}

impl Inviter {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let modale = cx.new(|cx| EtatModale::new(cx));
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        let _abonnement = cx.observe(&modale, |vue: &mut Self, modale, cx| {
            if !modale.read(cx).est_ouverte() {
                vue.etat.update(cx, |etat, cx| etat.fermer(cx));
            }
        });
        let serveur = etat.read(cx).serveur;
        let mut vue = Self {
            etat,
            serveur,
            modale,
            code: SharedString::default(),
            duree: 2,
            utilisations: 1,
            copie: false,
            occupe: false,
            erreur: None,
            invites: Vec::new(),
            _abonnement,
        };
        vue.generer(cx);
        vue
    }

    fn generer(&mut self, cx: &mut Context<Self>) {
        let reel = self.etat.read(cx).client.is_some();
        self.code = if reel { SharedString::default() } else { nouveau_code().into() };
        self.copie = false;
        cx.notify();
    }

    /// Le code ne devient une invitation active qu'une fois copié : ouvrir la fenêtre ou
    /// changer un réglage n'en laisse pas traîner.
    fn copier(&mut self, cx: &mut Context<Self>) {
        if self.code.is_empty()
            && let Some(client) = self.etat.read(cx).client.clone()
        {
            if std::mem::replace(&mut self.occupe, true) {
                return;
            }
            self.erreur = None;
            let demande = client.creer_invitation(self.serveur, self.demande());
            let choix = (self.duree, self.utilisations);
            return attendre(demande, cx, move |vue, reponse, cx| {
                vue.occupe = false;
                match reponse {
                    Ok(i) if choix == (vue.duree, vue.utilisations) => {
                        vue.code = i.code.into();
                        vue.copier(cx);
                    }
                    // Un réglage a changé entre-temps : ce code ne lui correspond plus.
                    Ok(_) => {}
                    Err(erreur) => vue.erreur = Some(erreur),
                }
            });
        }
        cx.write_to_clipboard(ClipboardItem::new_string(self.code.to_string()));
        if self.etat.read(cx).client.is_some() {
            self.copie = true;
        } else if !self.copie {
            let par = self.etat.read(cx).moi;
            donnees(self.serveur, cx).invitations.push(Invitation {
                code: self.code.clone(),
                par,
                duree: DUREES[self.duree].1.into(),
                utilisations: UTILISATIONS[self.utilisations].1,
            });
            self.copie = true;
        }
        cx.notify();
    }

    fn demande(&self) -> CreationInvitation {
        CreationInvitation {
            utilisations: UTILISATIONS[self.utilisations].1,
            duree_s: DUREES[self.duree].2,
        }
    }

    /// Envoie un code à cet ami, en message privé.
    fn inviter(&mut self, id: IdUtilisateur, cx: &mut Context<Self>) {
        let etat = self.etat.read(cx);
        let Some(client) = etat.client.clone() else {
            let (serveur, role) = (self.serveur, Role::Membre);
            return self.etat.update(cx, |etat, cx| {
                etat.membres.push(Membre { serveur, utilisateur: id, role, arrive_le: 0 });
                cx.notify();
            });
        };
        let nom = etat.serveur(self.serveur).map(|s| s.nom.clone()).unwrap_or_default();
        let demande = CreationInvitation { utilisations: Some(1), ..self.demande() };
        self.invites.push(id);
        self.erreur = None;
        cx.notify();
        let envoi = envoyer_code(client, self.serveur, nom, demande, id);
        attendre(Box::pin(envoi), cx, move |vue, reponse, _| {
            if let Err(erreur) = reponse {
                vue.invites.retain(|i| *i != id);
                vue.erreur = Some(erreur);
            }
        });
    }

    fn ami(
        &self,
        id: IdUtilisateur,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (nom, avatar) =
            self.etat.update(cx, |etat, _| (etat.nom(id), etat.avatar(id, e(8.), false, window)));
        let membre = self.etat.read(cx).role(self.serveur, id).is_some();
        let invite = self.invites.contains(&id);
        let libelle = match (membre, invite) {
            (true, _) => "Membre",
            (_, true) => "Code envoyé",
            _ => "Inviter",
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(e(3.))
            .h(jetons::CHAMP)
            .px(px(2.))
            .child(Avatar::new(e(8.), avatar))
            .child(div().flex_1().min_w_0().truncate().child(nom))
            .child(
                Bouton::new(("inviter", id.0 as usize), libelle)
                    .desactive(membre || invite)
                    .on_click(cx.listener(move |vue, _, _, cx| vue.inviter(id, cx))),
            )
    }
}

async fn envoyer_code(
    client: Client,
    serveur: IdServeur,
    nom: String,
    demande: CreationInvitation,
    ami: IdUtilisateur,
) -> Result<(), Echec> {
    let conversation = client.conversation(ami).await?;
    let invitation = client.creer_invitation(serveur, demande).await?;
    let message = EnvoiMessage {
        cle: cle(),
        texte: format!("Rejoins {nom} avec ce code : {}", invitation.code),
        reponse_a: None,
        pieces_jointes: Vec::new(),
        gif: None,
        autocollant: None,
    };
    client.envoyer_message(conversation.salon, message).await?;
    Ok(())
}

impl Render for Inviter {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let nom =
            self.etat.read(cx).serveur(self.serveur).map(|s| s.nom.clone()).unwrap_or_default();
        let libelle = |texte: &'static str| {
            div().mt(e(5.)).mb(e(2.)).font_weight(FontWeight::SEMIBOLD).child(texte)
        };
        let amis = self.etat.read(cx).amis.clone();
        let lignes: Vec<_> = amis.iter().map(|id| self.ami(*id, window, cx)).collect();
        let fermer = self.modale.clone();
        let (vue_duree, vue_nombre) = (cx.entity(), cx.entity());
        let haut = window.viewport_size().height - e(10.);
        // Rien n'est créé tant que la personne ne demande pas le code.
        let a_creer = self.code.is_empty();
        let bouton = match (a_creer, self.copie) {
            (true, _) => "Créer et copier",
            (_, true) => "Copié",
            _ => "Copier",
        };
        let contenu = div()
            .id("inviter")
            .flex()
            .flex_col()
            .max_h(haut)
            .overflow_y_scroll()
            .p(e(6.))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(e(3.))
                    .child(
                        div()
                            .titre(jetons::TITRE_20)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(format!("Inviter dans {nom}")),
                    )
                    .child(BoutonIcone::new("fermer", "x", "Fermer").on_click(
                        move |_, window, cx| fermer.update(cx, |m, cx| m.fermer(window, cx)),
                    )),
            )
            .child(libelle("Code d'invitation"))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(e(3.))
                    .h(jetons::CHAMP + e(2.))
                    .pl(e(3.5))
                    .pr(e(1.5))
                    .rounded(jetons::RAYON_CONTROLE)
                    .bg(c.b3)
                    .child(div().flex_1().map(|d| match a_creer {
                        true => d.text_color(c.discret).child("Pas encore de code"),
                        false => d.titre(jetons::TITRE_20).child(self.code.clone()),
                    }))
                    .child(
                        Bouton::new("copier", bouton)
                            .principal()
                            .desactive(self.occupe)
                            .on_click(cx.listener(|vue, _, _, cx| vue.copier(cx))),
                    ),
            )
            .children(self.erreur.clone().map(|m| div().mt(e(2.)).text_color(c.erreur).child(m)))
            .child(libelle("Durée"))
            .child(Segmente::new("duree", DUREES.map(|d| d.0), self.duree).on_change(
                move |i, _, cx| {
                    vue_duree.update(cx, |vue, cx| {
                        vue.duree = i;
                        vue.generer(cx);
                    });
                },
            ))
            .child(libelle("Nombre d'utilisations"))
            .child(Segmente::new("nombre", UTILISATIONS.map(|u| u.0), self.utilisations).on_change(
                move |i, _, cx| {
                    vue_nombre.update(cx, |vue, cx| {
                        vue.utilisations = i;
                        vue.generer(cx);
                    });
                },
            ))
            .child(libelle("Tes amis"))
            .child(if lignes.is_empty() {
                div()
                    .text_color(c.discret)
                    .child("Pas encore d'amis. Envoie-leur le code.")
                    .into_any_element()
            } else {
                div()
                    .id("amis-invites")
                    .flex()
                    .flex_col()
                    .flex_none()
                    .max_h(jetons::CHAMP * 4.)
                    .overflow_y_scroll()
                    .children(lignes)
                    .into_any_element()
            });
        modale(&self.modale, "Inviter des amis", px(480.), contenu, cx)
    }
}
