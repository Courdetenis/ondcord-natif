use crate::Resultat;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Peripherique {
    /// Stable d'un démarrage à l'autre.
    pub id: String,
    pub nom: String,
    pub par_defaut: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Peripheriques {
    pub micros: Vec<Peripherique>,
    pub sorties: Vec<Peripherique>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProfilEcoute {
    #[default]
    Casque,
    /// Anti-écho complet.
    Enceintes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReductionBruit {
    Aucune,
    #[default]
    Douce,
    Forte,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OuvertureMicro {
    #[default]
    Voix,
    /// Suit [`MoteurAudio::touche_parler`].
    Touche,
}

/// Réglage appliqué en bloc, sans couper le son.
#[derive(Debug, Clone, PartialEq)]
pub struct ReglagesAudio {
    /// `None` : périphérique par défaut du système, suivi quand il change.
    pub micro: Option<String>,
    pub sortie: Option<String>,
    pub profil: ProfilEcoute,
    pub bruit: ReductionBruit,
    pub ouverture: OuvertureMicro,
    pub gain_automatique: bool,
    /// De 0 à 2, comme les volumes. 1 ne change rien.
    pub niveau_micro: f32,
}

impl Default for ReglagesAudio {
    fn default() -> Self {
        Self {
            micro: None,
            sortie: None,
            profil: ProfilEcoute::default(),
            bruit: ReductionBruit::default(),
            ouverture: OuvertureMicro::default(),
            gain_automatique: false,
            niveau_micro: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Canal {
    Voix,
    Soundboard,
    Partages,
    /// Identifiant de l'utilisateur. S'ajoute au volume de [`Canal::Voix`].
    Personne(i64),
    /// Le son du partage de cette personne. S'ajoute au volume de [`Canal::Partages`].
    Partage(i64),
}

/// Valeurs crêtes de 0 à 1 depuis la lecture précédente.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NiveauxMicro {
    /// Ce que le micro capte.
    pub capte: f32,
    /// Ce que les autres entendent.
    pub envoye: f32,
    pub parle: bool,
}

/// Micro, traitement de la voix et mixage de tout ce qu'OndCord fait entendre.
///
/// Ces méthodes s'appellent depuis l'interface et ne bloquent jamais le fil audio.
pub trait MoteurAudio: Send {
    fn peripheriques(&self) -> Resultat<Peripheriques>;
    fn regler(&mut self, reglages: ReglagesAudio) -> Resultat<()>;
    fn couper_micro(&mut self, coupe: bool);
    fn sourdine(&mut self, active: bool);
    fn touche_parler(&mut self, appuyee: bool);
    /// De 0 à 2.
    fn volume(&mut self, canal: Canal, volume: f32);
    fn niveaux_micro(&self) -> NiveauxMicro;
    /// Niveau de 0 à 1 d'une personne distante, pour l'onde et la bouche.
    fn niveau_personne(&self, utilisateur: i64) -> f32;
    /// 48 kHz mono. Passe par le même mixage que les voix : l'anti-écho le connaît.
    fn jouer_son(&mut self, echantillons: Arc<[f32]>);
    /// 48 kHz stéréo entrelacée, gauche puis droite. Même volume et sourdine.
    fn jouer_son_stereo(&mut self, echantillons: Arc<[f32]>);
}
