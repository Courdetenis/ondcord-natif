//! Inviter des amis : code, durée, nombre d'utilisations.

use std::{cell::Cell, rc::Rc};

use client_reseau::{Client, Echec};
use gpui_kit::{
    AnyElement, Bounds, ClipboardItem, Context, Entity, FontWeight, SharedString, Subscription,
    Window,
    base::{Button, input::InputState},
    canvas, div, point,
    prelude::*,
    px,
};
use protocole::{CreationInvitation, EnvoiMessage, IdServeur, IdUtilisateur, Membre, Role};

use super::{
    choix::champ_texte,
    exemple::{Invitation, donnees},
    operations::nouveau_code,
};
use crate::{
    branchement::attendre,
    composants::{
        menu::{self, Entree},
        *,
    },
    ecrans::discussion::cle,
    etat::Etat,
    jetons::{self, e},
    theme::couleurs,
};

const DUREES: [(&str, &str, Option<u64>); 4] = [
    ("Dans 30 minutes", "expire dans 30 minutes", Some(1800)),
    ("Dans 1 jour", "expire dans 1 jour", Some(86_400)),
    ("Dans 7 jours", "expire dans 7 jours", Some(604_800)),
    ("Jamais", "n'expire pas", None),
];
const UTILISATIONS: [(&str, Option<u32>); 3] =
    [("1 fois", Some(1)), ("10 fois", Some(10)), ("Sans limite", None)];
/// Ce qu'on copie ; « J'ai un code » accepte le lien entier.
pub(super) const PREFIXE_LIEN: &str = "ondcord://";

/// Une liste déroulante de la maquette 38.
#[derive(Clone, Copy)]
enum Liste {
    Duree,
    Nombre,
}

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
    recherche: Entity<InputState>,
    _abonnements: [Subscription; 2],
}

impl Inviter {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let modale = cx.new(|cx| EtatModale::new(cx));
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        let recherche = champ_texte("Chercher un ami", window, cx);
        let _abonnements = [
            cx.observe(&modale, |vue: &mut Self, modale, cx| {
                if !modale.read(cx).est_ouverte() {
                    vue.etat.update(cx, |etat, cx| etat.fermer(cx));
                }
            }),
            cx.observe(&recherche, |_, _, cx| cx.notify()),
        ];
        let serveur = etat.read(cx).serveur;
        let mut vue = Self {
            etat,
            serveur,
            modale,
            code: SharedString::default(),
            duree: 2,
            utilisations: 0,
            copie: false,
            occupe: false,
            erreur: None,
            invites: Vec::new(),
            recherche,
            _abonnements,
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
        let lien = format!("{PREFIXE_LIEN}{}", self.code);
        cx.write_to_clipboard(ClipboardItem::new_string(lien));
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

    fn ami(&self, id: IdUtilisateur, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let (nom, avatar) = self
            .etat
            .update(cx, |etat, cx| (etat.nom(id), etat.avatar(id, e(10.), false, window, cx)));
        let etat = self.etat.read(cx);
        // Ce qui le situe : un autre serveur en commun, sinon son activité.
        let commun = etat
            .membres
            .iter()
            .filter(|m| m.utilisateur == id && m.serveur != self.serveur)
            .find_map(|m| etat.serveur(m.serveur));
        let detail = commun
            .map(|s| format!("{} en commun", s.nom))
            .or_else(|| etat.utilisateur(id).and_then(|u| u.activite.clone()))
            .unwrap_or_default();
        let droite = if self.invites.contains(&id) {
            div()
                .flex()
                .items_center()
                .gap(e(2.))
                .pr(e(4.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(icone_pleine("check-circle", c.succes))
                .child("Envoyée")
                .into_any_element()
        } else {
            Bouton::new(("inviter", id.0 as usize), "Inviter")
                .on_click(cx.listener(move |vue, _, _, cx| vue.inviter(id, cx)))
                .into_any_element()
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(e(3.5))
            .h(e(14.))
            .child(Avatar::new(e(10.), avatar))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::SEMIBOLD).truncate().child(nom))
                    .child(
                        div()
                            .taille(jetons::TEXTE_SECONDAIRE)
                            .text_color(c.secondaire)
                            .truncate()
                            .child(detail),
                    ),
            )
            .child(droite)
            .into_any_element()
    }

    fn choisir(&mut self, liste: Liste, i: usize, cx: &mut Context<Self>) {
        match liste {
            Liste::Duree => self.duree = i,
            Liste::Nombre => self.utilisations = i,
        }
        self.generer(cx);
    }

    fn deroulante(&self, liste: Liste, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let (nom, choisi, choix): (_, _, Vec<&'static str>) = match liste {
            Liste::Duree => ("Expire", self.duree, DUREES.map(|d| d.0).to_vec()),
            Liste::Nombre => {
                ("Utilisations", self.utilisations, UTILISATIONS.map(|u| u.0).to_vec())
            }
        };
        let halo = c.halo(c.b2, c.texte);
        let vue = cx.entity();
        // La liste se déroule sous le champ, à sa largeur, à la souris comme au clavier.
        let place = Rc::new(Cell::new(Bounds::default()));
        let note = place.clone();
        div()
            .flex_1()
            .child(
                div()
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.secondaire)
                    .mb(e(1.))
                    .child(nom),
            )
            .child(
                Button::new(nom)
                    .accessibility_label(format!("{nom} : {}", choix[choisi]))
                    .relative()
                    .flex()
                    .justify_between()
                    .w_full()
                    .h(jetons::CHAMP)
                    .px(e(3.5))
                    .rounded(jetons::RAYON_CONTROLE)
                    .bg(c.b3)
                    .cursor_pointer()
                    .focus_visible(|s| s.shadow(halo))
                    .child(
                        canvas(move |b, _, _| note.set(b), |_, (), _, _| ())
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full(),
                    )
                    .child(choix[choisi])
                    .child(icone("caret-down", c.texte).size(e(4.)))
                    .on_click(move |_, window, cx| {
                        let lignes = choix.iter().enumerate().map(|(i, texte)| {
                            let vue = vue.clone();
                            Entree::action(*texte, move |_, cx| {
                                vue.update(cx, |v, cx| v.choisir(liste, i, cx));
                            })
                            .coche(i == choisi)
                        });
                        let lignes = lignes.collect();
                        let b = place.get();
                        let a = b.bottom_left() + point(px(0.), e(2.));
                        menu::ouvrir_large(a, b.size.width, lignes, window, cx);
                    }),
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
        let cherche = self.recherche.read(cx).value().to_lowercase();
        let etat = self.etat.read(cx);
        // Les membres n'ont pas à être invités.
        let amis: Vec<_> =
            etat.amis.iter().copied().filter(|id| etat.role(self.serveur, *id).is_none()).collect();
        let aucun = amis.is_empty();
        let trouves: Vec<_> =
            amis.into_iter().filter(|id| etat.nom(*id).to_lowercase().contains(&cherche)).collect();
        let vide = match (aucun, trouves.is_empty()) {
            (true, _) => Some("Tous tes amis sont déjà là. Envoie ce lien aux autres."),
            (_, true) => Some("Aucun ami à ce nom."),
            _ => None,
        };
        let lignes: Vec<_> = trouves.into_iter().map(|id| self.ami(id, window, cx)).collect();
        let fermer = self.modale.clone();
        let haut = window.viewport_size().height - e(10.);
        // Rien n'est créé tant que la personne ne demande pas le lien.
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
                    .mb(e(4.))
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
            .child(Champ::new(&self.recherche).icone("magnifying-glass"))
            .child(
                div()
                    .id("amis-invites")
                    .flex()
                    .flex_col()
                    .flex_none()
                    .mt(e(2.))
                    .max_h(e(42.))
                    .overflow_y_scroll()
                    .children(vide.map(|texte| div().py(e(3.)).text_color(c.discret).child(texte)))
                    .children(lignes),
            )
            .child(div().flex_none().h(px(1.)).my(e(3.)).bg(c.filet))
            .child(div().font_weight(FontWeight::SEMIBOLD).mb(e(2.)).child("Ou envoie ce lien"))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(e(2.))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .h(jetons::CHAMP)
                            .px(e(3.5))
                            .rounded(jetons::RAYON_CONTROLE)
                            .bg(c.b3)
                            .map(|d| match a_creer {
                                true => d.text_color(c.discret).child("Pas encore de lien"),
                                false => d.child(format!("{PREFIXE_LIEN}{}", self.code)),
                            }),
                    )
                    .child(
                        Bouton::new("copier", bouton)
                            .principal()
                            .grand()
                            .icone("copy")
                            .desactive(self.occupe)
                            .on_click(cx.listener(|vue, _, _, cx| vue.copier(cx))),
                    ),
            )
            .children(self.erreur.clone().map(|m| div().mt(e(2.)).text_color(c.erreur).child(m)))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(e(2.5))
                    .mt(e(4.))
                    .child(self.deroulante(Liste::Duree, cx))
                    .child(self.deroulante(Liste::Nombre, cx)),
            );
        modale(&self.modale, "Inviter des amis", px(540.), contenu, cx)
    }
}
