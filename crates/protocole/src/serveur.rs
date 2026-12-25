use crate::{Horodatage, IdFichier, IdSalon, IdServeur, IdUtilisateur};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ambiance {
    #[default]
    Cassis,
    LaitFraise,
    Caramel,
    BleuNuit,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageServeur {
    Fromage,
    Canape,
    Feu,
    Clap,
    Envoyee(IdFichier),
}

/// Du moins puissant au plus puissant : l'ordre sert aux contrôles de droits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Membre,
    Administrateur,
    Proprietaire,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Serveur {
    pub id: IdServeur,
    pub nom: String,
    pub image: ImageServeur,
    pub ambiance: Ambiance,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Membre {
    pub serveur: IdServeur,
    pub utilisateur: IdUtilisateur,
    pub role: Role,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decor {
    #[default]
    Salon,
    Campement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GenreSalon {
    Texte,
    Vocal { decor: Decor },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Salon {
    pub id: IdSalon,
    pub serveur: IdServeur,
    pub nom: String,
    pub genre: GenreSalon,
    pub position: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreationServeur {
    pub nom: String,
    pub image: ImageServeur,
    pub ambiance: Ambiance,
    /// Amis ajoutés tout de suite comme membres.
    pub inviter: Vec<IdUtilisateur>,
}

/// Les champs absents ne changent pas.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModificationServeur {
    pub nom: Option<String>,
    pub image: Option<ImageServeur>,
    pub ambiance: Option<Ambiance>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreationSalon {
    pub nom: String,
    pub genre: GenreSalon,
}

/// Les champs absents ne changent pas.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModificationSalon {
    pub nom: Option<String>,
    /// Refusé pour un salon texte.
    pub decor: Option<Decor>,
}

/// Tous les salons du serveur, dans le nouvel ordre.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrdreSalons {
    pub salons: Vec<IdSalon>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangementRole {
    pub role: Role,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreationInvitation {
    pub utilisations: Option<u32>,
    pub duree_s: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Invitation {
    pub code: String,
    pub serveur: IdServeur,
    pub par: IdUtilisateur,
    pub utilisations_restantes: Option<u32>,
    pub expire_le: Option<Horodatage>,
}

/// Visible sans compte, par qui possède le code (maquette 11).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApercuInvitation {
    pub par: String,
    pub bonhomme: crate::Bonhomme,
    pub serveur: String,
    pub image: ImageServeur,
    pub membres: u32,
    pub en_vocal: u32,
}
