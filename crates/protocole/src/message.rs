use crate::{
    Horodatage, IdAutocollant, IdFichier, IdMessage, IdSalon, IdServeur, IdUtilisateur, Secret,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PieceJointe {
    pub fichier: IdFichier,
    /// Nom d'origine, pour l'affichage seulement.
    pub nom: String,
    /// Type constaté par le serveur, pas celui annoncé par le client.
    pub type_mime: String,
    pub octets: u64,
    pub largeur: Option<u32>,
    pub hauteur: Option<u32>,
    pub duree_ms: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reaction {
    /// Un émoji, ou le nom d'une icône Phosphor.
    pub symbole: String,
    pub par: Vec<IdUtilisateur>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub id: IdMessage,
    pub salon: IdSalon,
    pub auteur: IdUtilisateur,
    /// Markdown simple. Une mention s'écrit `<@identifiant>`.
    pub texte: String,
    pub mentions: Vec<IdUtilisateur>,
    pub reponse_a: Option<IdMessage>,
    pub pieces_jointes: Vec<PieceJointe>,
    #[serde(default)]
    pub gif: Option<Gif>,
    #[serde(default)]
    pub autocollant: Option<AutocollantEnvoye>,
    pub reactions: Vec<Reaction>,
    pub envoye_le: Horodatage,
    pub modifie_le: Option<Horodatage>,
    #[serde(default)]
    pub epingle: bool,
    /// Reprise de [`EnvoiMessage::cle`], pour remplacer l'affichage provisoire.
    pub cle: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvoiMessage {
    /// Aléatoire, choisie par le client. Renvoyer la même clé après une coupure ne crée pas de doublon.
    pub cle: String,
    pub texte: String,
    pub reponse_a: Option<IdMessage>,
    pub pieces_jointes: Vec<IdFichier>,
    /// Le texte peut alors être vide.
    #[serde(default)]
    pub gif: Option<Gif>,
    /// Du serveur de ce salon. Dans une conversation privée, d'un serveur où la personne est.
    /// Le texte peut alors être vide.
    #[serde(default)]
    pub autocollant: Option<IdAutocollant>,
}

/// Image prête à envoyer, partagée par les membres d'un serveur.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Autocollant {
    pub id: IdAutocollant,
    pub serveur: IdServeur,
    pub nom: String,
    pub fichier: IdFichier,
    pub largeur: u32,
    pub hauteur: u32,
    pub ajoute_par: IdUtilisateur,
}

/// Dans un message : reste après la suppression de l'autocollant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutocollantEnvoye {
    pub nom: String,
    pub fichier: IdFichier,
    pub largeur: u32,
    pub hauteur: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModificationMessage {
    pub texte: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageMessages {
    /// Du plus ancien au plus récent.
    pub messages: Vec<Message>,
    pub reste_avant: bool,
}

/// Un GIF de KLIPY. Ses règles : adresses jamais réécrites, chargées par chaque application, sans
/// copie. Voir [`gif_valide`](crate::limites::gif_valide).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gif {
    pub adresse: String,
    /// Le même, plus petit, pour la grille de recherche.
    pub apercu: String,
    pub description: String,
    /// Taille de `adresse` ; l'aperçu a les mêmes proportions.
    pub largeur: u32,
    pub hauteur: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageGifs {
    pub gifs: Vec<Gif>,
    pub reste_apres: bool,
}

/// De quoi interroger KLIPY depuis l'application. Tout membre du serveur peut la lire.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleGifs {
    pub cle: Secret,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationPrivee {
    pub salon: IdSalon,
    pub avec: IdUtilisateur,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Lecture {
    pub salon: IdSalon,
    pub dernier_lu: Option<IdMessage>,
    pub non_lus: u32,
    pub mentions: u32,
}
