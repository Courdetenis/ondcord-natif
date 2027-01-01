//! Salon texte (maquette 01).

mod emojis;
mod exemple;
mod fil;
mod gifs;
mod klipy;
mod panneaux;
mod rangee;
mod reactions;
mod recherche;
mod selecteur;

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    time::{Duration, Instant},
};

use crate::composants::mouvement;
use client_reseau::{Liaison, Reponse};
use gpui_kit::{
    App, AppContext as _, ClipboardEntry, Context, Entity, EntityId, ExternalPaths, FocusHandle,
    Focusable as _, Global, ListAlignment, ListOffset, ListScrollEvent, ListState,
    PathPromptOptions, ScrollHandle, SharedString, Task, Window,
    base::{
        Button,
        input::{Enter, InputEvent, InputState, Paste},
    },
    div, list,
    prelude::*,
    px,
};
use protocole::{
    Cible, IdMessage, IdSalon, IdUtilisateur, MessageClient, NiveauNotification, Presence, Role,
    Utilisateur,
    limites::{MESSAGE_MAX, cle_pseudo},
};

use self::{
    fil::{Charge, Envoi, Genre, Joint},
    panneaux::{Droite, Fenetre, Panneau},
};
pub(crate) use self::{
    fil::{Depot, Piece, cle, extrait},
    panneaux::{actions, annonce},
};
use crate::{
    branchement::{agir, attendre, marquer_lu},
    composants::*,
    ecrans::{
        Scene,
        serveurs::{lire_autocollant, nom_autocollant},
    },
    etat::{Ecran, Etat, Superposition},
    exemple::GENERAL,
    jetons::{self, e},
    theme::couleurs,
};
#[cfg(test)]
pub(crate) use klipy::FauxKlipy;

/// Change le niveau de notification sans toucher au reste du réglage.
fn regler(etat: &Entity<Etat>, cible: Cible, niveau: Option<NiveauNotification>, cx: &mut App) {
    let mut reglage = etat.read(cx).reglage(cible);
    reglage.niveau = niveau;
    match etat.read(cx).client.clone() {
        Some(client) => agir(etat, client.regler_notifications(reglage), cx, |_, (), _| {}),
        None => etat.update(cx, |etat, cx| {
            etat.reglages.retain(|r| r.cible != cible);
            etat.reglages.push(reglage);
            cx.notify();
        }),
    }
}

/// Délais qui imitent le serveur.
const ENVOI: Duration = Duration::from_millis(600);
const LECTURE: Duration = Duration::from_millis(900);
/// « Untel écrit » part au plus toutes les trois secondes.
const SIGNAL: Duration = Duration::from_secs(3);
/// Pause dans la frappe avant de chercher.
const RECHERCHE: Duration = Duration::from_millis(300);
/// En dessous, le panneau de droite ne s'ouvre que sur demande.
const LARGEUR_AVEC_MEMBRES: f32 = 1200.;

pub struct Discussion {
    etat: Entity<Etat>,
    salon: IdSalon,
    nom: SharedString,
    depot: Entity<Depot>,
    pub(crate) saisie: Entity<Saisie>,
    liste: ListState,
    /// Ce que la liste connaît, pour ne lui signaler que les changements.
    ids: Vec<i64>,
    /// Dernier message ajouté en bas, quand, et le nom de son mouvement : lui seul en a un.
    arrivee: Option<(i64, Instant, i64)>,
    survole: Option<i64>,
    focus: HashMap<i64, FocusHandle>,
    panneau: Option<Panneau>,
    gifs: gifs::Gifs,
    /// `None` : les membres si la fenêtre est assez large.
    droite: Option<Droite>,
    /// Message que vise le sélecteur d'émojis.
    reagir: Option<i64>,
    /// Recherche du sélecteur, émoji survolé et défilement.
    filtre: Entity<InputState>,
    vise: Option<&'static emojis::Emoji>,
    defile: ScrollHandle,
    /// Messages dont le texte caché est montré.
    reveles: HashSet<i64>,
    /// Non lus à l'ouverture, puis le premier d'entre eux une fois chargé.
    nouveaux: Option<u32>,
    premier_nouveau: Option<i64>,
    reponse: Option<i64>,
    edition: Option<i64>,
    surligne: Option<i64>,
    enregistres: Vec<(i64, usize)>,
    erreur: Option<SharedString>,
    modale: Entity<EtatModale>,
    fenetre: Option<Fenetre>,
    recherche: Entity<InputState>,
    /// Réponse du serveur à la recherche, et la demande en cours.
    trouves: Vec<(IdSalon, fil::Message)>,
    /// Résultats du plus ancien au plus récent.
    anciens: bool,
    cherche: Option<Task<()>>,
    /// Message à montrer dès qu'il sera chargé.
    cible: Option<i64>,
    /// Dernier « écrit » envoyé.
    signale: Option<Instant>,
    /// Conversation privée : l'écran autour a son en-tête et son profil.
    privee: bool,
    /// Dans un panneau latéral : ni en-tête ni colonne de droite.
    etroit: bool,
}

/// Largeur du panneau de discussion d'un salon vocal.
pub const LARGEUR_PANNEAU: f32 = 352.;

/// La discussion d'un salon, texte ou vocal, pour un panneau de [`LARGEUR_PANNEAU`] points.
/// La vue se garde d'une image à l'autre : en créer une par salon, pas à chaque rendu.
pub fn panneau_de_salon(
    etat: &Entity<Etat>,
    salon: IdSalon,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Discussion> {
    let etat = etat.clone();
    cx.new(|cx| {
        let mut vue = Discussion::new(etat, salon, window, cx);
        vue.etroit = true;
        vue
    })
}

/// La scène photographiée du panneau : l'écran texte de cet état s'affiche en étroit.
struct Demonstration {
    etat: EntityId,
    etroit: bool,
    /// Déjà dans le champ.
    ecrit: &'static str,
}

impl Global for Demonstration {}

impl Discussion {
    pub fn new(
        etat: Entity<Etat>,
        salon: IdSalon,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let nom: SharedString =
            etat.read(cx).salon(salon).map(|s| s.nom.clone()).unwrap_or_default().into();
        let indication = format!("Écrire dans {nom}");
        Self::ouvrir(etat, salon, nom, indication, false, window, cx)
    }

    pub(crate) fn privee(
        etat: Entity<Etat>,
        salon: IdSalon,
        avec: IdUtilisateur,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let nom = etat.read(cx).nom(avec);
        let indication = format!("Écrire à {nom}");
        Self::ouvrir(etat, salon, nom, indication, true, window, cx)
    }

    fn ouvrir(
        etat: Entity<Etat>,
        salon: IdSalon,
        nom: SharedString,
        indication: String,
        privee: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let id_etat = etat.entity_id();
        let depot = Depot::de(&etat, cx);
        depot.update(cx, |d, _| d.fil_ouvert());
        let reel = etat.read(cx).client.is_some();
        let saisie = cx.new(|cx| Saisie::new(indication, window, cx));
        let brouillon = depot.update(cx, |d, _| d.fil(salon).brouillon.clone());
        let faible = cx.weak_entity();
        saisie.update(cx, |s, cx| {
            s.au_dessus(move |window, cx| {
                faible.update(cx, |vue, cx| vue.dans_cadre(window, cx)).unwrap_or_default()
            });
            if !brouillon.is_empty() {
                s.definir_texte(&brouillon, window, cx);
            }
            if !reel {
                s.ecrivent(exemple::ecrivent(salon), cx);
            }
        });
        let recherche = cx.new(|cx| InputState::new(window, cx).placeholder("Chercher un mot"));
        let modale = cx.new(|cx| EtatModale::new(cx));
        let filtre = cx.new(|cx| InputState::new(window, cx).placeholder("Chercher"));
        cx.subscribe_in(&filtre, window, |vue, champ, evenement, window, cx| match evenement {
            InputEvent::Change => {
                vue.defile.scroll_to_top_of_item(0);
                cx.notify();
            }
            // Entrée prend le premier émoji trouvé.
            InputEvent::PressEnter { shift, .. } if vue.panneau == Some(Panneau::Emoji) => {
                let mot = champ.read(cx).value();
                if let Some(emoji) = emojis::chercher(&mot).first() {
                    vue.choisir_emoji(emoji.car, *shift, window, cx);
                }
            }
            _ => {}
        })
        .detach();
        // Relevés avant que l'ouverture ne les marque lus.
        let nouveaux = Some(etat.read(cx).non_lus(salon)).filter(|n| *n > 0);
        let gifs = gifs::Gifs::new(window, cx);
        cx.observe(&etat, |vue, _, cx| {
            vue.accorder_membres(cx);
            vue.accorder_liaison(cx);
            cx.notify();
        })
        .detach();
        cx.observe(&depot, |vue, _, cx| {
            vue.accorder(cx);
            cx.notify();
        })
        .detach();
        cx.observe(&modale, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&recherche, |vue, _, evenement, cx| match evenement {
            InputEvent::Change => {
                vue.chercher(cx);
                cx.notify();
            }
            InputEvent::PressEnter { .. } => vue.retenir_recherche(cx),
            _ => {}
        })
        .detach();
        cx.subscribe_in(&saisie, window, |vue, _, evenement, window, cx| {
            vue.sur_saisie(evenement, window, cx);
        })
        .detach();
        // Le texte en cours attend qu'on revienne dans le salon.
        cx.on_release(|vue, cx| {
            let texte = vue.saisie.read(cx).texte(cx).to_string();
            let (salon, edition) = (vue.salon, vue.edition);
            vue.depot.update(cx, |d, cx| {
                d.fil_ferme(cx);
                if edition.is_none() {
                    d.fil(salon).brouillon = texte;
                }
            });
        })
        .detach();

        let liste = ListState::new(0, ListAlignment::Bottom, px(400.));
        let faible = cx.weak_entity();
        liste.set_scroll_handler(move |ev: &ListScrollEvent, _, cx| {
            if ev.visible_range.start < 5 {
                let _ = faible.update(cx, |vue, cx| vue.remonter(cx));
            }
        });
        let mut vue = Self {
            etat,
            salon,
            nom,
            depot,
            saisie,
            liste,
            ids: Vec::new(),
            arrivee: None,
            survole: None,
            focus: HashMap::new(),
            panneau: None,
            gifs,
            droite: None,
            reagir: None,
            filtre,
            vise: None,
            defile: ScrollHandle::new(),
            reveles: HashSet::new(),
            nouveaux,
            premier_nouveau: None,
            reponse: None,
            edition: None,
            surligne: None,
            enregistres: Vec::new(),
            erreur: None,
            modale,
            fenetre: None,
            recherche,
            trouves: Vec::new(),
            anciens: false,
            cherche: None,
            cible: None,
            signale: None,
            privee,
            etroit: false,
        };
        let demonstration = cx.try_global::<Demonstration>().filter(|d| d.etat == id_etat);
        if let Some(&Demonstration { etroit, ecrit, .. }) = demonstration {
            vue.etroit = etroit;
            vue.saisie.update(cx, |s, cx| s.inserer(ecrit, window, cx));
            // La maquette 43 : un message écrit pendant la coupure.
            if ecrit.is_empty() {
                let id_moi = vue.etat.read(cx).moi;
                let mut message = fil::Message::new(
                    99,
                    id_moi,
                    "Aujourd'hui",
                    "21:06",
                    "2 min, je branche le volant",
                );
                (message.envoi, message.sans_reseau) = (fil::Envoi::Echec, true);
                vue.depot.update(cx, |d, _| d.fil(salon).messages.push(message));
            }
            // La maquette 25 : une réponse et deux pièces, prises dans le dépôt.
            if ecrit.len() > 1 {
                vue.reponse = Some(3);
                vue.joindre(&["assets/exemples/course.png", "Cargo.toml"].map(PathBuf::from), cx);
            }
        }
        // Un résultat de recherche d'un autre salon.
        vue.cible = vue.depot.update(cx, |d, _| d.cible.take_if(|c| c.0 == salon).map(|c| c.1));
        vue.accorder(cx);
        vue.accorder_membres(cx);
        vue.accorder_liaison(cx);
        if !reel && vue.charge(cx) == Charge::EnCours {
            vue.lire(cx);
        }
        vue
    }

    fn charge(&self, cx: &Context<Self>) -> Charge {
        self.depot.read(cx).fils.get(&self.salon).map_or(Charge::Pret, |f| f.charge)
    }

    /// Suit le dépôt : relit s'il le faut, puis met à jour la liste.
    fn accorder(&mut self, cx: &mut Context<Self>) {
        if self.etat.read(cx).client.is_some() {
            let (salon, moi) = (self.salon, self.etat.read(cx).moi);
            self.depot.update(cx, |d, cx| d.preparer(salon, moi, cx));
            self.accorder_epingles(cx);
            let noms = {
                let etat = self.etat.read(cx);
                self.depot.read(cx).ecrivent(salon).map(|qui| etat.nom(qui)).collect()
            };
            self.saisie.update(cx, |s, cx| s.ecrivent(noms, cx));
            marquer_lu(&self.etat, cx);
        }
        self.accorder_liste(cx);
        if let Some(cible) = self.cible {
            self.aller_au_message(cible, cx);
        }
    }

    fn remonter(&mut self, cx: &mut Context<Self>) {
        let (salon, moi) = (self.salon, self.etat.read(cx).moi);
        self.depot.update(cx, |d, cx| d.remonter(salon, moi, cx));
    }

    /// Lance une action ; l'échec se montre au-dessus du champ, l'effet revient par un événement.
    fn demander(&mut self, demande: Reponse<()>, cx: &mut Context<Self>) {
        attendre(demande, cx, |vue, reponse, _| vue.erreur = reponse.err());
    }

    /// Les personnes qui voient ce salon.
    fn membres_du_salon<'a>(&self, etat: &'a Etat) -> Vec<&'a Utilisateur> {
        let salon = etat.salon(self.salon);
        etat.utilisateurs
            .iter()
            .filter(|u| {
                if self.privee {
                    return u.id == etat.moi || etat.conversation(u.id) == Some(self.salon);
                }
                let serveur = salon.map_or(etat.serveur, |s| s.serveur);
                // Sans serveur, les exemples montrent tout le monde.
                let role = etat.role(serveur, u.id);
                let membre = etat.client.is_none() || role.is_some();
                let reserve = salon.and_then(|s| s.reserve_a.as_ref());
                membre
                    && reserve
                        .is_none_or(|r| r.contains(&u.id) || role >= Some(Role::Administrateur))
            })
            .collect()
    }

    /// Tient à jour la liste de « @ ».
    fn accorder_liaison(&mut self, cx: &mut Context<Self>) {
        let coupe = self.etat.read(cx).liaison == Some(Liaison::Reconnexion);
        self.saisie.update(cx, |s, cx| s.coupe(coupe, cx));
    }

    fn accorder_membres(&mut self, cx: &mut Context<Self>) {
        let membres = self
            .membres_du_salon(self.etat.read(cx))
            .into_iter()
            .map(|u| Mentionnable {
                id: u.id,
                nom: u.pseudo.clone().into(),
                en_ligne: !matches!(u.presence, Presence::Invisible | Presence::HorsLigne),
            })
            .collect();
        let etat = self.etat.clone();
        self.saisie.update(cx, |s, cx| {
            let portrait = move |id, window: &mut Window, cx: &mut App| {
                etat.update(cx, |etat, cx| etat.avatar(id, e(7.), false, window, cx))
            };
            s.mentions(membres, portrait, cx);
        });
    }

    /// `@zoé` devient la mention du compte, si la personne peut lire ce salon.
    fn avec_mentions(&self, texte: &str, cx: &Context<Self>) -> String {
        let ici: Vec<_> = self
            .membres_du_salon(self.etat.read(cx))
            .into_iter()
            .map(|u| (u.id, cle_pseudo(&u.pseudo)))
            .collect();
        mentionner(texte, &ici)
    }

    /// L'inverse, pour modifier un message.
    fn avec_pseudos(&self, texte: &str, cx: &Context<Self>) -> String {
        let texte = texte.replace("<@tous>", "@tous").replace("<@ici>", "@ici");
        self.etat.read(cx).utilisateurs.iter().fold(texte, |texte, u| {
            texte.replace(&format!("<@{}>", u.id.0), &format!("@{}", cle_pseudo(&u.pseudo)))
        })
    }

    /// Signale à la liste les messages ajoutés ou retirés.
    fn accorder_liste(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<i64> = self
            .depot
            .read(cx)
            .fils
            .get(&self.salon)
            .map(|f| f.messages.iter().map(|m| m.id).collect())
            .unwrap_or_default();
        if ids == self.ids {
            return self.placer_nouveaux(cx);
        }
        // Un retrait change le regroupement du suivant.
        let retrait = ids.len() < self.ids.len();
        let debut = self.ids.iter().zip(&ids).take_while(|(a, b)| a == b).count();
        let fin = self.ids[debut..]
            .iter()
            .rev()
            .zip(ids[debut..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        // Pas l'historique qui se charge. Le message provisoire que le serveur confirme garde le sien.
        if debut > 0 && debut == self.ids.len() && ids.len() == debut + 1 {
            self.arrivee = Some((ids[debut], cx.background_executor().now(), ids[debut]));
        } else if let (Some(arrivee), Some(neuf)) = (&mut self.arrivee, ids.last())
            && ids.len() == self.ids.len()
            && self.ids.last() == Some(&arrivee.0)
        {
            arrivee.0 = *neuf;
        }
        self.liste.splice(debut..self.ids.len() - fin, ids.len() - fin - debut);
        self.ids = ids;
        if retrait {
            self.liste.remeasure();
        }
        self.placer_nouveaux(cx);
    }

    /// Le séparateur « Nouveaux » se pose une fois, sur les messages arrivés avant l'ouverture.
    fn placer_nouveaux(&mut self, cx: &mut Context<Self>) {
        if self.charge(cx) != Charge::Pret || self.ids.is_empty() {
            return;
        }
        if let Some(n) = self.nouveaux.take() {
            let partis = self.ids.iter().rev().filter(|id| **id > 0);
            self.premier_nouveau = partis.take(n as usize).last().copied();
        }
    }

    /// « 3 nouveaux messages depuis 21:02 », au-dessus du fil.
    fn barre_nouveaux(&mut self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let premier = self.premier_nouveau?;
        let salon = self.salon;
        let heure =
            self.depot.update(cx, |d, _| d.message(salon, premier).map(|m| m.heure.clone()))?;
        let n = self.ids.iter().filter(|id| **id >= premier).count();
        let pluriel = if n > 1 { "nouveaux messages" } else { "nouveau message" };
        let c = couleurs(cx);
        let halo = c.focus();
        let aller = cx.entity();
        let lu = cx.entity();
        Some(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(e(2.))
                .h(e(9.))
                .mx(e(6.))
                .mt(e(2.))
                .pl(e(1.5))
                .pr(e(1.5))
                .rounded(jetons::RAYON_CONTROLE)
                .bg(c.accent)
                .text_color(c.sur_accent)
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .child(
                    Button::new("aller-nouveaux")
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .h(e(7.))
                        .justify_start()
                        .items_center()
                        .px(e(2.))
                        .rounded(jetons::RAYON_PETIT)
                        .cursor_pointer()
                        .focus_visible(|s| s.shadow(halo.clone()))
                        .accessibility_label("Aller au premier nouveau message")
                        .child(
                            div()
                                .truncate()
                                .taille(jetons::TEXTE)
                                .child(format!("{n} {pluriel} depuis {heure}")),
                        )
                        .on_click(move |_, _, cx| {
                            aller.update(cx, |vue, cx| vue.aller_au_message(premier, cx));
                        }),
                )
                .child(
                    Button::new("marquer-lu")
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(e(1.5))
                        .h(e(6.5))
                        .px(e(2.5))
                        .rounded(jetons::RAYON_PETIT)
                        // `#2b10251f` de la maquette : le texte posé sur l'accent, très dilué.
                        .bg(c.sur_accent.opacity(0.12))
                        .cursor_pointer()
                        .hover(|s| s.bg(c.sur_accent.opacity(0.2)))
                        .focus_visible(|s| s.shadow(halo.clone()))
                        .accessibility_label("Marquer comme lu")
                        .child("Marquer comme lu")
                        .child(icone("check", c.sur_accent))
                        .on_click(move |_, _, cx| {
                            lu.update(cx, |vue, cx| {
                                vue.premier_nouveau = None;
                                vue.liste.remeasure();
                                cx.notify();
                            });
                        }),
                )
                .into_any_element(),
        )
    }

    /// Imite la lecture des messages sur le serveur.
    fn lire(&mut self, cx: &mut Context<Self>) {
        let salon = self.salon;
        let depot = self.depot.clone();
        if self.etat.read(cx).client.is_some() {
            let moi = self.etat.read(cx).moi;
            return depot.update(cx, |d, cx| d.charger(salon, moi, cx));
        }
        depot.update(cx, |d, cx| {
            d.fil(salon).charge = Charge::EnCours;
            cx.notify();
        });
        cx.spawn(async move |_, cx| {
            cx.background_executor().timer(LECTURE).await;
            depot.update(cx, |d, cx| {
                let fil = d.fil(salon);
                fil.charge = Charge::Pret;
                if fil.messages.is_empty() && salon == IdSalon(10) {
                    fil.messages.push(fil::Message::new(
                        41,
                        crate::exemple::NONO,
                        "Hier",
                        "22:40",
                        "séance vendredi, je m'occupe du pop-corn",
                    ));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Imite la réponse du serveur à un envoi.
    fn confirmer(&self, id: i64, cx: &mut Context<Self>) {
        let salon = self.salon;
        let depot = self.depot.clone();
        cx.spawn(async move |_, cx| {
            cx.background_executor().timer(ENVOI).await;
            depot.update(cx, |d, cx| {
                if let Some(message) = d.message(salon, id) {
                    message.envoi = Envoi::Recu;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn envoyer(&mut self, texte: &str, pieces: Vec<Piece>, cx: &mut Context<Self>) {
        self.envoyer_avec(texte, Joint { pieces, ..Joint::default() }, cx);
    }

    fn envoyer_avec(&mut self, texte: &str, mut joint: Joint, cx: &mut Context<Self>) {
        let salon = self.salon;
        let moi = self.etat.read(cx).moi;
        joint.reponse_a = self.reponse.take();
        let id = self.depot.update(cx, |d, cx| d.envoyer(salon, moi, texte, joint, cx));
        self.accorder_liste(cx);
        self.liste.scroll_to(ListOffset { item_ix: self.ids.len(), offset_in_item: px(0.) });
        self.surligne = None;
        if self.etat.read(cx).client.is_none() {
            self.confirmer(id, cx);
        }
        cx.notify();
    }

    /// Envoie ce qui est écrit avec les pièces en attente, ou termine la modification.
    fn valider(&mut self, texte: String, window: &mut Window, cx: &mut Context<Self>) {
        let salon = self.salon;
        let ecrit = texte;
        let texte = self.avec_mentions(&emojis::remplacer_noms(&ecrit), cx);
        if texte.chars().count() > MESSAGE_MAX {
            // Une mention est parfois plus longue que le pseudo tapé.
            self.erreur = Some(format!("Reste sous {MESSAGE_MAX} caractères.").into());
            self.saisie.update(cx, |s, cx| s.definir_texte(&ecrit, window, cx));
            return cx.notify();
        }
        if let Some(id) = self.edition
            && let Some(client) = self.etat.read(cx).client.clone()
        {
            self.edition = None;
            self.reprendre_brouillon(window, cx);
            let demande = client.modifier_message(IdMessage(id), &texte);
            cx.spawn_in(window, async move |vue, cx| {
                let Err(echec) = demande.await else { return };
                let _ = vue.update_in(cx, |vue, window, cx| {
                    vue.erreur = Some(echec.message.into());
                    // Le texte refusé revient, sauf si autre chose est en cours.
                    if vue.edition.is_none() && vue.saisie.read(cx).texte(cx).is_empty() {
                        vue.edition = Some(id);
                        vue.saisie.update(cx, |s, cx| s.definir_texte(&ecrit, window, cx));
                    }
                    cx.notify();
                });
            })
            .detach();
            return cx.notify();
        }
        if let Some(id) = self.edition.take() {
            self.depot.update(cx, |d, cx| {
                if let Some(m) = d.message(salon, id)
                    && m.texte != texte
                {
                    (m.texte, m.blocs, m.modifie) = (texte, None, true);
                }
                cx.notify();
            });
            self.liste.remeasure();
            self.reprendre_brouillon(window, cx);
            return;
        }
        let pieces = self.depot.update(cx, |d, _| {
            let fil = d.fil(salon);
            fil.brouillon.clear();
            std::mem::take(&mut fil.pieces)
        });
        self.erreur = None;
        window.focus(&self.saisie.focus_handle(cx), cx);
        self.envoyer(&texte, pieces, cx);
    }

    fn reprendre_brouillon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let salon = self.salon;
        let brouillon = self.depot.update(cx, |d, _| d.fil(salon).brouillon.clone());
        self.saisie.update(cx, |s, cx| s.definir_texte(&brouillon, window, cx));
    }

    fn sur_saisie(
        &mut self,
        evenement: &EvenementSaisie,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match evenement {
            EvenementSaisie::Envoyer(texte) => self.valider(texte.clone(), window, cx),
            EvenementSaisie::Joindre => self.basculer(Panneau::Plus, cx),
            EvenementSaisie::Gif => self.basculer_onglet(Panneau::Gif, window, cx),
            EvenementSaisie::Autocollant => {
                self.basculer_onglet(Panneau::Autocollant, window, cx);
            }
            EvenementSaisie::Emoji => self.basculer_onglet(Panneau::Emoji, window, cx),
            EvenementSaisie::Ecrit => {
                if self.signale.is_none_or(|quand| quand.elapsed() >= SIGNAL)
                    && let Some(client) = &self.etat.read(cx).client
                {
                    client.signaler(MessageClient::EntrainDEcrire { salon: self.salon });
                    self.signale = Some(Instant::now());
                }
            }
        }
    }

    fn basculer_onglet(&mut self, panneau: Panneau, window: &mut Window, cx: &mut Context<Self>) {
        if self.panneau == Some(panneau) {
            self.fermer_panneau(cx);
        } else {
            self.reagir = None;
            self.ouvrir_onglet(panneau, window, cx);
        }
    }

    fn basculer(&mut self, panneau: Panneau, cx: &mut Context<Self>) {
        let ouvert = self.panneau == Some(panneau);
        self.fermer_panneau(cx);
        self.panneau = (!ouvert).then_some(panneau);
        cx.notify();
    }

    /// Vrai s'il y en avait un.
    fn fermer_panneau(&mut self, cx: &mut Context<Self>) -> bool {
        self.gifs.vider();
        (self.reagir, self.vise) = (None, None);
        cx.notify();
        self.panneau.take().is_some()
    }

    fn joindre(&mut self, chemins: &[PathBuf], cx: &mut Context<Self>) {
        let salon = self.salon;
        let mut erreur = None;
        let pieces: Vec<Piece> = chemins
            .iter()
            .filter_map(|c| Piece::depuis(c.clone()).map_err(|e| erreur = Some(e)).ok())
            .collect();
        self.erreur = erreur;
        self.depot.update(cx, |d, cx| {
            d.fil(salon).pieces.extend(pieces);
            cx.notify();
        });
        cx.notify();
    }

    /// Fenêtre de choix du système.
    fn choisir(&mut self, pour: Panneau, window: &mut Window, cx: &mut Context<Self>) {
        self.fermer_panneau(cx);
        let choix = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: pour == Panneau::Plus,
            prompt: Some("Choisir".into()),
        });
        cx.spawn_in(window, async move |vue, cx| {
            let choisi = choix.await;
            // La vue peut avoir disparu entre-temps.
            let _ = vue.update(cx, |vue, cx| match choisi {
                Ok(Ok(Some(chemins))) => vue.choisis(pour, &chemins, cx),
                Ok(Err(_)) => {
                    vue.erreur = Some(
                        "Impossible d'ouvrir le choix de fichier. Glisse le fichier ici.".into(),
                    );
                    cx.notify();
                }
                _ => {}
            });
        })
        .detach();
        cx.notify();
    }

    /// L'événement du serveur le fera apparaître dans le panneau.
    fn ajouter_autocollant(&mut self, chemin: PathBuf, cx: &mut Context<Self>) {
        let etat = self.etat.read(cx);
        let Some(client) = etat.client.clone() else { return };
        let Some(serveur) = etat.salon(self.salon).map(|s| s.serveur) else { return };
        self.erreur = None;
        self.panneau = Some(Panneau::Autocollant);
        cx.spawn(async move |vue, cx| {
            let nom = nom_autocollant(&chemin);
            let lu = cx.background_executor().spawn(async move { lire_autocollant(&chemin) }).await;
            let ajoute = match lu {
                Ok(image) => client
                    .ajouter_autocollant(serveur, &nom, image)
                    .await
                    .map_err(|echec| echec.message.into()),
                Err(raison) => Err(SharedString::from(raison)),
            };
            // Changer de salon n'annule pas l'ajout.
            let _ = vue.update(cx, |vue, cx| {
                vue.erreur = ajoute.err();
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn choisis(&mut self, pour: Panneau, chemins: &[PathBuf], cx: &mut Context<Self>) {
        match (pour, chemins.first().map(|c| Piece::depuis(c.clone()))) {
            (Panneau::Plus, _) => self.joindre(chemins, cx),
            (Panneau::Autocollant, Some(_)) if self.etat.read(cx).client.is_some() => {
                self.ajouter_autocollant(chemins[0].clone(), cx);
            }
            (Panneau::Autocollant, Some(Ok(mut piece))) if piece.genre == Genre::Image => {
                piece.genre = Genre::Autocollant;
                (piece.largeur, piece.hauteur) = (160, 160);
                self.depot.update(cx, |d, cx| {
                    d.autocollants.push(piece);
                    cx.notify();
                });
                self.panneau = Some(Panneau::Autocollant);
                cx.notify();
            }
            (Panneau::Gif, Some(Ok(piece))) if piece.nom.to_lowercase().ends_with(".gif") => {
                self.envoyer("", vec![piece], cx);
            }
            (_, Some(Err(erreur))) => {
                self.erreur = Some(erreur);
                cx.notify();
            }
            _ => {
                self.erreur = Some(if pour == Panneau::Gif {
                    "Ce n'est pas un GIF. Choisis un fichier .gif.".into()
                } else {
                    "Ce n'est pas une image. Choisis un PNG, un JPEG ou un WebP.".into()
                });
                cx.notify();
            }
        }
    }

    /// Ctrl+V d'une image ou de fichiers. Le texte reste au champ.
    fn coller(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(presse_papiers) = cx.read_from_clipboard() else { return false };
        let mut pris = false;
        for entree in presse_papiers.into_entries() {
            match entree {
                ClipboardEntry::ExternalPaths(chemins) => {
                    self.joindre(chemins.paths(), cx);
                    pris = true;
                }
                ClipboardEntry::Image(image) => {
                    let image = std::sync::Arc::new(image);
                    let vide = gpui_kit::ImageSource::Image(image.clone());
                    let piece = Piece {
                        octets: image.bytes.len() as u64,
                        source: None,
                        image: Some(image),
                        ..exemple::image("image collée.png", vide, 0, 0)
                    };
                    let salon = self.salon;
                    self.depot.update(cx, |d, cx| {
                        d.fil(salon).pieces.push(piece);
                        cx.notify();
                    });
                    pris = true;
                }
                ClipboardEntry::String(_) => {}
            }
        }
        pris
    }

    /// Échap : ferme ce qui est ouvert, du plus proche au plus lointain.
    fn echapper(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fermer_panneau(cx) {
            // Le champ de recherche disparaît avec son panneau.
            window.focus(&self.saisie.focus_handle(cx), cx);
        } else if self.reponse.take().is_some() || self.erreur.take().is_some() {
        } else if self.edition.take().is_some() {
            self.reprendre_brouillon(window, cx);
        } else if matches!(self.droite, Some(Droite::Recherche | Droite::Epingles)) {
            self.droite = None;
            // Le champ de recherche disparaît avec sa place.
            window.focus(&self.saisie.focus_handle(cx), cx);
        } else {
            cx.propagate();
            return;
        }
        cx.notify();
    }

    fn droite(&self, window: &Window) -> Droite {
        if self.privee || self.etroit {
            return Droite::Rien;
        }
        self.droite.unwrap_or(if f32::from(window.viewport_size().width) < LARGEUR_AVEC_MEMBRES {
            Droite::Rien
        } else {
            Droite::Membres
        })
    }

    fn montrer(&mut self, droite: Droite, window: &mut Window, cx: &mut Context<Self>) {
        let ouvert = self.droite(window) == droite;
        self.droite = Some(if ouvert { Droite::Rien } else { droite });
        if !ouvert && droite == Droite::Recherche {
            window.focus(&self.recherche.focus_handle(cx), cx);
        }
        if !ouvert && droite == Droite::Epingles {
            // Un échec se réessaie en rouvrant.
            let salon = self.salon;
            self.depot.update(cx, |d, _| {
                if d.epingles.get(&salon).is_some_and(|e| matches!(e.recus, Some(Err(_)))) {
                    d.epingles.remove(&salon);
                }
            });
            self.accorder_epingles(cx);
        }
        cx.notify();
    }

    /// Demande la liste ouverte si elle manque, aussi après une resynchronisation.
    fn accorder_epingles(&mut self, cx: &mut Context<Self>) {
        let (salon, moi) = (self.salon, self.etat.read(cx).moi);
        if self.droite == Some(Droite::Epingles)
            && !self.depot.read(cx).epingles.contains_key(&salon)
        {
            self.depot.update(cx, |d, cx| d.lire_epingles(salon, moi, cx));
        }
    }

    fn aller_au_message(&mut self, id: i64, cx: &mut Context<Self>) {
        if let Some(rang) = self.ids.iter().position(|i| *i == id) {
            self.liste.scroll_to_reveal_item(rang);
            (self.surligne, self.cible) = (Some(id), None);
            cx.notify();
            return;
        }
        // Plus haut dans l'historique : remonte page par page jusqu'à lui.
        let reste = self.depot.read(cx).fils.get(&self.salon).is_some_and(|f| f.reste_avant);
        self.cible = (reste && self.ids.iter().any(|i| *i > id)).then_some(id);
        if self.cible.is_some() {
            self.remonter(cx);
        }
    }

    fn entete(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let droite = self.droite(window);
        let (c, cloche) = (couleurs(cx), self.cloche(cx));
        let bouton = |cible: Droite, icone, nom| {
            let vue = cx.entity();
            BoutonIcone::new(nom, icone, nom).actif(droite == cible).on_click(
                move |_, window, cx| {
                    vue.update(cx, |vue, cx| vue.montrer(cible, window, cx));
                },
            )
        };
        let etat = self.etat.read(cx);
        let attend = etat.mentions.iter().any(|(_, n)| *n > 0);
        let reception = etat.superposition == Some(Superposition::Reception);
        let etat = self.etat.clone();
        let boite = div()
            .relative()
            .child(
                BoutonIcone::new("reception", "tray", "Boîte de réception")
                    .actif(reception)
                    .on_click(move |_, _, cx| {
                        etat.update(cx, |e, cx| e.ouvrir(Superposition::Reception, cx));
                    }),
            )
            .when(attend, |d| {
                d.child(
                    div()
                        .absolute()
                        .top(e(1.))
                        .right(e(1.))
                        .size(e(2.))
                        .rounded_full()
                        .bg(c.accent),
                )
            });
        EnTete::new(Some("hash"), self.nom.clone())
            .child(cloche)
            .child(bouton(Droite::Epingles, "push-pin", "Messages épinglés"))
            .child(bouton(Droite::Recherche, "magnifying-glass", "Rechercher"))
            .child(boite)
            .child(bouton(Droite::Membres, "users-three", "Membres"))
    }

    /// Quand prévenir pour ce salon : « comme le serveur », ou un des trois niveaux.
    fn cloche(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let cible = Cible::Salon(self.salon);
        let coupe = self.etat.read(cx).niveau(self.salon) == NiveauNotification::Rien;
        let etat = self.etat.clone();
        let image = if coupe { "bell-slash" } else { "bell" };
        BoutonIcone::new("cloche", image, "Notifications").on_click(move |ev, window, cx| {
            let actuel = etat.read(cx).reglage(cible).niveau;
            let entrees = [
                ("Comme le serveur", None),
                ("Tous les messages", Some(NiveauNotification::Tout)),
                ("Mentions seulement", Some(NiveauNotification::Mentions)),
                ("Rien", Some(NiveauNotification::Rien)),
            ]
            .map(|(nom, niveau)| {
                let etat = etat.clone();
                menu::Entree::action(nom, move |_, cx| regler(&etat, cible, niveau, cx))
                    .radio(actuel == niveau)
            });
            menu::ouvrir(ev.position(), entrees.to_vec(), window, cx);
        })
    }

    fn contenu(&self, cx: &mut Context<Self>) -> gpui_kit::AnyElement {
        // Pendant une relecture, ce qui était affiché le reste.
        let reel = self.etat.read(cx).client.is_some();
        let charge = match self.charge(cx) {
            Charge::EnCours if reel && !self.ids.is_empty() => Charge::Pret,
            charge => charge,
        };
        match charge {
            Charge::EnCours | Charge::Absent => panneaux::chargement(cx),
            Charge::Echec => {
                let vue = cx.entity();
                panneaux::annonce(
                    "warning",
                    "Les messages ne sont pas arrivés",
                    "Vérifie ta connexion, puis réessaie.",
                    cx,
                )
                .child(panneaux::actions([Bouton::new("relire", "Réessayer")
                    .grand()
                    .principal()
                    .on_click(move |_, _, cx| vue.update(cx, Self::lire))]))
                .into_any_element()
            }
            Charge::Pret if self.ids.is_empty() => panneaux::annonce(
                "hash",
                "C'est calme ici",
                if self.privee {
                    format!("Dis bonjour à {}.", self.nom)
                } else {
                    format!("Écris le premier message dans {}.", self.nom)
                },
                cx,
            )
            .into_any_element(),
            Charge::Pret => {
                let vue = cx.entity();
                list(self.liste.clone(), move |rang, window, cx| {
                    vue.update(cx, |vue, cx| vue.rangee(rang, window, cx))
                })
                .size_full()
                .into_any_element()
            }
        }
    }
}

impl Render for Discussion {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.depot.update(cx, |d, cx| d.oublier_gifs_caches(cx));
        let outil = self.panneau.and_then(|p| match p {
            Panneau::Gif => Some("gif"),
            Panneau::Autocollant => Some("sticker"),
            Panneau::Emoji => Some("smiley"),
            _ => None,
        });
        self.saisie.update(cx, |s, cx| s.ouvert(outil, cx));
        let c = couleurs(cx);
        let vue = cx.entity();
        let fermer_panneau = cx.listener(|vue, _: &gpui_kit::MouseDownEvent, _, cx| {
            if vue.panneau.is_some() {
                vue.fermer_panneau(cx);
            }
        });
        let haut = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .on_any_mouse_down(fermer_panneau)
            .children((!self.privee && !self.etroit).then(|| self.entete(window, cx)))
            .children({
                let ici = crate::application::bandeau_dans_le_fil(self.etat.read(cx));
                ici.then(|| crate::application::bandeau(&self.etat, window, cx)).flatten()
            })
            .children(self.barre_nouveaux(cx))
            .child(div().flex_1().min_h_0().child(self.contenu(cx)));

        let bas = div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .children(self.bandeaux(cx))
            // Entrée envoie aussi des pièces sans texte, que le champ garderait pour lui.
            .capture_action(cx.listener(|vue, entree: &Enter, window, cx| {
                let vide = vue.saisie.read(cx).texte(cx).trim().is_empty();
                let salon = vue.salon;
                let pieces =
                    vue.depot.read(cx).fils.get(&salon).is_some_and(|f| !f.pieces.is_empty());
                let cherche = vue.gifs.champ.focus_handle(cx).is_focused(window);
                if vide && pieces && !entree.shift && !cherche {
                    vue.valider(String::new(), window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|vue, _: &Paste, _, cx| {
                if vue.coller(cx) {
                    cx.stop_propagation();
                }
            }))
            .child(self.saisie.clone())
            .children(self.panneau.map(|p| {
                mouvement::panneau(self.panneau_saisie(p, window, cx), ("panneau", p as usize))
            }));

        let centre = div()
            .group("centre")
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(c.b2)
            .on_drop(move |chemins: &ExternalPaths, _, cx| {
                vue.update(cx, |vue, cx| vue.joindre(chemins.paths(), cx));
            })
            .child(haut)
            .child(bas)
            .children(
                (self.droite(window) == Droite::Recherche && self.recherche_en_entete(cx)).then(
                    || {
                        self.menu_recherche(cx).on_mouse_down_out(cx.listener(|vue, _, _, cx| {
                            if vue.recherche_en_entete(cx) {
                                vue.droite = None;
                                cx.notify();
                            }
                        }))
                    },
                ),
            )
            .child(panneaux::depose(&self.nom, cx));

        let demonstration = self.etroit
            && cx.try_global::<Demonstration>().is_some_and(|d| d.etat == self.etat.entity_id());
        div()
            .flex()
            .size_full()
            .when(demonstration, |d| d.justify_end().bg(c.b0))
            .on_action(cx.listener(|vue, _: &gpui_kit::base::actions::Cancel, window, cx| {
                vue.echapper(window, cx);
            }))
            .on_key_down(cx.listener(|vue, touche: &gpui_kit::KeyDownEvent, window, cx| {
                let commande = touche.keystroke.modifiers.secondary(cx);
                match touche.keystroke.key.as_str() {
                    "escape" => vue.echapper(window, cx),
                    "e" if commande => vue.basculer_onglet(Panneau::Emoji, window, cx),
                    "f" if commande && !vue.privee && !vue.etroit => {
                        vue.montrer(Droite::Recherche, window, cx);
                    }
                    _ => {}
                }
            }))
            .child(centre.when(demonstration, |d| d.flex_none().w(px(LARGEUR_PANNEAU))))
            .children(self.panneau_droit(window, cx))
            .children(self.fenetre_ouverte(window, cx))
    }
}

/// Remplace `@pseudo` par la mention. Un point ou un tiret final appartient à la phrase.
fn mentionner(texte: &str, ici: &[(IdUtilisateur, String)]) -> String {
    let mut morceaux = texte.split('@');
    let mut sortie = morceaux.next().unwrap_or_default().to_string();
    for morceau in morceaux {
        // Une adresse e-mail n'est pas une mention, ni un compte déjà mentionné.
        let colle = sortie.chars().last().is_some_and(|c| c.is_alphanumeric() || c == '<');
        let fin = morceau
            .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '-' | '.')))
            .unwrap_or(morceau.len());
        let mot = &morceau[..fin];
        let trouve = [mot, mot.trim_end_matches(['.', '-'])].into_iter().find_map(|mot| {
            let cle = cle_pseudo(mot);
            ici.iter().find(|(_, c)| !colle && *c == cle).map(|(id, _)| (id, mot.len()))
        });
        // « tous » et « ici » passent avant un pseudo du même nom.
        let groupe = ["tous", "ici"]
            .into_iter()
            .find(|g| !colle && cle_pseudo(mot.trim_end_matches(['.', '-'])) == *g);
        match trouve {
            _ if groupe.is_some() => {
                let longueur = mot.trim_end_matches(['.', '-']).len();
                let groupe = groupe.unwrap_or_default();
                sortie.push_str(&format!("<@{groupe}>{}", &morceau[longueur..]));
            }
            Some((id, longueur)) => {
                sortie.push_str(&format!("<@{}>{}", id.0, &morceau[longueur..]));
            }
            None => {
                sortie.push('@');
                sortie.push_str(morceau);
            }
        }
    }
    sortie
}

pub fn scenes() -> Vec<Scene> {
    macro_rules! scene {
        ($nom:literal, $salon:expr, $clair:literal, $clics:expr) => {
            Scene {
                nom: $nom,
                clair: $clair,
                preparer: |etat, cx| etat.aller(Ecran::Texte($salon), cx),
                clics: $clics,
            }
        };
    }
    macro_rules! demonstration {
        ($nom:literal, $clair:literal, $etroit:literal, $ecrit:literal $(, $clic:expr)*) => {
            Scene {
                nom: $nom,
                clair: $clair,
                preparer: |etat, cx| {
                    let id = cx.entity_id();
                    cx.set_global(Demonstration { etat: id, etroit: $etroit, ecrit: $ecrit });
                    etat.aller(Ecran::Texte(GENERAL), cx);
                },
                clics: &[$($clic),*],
            }
        };
    }
    vec![
        demonstration!("01-panneau-vocal", false, true, ""),
        demonstration!("01-panneau-vocal-clair", true, true, ""),
        Scene {
            nom: "58-jeux-en-cours",
            clair: false,
            preparer: |etat, cx| {
                crate::exemple::en_jeu(etat);
                etat.aller(Ecran::Texte(GENERAL), cx);
            },
            // Deux fois : le temps que l'infobulle vienne.
            clics: &[(270., -478.), (270., -478.)],
        },
        Scene {
            nom: "58-jeux-en-cours-clair",
            clair: true,
            preparer: |etat, cx| {
                crate::exemple::en_jeu(etat);
                etat.aller(Ecran::Texte(GENERAL), cx);
            },
            clics: &[],
        },
        demonstration!("25-mention", false, false, "mets ce setup la prochaine fois, demande à @z"),
        demonstration!("25-mention-clair", true, false, "@"),
        Scene {
            nom: "43-coupure",
            clair: false,
            preparer: |etat, cx| {
                let id = cx.entity_id();
                cx.set_global(Demonstration { etat: id, etroit: false, ecrit: "" });
                etat.liaison = Some(Liaison::Reconnexion);
                etat.aller(Ecran::Texte(GENERAL), cx);
            },
            clics: &[],
        },
        demonstration!("25-mention-etroit", false, true, "@"),
        demonstration!("23-emojis-etroit", false, true, "", (1409., 852.)),
        Scene {
            nom: "34-boite",
            clair: false,
            preparer: |etat, cx| {
                etat.definir_mentions(GENERAL, 1);
                etat.definir_mentions(IdSalon(8), 2);
                etat.aller(Ecran::Texte(GENERAL), cx);
                etat.ouvrir(Superposition::Reception, cx);
            },
            clics: &[],
        },
        Scene {
            nom: "35-aller-a",
            clair: false,
            preparer: |etat, cx| {
                etat.aller(Ecran::Texte(GENERAL), cx);
                etat.ouvrir(Superposition::AllerA, cx);
            },
            clics: &[],
        },
        Scene {
            nom: "34-boite-clair",
            clair: true,
            preparer: |etat, cx| {
                etat.definir_mentions(GENERAL, 1);
                etat.definir_mentions(IdSalon(8), 2);
                etat.aller(Ecran::Texte(GENERAL), cx);
                etat.ouvrir(Superposition::Reception, cx);
            },
            clics: &[],
        },
        Scene {
            nom: "35-aller-a-clair",
            clair: true,
            preparer: |etat, cx| {
                etat.aller(Ecran::Texte(GENERAL), cx);
                etat.ouvrir(Superposition::AllerA, cx);
            },
            clics: &[],
        },
        scene!("22-menu-message", GENERAL, false, &[(700., 384.), (1127., 336.)]),
        scene!("22-barre-message", GENERAL, false, &[(700., 334.)]),
        scene!("45-menu-message-clair", GENERAL, true, &[(700., 384.), (1127., 336.)]),
        scene!("26-types", IdSalon(2), false, &[]),
        scene!("26-types-clair", IdSalon(2), true, &[]),
        Scene {
            nom: "26-nouveaux",
            clair: false,
            preparer: |etat, cx| {
                etat.aller(Ecran::Texte(GENERAL), cx);
                etat.non_lus.push((GENERAL, 2));
            },
            clics: &[],
        },
        scene!("23-emojis", GENERAL, false, &[(1121., 852.)]),
        scene!("23-emojis-clair", GENERAL, true, &[(1121., 852.)]),
        scene!("24-stickers", GENERAL, false, &[(1091., 852.)]),
        scene!("48-filtres", GENERAL, false, &[(1042., 62.)]),
        // Le survol de la pastille au feu (y négatif).
        scene!("46-reactions", GENERAL, false, &[(420., -709.)]),
        scene!("48-filtres-clair", GENERAL, true, &[(1042., 62.)]),
        // Le premier filtre, « de : », puis la première personne proposée.
        scene!("33-resultats", GENERAL, false, &[(1042., 62.), (850., 145.), (850., 145.)]),
        scene!("01-chat", GENERAL, false, &[]),
        scene!("01-chat-clair", GENERAL, true, &[]),
        scene!("01-medias", IdSalon(2), false, &[]),
        scene!("01-medias-clair", IdSalon(2), true, &[]),
        scene!("01-brouillon", IdSalon(3), false, &[]),
        scene!("01-vide", IdSalon(4), false, &[]),
        scene!("01-vide-clair", IdSalon(4), true, &[]),
        scene!("01-chargement", IdSalon(8), false, &[]),
        scene!("01-erreur", IdSalon(10), false, &[]),
        scene!("01-plus", GENERAL, false, &[(368., 852.)]),
        scene!("01-gif", GENERAL, false, &[(1061., 852.)]),
        scene!("01-autocollants", GENERAL, false, &[(1091., 852.)]),
        scene!("01-epingles", IdSalon(2), false, &[(994., 62.)]),
        scene!("01-image", GENERAL, false, &[(688., 530.)]),
        scene!("01-sans-membres", GENERAL, false, &[(1138., 62.)]),
    ]
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, base::Root};

    use super::*;

    #[test]
    fn mentions_tapees() {
        let ici = [(IdUtilisateur(2), "zoe".to_string()), (IdUtilisateur(3), "a.b".to_string())];
        let dit = |texte| mentionner(texte, &ici);
        assert_eq!(dit("salut @Zoé, et @a.b."), "salut <@2>, et <@3>.");
        assert_eq!(dit("@Tous, @ici."), "<@tous>, <@ici>.");
        assert_eq!(dit("@zoe"), "<@2>");
        assert_eq!(dit("moi@zoe.fr <@2> @inconnu @"), "moi@zoe.fr <@2> @inconnu @");
    }

    #[gpui_kit::test]
    fn mentionner_au_clavier(cx: &mut TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let mut vue = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let etat = cx.new(|_| crate::exemple::etat());
            let discussion = cx.new(|cx| Discussion::new(etat, GENERAL, window, cx));
            vue = Some(discussion.clone());
            Root::new(discussion, window, cx)
        });
        let vue = vue.unwrap();
        vue.update_in(cx, |v, window, cx| window.focus(&v.saisie.focus_handle(cx), cx));
        let champ = |v: &Discussion, cx: &gpui_kit::App| v.saisie.read(cx).texte(cx).to_string();

        // Entrée choisit sans envoyer, puis Entrée envoie la mention.
        cx.simulate_input("salut @zé");
        cx.simulate_keystrokes("enter");
        assert_eq!(vue.read_with(cx, champ), "salut @zelie ");
        cx.simulate_input("et @");
        cx.simulate_keystrokes("down tab");
        assert_eq!(vue.read_with(cx, champ), "salut @zelie et @alexis ");
        cx.simulate_keystrokes("enter");
        let envoye = vue.read_with(cx, |v, cx| {
            v.depot.read(cx).fils[&GENERAL].messages.last().unwrap().texte.clone()
        });
        assert_eq!(envoye, "salut <@2> et <@1>");

        // Échap ferme la liste : Entrée envoie alors tel quel.
        cx.simulate_input("@to");
        cx.simulate_keystrokes("escape enter");
        assert_eq!(vue.read_with(cx, champ), "");
    }

    #[gpui_kit::test]
    fn raccourcis_d_un_message(cx: &mut TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let mut vue = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let etat = cx.new(|_| crate::exemple::etat());
            let discussion = cx.new(|cx| Discussion::new(etat, GENERAL, window, cx));
            vue = Some(discussion.clone());
            Root::new(discussion, window, cx)
        });
        let vue = vue.unwrap();
        let touche = |t: &'static str| gpui_kit::Keystroke::parse(t).unwrap();
        vue.update_in(cx, |v, window, cx| {
            // Le message 4 est de Kiwi : je ne le modifie pas, mais j'y réponds.
            assert!(!v.touche_message(4, &touche("e"), window, cx));
            assert!(v.touche_message(4, &touche("r"), window, cx));
            assert_eq!(v.reponse, Some(4));
            assert!(v.touche_message(4, &touche("delete"), window, cx));
            assert!(v.fenetre.is_some(), "sans Maj, on demande confirmation");
        });
    }

    #[gpui_kit::test]
    fn reponse_et_pieces_dans_le_cadre(cx: &mut TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let mut vue = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let etat = cx.new(|_| crate::exemple::etat());
            let discussion = cx.new(|cx| Discussion::new(etat, GENERAL, window, cx));
            vue = Some(discussion.clone());
            Root::new(discussion, window, cx)
        });
        let vue = vue.unwrap();
        vue.update(cx, |v, cx| {
            v.reponse = Some(4);
            v.joindre(&[PathBuf::from("Cargo.toml")], cx);
        });
        // Le champ redemande le cadre à la discussion pendant son propre dessin.
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(vue.update_in(cx, |v, window, cx| v.dans_cadre(window, cx).len()), 2);
    }

    #[gpui_kit::test]
    fn la_recherche_quitte_l_en_tete_des_qu_on_tape(cx: &mut TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let mut vue = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let etat = cx.new(|_| crate::exemple::etat());
            let discussion = cx.new(|cx| Discussion::new(etat, GENERAL, window, cx));
            vue = Some(discussion.clone());
            Root::new(discussion, window, cx)
        });
        let vue = vue.unwrap();
        vue.update_in(cx, |v, window, cx| v.montrer(Droite::Recherche, window, cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(vue.update(cx, |v, cx| v.recherche_en_entete(cx)));
        cx.simulate_input("volant");
        cx.simulate_keystrokes("enter");
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(!vue.update(cx, |v, cx| v.recherche_en_entete(cx)));
        let recente = vue.read_with(cx, |v, cx| v.depot.read(cx).recentes[0].clone());
        assert_eq!(recente, "volant");
    }

    #[gpui_kit::test]
    fn ecrire_envoyer_et_echap(cx: &mut TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let mut vue = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let etat = cx.new(|_| crate::exemple::etat());
            let discussion = cx.new(|cx| Discussion::new(etat, GENERAL, window, cx));
            vue = Some(discussion.clone());
            Root::new(discussion, window, cx)
        });
        let vue = vue.unwrap();
        vue.update_in(cx, |v, window, cx| window.focus(&v.saisie.focus_handle(cx), cx));

        cx.simulate_input("salut");
        cx.simulate_keystrokes("enter");
        let dernier = |v: &Discussion, cx: &gpui_kit::App| {
            let m = v.depot.read(cx).fils[&GENERAL].messages.last().unwrap();
            (m.texte.clone(), m.envoi, v.ids.len())
        };
        assert_eq!(vue.read_with(cx, dernier), ("salut".into(), Envoi::EnCours, 6));
        cx.executor().advance_clock(ENVOI);
        cx.run_until_parked();
        assert_eq!(vue.read_with(cx, dernier).1, Envoi::Recu);

        vue.update(cx, |v, cx| v.basculer(Panneau::Emoji, cx));
        cx.simulate_keystrokes("escape");
        assert_eq!(vue.read_with(cx, |v, _| v.panneau), None);
    }

    #[gpui_kit::test]
    fn brouillon_garde_par_salon(cx: &mut TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let mut garde = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let etat = cx.new(|_| crate::exemple::etat());
            garde = Some(etat.clone());
            let discussion = cx.new(|cx| Discussion::new(etat, GENERAL, window, cx));
            Root::new(discussion, window, cx)
        });
        let etat = garde.unwrap();
        let ouvrir = |salon, cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|window, cx| cx.new(|cx| Discussion::new(etat.clone(), salon, window, cx)))
        };
        let champ = |v: &Discussion, cx: &gpui_kit::App| v.saisie.read(cx).texte(cx).to_string();

        let vue = ouvrir(IdSalon(2), cx);
        vue.update_in(cx, |v, window, cx| {
            v.saisie.update(cx, |s, cx| s.definir_texte("pas fini", window, cx));
        });
        // Changer de salon détruit la vue : le texte reste en mémoire.
        drop(vue);
        cx.run_until_parked();
        let autre = ouvrir(IdSalon(4), cx);
        assert_eq!(autre.read_with(cx, champ), "");
        let retour = ouvrir(IdSalon(2), cx);
        assert_eq!(retour.read_with(cx, champ), "pas fini");
    }
}
