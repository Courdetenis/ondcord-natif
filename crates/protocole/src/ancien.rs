//! Le bonhomme d'avant la V8. Ne sert plus qu'à convertir les comptes en [`Recette`](crate::Recette).

use serde::{Deserialize, Serialize};

/// Déclare une énumération avec son nom JSON.
macro_rules! choix {
    ($(#[$doc:meta])* $nom:ident { $($variante:ident => $calque:literal),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $nom { $(#[serde(rename = $calque)] $variante),* }

        impl $nom {
            pub const TOUS: &[Self] = &[$(Self::$variante),*];
        }
    };
}

choix!(CouleurCorps {
    Corail => "corail", Soleil => "soleil", Ciel => "ciel", Menthe => "menthe",
    Bonbon => "bonbon", Creme => "creme", Pomme => "pomme", Lavande => "lavande",
});
choix!(CouleurJoues {
    Peche => "peche", Abricot => "abricot", Rose => "rose",
    Mauve => "mauve", Miel => "miel", Menthe => "menthe",
});
choix!(Regard {
    Grands => "grands", Malin => "malin", Content => "content", Fatigue => "fatigue",
});
choix!(Accessoire {
    Casquette => "casquette", Casque => "casque", Oreilles => "oreilles",
    Antennes => "antennes", Feuille => "feuille", Lunettes => "lunettes",
    Noeud => "noeud", Cornes => "cornes", Bonnet => "bonnet",
});
choix!(
    /// Pastilles de la maquette 14, dans l'ordre.
    CouleurAccessoire {
        Marine => "marine", Brique => "brique", Bonbon => "bonbon", Soleil => "soleil",
        Menthe => "menthe", Ciel => "ciel", Lavande => "lavande", Blanc => "blanc",
    }
);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct AncienBonhomme {
    pub corps: CouleurCorps,
    pub joues: CouleurJoues,
    pub regard: Regard,
    pub accessoire: Option<Accessoire>,
    /// Absente : couleur d'origine de l'accessoire.
    pub couleur_accessoire: Option<CouleurAccessoire>,
    pub bouche_animee: bool,
}

impl Default for AncienBonhomme {
    fn default() -> Self {
        Self {
            corps: CouleurCorps::Corail,
            joues: CouleurJoues::Peche,
            regard: Regard::Grands,
            accessoire: None,
            couleur_accessoire: None,
            bouche_animee: true,
        }
    }
}
