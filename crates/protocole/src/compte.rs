use crate::{Horodatage, IdFichier, IdServeur, IdUtilisateur, Recette};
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
    pub bonhomme: Recette,
    /// Remplace le bonhomme comme avatar, jamais dans la vue Salon.
    pub photo: Option<IdFichier>,
    pub presence: Presence,
    pub activite: Option<String>,
    /// Début de l'activité. Absent avec un serveur ou une application d'avant l'Alpha 0.6.1.
    #[serde(default)]
    pub activite_depuis: Option<Horodatage>,
    /// Écrit par la personne, avec un émoji. Vide : pas de statut.
    pub statut: Option<String>,
    pub vu_le: Option<Horodatage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Inscription {
    /// Rejoint ce serveur en arrivant. Obligatoire seulement quand [`OptionsInscription::courriel`]
    /// est faux : sans courriel à confirmer, le code reste la seule barrière.
    #[serde(default)]
    pub invitation: Option<String>,
    pub pseudo: String,
    pub mot_de_passe: Secret,
    /// Obligatoire quand [`OptionsInscription::courriel`] est vrai.
    pub email: Option<String>,
}

/// Ce que ce serveur demande pour s'inscrire. Public.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct OptionsInscription {
    /// Le serveur sait envoyer du courriel : adresse à confirmer, invitation facultative.
    pub courriel: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReponseInscription {
    /// Compte créé tout de suite.
    Session(Session),
    /// Un code à six chiffres est parti par courriel.
    Confirmation(ConfirmationAttendue),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfirmationAttendue {
    /// Identifie l'inscription en attente. À garder pour reprendre après une fermeture.
    pub jeton: Secret,
    pub expire_le: Horodatage,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfirmationCourriel {
    pub jeton: Secret,
    pub code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenvoiCourriel {
    pub jeton: Secret,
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
    /// Refusé si [`Recette::est_valide`] est faux.
    pub bonhomme: Option<Recette>,
    pub presence: Option<Presence>,
    /// Avec `presence` : revient à « en ligne » à cette heure. Absent : jusqu'au prochain choix.
    pub presence_jusqu_a: Option<Horodatage>,
    /// Chaîne vide : efface le statut.
    pub statut: Option<String>,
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
    /// Note privée de qui demande. Jamais envoyée à une autre personne.
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModificationNote {
    pub note: String,
}
