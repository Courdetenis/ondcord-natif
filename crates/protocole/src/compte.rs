use crate::{Bonhomme, Horodatage, IdFichier, IdServeur, IdUtilisateur};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Mot de passe ou jeton. Son contenu n'apparaît jamais dans un journal.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Presence {
    EnLigne,
    Absent,
    NePasDeranger,
    /// Vu par les autres comme `HorsLigne`. Seule la personne elle-même reçoit cette valeur.
    Invisible,
    HorsLigne,
}

/// Ce que tout le monde peut voir d'une personne.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Utilisateur {
    pub id: IdUtilisateur,
    pub pseudo: String,
    pub description: String,
    pub bonhomme: Bonhomme,
    /// Remplace le bonhomme comme avatar, jamais dans la vue Salon.
    pub photo: Option<IdFichier>,
    pub presence: Presence,
    pub activite: Option<String>,
    pub vu_le: Option<Horodatage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Inscription {
    pub invitation: String,
    pub pseudo: String,
    pub mot_de_passe: Secret,
    pub email: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Connexion {
    pub pseudo: String,
    pub mot_de_passe: Secret,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    /// À envoyer dans `Authorization: Bearer`.
    pub jeton: Secret,
    pub utilisateur: Utilisateur,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisponibilitePseudo {
    pub libre: bool,
}

/// Les champs absents ne changent pas.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModificationProfil {
    pub pseudo: Option<String>,
    pub description: Option<String>,
    pub bonhomme: Option<Bonhomme>,
    pub presence: Option<Presence>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangementMotDePasse {
    pub ancien: Secret,
    pub nouveau: Secret,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EtatRelation {
    DemandeEnvoyee,
    DemandeRecue,
    Ami,
    /// Bloqué par soi. L'autre personne n'en est pas informée.
    Bloque,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Relation {
    pub avec: IdUtilisateur,
    pub etat: EtatRelation,
    pub depuis: Horodatage,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemandeAmi {
    pub pseudo: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profil {
    pub utilisateur: Utilisateur,
    pub serveurs_en_commun: Vec<IdServeur>,
    pub amis_depuis: Option<Horodatage>,
}
