use serde::{Deserialize, Serialize};

/// Les dix gestes du menu, dans l'ordre des touches 1 à 9 puis 0 (maquette 55). Servent aussi de
/// réaction à un son.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Geste {
    Salut,
    Rire,
    Danse,
    Sursaut,
    Applaudir,
    Saut,
    Coeur,
    Gg,
    Facepalm,
    Etirement,
}

impl Geste {
    pub const TOUS: &[Self] = &[
        Self::Salut,
        Self::Rire,
        Self::Danse,
        Self::Sursaut,
        Self::Applaudir,
        Self::Saut,
        Self::Coeur,
        Self::Gg,
        Self::Facepalm,
        Self::Etirement,
    ];

    pub const fn nom(self) -> &'static str {
        match self {
            Self::Salut => "Coucou",
            Self::Rire => "Rire",
            Self::Danse => "Danser",
            Self::Sursaut => "Sursaut",
            Self::Applaudir => "Applaudir",
            Self::Saut => "Sauter",
            Self::Coeur => "Cœur",
            Self::Gg => "GG",
            Self::Facepalm => "La honte",
            Self::Etirement => "S'étirer",
        }
    }

    /// Réaction proposée à l'ajout d'un son, et donnée à ceux d'avant la V8.
    pub const fn d_un_son(duree_ms: u32) -> Self {
        if duree_ms > 3_000 { Self::Danse } else { Self::Sursaut }
    }
}
