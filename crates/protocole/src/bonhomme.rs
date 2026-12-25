use serde::{Deserialize, Serialize};

/// Déclare une énumération dont le nom JSON est aussi celui du calque dans `assets/bonhommes/`.
macro_rules! choix {
    ($(#[$doc:meta])* $nom:ident { $($variante:ident => $calque:literal),* $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $nom { $(#[serde(rename = $calque)] $variante),* }

        impl $nom {
            pub const TOUS: &[Self] = &[$(Self::$variante),*];

            /// Nom utilisé dans les fichiers de calques.
            pub const fn calque(self) -> &'static str {
                match self { $(Self::$variante => $calque),* }
            }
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

impl Accessoire {
    /// Les oreilles et les antennes prennent la couleur du corps.
    pub const fn suit_le_corps(self) -> bool {
        matches!(self, Self::Oreilles | Self::Antennes)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Bonhomme {
    pub corps: CouleurCorps,
    pub joues: CouleurJoues,
    pub regard: Regard,
    pub accessoire: Option<Accessoire>,
    /// Absente : couleur d'origine de l'accessoire.
    pub couleur_accessoire: Option<CouleurAccessoire>,
    pub bouche_animee: bool,
}

impl Default for Bonhomme {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn chaque_choix_a_son_calque() {
        let dossier = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/bonhommes");
        for angle in ["face", "gauche", "droite"] {
            let verifie = |nom: String| {
                assert!(dossier.join(angle).join(&nom).is_file(), "{angle}/{nom} manque");
            };
            for c in CouleurCorps::TOUS {
                verifie(format!("corps-{}.png", c.calque()));
            }
            for j in CouleurJoues::TOUS {
                verifie(format!("joues-{}.png", j.calque()));
            }
            for r in Regard::TOUS {
                verifie(format!("visage-{}-ferme.png", r.calque()));
                verifie(format!("visage-{}-parle.png", r.calque()));
            }
            for a in Accessoire::TOUS {
                if a.suit_le_corps() {
                    for c in CouleurCorps::TOUS {
                        verifie(format!("accessoire-{}-{}.png", a.calque(), c.calque()));
                    }
                } else {
                    verifie(format!("accessoire-{}.png", a.calque()));
                }
            }
        }
    }
}
