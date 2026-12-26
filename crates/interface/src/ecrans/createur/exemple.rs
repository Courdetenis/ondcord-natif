//! Noms et pastilles des choix, relevés sur les maquettes 12 à 14. Ce sont les teintes des
//! rendus, pas des couleurs d'interface : elles ne suivent ni l'ambiance ni le mode.

use protocole::{Accessoire, CouleurAccessoire, CouleurCorps, CouleurJoues, Regard};

pub(super) fn corps(c: CouleurCorps) -> &'static str {
    use CouleurCorps::*;
    match c {
        Corail => "Corail",
        Soleil => "Soleil",
        Ciel => "Ciel",
        Menthe => "Menthe",
        Bonbon => "Bonbon",
        Creme => "Crème",
        Pomme => "Pomme",
        Lavande => "Lavande",
    }
}

pub(super) fn regard(r: Regard) -> &'static str {
    match r {
        Regard::Grands => "Grands yeux",
        Regard::Malin => "Malin",
        Regard::Content => "Content",
        Regard::Fatigue => "Fatigué",
    }
}

pub(super) fn accessoire(a: Option<Accessoire>) -> &'static str {
    use Accessoire::*;
    match a {
        None => "Rien",
        Some(Casquette) => "Casquette",
        Some(Casque) => "Casque",
        Some(Oreilles) => "Oreilles",
        Some(Antennes) => "Antennes",
        Some(Feuille) => "Feuille",
        Some(Lunettes) => "Lunettes",
        Some(Noeud) => "Nœud",
        Some(Cornes) => "Cornes",
        Some(Bonnet) => "Bonnet",
    }
}

pub(super) fn joues(j: CouleurJoues) -> (&'static str, u32) {
    use CouleurJoues::*;
    match j {
        Peche => ("Pêche", 0xFF9C93),
        Abricot => ("Abricot", 0xFFB38A),
        Rose => ("Rose", 0xFF8DB8),
        Mauve => ("Mauve", 0xE9A0E0),
        Miel => ("Miel", 0xF2C14B),
        Menthe => ("Menthe", 0x9FD8C0),
    }
}

pub(super) fn teinte(c: CouleurAccessoire) -> (&'static str, u32) {
    use CouleurAccessoire::*;
    match c {
        Marine => ("Marine", 0x2C4A6B),
        Brique => ("Brique", 0xD9573F),
        Bonbon => ("Bonbon", 0xFF9CC9),
        Soleil => ("Soleil", 0xFFE066),
        Menthe => ("Menthe", 0x8FE3BE),
        Ciel => ("Ciel", 0x7CCBFF),
        Lavande => ("Lavande", 0xB99BFF),
        Blanc => ("Blanc", 0xFFFFFF),
    }
}
