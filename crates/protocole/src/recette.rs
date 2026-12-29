//! Recette d'un bonhomme V8 : des noms de pièces et trois couleurs. Mêmes clés et mêmes valeurs
//! que `reference/ondavatar.js` et `reference/ondvie.js`.
use serde::{Deserialize, Serialize};

macro_rules! choix {
    ($(#[$doc:meta])* $nom:ident { $($variante:ident => $cle:literal, $texte:literal;)* }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $nom { $(#[serde(rename = $cle)] $variante),* }

        impl $nom {
            pub const TOUS: &[Self] = &[$(Self::$variante),*];

            /// Nom dans le JSON.
            pub const fn cle(self) -> &'static str {
                match self { $(Self::$variante => $cle),* }
            }

            /// Nom affiché.
            pub const fn nom(self) -> &'static str {
                match self { $(Self::$variante => $texte),* }
            }
        }
    };
}

/// Les curseurs vont de `-REGLAGE_MAX` à `REGLAGE_MAX`.
pub const REGLAGE_MAX: i8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Recette {
    /// Version du format, pour convertir plus tard.
    pub version: u8,
    pub style: Famille,
    pub tete: FormeTete,
    /// Corps, seconde couleur, accent.
    pub c1: Couleur,
    pub c2: Couleur,
    pub c3: Couleur,
    pub motif: Motif,
    pub yeux: Yeux,
    pub sourcils: Sourcils,
    pub nez: Nez,
    pub bouche: Bouche,
    pub oreilles: Oreilles,
    pub chapeau: Chapeau,
    pub extra: Extra,
    pub tenue: Tenue,
    pub sig: Signature,
    pub fin: Finition,
    pub effet: Effet,
    /// Taille, écart et hauteur des yeux.
    pub yt: i8,
    pub ye: i8,
    pub yh: i8,
    /// Taille du nez, hauteur du nez et de la bouche.
    pub nt: i8,
    pub nh: i8,
}

impl Default for Recette {
    fn default() -> Self {
        Self::de(Famille::Laine)
    }
}

impl Recette {
    /// Change de famille en gardant le reste. La signature d'une autre famille est remplacée.
    pub fn avec_famille(self, style: Famille) -> Self {
        Self { style, ..self }.corrige()
    }

    /// Remet la signature dans sa famille et les curseurs dans leurs bornes.
    pub fn corrige(mut self) -> Self {
        let signatures = self.style.signatures();
        if !signatures.contains(&self.sig) {
            self.sig = signatures[0];
        }
        for v in [&mut self.yt, &mut self.ye, &mut self.yh, &mut self.nt, &mut self.nh] {
            *v = (*v).clamp(-REGLAGE_MAX, REGLAGE_MAX);
        }
        self
    }

    /// Le serveur refuse ce qui n'est pas déjà correct. Les noms inconnus échouent à la lecture.
    pub fn est_valide(self) -> bool {
        self.version == 1 && self == self.corrige()
    }
}

choix!(Famille {
    Laine => "laine", "Laine";
    Circuit => "circuit", "Circuit";
    Papier => "papier", "Papier";
    Pixel => "pixel", "Pixel";
    Poils => "poils", "Boule de poils";
    Doudou => "doudou", "Doudou ailé";
    Mare => "mare", "Mare";
    Bonbon => "bonbon", "Pâtisserie";
    Farceur => "farceur", "Farceurs";
    Mouton => "mouton", "Moutons";
    Esprit => "esprit", "Esprits";
});
choix!(FormeTete {
    Large => "large", "Large";
    Haute => "haute", "Haute";
    Carree => "carree", "Carrée";
    Poire => "poire", "Poire";
});
choix!(Yeux {
    Ronds => "ronds", "Ronds";
    Perles => "perles", "Perles";
    Iris => "iris", "Pétillants";
    Blases => "blases", "Blasés";
    Contents => "contents", "Contents";
    Cils => "cils", "Cils";
    Boutons => "boutons", "Boutons";
    Etoiles => "etoiles", "Étoiles";
    Fous => "fous", "Foufous";
    Cyclope => "cyclope", "Cyclope";
});
choix!(Sourcils {
    Rien => "rien", "Aucun";
    Doux => "doux", "Doux";
    Faches => "faches", "Fâchés";
    Inquiets => "inquiets", "Inquiets";
    Epais => "epais", "Épais";
});
choix!(Nez {
    Rien => "rien", "Aucun";
    Rond => "rond", "Rond";
    Truffe => "truffe", "Truffe";
    Museau => "museau", "Museau";
    Groin => "groin", "Groin";
    Bec => "bec", "Bec";
    Long => "long", "Long";
    Moustaches => "moustaches", "Moustaches";
});
choix!(Bouche {
    Sourire => "sourire", "Sourire";
    Chat => "chat", "Chat";
    Grand => "grand", "Hilare";
    Lapin => "lapin", "Quenottes";
    Crocs => "crocs", "Crocs";
    Langue => "langue", "Langue";
    Moue => "moue", "Moue";
});
choix!(Oreilles {
    Rien => "rien", "Aucune";
    Pointues => "pointues", "Pointues";
    Lapin => "lapin", "Lapin";
    Ours => "ours", "Ours";
    Tombantes => "tombantes", "Tombantes";
    Cornes => "cornes", "Cornes";
    Belier => "belier", "Bélier";
    Antennes => "antennes", "Antennes";
});
choix!(Chapeau {
    Rien => "rien", "Rien";
    Casquette => "casquette", "Casquette";
    Bonnet => "bonnet", "Bonnet";
    Couronne => "couronne", "Couronne";
    Haut => "haut", "Haut-de-forme";
    Sorcier => "sorcier", "Sorcier";
    Audio => "audio", "Casque audio";
    Course => "course", "Pilote";
    Pousse => "pousse", "Pousse";
    Oeuf => "oeuf", "Œuf au plat";
    Fete => "fete", "Fête";
    Noeud => "noeud", "Nœud";
});
choix!(Extra {
    Rien => "rien", "Rien";
    Joues => "joues", "Joues roses";
    Rondes => "rondes", "Lunettes";
    Soleil => "soleil", "Soleil";
    Cache => "cache", "Cache-œil";
    Masque => "masque", "Bandit";
    Moustache => "moustache", "Moustache";
});
choix!(Tenue {
    Rien => "rien", "Rien";
    Raye => "raye", "Rayures";
    Combi => "combi", "Combi";
    Echarpe => "echarpe", "Écharpe";
    Cape => "cape", "Cape";
    Papillon => "papillon", "Nœud pap";
});
choix!(Motif {
    Uni => "uni", "Uni";
    Clair => "clair", "Ventre clair";
    Taches => "taches", "Taches";
    Tigre => "tigre", "Tigré";
    Moitie => "moitie", "Moitié";
});
choix!(Finition {
    Normal => "normal", "Normale";
    Givre => "givre", "Givrée";
    Or => "or", "Dorée";
    Holo => "holo", "Holo";
    Cosmos => "cosmos", "Cosmique";
});
choix!(Effet {
    Auto => "auto", "Selon le perso";
    Rien => "rien", "Aucun";
    Etincelles => "etincelles", "Étincelles";
    Bulles => "bulles", "Bulles";
    Coeurs => "coeurs", "Cœurs";
    Braises => "braises", "Braises";
    Neige => "neige", "Neige";
    Notes => "notes", "Notes";
    Eclairs => "eclairs", "Éclairs";
    Petales => "petales", "Pétales";
    Cosmos => "cosmos", "Cosmos";
});
choix!(Signature {
    Pouf => "pouf", "Sur son pouf";
    Poche => "poche", "Poche cœur";
    Pelote => "pelote", "Pelote";
    Kart => "kart", "Kart";
    Skate => "skate", "Skate";
    Podium => "podium", "Podium";
    Panache => "panache", "Queue touffue";
    Eventail => "eventail", "Queue éventail";
    Pompon => "pompon", "Queue pompon";
    Dragon => "dragon", "Ailes de dragon";
    Ange => "ange", "Ailes de plumes";
    Sans => "sans", "Sans ailes";
    Touffe => "touffe", "Grosse queue";
    Gemme => "gemme", "Gemme";
    Grelot => "grelot", "Grelot";
    Plume => "plume", "Ailes plume";
    Chauve => "chauve", "Ailes de nuit";
    Fee => "fee", "Ailes de fée";
    Nenuphar => "nenuphar", "Nénuphar";
    Feuille => "feuille", "Feuille parapluie";
    Bulles => "bulles", "Bulles";
    Cupcake => "cupcake", "Cupcake";
    Donut => "donut", "Donut";
    Cornet => "cornet", "Cornet";
    Flamme => "flamme", "Flamme";
    Goutte => "goutte", "Goutte";
    Eclair => "eclair", "Éclair";
    Plante => "plante", "Plante";
    Flotte => "flotte", "Il flotte";
    Nuage => "nuage", "Sur un nuage";
    Clochette => "clochette", "Clochette";
    Vague => "vague", "Eau";
    Braise => "braise", "Feu";
    Bourgeon => "bourgeon", "Plante";
    Astre => "astre", "Astre";
    Ombre => "ombre", "Ombre";
});
choix!(
    /// Les douze couleurs, nommées par leur valeur comme dans la référence.
    Couleur {
    Rouge => "#ff5a4f", "Rouge";
    Orange => "#ff8f2e", "Orange";
    Jaune => "#ffcb2e", "Jaune";
    Vert => "#35bf74", "Vert";
    Turquoise => "#25c4c1", "Turquoise";
    Ciel => "#55b4ff", "Ciel";
    Bleu => "#3f63f0", "Bleu";
    Violet => "#8d5cf0", "Violet";
    Rose => "#ff82bd", "Rose";
    Creme => "#fff0d8", "Crème";
    Chocolat => "#8a5540", "Chocolat";
    Nuit => "#3d3556", "Nuit";
});
impl Couleur {
    /// `0xRRGGBB`
    pub const fn rvb(self) -> u32 {
        match self {
            Self::Rouge => 0xff5a4f,
            Self::Orange => 0xff8f2e,
            Self::Jaune => 0xffcb2e,
            Self::Vert => 0x35bf74,
            Self::Turquoise => 0x25c4c1,
            Self::Ciel => 0x55b4ff,
            Self::Bleu => 0x3f63f0,
            Self::Violet => 0x8d5cf0,
            Self::Rose => 0xff82bd,
            Self::Creme => 0xfff0d8,
            Self::Chocolat => 0x8a5540,
            Self::Nuit => 0x3d3556,
        }
    }
}
impl Famille {
    /// Les signatures de la famille ; la première est celle par défaut.
    pub const fn signatures(self) -> &'static [Signature] {
        use Signature as S;
        match self {
            Self::Laine => &[S::Pouf, S::Poche, S::Pelote],
            Self::Circuit => &[S::Kart, S::Skate, S::Podium],
            Self::Papier => &[S::Panache, S::Eventail, S::Pompon],
            Self::Pixel => &[S::Dragon, S::Ange, S::Sans],
            Self::Poils => &[S::Touffe, S::Gemme, S::Grelot],
            Self::Doudou => &[S::Plume, S::Chauve, S::Fee],
            Self::Mare => &[S::Nenuphar, S::Feuille, S::Bulles],
            Self::Bonbon => &[S::Cupcake, S::Donut, S::Cornet],
            Self::Farceur => &[S::Flamme, S::Goutte, S::Eclair, S::Plante],
            Self::Mouton => &[S::Flotte, S::Nuage, S::Clochette],
            Self::Esprit => &[S::Vague, S::Braise, S::Bourgeon, S::Astre, S::Ombre],
        }
    }
}
impl Recette {
    /// Le bonhomme de départ de chaque famille.
    pub const fn de(style: Famille) -> Self {
        match style {
            Famille::Laine => Self {
                style: Famille::Laine,
                tete: FormeTete::Poire,
                yeux: Yeux::Perles,
                sourcils: Sourcils::Rien,
                nez: Nez::Rond,
                bouche: Bouche::Sourire,
                oreilles: Oreilles::Ours,
                chapeau: Chapeau::Rien,
                extra: Extra::Joues,
                tenue: Tenue::Raye,
                motif: Motif::Clair,
                fin: Finition::Normal,
                effet: Effet::Auto,
                c1: Couleur::Turquoise,
                c2: Couleur::Creme,
                c3: Couleur::Orange,
                sig: Signature::Pouf,
                version: 1,
                yt: 0,
                ye: 0,
                yh: 0,
                nt: 0,
                nh: 0,
            },
            Famille::Circuit => Self {
                style: Famille::Circuit,
                tete: FormeTete::Large,
                yeux: Yeux::Ronds,
                sourcils: Sourcils::Rien,
                nez: Nez::Truffe,
                bouche: Bouche::Grand,
                oreilles: Oreilles::Pointues,
                chapeau: Chapeau::Course,
                extra: Extra::Rien,
                tenue: Tenue::Combi,
                motif: Motif::Clair,
                fin: Finition::Normal,
                effet: Effet::Auto,
                c1: Couleur::Orange,
                c2: Couleur::Creme,
                c3: Couleur::Bleu,
                sig: Signature::Kart,
                version: 1,
                yt: 0,
                ye: 0,
                yh: 0,
                nt: 0,
                nh: 0,
            },
            Famille::Papier => Self {
                style: Famille::Papier,
                tete: FormeTete::Large,
                yeux: Yeux::Ronds,
                sourcils: Sourcils::Rien,
                nez: Nez::Museau,
                bouche: Bouche::Sourire,
                oreilles: Oreilles::Pointues,
                chapeau: Chapeau::Rien,
                extra: Extra::Rien,
                tenue: Tenue::Echarpe,
                motif: Motif::Clair,
                fin: Finition::Normal,
                effet: Effet::Auto,
                c1: Couleur::Rouge,
                c2: Couleur::Creme,
                c3: Couleur::Turquoise,
                sig: Signature::Panache,
                version: 1,
                yt: 0,
                ye: 0,
                yh: 0,
                nt: 0,
                nh: 0,
            },
            Famille::Pixel => Self {
                style: Famille::Pixel,
                tete: FormeTete::Large,
                yeux: Yeux::Perles,
                sourcils: Sourcils::Rien,
                nez: Nez::Museau,
                bouche: Bouche::Crocs,
                oreilles: Oreilles::Cornes,
                chapeau: Chapeau::Rien,
                extra: Extra::Joues,
                tenue: Tenue::Rien,
                motif: Motif::Clair,
                fin: Finition::Normal,
                effet: Effet::Auto,
                c1: Couleur::Vert,
                c2: Couleur::Creme,
                c3: Couleur::Rouge,
                sig: Signature::Dragon,
                version: 1,
                yt: 0,
                ye: 0,
                yh: 0,
                nt: 0,
                nh: 0,
            },
            Famille::Poils => Self {
                style: Famille::Poils,
                tete: FormeTete::Large,
                yeux: Yeux::Iris,
                sourcils: Sourcils::Rien,
                nez: Nez::Truffe,
                bouche: Bouche::Chat,
                oreilles: Oreilles::Pointues,
                chapeau: Chapeau::Rien,
                extra: Extra::Joues,
                tenue: Tenue::Papillon,
                motif: Motif::Uni,
                fin: Finition::Normal,
                effet: Effet::Auto,
                c1: Couleur::Creme,
                c2: Couleur::Rose,
                c3: Couleur::Ciel,
                sig: Signature::Touffe,
                version: 1,
                yt: 0,
                ye: 0,
                yh: 0,
                nt: 0,
                nh: 0,
            },
            Famille::Doudou => Self {
                style: Famille::Doudou,
                tete: FormeTete::Large,
                yeux: Yeux::Perles,
                sourcils: Sourcils::Rien,
                nez: Nez::Museau,
                bouche: Bouche::Sourire,
                oreilles: Oreilles::Tombantes,
                chapeau: Chapeau::Rien,
                extra: Extra::Joues,
                tenue: Tenue::Papillon,
                motif: Motif::Clair,
                fin: Finition::Normal,
                effet: Effet::Auto,
                c1: Couleur::Violet,
                c2: Couleur::Creme,
                c3: Couleur::Jaune,
                sig: Signature::Plume,
                version: 1,
                yt: 0,
                ye: 0,
                yh: 0,
                nt: 0,
                nh: 0,
            },
            Famille::Mare => Self {
                style: Famille::Mare,
                tete: FormeTete::Poire,
                yeux: Yeux::Blases,
                sourcils: Sourcils::Rien,
                nez: Nez::Rien,
                bouche: Bouche::Langue,
                oreilles: Oreilles::Rien,
                chapeau: Chapeau::Rien,
                extra: Extra::Joues,
                tenue: Tenue::Rien,
                motif: Motif::Clair,
                fin: Finition::Normal,
                effet: Effet::Auto,
                c1: Couleur::Vert,
                c2: Couleur::Creme,
                c3: Couleur::Rouge,
                sig: Signature::Nenuphar,
                version: 1,
                yt: 0,
                ye: 0,
                yh: 0,
                nt: 0,
                nh: 0,
            },
            Famille::Bonbon => Self {
                style: Famille::Bonbon,
                tete: FormeTete::Large,
                yeux: Yeux::Iris,
                sourcils: Sourcils::Rien,
                nez: Nez::Rien,
                bouche: Bouche::Chat,
                oreilles: Oreilles::Ours,
                chapeau: Chapeau::Rien,
                extra: Extra::Joues,
                tenue: Tenue::Rien,
                motif: Motif::Uni,
                fin: Finition::Normal,
                effet: Effet::Auto,
                c1: Couleur::Rose,
                c2: Couleur::Creme,
                c3: Couleur::Turquoise,
                sig: Signature::Cupcake,
                version: 1,
                yt: 0,
                ye: 0,
                yh: 0,
                nt: 0,
                nh: 0,
            },
            Famille::Farceur => Self {
                style: Famille::Farceur,
                tete: FormeTete::Large,
                yeux: Yeux::Ronds,
                sourcils: Sourcils::Faches,
                nez: Nez::Rien,
                bouche: Bouche::Crocs,
                oreilles: Oreilles::Rien,
                chapeau: Chapeau::Rien,
                extra: Extra::Rien,
                tenue: Tenue::Cape,
                motif: Motif::Uni,
                fin: Finition::Normal,
                effet: Effet::Auto,
                c1: Couleur::Orange,
                c2: Couleur::Jaune,
                c3: Couleur::Turquoise,
                sig: Signature::Flamme,
                version: 1,
                yt: 0,
                ye: 0,
                yh: 0,
                nt: 0,
                nh: 0,
            },
            Famille::Mouton => Self {
                style: Famille::Mouton,
                tete: FormeTete::Large,
                yeux: Yeux::Blases,
                sourcils: Sourcils::Rien,
                nez: Nez::Rien,
                bouche: Bouche::Moue,
                oreilles: Oreilles::Belier,
                chapeau: Chapeau::Rien,
                extra: Extra::Joues,
                tenue: Tenue::Rien,
                motif: Motif::Uni,
                fin: Finition::Normal,
                effet: Effet::Auto,
                c1: Couleur::Rose,
                c2: Couleur::Creme,
                c3: Couleur::Jaune,
                sig: Signature::Flotte,
                version: 1,
                yt: 0,
                ye: 0,
                yh: 0,
                nt: 0,
                nh: 0,
            },
            Famille::Esprit => Self {
                style: Famille::Esprit,
                tete: FormeTete::Large,
                yeux: Yeux::Iris,
                sourcils: Sourcils::Rien,
                nez: Nez::Rien,
                bouche: Bouche::Chat,
                oreilles: Oreilles::Rien,
                chapeau: Chapeau::Rien,
                extra: Extra::Joues,
                tenue: Tenue::Rien,
                motif: Motif::Clair,
                fin: Finition::Normal,
                effet: Effet::Auto,
                c1: Couleur::Turquoise,
                c2: Couleur::Creme,
                c3: Couleur::Violet,
                sig: Signature::Vague,
                version: 1,
                yt: 0,
                ye: 0,
                yh: 0,
                nt: 0,
                nh: 0,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_famille_part_d_une_recette_valide() {
        for f in Famille::TOUS {
            let r = Recette::de(*f);
            assert!(r.est_valide() && r.style == *f, "{}", f.cle());
            let texte = serde_json::to_string(&r).unwrap();
            assert_eq!(serde_json::from_str::<Recette>(&texte).unwrap(), r);
        }
    }

    #[test]
    fn refuse_les_valeurs_inconnues_et_hors_bornes() {
        let r = Recette::default();
        assert!(!Recette { yt: 4, ..r }.est_valide());
        assert!(
            !Recette { sig: Signature::Kart, ..r }.est_valide(),
            "signature d'une autre famille"
        );
        assert_eq!(Recette { sig: Signature::Kart, ..r }.corrige().sig, Signature::Pouf);
        let texte = serde_json::to_string(&r).unwrap().replace("#25c4c1", "#25c4c2");
        assert!(serde_json::from_str::<Recette>(&texte).is_err());
    }
}

/// Un bonhomme d'avant la V8 devient un perso de laine : couleur la plus proche, même accessoire.
impl From<crate::ancien::AncienBonhomme> for Recette {
    fn from(b: crate::ancien::AncienBonhomme) -> Self {
        use crate::ancien::{Accessoire as A, CouleurAccessoire as Ca, CouleurCorps as Cc, Regard};
        let corps = match b.corps {
            Cc::Corail => 0xFFA19C,
            Cc::Ciel => 0x8FD3FF,
            Cc::Soleil => 0xFFDD7E,
            Cc::Menthe => 0xA5EBCB,
            Cc::Bonbon => 0xFFB6D6,
            Cc::Creme => 0xFFF0D6,
            Cc::Pomme => 0xCDEB9B,
            Cc::Lavande => 0xC9B0FF,
        };
        let c3 = b.couleur_accessoire.map(|c| match c {
            Ca::Marine => Couleur::Bleu,
            Ca::Brique => Couleur::Rouge,
            Ca::Bonbon => Couleur::Rose,
            Ca::Soleil => Couleur::Jaune,
            Ca::Menthe => Couleur::Turquoise,
            Ca::Ciel => Couleur::Ciel,
            Ca::Lavande => Couleur::Violet,
            Ca::Blanc => Couleur::Creme,
        });
        let base = Self::de(Famille::Laine);
        let mut r = Self {
            c1: Couleur::proche(corps),
            c3: c3.unwrap_or(base.c3),
            yeux: match b.regard {
                Regard::Grands => Yeux::Perles,
                Regard::Malin | Regard::Fatigue => Yeux::Blases,
                Regard::Content => Yeux::Contents,
            },
            sourcils: if b.regard == Regard::Malin { Sourcils::Doux } else { Sourcils::Rien },
            ..base
        };
        // Un corps crème sur un ventre crème ne se verrait pas.
        if r.c1 == r.c2 {
            r.c2 = Couleur::Chocolat;
        }
        match b.accessoire {
            None => {}
            Some(A::Casquette) => r.chapeau = Chapeau::Casquette,
            Some(A::Casque) => r.chapeau = Chapeau::Audio,
            Some(A::Oreilles) => r.oreilles = Oreilles::Pointues,
            Some(A::Antennes) => r.oreilles = Oreilles::Antennes,
            Some(A::Feuille) => r.chapeau = Chapeau::Pousse,
            Some(A::Lunettes) => r.extra = Extra::Rondes,
            Some(A::Noeud) => r.chapeau = Chapeau::Noeud,
            Some(A::Cornes) => r.oreilles = Oreilles::Cornes,
            Some(A::Bonnet) => r.chapeau = Chapeau::Bonnet,
        }
        r
    }
}
impl Couleur {
    /// La couleur la plus proche parmi les douze, d'abord par la teinte : les anciens corps sont
    /// des pastels, et la distance directe les ramènerait tous au crème.
    fn proche(rvb: u32) -> Self {
        let teinte = |c: u32| {
            let v = [c >> 16 & 255, c >> 8 & 255, c & 255].map(|v| v as i32);
            let (max, min) = (v[0].max(v[1]).max(v[2]), v[0].min(v[1]).min(v[2]));
            let d = max - min;
            // Trop pâle pour avoir une teinte.
            if d < 45 {
                return None;
            }
            let part = if max == v[0] {
                60 * (v[1] - v[2]) / d
            } else if max == v[1] {
                120 + 60 * (v[2] - v[0]) / d
            } else {
                240 + 60 * (v[0] - v[1]) / d
            };
            Some(part.rem_euclid(360))
        };
        let Some(h) = teinte(rvb) else { return Self::Creme };
        let ecart = |c: &Self| match (c, teinte(c.rvb())) {
            (Self::Creme | Self::Chocolat | Self::Nuit, _) | (_, None) => i32::MAX,
            (_, Some(v)) => (v - h).abs().min(360 - (v - h).abs()),
        };
        Self::TOUS.iter().copied().min_by_key(ecart).unwrap_or(Self::Creme)
    }
}

#[cfg(test)]
mod tests_conversion {
    use super::*;
    use crate::ancien::{Accessoire, AncienBonhomme as Bonhomme, CouleurCorps, Regard};

    #[test]
    fn chaque_ancien_bonhomme_devient_une_recette_valide() {
        let couleurs: Vec<_> = CouleurCorps::TOUS
            .iter()
            .map(|c| Recette::from(Bonhomme { corps: *c, ..Bonhomme::default() }).c1)
            .collect();
        use Couleur as C;
        let voulu = [C::Rouge, C::Jaune, C::Ciel, C::Vert, C::Rose, C::Creme, C::Jaune, C::Violet];
        assert_eq!(couleurs, voulu);
        for corps in CouleurCorps::TOUS {
            for regard in Regard::TOUS {
                for accessoire in Accessoire::TOUS.iter().copied().map(Some).chain([None]) {
                    let (corps, regard) = (*corps, *regard);
                    let r: Recette =
                        Bonhomme { corps, regard, accessoire, ..Bonhomme::default() }.into();
                    assert!(r.est_valide() && r.style == Famille::Laine && r.c1 != r.c2);
                }
            }
        }
    }
}
