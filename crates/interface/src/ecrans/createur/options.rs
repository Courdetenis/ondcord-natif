//! Ce que le créateur propose et comment une recette change. Rien de visible ici.

use protocole::{
    Bouche, Chapeau, Couleur, Effet, Extra, Famille, Finition, FormeTete, Motif, Nez, Oreilles,
    REGLAGE_MAX, Recette, Sourcils, Tenue, Yeux,
};

/// Ordre de la maquette 12.
pub(super) const FAMILLES: [Famille; 11] = [
    Famille::Poils,
    Famille::Laine,
    Famille::Esprit,
    Famille::Mare,
    Famille::Bonbon,
    Famille::Mouton,
    Famille::Papier,
    Famille::Pixel,
    Famille::Doudou,
    Famille::Circuit,
    Famille::Farceur,
];

/// Les huit palettes de la maquette 49, ramenées aux douze couleurs de la recette.
pub(super) const PALETTES: [(&str, [Couleur; 3]); 8] = {
    use Couleur as C;
    [
        ("Braise", [C::Orange, C::Creme, C::Bleu]),
        ("Orage", [C::Violet, C::Ciel, C::Jaune]),
        ("Lagon", [C::Turquoise, C::Creme, C::Rouge]),
        ("Bonbon", [C::Rose, C::Creme, C::Ciel]),
        ("Citron", [C::Jaune, C::Creme, C::Violet]),
        ("Nuit", [C::Bleu, C::Ciel, C::Jaune]),
        ("Pomme", [C::Vert, C::Creme, C::Rouge]),
        ("Neige", [C::Creme, C::Creme, C::Rose]),
    ]
};

/// Les particules dans l'ordre de la maquette 54, puis « Selon le perso ».
pub(super) const EFFETS: [Effet; 11] = {
    use Effet as E;
    [
        E::Rien,
        E::Etincelles,
        E::Bulles,
        E::Coeurs,
        E::Braises,
        E::Neige,
        E::Notes,
        E::Eclairs,
        E::Petales,
        E::Cosmos,
        E::Auto,
    ]
};

/// Change de famille comme la référence : ce qui est resté au départ de l'ancienne famille prend
/// le départ de la nouvelle, le reste est gardé. La signature repart toujours.
pub(super) fn changer_famille(r: Recette, famille: Famille) -> Recette {
    if r.style == famille {
        return r;
    }
    let (avant, mut apres) = (Recette::de(r.style), Recette::de(famille));
    macro_rules! garder {
        ($($champ:ident)*) => {
            $(if r.$champ != avant.$champ {
                apres.$champ = r.$champ;
            })*
        };
    }
    garder!(tete c1 c2 c3 motif yeux sourcils nez bouche oreilles chapeau extra tenue fin effet
        yt ye yh nt nh);
    apres
}

/// Générateur splitmix64 : un tirage par graine, rejouable dans les essais.
struct Tirage(u64);

impl Tirage {
    fn suivant(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn sous(&mut self, n: u64) -> u64 {
        self.suivant() % n
    }

    fn parmi<T: Copy>(&mut self, liste: &[T]) -> T {
        liste[self.sous(liste.len() as u64) as usize]
    }

    /// Trois fois sur dix, `rien` : un bonhomme chargé de tout se lit mal.
    fn parfois<T: Copy>(&mut self, rien: T, liste: &[T]) -> T {
        if self.sous(10) < 3 { rien } else { self.parmi(liste) }
    }

    /// De −2 à 2, le plus souvent près de zéro, comme la référence.
    fn reglage(&mut self) -> i8 {
        let part = |t: &mut Self| (t.suivant() >> 11) as f64 / (1u64 << 53) as f64;
        (((part(self) + part(self) - 1.) * 2.).round() as i8).clamp(-REGLAGE_MAX, REGLAGE_MAX)
    }
}

/// Un bonhomme entier tiré de la graine, comme `random()` de la référence.
pub(super) fn au_hasard(graine: u64) -> Recette {
    let mut t = Tirage(graine);
    let style = t.parmi(Famille::TOUS);
    let mut couleurs = Couleur::TOUS.to_vec();
    let [mut c1, mut c2, c3] =
        std::array::from_fn(|_| couleurs.swap_remove(t.sous(couleurs.len() as u64) as usize));
    if t.sous(2) == 0 {
        c2 = Couleur::Creme;
    }
    if c1 == c2 {
        c1 = Couleur::Ciel;
    }
    Recette {
        style,
        c1,
        c2,
        c3,
        tete: t.parmi(FormeTete::TOUS),
        motif: t.parmi(Motif::TOUS),
        yeux: t.parmi(Yeux::TOUS),
        sourcils: t.parfois(Sourcils::Rien, Sourcils::TOUS),
        nez: t.parmi(Nez::TOUS),
        bouche: t.parmi(Bouche::TOUS),
        oreilles: t.parmi(Oreilles::TOUS),
        chapeau: t.parfois(Chapeau::Rien, Chapeau::TOUS),
        extra: t.parfois(Extra::Rien, Extra::TOUS),
        tenue: t.parfois(Tenue::Rien, Tenue::TOUS),
        sig: t.parmi(style.signatures()),
        fin: if t.sous(5) < 4 { Finition::Normal } else { t.parmi(Finition::TOUS) },
        effet: t.parmi(Effet::TOUS),
        yt: t.reglage(),
        ye: t.reglage(),
        yh: t.reglage(),
        nt: t.reglage(),
        nh: t.reglage(),
        ..Recette::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn au_hasard_donne_toujours_une_recette_valide() {
        let tires: Vec<_> = (0..20_000).map(au_hasard).collect();
        assert!(tires.iter().all(|r| r.est_valide() && r.c1 != r.c2));
        assert!(Famille::TOUS.iter().all(|f| tires.iter().any(|r| r.style == *f)));
        assert!(Effet::TOUS.iter().all(|e| tires.iter().any(|r| r.effet == *e)));
    }

    #[test]
    fn les_listes_montrees_sont_completes() {
        assert!(Famille::TOUS.iter().all(|f| FAMILLES.contains(f)));
        assert!(Effet::TOUS.iter().all(|e| EFFETS.contains(e)));
    }

    #[test]
    fn changer_de_famille_garde_ce_qu_on_a_choisi() {
        let depart = Recette::de(Famille::Laine);
        assert_eq!(changer_famille(depart, Famille::Poils), Recette::de(Famille::Poils));
        let choisie = Recette { chapeau: Chapeau::Couronne, yt: 2, ..depart };
        let pixel = changer_famille(choisie, Famille::Pixel);
        assert_eq!(
            pixel,
            Recette { chapeau: Chapeau::Couronne, yt: 2, ..Recette::de(Famille::Pixel) }
        );
        assert!(pixel.est_valide());
    }
}
