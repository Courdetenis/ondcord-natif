use crate::{Geste, Horodatage, IdFichier, IdSalon, IdServeur, IdSon, IdUtilisateur, Secret};
use serde::{Deserialize, Serialize};

/// Accès à un salon vocal. L'identité LiveKit est l'identifiant de l'utilisateur en texte.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccesVocal {
    pub url: String,
    /// Limité à ce salon, valable 10 minutes pour se connecter.
    pub jeton: Secret,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EtatVocal {
    pub micro_coupe: bool,
    pub sourdine: bool,
    /// Icône d'enceinte à côté du pseudo.
    pub sur_enceintes: bool,
    pub partage: bool,
    pub camera: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresenceVocale {
    pub salon: IdSalon,
    pub utilisateur: IdUtilisateur,
    pub depuis: Horodatage,
    pub etat: EtatVocal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CouleurPad {
    Ciel,
    Soleil,
    Bonbon,
    Menthe,
    Corail,
    Lavande,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Son {
    pub id: IdSon,
    pub serveur: IdServeur,
    pub nom: String,
    /// Nom d'une icône Phosphor.
    pub icone: String,
    pub couleur: CouleurPad,
    pub position: u32,
    pub duree_ms: u32,
    /// Opus, déjà ramené au volume commun.
    pub fichier: IdFichier,
    /// Ce que tout le monde fait quand il se joue. `None` : rien.
    #[serde(default)]
    pub reaction: Option<Geste>,
    pub ajoute_par: IdUtilisateur,
}

/// Partie `infos` de l'envoi. Le fichier d'origine est dans la partie `fichier`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AjoutSon {
    pub nom: String,
    pub icone: String,
    pub couleur: CouleurPad,
    pub debut_ms: u32,
    pub fin_ms: u32,
    /// De 0 à [`SON_VOLUME_MAX`](crate::limites::SON_VOLUME_MAX), appliqué après la mise au volume
    /// commun, sous le même plafond. 1 : volume commun.
    #[serde(default = "volume_commun")]
    pub volume: f32,
    /// `None` : aucune. L'application propose d'abord [`Geste::d_un_son`].
    #[serde(default)]
    pub reaction: Option<Geste>,
}

fn volume_commun() -> f32 {
    1.
}
