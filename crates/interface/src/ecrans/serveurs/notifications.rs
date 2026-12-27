//! Silence, niveaux de notification, pastilles et « marquer comme lu ».

use gpui_kit::{App, Entity};
use protocole::{
    Cible, Horodatage, IdSalon, IdServeur, Message, NiveauNotification as Niveau,
    ReglageNotification,
};

use crate::{dates, etat::Etat};

pub(super) const SANS_FIN: Horodatage = Horodatage::MAX;

impl Etat {
    /// Le réglage gardé, ou celui de départ.
    pub(crate) fn reglage(&self, cible: Cible) -> ReglageNotification {
        self.reglages.iter().find(|r| r.cible == cible).cloned().unwrap_or(ReglageNotification {
            cible,
            niveau: None,
            silence_jusqu_a: None,
            ignorer_tous: false,
        })
    }

    fn en_silence(&self, cible: Cible) -> bool {
        // shortcut: un silence qui expire ne se voit qu'au dessin suivant ; minuterie si ça gêne.
        self.reglage(cible).silence_jusqu_a.is_some_and(|fin| fin > dates::maintenant())
    }

    fn serveur_de(&self, salon: IdSalon) -> Option<IdServeur> {
        self.salon(salon).map(|s| s.serveur)
    }

    /// Le salon ou son serveur est en silence : grisé, sans pastille sauf mention.
    pub(crate) fn silencieux(&self, salon: IdSalon) -> bool {
        self.en_silence(Cible::Salon(salon))
            || self.serveur_de(salon).is_some_and(|s| self.en_silence(Cible::Serveur(s)))
    }

    pub(crate) fn serveur_silencieux(&self, serveur: IdServeur) -> bool {
        self.en_silence(Cible::Serveur(serveur))
    }

    /// Le plus précis l'emporte : salon, puis serveur. Sans réglage, les mentions seulement,
    /// comme l'annoncent les réglages de notifications.
    pub(crate) fn niveau(&self, salon: IdSalon) -> Niveau {
        let serveur = self.serveur_de(salon).and_then(|s| self.reglage(Cible::Serveur(s)).niveau);
        self.reglage(Cible::Salon(salon)).niveau.or(serveur).unwrap_or(Niveau::Mentions)
    }

    pub(crate) fn mentions_de(&self, salon: IdSalon) -> u32 {
        self.mentions.iter().find(|(s, _)| *s == salon).map_or(0, |(_, n)| *n)
    }

    pub(crate) fn definir_mentions(&mut self, salon: IdSalon, nombre: u32) {
        self.mentions.retain(|(s, _)| *s != salon);
        if nombre > 0 {
            self.mentions.push((salon, nombre));
        }
    }

    pub(crate) fn ajouter_mention(&mut self, salon: IdSalon) {
        self.definir_mentions(salon, self.mentions_de(salon) + 1);
    }

    /// Ce que montre la pastille d'un salon.
    pub(crate) fn pastille(&self, salon: IdSalon) -> u32 {
        match self.silencieux(salon) {
            true => self.mentions_de(salon),
            false => self.non_lus(salon),
        }
    }

    pub(crate) fn pastille_serveur(&self, serveur: IdServeur) -> u32 {
        self.salons.iter().filter(|s| s.serveur == serveur).map(|s| self.pastille(s.id)).sum()
    }

    /// Vrai si ce message me mentionne, « @tous » et « @ici » ignorés si demandé.
    pub(crate) fn mentionne(&self, message: &Message) -> bool {
        if !message.mentions.contains(&self.moi) {
            return false;
        }
        let ignorer = self.reglage(Cible::Salon(message.salon)).ignorer_tous
            || self
                .serveur_de(message.salon)
                .is_some_and(|s| self.reglage(Cible::Serveur(s)).ignorer_tous);
        let texte = &message.texte;
        let generale = texte.contains("<@tous>") || texte.contains("<@ici>");
        !(ignorer && generale) || texte.contains(&format!("<@{}>", self.moi.0))
    }

    /// `None` : pas de bulle. Sinon, vrai pour une mention.
    pub(crate) fn previent(&self, message: &Message) -> Option<bool> {
        // En silence : la pastille garde les mentions, mais ni son ni bulle.
        if self.silencieux(message.salon) {
            return None;
        }
        let mention = self.mentionne(message);
        match self.niveau(message.salon) {
            Niveau::Rien => None,
            _ if mention => Some(true),
            Niveau::Tout if !message.mentions.contains(&self.moi) => Some(false),
            _ => None,
        }
    }
}

/// Envoie le réglage ; en données d'exemple, l'applique ici.
pub(super) fn regler(etat: &Entity<Etat>, reglage: ReglageNotification, cx: &mut App) {
    match etat.read(cx).client.clone() {
        Some(client) => super::envoyer(etat, client.regler_notifications(reglage), cx, |_, ()| {}),
        None => etat.update(cx, |etat, cx| {
            etat.reglages.retain(|r| r.cible != reglage.cible);
            etat.reglages.push(reglage);
            cx.notify();
        }),
    }
}

/// Change le réglage d'une cible sans perdre le reste.
pub(super) fn changer(
    etat: &Entity<Etat>,
    cible: Cible,
    cx: &mut App,
    changer: impl FnOnce(&mut ReglageNotification),
) {
    let mut reglage = etat.read(cx).reglage(cible);
    changer(&mut reglage);
    regler(etat, reglage, cx);
}

/// Demain à 8 h, heure d'ici.
pub(super) fn demain_8h() -> Horodatage {
    jiff::ZonedDateTime::now()
        .tomorrow()
        .and_then(|j| j.with().hour(8).minute(0).second(0).subsec_nanosecond(0).build())
        .map_or_else(|_| dates::maintenant() + 86_400_000, |j| j.timestamp().as_millisecond())
}

/// Marque lus ces salons jusqu'à leur dernier message.
pub(super) fn marquer_lus(etat: &Entity<Etat>, salons: Vec<IdSalon>, cx: &mut App) {
    let salons: Vec<_> = salons.into_iter().filter(|s| etat.read(cx).non_lus(*s) > 0).collect();
    for salon in salons {
        let Some(client) = etat.read(cx).client.clone() else {
            etat.update(cx, |etat, cx| {
                etat.definir_non_lus(salon, 0);
                cx.notify();
            });
            continue;
        };
        // Le dernier message d'un salon jamais ouvert n'est pas connu : on le demande.
        let demande = client.messages(salon, None, 1);
        super::envoyer(etat, demande, cx, move |etat, page| {
            if let Some(dernier) = page.messages.last() {
                // Sans réponse, le compteur reviendra avec le prochain état.
                drop(client.lire(salon, dernier.id));
                etat.definir_non_lus(salon, 0);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use protocole::{IdMessage, IdUtilisateur};

    use super::*;
    use crate::exemple::{ALEXIS, CANAPES, GENERAL};

    fn message(texte: &str) -> Message {
        Message {
            id: IdMessage(1),
            salon: GENERAL,
            auteur: IdUtilisateur(2),
            texte: texte.into(),
            mentions: vec![ALEXIS],
            reponse_a: None,
            pieces_jointes: Vec::new(),
            gif: None,
            autocollant: None,
            reactions: Vec::new(),
            envoye_le: 0,
            modifie_le: None,
            epingle: false,
            cle: String::new(),
        }
    }

    #[test]
    fn silence_niveau_et_tous() {
        let mut etat = crate::exemple::etat();
        let salon = Cible::Salon(GENERAL);
        etat.definir_non_lus(GENERAL, 4);
        etat.ajouter_mention(GENERAL);
        assert_eq!(etat.pastille(GENERAL), 4);
        let mut r = etat.reglage(Cible::Serveur(CANAPES));
        r.silence_jusqu_a = Some(SANS_FIN);
        r.ignorer_tous = true;
        etat.reglages.push(r);
        assert!(etat.silencieux(GENERAL));
        assert_eq!(etat.pastille(GENERAL), 1, "seules les mentions restent");
        assert_eq!(etat.previent(&message("<@1> viens")), None, "ni son ni bulle en silence");
        etat.reglages.last_mut().unwrap().silence_jusqu_a = None;
        assert_eq!(etat.previent(&message("<@1> viens")), Some(true));
        assert_eq!(etat.previent(&message("<@tous> viens")), None);
        let mut r = etat.reglage(salon);
        r.niveau = Some(Niveau::Rien);
        etat.reglages.push(r);
        assert_eq!(etat.previent(&message("<@1> viens")), None);
        assert!(demain_8h() > dates::maintenant());
    }
}
