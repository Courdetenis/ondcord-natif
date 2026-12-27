use crate::{Horodatage, IdFichier, IdMessage, IdSalon, IdUtilisateur};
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
    pub reactions: Vec<Reaction>,
    pub envoye_le: Horodatage,
    pub modifie_le: Option<Horodatage>,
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

/// Résultat de recherche. Le serveur interroge le service de GIF : personne d'autre ne voit qui cherche.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gif {
    /// Valable une heure après la recherche.
    pub id: String,
    pub description: String,
    /// Taille de l'aperçu.
    pub largeur: u32,
    pub hauteur: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageGifs {
    pub gifs: Vec<Gif>,
    pub reste_apres: bool,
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
