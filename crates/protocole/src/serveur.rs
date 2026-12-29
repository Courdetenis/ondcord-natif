use crate::{Horodatage, IdCategorie, IdFichier, IdSalon, IdServeur, IdUtilisateur};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ambiance {
    #[default]
    Reglisse,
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
    #[serde(default)]
    pub arrive_le: Horodatage,
}

/// Groupe de salons, repliable. L'état replié reste sur chaque ordinateur.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Categorie {
    pub id: IdCategorie,
    pub serveur: IdServeur,
    pub nom: String,
    pub position: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decor {
    #[default]
    Salon,
    Campement,
    Toit,
    Station,
    Lagon,
}
impl Decor {
    pub const TOUS: &[Self] =
        &[Self::Salon, Self::Campement, Self::Toit, Self::Station, Self::Lagon];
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
    /// `None` : au-dessus des catégories.
    pub categorie: Option<IdCategorie>,
    /// Les seules personnes qui le voient, avec les administrateurs. `None` : tout le serveur.
    pub reserve_a: Option<Vec<IdUtilisateur>>,
    /// Places d'un salon vocal, de 1 à [`PERSONNES_EN_VOCAL`](crate::limites::PERSONNES_EN_VOCAL).
    pub places: Option<u32>,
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
    #[serde(default)]
    pub categorie: Option<IdCategorie>,
    #[serde(default)]
    pub reserve_a: Option<Vec<IdUtilisateur>>,
    #[serde(default)]
    pub places: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NomCategorie {
    pub nom: String,
}

/// Les champs absents ne changent pas.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModificationSalon {
    pub nom: Option<String>,
    /// Refusé pour un salon texte.
    pub decor: Option<Decor>,
    pub places: Option<u32>,
    /// Remplace [`Salon::reserve_a`] ; `Some(None)` rouvre le salon à tout le serveur.
    #[serde(default, with = "crate::double_option", skip_serializing_if = "Option::is_none")]
    pub reserve_a: Option<Option<Vec<IdUtilisateur>>>,
}

/// Toutes les catégories et tous les salons du serveur, dans le nouvel ordre.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrdreSalons {
    pub groupes: Vec<GroupeSalons>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupeSalons {
    /// `None` seulement pour le premier groupe.
    pub categorie: Option<IdCategorie>,
    pub salons: Vec<IdSalon>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NouveauProprietaire {
    pub utilisateur: IdUtilisateur,
}

/// Quand prévenir. Au plus précis : le salon passe avant le serveur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NiveauNotification {
    Tout,
    #[default]
    Mentions,
    Rien,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", content = "id", rename_all = "snake_case")]
pub enum Cible {
    Serveur(IdServeur),
    Salon(IdSalon),
}

/// Réglage de notification d'une personne, suivi d'un ordinateur à l'autre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReglageNotification {
    pub cible: Cible,
    /// `None` : comme le serveur pour un salon, tout pour un serveur.
    pub niveau: Option<NiveauNotification>,
    /// Silence jusqu'à cette heure. `i64::MAX` : sans fin.
    pub silence_jusqu_a: Option<Horodatage>,
    pub ignorer_tous: bool,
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
    pub bonhomme: crate::Recette,
    pub serveur: String,
    pub image: ImageServeur,
    pub membres: u32,
    pub en_vocal: u32,
}
