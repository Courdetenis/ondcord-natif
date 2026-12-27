//! La page Amis : onglets, demandes, liste et profil de la personne choisie.

use gpui_kit::{
    Context, Entity, FocusHandle, FontWeight, SharedString, Window,
    base::{
        Button,
        input::{InputEvent, InputState},
    },
    div,
    prelude::*,
    px,
};
use protocole::{EtatRelation, IdUtilisateur, Presence};

use super::{
    colonne::Colonne,
    commun::{Ton, activite, appeler, avatar, bouton, ecrire_a, en_commun},
    exemple,
    profil::{Menu, panneau},
    relations::{Relations, accepter, annuler, debloquer, pseudo_demande, relations, retirer},
};
use crate::{
    branchement::attendre,
    composants::*,
    ecrans::discussion::annonce,
    etat::{Etat, Superposition},
    jetons::{self, e},
    theme::couleurs,
};

const ONGLETS: [&str; 4] = ["Tous", "En ligne", "En attente", "Bloqués"];
const TOUS: usize = 0;
const EN_LIGNE: usize = 1;
const DEMANDES: usize = 2;
const BLOQUES: usize = 3;

/// En dessous, le profil s'ouvre en carte au lieu du panneau.
pub(super) const LARGEUR_PROFIL: gpui_kit::Pixels = px(1180.);

pub struct Amis {
    etat: Entity<Etat>,
    relations: Entity<Relations>,
    colonne: Entity<Colonne>,
    menu: Entity<Menu>,
    pseudo: Entity<InputState>,
    /// Réponse au dernier envoi.
    reponse: Option<Result<String, String>>,
    envoi: bool,
    onglet: usize,
    focus: FocusHandle,
}

impl Amis {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let relations = relations(&etat, cx);
        let colonne = cx.new(|cx| Colonne::new(etat.clone(), cx));
        let premier = etat.read(cx).amis.first().copied().unwrap_or(etat.read(cx).moi);
        let menu = cx.new(|_| Menu::new(etat.clone(), premier));
        let pseudo = cx.new(|cx| InputState::new(window, cx).placeholder("Pseudo"));
        cx.observe(&etat, |_, _, cx| cx.notify()).detach();
        cx.observe(&relations, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&pseudo, |vue: &mut Self, _, ev: &InputEvent, cx| match ev {
            InputEvent::PressEnter { .. } => vue.envoyer(cx),
            InputEvent::Change => {
                // Le champ vidé après un envoi garde la confirmation affichée.
                if !vue.pseudo.read(cx).value().is_empty() && vue.reponse.take().is_some() {
                    cx.notify();
                }
            }
            _ => {}
        })
        .detach();
        let focus = cx.focus_handle();
        Self {
            etat,
            relations,
            colonne,
            menu,
            pseudo,
            reponse: None,
            envoi: false,
            onglet: TOUS,
            focus,
        }
    }

    fn envoyer(&mut self, cx: &mut Context<Self>) {
        let saisi = self.pseudo.read(cx).value();
        let etat = self.etat.clone();
        if let Some(client) = etat.read(cx).client.clone() {
            let pseudo = match pseudo_demande(&saisi) {
                _ if self.envoi => return,
                Ok(pseudo) => pseudo.to_string(),
                Err(erreur) => {
                    self.reponse = Some(Err(erreur));
                    return cx.notify();
                }
            };
            (self.envoi, self.reponse) = (true, None);
            cx.notify();
            return attendre(client.demander_ami(&pseudo), cx, move |vue, reponse, _| {
                vue.envoi = false;
                vue.reponse = Some(match reponse {
                    // La personne avait déjà demandé : c'est fait.
                    Ok(r) if r.etat == EtatRelation::Ami => Ok(format!("{pseudo} est ton ami.")),
                    Ok(_) => Ok(format!("Demande envoyée à {pseudo}.")),
                    Err(erreur) => Err(erreur.to_string()),
                });
            });
        }
        self.reponse = Some(self.relations.update(cx, |r, cx| {
            cx.notify();
            r.demander(&saisi, etat.read(cx))
        }));
        cx.notify();
    }

    fn titre(texte: impl Into<SharedString>, haut: f32, bas: f32) -> gpui_kit::Div {
        div().flex_none().mt(e(haut)).mb(e(bas)).titre(jetons::TITRE_16).child(texte.into())
    }

    fn ajout(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui_kit::Div {
        let c = couleurs(cx);
        let (erreur, succes) = match &self.reponse {
            Some(Err(erreur)) => (Some(SharedString::from(erreur.clone())), None),
            Some(Ok(message)) => (None, Some(message.clone())),
            None => (None, None),
        };
        // Sans envoi le champ garde sa valeur pour être corrigée.
        if succes.is_some() && !self.pseudo.read(cx).value().is_empty() {
            self.pseudo.update(cx, |champ, cx| champ.set_value("", window, cx));
        }
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(e(1.5))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(e(2.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Champ::new(&self.pseudo).icone("at").erreur(erreur)),
                    )
                    .child(
                        bouton("envoyer", "Envoyer une demande", Ton::Neutre, jetons::CHAMP, c)
                            .bg(c.b3)
                            .px(e(4.))
                            .disabled(self.envoi)
                            .when(self.envoi, |b| b.opacity(0.45))
                            .child("Envoyer une demande")
                            .on_click(cx.listener(|v, _, _, cx| v.envoyer(cx))),
                    ),
            )
            .children(succes.map(|message| {
                div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.succes).child(message)
            }))
    }

    /// Ligne d'une demande : avatar, texte, actions.
    fn demande(
        nom: SharedString,
        detail: SharedString,
        avatar: Avatar,
        actions: Vec<Bouton>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let c = couleurs(cx);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(e(4.))
            .h(e(17.))
            .border_b_1()
            .border_color(c.filet)
            .child(avatar)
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
            .child(div().flex().gap(e(2.)).children(actions))
    }

    fn recues(&self, window: &Window, cx: &mut Context<Self>) -> Vec<gpui_kit::Div> {
        let recues = self.relations.read(cx).recues.clone();
        recues
            .into_iter()
            .map(|qui| {
                let nom = self.etat.read(cx).nom(qui);
                let lu = self.etat.read(cx);
                let detail: SharedString = match lu.client {
                    None => exemple::RECUES
                        .iter()
                        .find(|(id, _)| *id == qui)
                        .map_or("", |(_, texte)| texte)
                        .into(),
                    // Un serveur en commun aide à reconnaître la personne.
                    Some(_) => en_commun(lu, qui)
                        .first()
                        .and_then(|id| lu.serveur(*id))
                        .map_or("Veut être ton ami".into(), |s| format!("Dans {}", s.nom).into()),
                };
                let avatar = avatar(&self.etat, qui, e(11.), None, window, cx);
                let (refus, accord) = (self.etat.clone(), self.etat.clone());
                let id = qui.0 as usize;
                let actions = vec![
                    Bouton::new(("refuser", id), "Refuser")
                        .on_click(move |_, _, cx| retirer(&refus, qui, false, cx)),
                    Bouton::new(("accepter", id), "Accepter")
                        .principal()
                        .on_click(move |_, _, cx| accepter(&accord, qui, cx)),
                ];
                Self::demande(nom, detail, avatar, actions, cx)
            })
            .collect()
    }

    fn demandes(&self, window: &Window, cx: &mut Context<Self>) -> Vec<gpui_kit::AnyElement> {
        let mut page = Vec::new();
        let recues = self.recues(window, cx);
        let envoyees = self.relations.read(cx).envoyees.clone();
        if recues.is_empty() && envoyees.is_empty() {
            page.push(vide(
                "user-plus",
                "Aucune demande",
                "Les demandes d'ami arriveront ici.",
                cx,
            ));
        }
        if !recues.is_empty() {
            page.push(
                Self::titre(compte(recues.len(), "demande reçue"), 0., 1.).into_any_element(),
            );
            page.extend(recues.into_iter().map(IntoElement::into_any_element));
        }
        if !envoyees.is_empty() {
            let haut = if page.is_empty() { 0. } else { 8. };
            page.push(
                Self::titre(compte(envoyees.len(), "demande envoyée"), haut, 1.).into_any_element(),
            );
            for (i, (qui, pseudo)) in envoyees.into_iter().enumerate() {
                let etat = self.etat.clone();
                let annuler = Bouton::new(("annuler", i), "Annuler")
                    .on_click(move |_, _, cx| annuler(&etat, i, cx));
                let avatar = match qui {
                    Some(qui) => avatar(&self.etat, qui, e(11.), None, window, cx),
                    None => Avatar::new(e(11.), None),
                };
                page.push(
                    Self::demande(pseudo, "En attente".into(), avatar, vec![annuler], cx)
                        .into_any_element(),
                );
            }
        }
        page
    }

    fn bloques(&self, window: &Window, cx: &mut Context<Self>) -> Vec<gpui_kit::AnyElement> {
        let bloques = self.relations.read(cx).bloques.clone();
        if bloques.is_empty() {
            return vec![vide(
                "prohibit",
                "Personne n'est bloqué",
                "Une personne bloquée ne peut plus t'écrire.",
                cx,
            )];
        }
        let mut page = Vec::new();
        page.push(Self::titre("Personnes bloquées", 0., 1.).into_any_element());
        for qui in bloques {
            let nom = self.etat.read(cx).nom(qui);
            let etat = self.etat.clone();
            let debloquer = Bouton::new(("debloquer", qui.0 as usize), "Débloquer")
                .on_click(move |_, _, cx| debloquer(&etat, qui, cx));
            let avatar = avatar(&self.etat, qui, e(11.), None, window, cx);
            page.push(
                Self::demande(nom, "Bloqué".into(), avatar, vec![debloquer], cx).into_any_element(),
            );
        }
        page
    }

    fn ami(
        &self,
        qui: IdUtilisateur,
        choisi: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let c = couleurs(cx);
        let nom = self.etat.read(cx).nom(qui);
        let detail = activite(self.etat.read(cx), qui);
        let fond = if choisi { c.b3 } else { c.b2 };
        let avatar = avatar(&self.etat, qui, e(10.), Some(fond), window, cx);
        let halo = c.halo(fond, c.accent);
        let (message, appel) = (self.etat.clone(), self.etat.clone());
        let id = qui.0 as usize;
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(e(1.))
            .h(e(15.))
            .mx(-e(3.))
            .pr(e(3.))
            .rounded(jetons::RAYON_SEGMENT)
            .map(|d| if choisi { d.bg(c.b3) } else { d.hover(|s| s.bg(c.b3.opacity(0.5))) })
            .child(
                Button::new(("ami", id))
                    .accessibility_label(format!("Voir le profil de {nom}"))
                    .selected(choisi)
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .justify_start()
                    .gap(e(4.))
                    .pl(e(3.))
                    .rounded(jetons::RAYON_SEGMENT)
                    .cursor_pointer()
                    .taille(jetons::TEXTE)
                    .focus_visible(|s| s.shadow(halo))
                    .child(avatar)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(nom.clone()),
                            )
                            .child(
                                div()
                                    .taille(jetons::TEXTE_SECONDAIRE)
                                    .text_color(c.secondaire)
                                    .truncate()
                                    .child(detail),
                            ),
                    )
                    .on_click(cx.listener(move |v, _, window, cx| {
                        v.menu.update(cx, |m, cx| {
                            m.definir(qui);
                            cx.notify();
                        });
                        if window.viewport_size().width < LARGEUR_PROFIL {
                            v.etat.update(cx, |e, cx| e.ouvrir(Superposition::Profil(qui), cx));
                        }
                        cx.notify();
                    })),
            )
            .child(
                BoutonIcone::new(("ecrire", id), "chat-circle", format!("Écrire à {nom}"))
                    .on_click(move |_, _, cx| ecrire_a(&message, qui, cx)),
            )
            .child(
                BoutonIcone::new(("appeler", id), "phone", format!("Appeler {nom}"))
                    .indisponible(self.etat.read(cx).client.is_some())
                    .on_click(move |_, _, cx| appeler(&appel, qui, cx)),
            )
    }
}

/// « 1 ami », « 5 amis », « 2 demandes reçues ».
fn compte(n: usize, mot: &str) -> String {
    let s = if n > 1 { "s" } else { "" };
    let mots: Vec<_> = mot.split(' ').map(|m| format!("{m}{s}")).collect();
    format!("{n} {}", mots.join(" "))
}

impl Render for Amis {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let amis = self.etat.read(cx).amis.clone();
        let montres: Vec<_> = amis
            .iter()
            .copied()
            .filter(|id| {
                self.onglet != EN_LIGNE
                    || self.etat.read(cx).utilisateur(*id).is_some_and(|u| {
                        !matches!(u.presence, Presence::HorsLigne | Presence::Invisible)
                    })
            })
            .collect();
        // La personne choisie disparaît avec l'onglet ou le retrait : la première la remplace.
        let choisi = Some(self.menu.read(cx).qui)
            .filter(|id| montres.contains(id))
            .or_else(|| montres.first().copied());
        if let Some(qui) = choisi {
            self.menu.update(cx, |m, _| m.definir(qui));
        }

        let mut page: Vec<gpui_kit::AnyElement> = Vec::new();
        match self.onglet {
            DEMANDES => page = self.demandes(window, cx),
            BLOQUES => page = self.bloques(window, cx),
            onglet => {
                if onglet == TOUS {
                    page.push(self.ajout(window, cx).into_any_element());
                    let recues = self.recues(window, cx);
                    if !recues.is_empty() {
                        page.push(
                            Self::titre(compte(recues.len(), "demande reçue"), 7., 1.)
                                .into_any_element(),
                        );
                        page.extend(recues.into_iter().map(IntoElement::into_any_element));
                    }
                }
                if montres.is_empty() {
                    let (titre, aide) = if amis.is_empty() {
                        ("Aucun ami pour l'instant", "Envoie une demande avec son pseudo.")
                    } else {
                        ("Personne en ligne", "Tes amis apparaîtront ici à leur arrivée.")
                    };
                    page.push(vide("users-three", titre, aide, cx));
                } else {
                    let haut = if onglet == TOUS { 8. } else { 0. };
                    let mot = if onglet == TOUS { "ami" } else { "ami en ligne" };
                    let titre = if onglet == TOUS {
                        compte(montres.len(), mot)
                    } else {
                        format!("En ligne, {}", montres.len())
                    };
                    page.push(Self::titre(titre, haut, 2.).into_any_element());
                    for qui in montres {
                        page.push(
                            self.ami(qui, choisi == Some(qui), window, cx).into_any_element(),
                        );
                    }
                }
            }
        }

        let large = window.viewport_size().width >= LARGEUR_PROFIL;
        let profil = choisi.filter(|_| large).map(|qui| {
            let etat = self.etat.clone();
            let ecrire = move |_: &mut Window, cx: &mut gpui_kit::App| ecrire_a(&etat, qui, cx);
            panneau(&self.etat, &self.menu, Box::new(ecrire), window, cx)
        });
        let vue = cx.entity();
        let attente = self.relations.read(cx).recues.len();
        let onglets = Segmente::new("onglets", ONGLETS, self.onglet)
            .onglets()
            .pastille(DEMANDES, attente)
            .on_change(move |i, _, cx| {
                vue.update(cx, |v, cx| {
                    (v.onglet, v.reponse) = (i, None);
                    cx.notify();
                });
            });
        let centre = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(c.b2)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(e(2.5))
                    .h(jetons::ENTETE)
                    .pl(e(6.))
                    .pr(e(3.))
                    .border_b_1()
                    .border_color(c.filet)
                    .child(icone_pleine("users", c.discret).size(e(5.)))
                    .child(div().titre(jetons::TITRE_20).child("Amis"))
                    .child(div().w(px(1.)).h(e(5.)).mx(e(2.)).bg(c.filet))
                    .child(onglets),
            )
            .child(
                div()
                    .id(("page", self.onglet))
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(e(6.))
                    .py(e(5.))
                    .children(page),
            );
        racine(cx)
            .track_focus(&self.focus)
            .flex()
            .size_full()
            .child(self.colonne.clone())
            .child(centre)
            .children(profil)
    }
}

/// Prend toute la place restante de la page.
fn vide(
    dessin: &'static str,
    titre: &'static str,
    aide: &'static str,
    cx: &gpui_kit::App,
) -> gpui_kit::AnyElement {
    annonce(dessin, titre, aide, cx).h_auto().flex_1().into_any_element()
}

#[cfg(test)]
mod tests {
    use super::compte;

    #[test]
    fn pluriels() {
        assert_eq!(compte(1, "demande reçue"), "1 demande reçue");
        assert_eq!(compte(2, "demande reçue"), "2 demandes reçues");
        assert_eq!(compte(5, "ami"), "5 amis");
    }
}
