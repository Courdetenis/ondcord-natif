//! Ce que ce groupe sait et que [`Etat`] ne porte pas : demandes, blocages, conversations.
//! Survit au changement d'écran. À remplacer par `client-reseau`.

use std::rc::Rc;

use gpui_kit::{App, AppContext as _, Context, Entity, EntityId, Global, SharedString};
use protocole::{IdUtilisateur, limites};

use super::exemple;
use crate::{
    etat::Etat,
    markdown::{Bloc, analyser},
};

pub(super) struct Message {
    pub de_moi: bool,
    pub heure: SharedString,
    pub corps: Rc<[Bloc]>,
}

pub(super) struct Conversation {
    pub avec: IdUtilisateur,
    pub apercu: SharedString,
    pub non_lus: u32,
    pub messages: Vec<Message>,
}

#[derive(Default)]
pub(super) struct Relations {
    pub recues: Vec<IdUtilisateur>,
    /// Pseudos demandés.
    pub envoyees: Vec<SharedString>,
    pub bloques: Vec<IdUtilisateur>,
    pub conversations: Vec<Conversation>,
    /// Appel privé en cours.
    pub appel: Option<IdUtilisateur>,
    /// Profil montré à droite.
    pub profil_masque: bool,
}

/// Une seule application par processus, mais les photos en créent une par scène.
struct Gardees(EntityId, Entity<Relations>);

impl Global for Gardees {}

/// Les relations de cet état, créées au premier appel.
pub(super) fn relations(etat: &Entity<Etat>, cx: &mut App) -> Entity<Relations> {
    if let Some(g) = cx.try_global::<Gardees>()
        && g.0 == etat.entity_id()
    {
        return g.1.clone();
    }
    // Sans ami, pas de données d'exemple : c'est l'état vide.
    let recues: Vec<_> = exemple::RECUES
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| etat.read(cx).amis.contains(id))
        .collect();
    etat.update(cx, |e, _| e.amis.retain(|id| !recues.contains(id)));
    let amis = etat.read(cx).amis.clone();
    let conversations = exemple::CONVERSATIONS
        .iter()
        .filter(|(id, ..)| amis.contains(id))
        .map(|&(avec, apercu, non_lus)| Conversation {
            avec,
            apercu: apercu.into(),
            non_lus,
            messages: exemple::messages(avec)
                .iter()
                .map(|&(de_moi, heure, texte)| message(de_moi, heure, texte))
                .collect(),
        })
        .collect();
    let envoyees = if amis.is_empty() { Vec::new() } else { vec![exemple::ENVOYEE.into()] };
    let nouvelles =
        cx.new(|_| Relations { recues, envoyees, conversations, ..Relations::default() });
    cx.set_global(Gardees(etat.entity_id(), nouvelles.clone()));
    nouvelles
}

fn message(de_moi: bool, heure: &str, texte: &str) -> Message {
    Message { de_moi, heure: heure.to_string().into(), corps: analyser(texte, |_| None).into() }
}

/// La personne qui porte ce pseudo, sans tenir compte des accents ni des majuscules.
fn trouver(etat: &Etat, pseudo: &str) -> Option<IdUtilisateur> {
    let cle = limites::cle_pseudo(pseudo);
    etat.utilisateurs.iter().find(|u| limites::cle_pseudo(&u.pseudo) == cle).map(|u| u.id)
}

impl Relations {
    /// Envoie une demande d'ami. Rend le message à afficher.
    pub fn demander(&mut self, saisi: &str, etat: &Etat) -> Result<String, String> {
        let pseudo = saisi.trim().trim_start_matches('@');
        if pseudo.is_empty() {
            return Err("Écris un pseudo.".into());
        }
        if !limites::pseudo_valide(pseudo) {
            return Err(format!(
                "Un pseudo fait {} à {} caractères : lettres, chiffres, _ - et point.",
                limites::PSEUDO_MIN,
                limites::PSEUDO_MAX
            ));
        }
        let cle = limites::cle_pseudo(pseudo);
        if let Some(id) = trouver(etat, pseudo) {
            let nom = etat.nom(id);
            if id == etat.moi {
                return Err("C'est toi.".into());
            }
            if self.bloques.contains(&id) {
                return Err(format!("Tu as bloqué {nom}. Débloque d'abord cette personne."));
            }
            if etat.amis.contains(&id) {
                return Err(format!("{nom} est déjà dans tes amis."));
            }
            if self.recues.contains(&id) {
                return Err(format!("{nom} t'a déjà envoyé une demande : accepte-la."));
            }
        }
        if self.envoyees.iter().any(|p| limites::cle_pseudo(p) == cle) {
            return Err(format!("Demande déjà envoyée à {pseudo}."));
        }
        let nom = trouver(etat, pseudo).map(|id| etat.nom(id)).or_else(|| {
            exemple::COMPTES.iter().find(|c| limites::cle_pseudo(c) == cle).map(|c| (*c).into())
        });
        let Some(nom) = nom else {
            return Err(format!("Aucun compte ne porte le pseudo « {pseudo} »."));
        };
        self.envoyees.push(nom.clone());
        Ok(format!("Demande envoyée à {nom}."))
    }

    pub fn ecrire(&mut self, avec: IdUtilisateur, heure: &str, texte: &str, apercu: &str) {
        let mut conversation = self.retirer_conversation(avec);
        conversation.messages.push(message(true, heure, texte));
        conversation.apercu = apercu.to_string().into();
        self.conversations.insert(0, conversation);
    }

    /// Retire la conversation de la liste, ou en prépare une vide.
    fn retirer_conversation(&mut self, avec: IdUtilisateur) -> Conversation {
        match self.conversations.iter().position(|c| c.avec == avec) {
            Some(i) => self.conversations.remove(i),
            None => Conversation { avec, apercu: "".into(), non_lus: 0, messages: Vec::new() },
        }
    }

    pub fn lire(&mut self, avec: IdUtilisateur, cx: &mut Context<Self>) {
        for c in self.conversations.iter_mut().filter(|c| c.avec == avec && c.non_lus > 0) {
            c.non_lus = 0;
            cx.notify();
        }
    }
}

/// Retire la personne des amis. Avec `bloquer`, elle ne peut plus écrire ni demander.
pub(super) fn retirer(etat: &Entity<Etat>, qui: IdUtilisateur, bloquer: bool, cx: &mut App) {
    let relations = relations(etat, cx);
    relations.update(cx, |r, cx| {
        r.recues.retain(|id| *id != qui);
        if bloquer {
            r.conversations.retain(|c| c.avec != qui);
            if !r.bloques.contains(&qui) {
                r.bloques.push(qui);
            }
        }
        if r.appel == Some(qui) {
            r.appel = None;
        }
        cx.notify();
    });
    etat.update(cx, |e, cx| {
        e.amis.retain(|id| *id != qui);
        cx.notify();
    });
}

pub(super) fn accepter(etat: &Entity<Etat>, qui: IdUtilisateur, cx: &mut App) {
    relations(etat, cx).update(cx, |r, cx| {
        r.recues.retain(|id| *id != qui);
        cx.notify();
    });
    etat.update(cx, |e, cx| {
        if !e.amis.contains(&qui) {
            e.amis.push(qui);
        }
        cx.notify();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exemple::{ZELIE, etat};

    #[test]
    fn demandes_refusees_et_acceptees() {
        let mut e = etat();
        e.amis = vec![ZELIE];
        let mut r = Relations::default();
        for refuse in ["", "a", "a b", "alexis", "zelie", "Personne"] {
            assert!(r.demander(refuse, &e).is_err(), "{refuse:?}");
        }
        assert!(r.demander(" @lulu ", &e).is_ok());
        assert!(r.demander("Lulu", &e).is_err(), "deux fois");
        assert_eq!(r.envoyees, ["Lulu"]);
    }

    #[test]
    fn ecrire_remonte_la_conversation() {
        let mut r = Relations::default();
        r.ecrire(ZELIE, "1:00", "a", "a");
        r.ecrire(IdUtilisateur(3), "1:01", "b", "b");
        r.ecrire(ZELIE, "1:02", "c", "c");
        assert_eq!(r.conversations[0].avec, ZELIE);
        assert_eq!(r.conversations[0].messages.len(), 2);
        assert_eq!(r.conversations.len(), 2);
    }
}
