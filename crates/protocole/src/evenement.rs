use crate::*;
use serde::{Deserialize, Serialize};

/// Ce que le client envoie par le WebSocket.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MessageClient {
    /// Toujours le premier message. Le jeton n'est jamais dans l'URL.
    Bonjour {
        version: u32,
        jeton: Secret,
        /// Dernier numéro reçu, pour reprendre après une coupure.
        dernier_evenement: Option<u64>,
    },
    EntrainDEcrire {
        salon: IdSalon,
    },
    EtatVocal {
        etat: EtatVocal,
    },
    JouerSon {
        son: IdSon,
    },
    /// Dans le salon vocal où je suis. Un par seconde ; au-delà, ignoré sans erreur.
    Geste {
        geste: Geste,
    },
    Activite {
        activite: Option<String>,
        /// Un serveur d'avant l'Alpha 0.6.1 l'ignore.
        #[serde(default)]
        activite_depuis: Option<Horodatage>,
    },
    /// Dans une conversation privée où quelqu'un appelle.
    RefuserAppel {
        salon: IdSalon,
    },
}

/// Ce que le serveur envoie par le WebSocket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[expect(clippy::large_enum_variant, reason = "un à la fois, jamais gardé en nombre")]
pub enum MessageServeur {
    /// La suite des événements arrive juste après.
    Bienvenue,
    /// Reprise impossible : redemander l'état complet, puis se reconnecter avec son numéro.
    Resynchroniser,
    Evenement(Evenement),
    Ephemere {
        contenu: Ephemere,
    },
    Erreur {
        erreur: Erreur,
    },
}

/// Conservé par le serveur et renvoyé à la reconnexion.
///
/// Les numéros croissent, mais avec des trous : le serveur n'envoie que ce que la personne a le
/// droit de voir. Un trou n'est donc pas une perte.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Evenement {
    pub numero: u64,
    pub contenu: ContenuEvenement,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "genre", rename_all = "snake_case")]
pub enum ContenuEvenement {
    MessageCree {
        message: Message,
    },
    /// Texte ou réactions.
    MessageModifie {
        message: Message,
    },
    MessageSupprime {
        salon: IdSalon,
        message: IdMessage,
    },
    LectureChangee {
        lecture: Lecture,
    },
    ConversationOuverte {
        conversation: ConversationPrivee,
    },

    UtilisateurChange {
        utilisateur: Utilisateur,
    },
    RelationChangee {
        relation: Relation,
    },
    RelationSupprimee {
        avec: IdUtilisateur,
    },

    ServeurChange {
        serveur: Serveur,
    },
    /// Supprimé, quitté ou exclu.
    ServeurRetire {
        serveur: IdServeur,
    },
    MembreChange {
        membre: Membre,
    },
    MembreRetire {
        serveur: IdServeur,
        utilisateur: IdUtilisateur,
    },
    SalonChange {
        salon: Salon,
    },
    CategorieChange {
        categorie: Categorie,
    },
    /// Ses salons remontent au-dessus des catégories.
    CategorieSupprimee {
        serveur: IdServeur,
        categorie: IdCategorie,
    },
    /// Le sien seulement. Tout vide : revenu au réglage de départ.
    ReglageChange {
        reglage: ReglageNotification,
    },
    SalonSupprime {
        serveur: IdServeur,
        salon: IdSalon,
    },

    SonChange {
        son: Son,
    },
    SonSupprime {
        serveur: IdServeur,
        son: IdSon,
    },
    AutocollantChange {
        autocollant: Autocollant,
    },
    AutocollantSupprime {
        serveur: IdServeur,
        autocollant: IdAutocollant,
    },

    VocalRejoint {
        presence: PresenceVocale,
    },
    VocalChange {
        presence: PresenceVocale,
    },
    VocalQuitte {
        salon: IdSalon,
        utilisateur: IdUtilisateur,
    },
}

/// Sans numéro et jamais renvoyé : périmé après une coupure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "genre", rename_all = "snake_case")]
pub enum Ephemere {
    Ecrit {
        salon: IdSalon,
        utilisateur: IdUtilisateur,
    },
    /// Chaque client le joue depuis son cache.
    SonJoue {
        salon: IdSalon,
        son: IdSon,
        par: IdUtilisateur,
    },
    /// Envoyé à toutes les personnes du salon vocal, `par` compris.
    Geste {
        salon: IdSalon,
        par: IdUtilisateur,
        geste: Geste,
    },
    /// Sonne tant que `par` est seul en vocal dans cette conversation privée.
    AppelEntrant {
        salon: IdSalon,
        par: IdUtilisateur,
    },
    AppelRefuse {
        salon: IdSalon,
        par: IdUtilisateur,
    },
}

/// Tout ce qu'il faut pour afficher l'application, messages exceptés.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EtatComplet {
    /// À renvoyer dans [`MessageClient::Bonjour`].
    pub dernier_evenement: u64,
    pub moi: IdUtilisateur,
    pub utilisateurs: Vec<Utilisateur>,
    pub relations: Vec<Relation>,
    pub serveurs: Vec<Serveur>,
    pub membres: Vec<Membre>,
    pub categories: Vec<Categorie>,
    pub salons: Vec<Salon>,
    pub conversations: Vec<ConversationPrivee>,
    pub lectures: Vec<Lecture>,
    pub sons: Vec<Son>,
    #[serde(default)]
    pub autocollants: Vec<Autocollant>,
    pub vocaux: Vec<PresenceVocale>,
    pub reglages: Vec<ReglageNotification>,
    /// Mon bonhomme vient d'une conversion et je ne l'ai pas refait : proposer le créateur.
    #[serde(default)]
    pub bonhomme_converti: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aller_retour_json() {
        let evenement = MessageServeur::Evenement(Evenement {
            numero: 7,
            contenu: ContenuEvenement::SalonChange {
                salon: Salon {
                    id: IdSalon(3),
                    serveur: IdServeur(1),
                    nom: "Le Canapé".into(),
                    genre: GenreSalon::Vocal { decor: Decor::Salon },
                    position: 0,
                    categorie: Some(IdCategorie(2)),
                    reserve_a: None,
                    places: Some(4),
                },
            },
        });
        let json = serde_json::to_string(&evenement).unwrap();
        assert_eq!(serde_json::from_str::<MessageServeur>(&json).unwrap(), evenement);
    }

    #[test]
    fn un_secret_ne_se_journalise_pas() {
        let bonjour = MessageClient::Bonjour {
            version: VERSION,
            jeton: Secret("motsecret".into()),
            dernier_evenement: None,
        };
        assert!(!format!("{bonjour:?}").contains("motsecret"));
    }

    #[test]
    fn code_erreur_inconnu() {
        let erreur: Erreur =
            serde_json::from_str(r#"{"code":"nouveau_code","message":"x"}"#).unwrap();
        assert_eq!(erreur.code, CodeErreur::Interne);
    }

    #[test]
    fn rouvrir_un_salon_n_est_pas_ne_rien_changer() {
        let lire = |json| serde_json::from_str::<ModificationSalon>(json).unwrap();
        assert_eq!(lire("{}").reserve_a, None);
        assert_eq!(lire(r#"{"reserve_a":null}"#).reserve_a, Some(None));
        let demande = ModificationSalon { reserve_a: Some(None), ..Default::default() };
        let json = serde_json::to_string(&demande).unwrap();
        assert_eq!(lire(&json).reserve_a, Some(None));
        let json = serde_json::to_string(&ModificationSalon::default()).unwrap();
        assert_eq!(lire(&json).reserve_a, None);
    }
}
