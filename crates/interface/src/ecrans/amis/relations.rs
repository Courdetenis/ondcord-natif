//! Demandes, blocages et conversations, comme les écrans de ce groupe les montrent.
//! Suit [`Etat`] et les messages reçus ; sans serveur, tient les données d'exemple.

use std::rc::Rc;

use gpui_kit::{App, AppContext as _, Context, Entity, EntityId, Global, SharedString};
use protocole::{EtatRelation, IdUtilisateur, limites};

use super::exemple;
use crate::{
    branchement::agir,
    ecrans::discussion::Depot,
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
    /// Personne si elle est connue, et pseudo demandé.
    pub envoyees: Vec<(Option<IdUtilisateur>, SharedString)>,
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
    if etat.read(cx).client.is_some() {
        let depot = Depot::de(etat, cx);
        let suivies = cx.new(|cx| {
            let (suivi, lu) = (etat.clone(), depot.clone());
            cx.observe(etat, move |r: &mut Relations, etat, cx| r.suivre(&etat, &lu, cx)).detach();
            cx.observe(&depot, move |r: &mut Relations, depot, cx| r.suivre(&suivi, &depot, cx))
                .detach();
            let mut r = Relations::default();
            r.suivre(etat, &depot, cx);
            r
        });
        cx.set_global(Gardees(etat.entity_id(), suivies.clone()));
        return suivies;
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
    let envoyees = if amis.is_empty() { Vec::new() } else { vec![(None, exemple::ENVOYEE.into())] };
    let nouvelles =
        cx.new(|_| Relations { recues, envoyees, conversations, ..Relations::default() });
    cx.set_global(Gardees(etat.entity_id(), nouvelles.clone()));
    nouvelles
}

/// Changement de compte : plus rien de l'ancien.
pub(crate) fn oublier(cx: &mut App) {
    if cx.has_global::<Gardees>() {
        cx.remove_global::<Gardees>();
    }
}

fn message(de_moi: bool, heure: &str, texte: &str) -> Message {
    Message { de_moi, heure: heure.to_string().into(), corps: analyser(texte, |_| None).into() }
}

/// La personne qui porte ce pseudo, sans tenir compte des accents ni des majuscules.
fn trouver(etat: &Etat, pseudo: &str) -> Option<IdUtilisateur> {
    let cle = limites::cle_pseudo(pseudo);
    etat.utilisateurs.iter().find(|u| limites::cle_pseudo(&u.pseudo) == cle).map(|u| u.id)
}

/// Le pseudo tapé, débarrassé de son `@`, ou ce qu'il faut corriger.
pub(super) fn pseudo_demande(saisi: &str) -> Result<&str, String> {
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
    Ok(pseudo)
}

impl Relations {
    /// Recopie ce que le serveur a dit, la conversation la plus récente en premier.
    fn suivre(&mut self, etat: &Entity<Etat>, depot: &Entity<Depot>, cx: &mut Context<Self>) {
        let lu = etat.read(cx);
        let avec = |voulu| {
            let relations = lu.relations.iter().filter(move |r| r.etat == voulu);
            relations.map(|r| r.avec)
        };
        self.recues = avec(EtatRelation::DemandeRecue).collect();
        self.envoyees =
            avec(EtatRelation::DemandeEnvoyee).map(|id| (Some(id), lu.nom(id))).collect();
        self.bloques = avec(EtatRelation::Bloque).collect();
        let (moi, ouvertes) = (lu.moi, lu.conversations.clone());
        // Le dernier message sert d'aperçu : la première page se lit une fois.
        depot.update(cx, |d, cx| {
            for c in &ouvertes {
                d.preparer(c.salon, moi, cx);
            }
        });
        let (lu, depot) = (etat.read(cx), depot.read(cx));
        let mut conversations: Vec<_> = ouvertes
            .iter()
            .filter(|c| !self.bloques.contains(&c.avec))
            .map(|c| {
                let (quand, apercu) = depot.apercu(c.salon, moi).unwrap_or_default();
                let non_lus = lu.non_lus(c.salon);
                let avec = c.avec;
                (quand, Conversation { avec, apercu, non_lus, messages: Vec::new() })
            })
            .collect();
        conversations.sort_by_key(|(quand, _)| std::cmp::Reverse(*quand));
        self.conversations = conversations.into_iter().map(|(_, c)| c).collect();
        cx.notify();
    }

    /// Envoie une demande d'ami aux comptes d'exemple. Rend le message à afficher.
    pub fn demander(&mut self, saisi: &str, etat: &Etat) -> Result<String, String> {
        let pseudo = pseudo_demande(saisi)?;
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
        if self.envoyees.iter().any(|(_, p)| limites::cle_pseudo(p) == cle) {
            return Err(format!("Demande déjà envoyée à {pseudo}."));
        }
        let nom = trouver(etat, pseudo).map(|id| etat.nom(id)).or_else(|| {
            exemple::COMPTES.iter().find(|c| limites::cle_pseudo(c) == cle).map(|c| (*c).into())
        });
        let Some(nom) = nom else {
            return Err(format!("Aucun compte ne porte le pseudo « {pseudo} »."));
        };
        self.envoyees.push((None, nom.clone()));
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
    if let Some(client) = etat.read(cx).client.clone() {
        let demande = if bloquer { client.bloquer(qui, true) } else { client.retirer_ami(qui) };
        return agir(etat, demande, cx, |_, (), _| {});
    }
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

/// Annule ma demande numéro `rang`.
pub(super) fn annuler(etat: &Entity<Etat>, rang: usize, cx: &mut App) {
    let relations = relations(etat, cx);
    if let Some((Some(qui), _)) = relations.read(cx).envoyees.get(rang) {
        return retirer(etat, *qui, false, cx);
    }
    relations.update(cx, |r, cx| {
        if rang < r.envoyees.len() {
            r.envoyees.remove(rang);
        }
        cx.notify();
    });
}

pub(super) fn debloquer(etat: &Entity<Etat>, qui: IdUtilisateur, cx: &mut App) {
    if let Some(client) = etat.read(cx).client.clone() {
        return agir(etat, client.bloquer(qui, false), cx, |_, (), _| {});
    }
    relations(etat, cx).update(cx, |r, cx| {
        r.bloques.retain(|id| *id != qui);
        cx.notify();
    });
}

pub(super) fn accepter(etat: &Entity<Etat>, qui: IdUtilisateur, cx: &mut App) {
    if let Some(client) = etat.read(cx).client.clone() {
        return agir(etat, client.accepter_ami(qui), cx, |_, (), _| {});
    }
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
        assert_eq!(r.envoyees, [(None, "Lulu".into())]);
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
