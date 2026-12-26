//! `places.json`, `cadrage.json` et la géométrie du salon. Tout est en pixels du décor d'origine,
//! jusqu'au recadrage.

use std::sync::LazyLock;

use protocole::Decor;
use serde::Deserialize;

/// Places assises par décor.
pub(crate) const PLACES: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Angle {
    Face,
    /// Tourné vers la droite de l'écran.
    Gauche,
    Droite,
}

impl Angle {
    pub const fn nom(self) -> &'static str {
        match self {
            Self::Face => "face",
            Self::Gauche => "gauche",
            Self::Droite => "droite",
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub(crate) struct Place {
    pub x: f32,
    pub y: f32,
    pub echelle: f32,
    pub angle: Angle,
    /// Hauteur du nom, pour le premier rang : au-dessus de sa tête, il
    /// cacherait le visage de derrière.
    pub nom: Option<f32>,
    /// Plus grand : plus près, donc dessiné après.
    pub avant: f32,
}

/// Teinte de nuit : `matrice × calque^gamma`, canaux de 0 à 1.
#[derive(Debug, Default, Clone, Copy, PartialEq, Deserialize)]
pub(crate) struct Teinte {
    pub gamma: [f32; 3],
    /// Une ligne par canal de sortie.
    pub matrice: [[f32; 3]; 3],
}

#[derive(Default, Deserialize)]
struct Teintes {
    salon: Teinte,
    campement: Teinte,
}

#[derive(Default, Deserialize)]
struct Fichier {
    taille: [f32; 2],
    teinte_nuit: Teintes,
    salon: Vec<Place>,
    campement: Vec<Place>,
}

#[derive(Default, Deserialize)]
struct Cadrage {
    ancre: [f32; 2],
    unite: f32,
}

fn lire<T: Default + serde::de::DeserializeOwned>(chemin: &str) -> T {
    // Fichiers intégrés au binaire et vérifiés par les tests.
    crate::fichier(chemin).and_then(|o| serde_json::from_slice(o).ok()).unwrap_or_default()
}

static DECORS: LazyLock<Fichier> = LazyLock::new(|| lire("decors/places.json"));
static CADRAGE: LazyLock<Cadrage> = LazyLock::new(|| lire("bonhommes/cadrage.json"));

/// Les places dans l'ordre : la première personne arrivée prend `places(d)[0]`.
pub(crate) fn places(decor: Decor) -> &'static [Place] {
    match decor {
        Decor::Salon => &DECORS.salon,
        Decor::Campement => &DECORS.campement,
    }
}

pub(crate) fn teinte_nuit(decor: Decor) -> Teinte {
    match decor {
        Decor::Salon => DECORS.teinte_nuit.salon,
        Decor::Campement => DECORS.teinte_nuit.campement,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Rect {
    pub x: f32,
    pub y: f32,
    pub l: f32,
    pub h: f32,
}

/// Le cadrage complet d'un bonhomme assis à cette place.
pub(crate) fn boite(place: &Place) -> Rect {
    let taille = place.echelle / CADRAGE.unite;
    Rect {
        x: place.x - CADRAGE.ancre[0] * taille,
        y: place.y - CADRAGE.ancre[1] * taille,
        l: taille,
        h: taille,
    }
}

/// Point sous lequel pend l'étiquette : le haut de la tête, relevé sur les
/// maquettes, sauf si la place donne une autre hauteur.
pub(crate) fn etiquette(decor: Decor, place: &Place) -> (f32, f32) {
    let hauteur = place.nom.unwrap_or(match decor {
        Decor::Salon => 1.93,
        Decor::Campement => 1.89,
    });
    let penche = match place.angle {
        Angle::Face => 0.,
        Angle::Gauche => -0.124,
        Angle::Droite => 0.124,
    };
    (place.x + penche * place.echelle, place.y - hauteur * place.echelle)
}

/// Du décor à la vue : `vue = origine + point * echelle`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Recadrage {
    pub x: f32,
    pub y: f32,
    pub echelle: f32,
}

impl Recadrage {
    pub fn appliquer(&self, r: Rect) -> Rect {
        Rect {
            x: self.x + r.x * self.echelle,
            y: self.y + r.y * self.echelle,
            l: r.l * self.echelle,
            h: r.h * self.echelle,
        }
    }

    pub fn decor(&self) -> Rect {
        let [l, h] = DECORS.taille;
        self.appliquer(Rect { x: 0., y: 0., l, h })
    }
}

/// Ce qu'un bonhomme assis occupe autour de son point d'assise, en unités :
/// accessoires les plus larges, antennes et pieds qui pendent compris.
const COTE: f32 = 0.92;
const HAUT: f32 = 1.94;
const BAS: f32 = 0.41;

/// Le décor couvre la vue. En hauteur, le milieu de la bande visible sur les
/// maquettes (1120 × 516) reste au milieu, sans découvrir de bord. Si une
/// personne présente sortait du cadre, il glisse, puis recule : le décor ne
/// couvre alors plus toute la vue, et ses bords sont étirés.
pub(crate) fn recadrer(
    decor: Decor,
    largeur: f32,
    hauteur: f32,
    occupees: impl IntoIterator<Item = Place>,
) -> Recadrage {
    let [dl, dh] = DECORS.taille;
    // Gauche, haut, droite, bas de tout le monde.
    let [g, h, d, b] = occupees.into_iter().fold([dl, dh, 0., 0.], |[g, h, d, b], p| {
        let e = p.echelle;
        [g.min(p.x - COTE * e), h.min(p.y - HAUT * e), d.max(p.x + COTE * e), b.max(p.y + BAS * e)]
    });
    let personne = d <= g;
    let mut echelle = (largeur / dl).max(hauteur / dh);
    if !personne {
        echelle = echelle.min(largeur / (d - g)).min(hauteur / (b - h));
    }
    // Décalage des maquettes (0,245 et 0,28 de la hauteur) plus la demi-bande.
    let milieu = match decor {
        Decor::Salon => 0.5547,
        Decor::Campement => 0.5897,
    };
    // Sur un axe : garder tout le monde, puis ne pas découvrir de bord.
    let caler = |voulu: f32, vue: f32, total: f32, debut: f32, fin: f32| {
        let dans_le_cadre =
            if personne { voulu } else { voulu.max(-debut * echelle).min(vue - fin * echelle) };
        let reste = vue - total * echelle;
        if reste >= 0. { reste / 2. } else { dans_le_cadre.clamp(reste, 0.) }
    };
    Recadrage {
        x: caler((largeur - dl * echelle) / 2., largeur, dl, g, d),
        y: caler(hauteur / 2. - milieu * dh * echelle, hauteur, dh, h, b),
        echelle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dix_places_par_decor() {
        for decor in [Decor::Salon, Decor::Campement] {
            assert_eq!(places(decor).len(), PLACES);
            assert!(teinte_nuit(decor).gamma.iter().all(|g| *g > 0.));
        }
        assert!(CADRAGE.unite > 0.);
    }

    #[test]
    fn recadrage_des_maquettes() {
        let salon = recadrer(Decor::Salon, 1120., 516., places(Decor::Salon)[..5].iter().copied());
        assert!((salon.y + 204.).abs() < 1., "{}", salon.y);
        let camp =
            recadrer(Decor::Campement, 1120., 516., places(Decor::Campement)[..5].iter().copied());
        assert!((camp.y + 233.4).abs() < 1., "{}", camp.y);
    }

    #[test]
    fn le_decor_couvre_toujours_la_vue() {
        for (l, h) in [(1120., 516.), (400., 900.), (2000., 400.), (1120., 812.)] {
            let d = recadrer(Decor::Salon, l, h, []).decor();
            assert!(d.x <= 0.01 && d.y <= 0.01, "{l} {h}");
            assert!(d.x + d.l >= l - 0.01 && d.y + d.h >= h - 0.01, "{l} {h}");
        }
    }

    /// Zone des maquettes, sans soundboard, étroite, très basse : personne n'est coupé.
    #[test]
    fn personne_n_est_coupe() {
        for decor in [Decor::Salon, Decor::Campement] {
            for (l, h) in [(1120., 516.), (1120., 812.), (600., 700.), (400., 900.), (1600., 400.)]
            {
                for n in [1, 5, PLACES] {
                    let assis = &places(decor)[..n];
                    let cadre = recadrer(decor, l, h, assis.iter().copied());
                    for (i, p) in assis.iter().enumerate() {
                        let e = p.echelle;
                        let r = cadre.appliquer(Rect {
                            x: p.x - COTE * e,
                            y: p.y - HAUT * e,
                            l: 2. * COTE * e,
                            h: (HAUT + BAS) * e,
                        });
                        assert!(
                            r.x >= -0.5
                                && r.y >= -0.5
                                && r.x + r.l <= l + 0.5
                                && r.y + r.h <= h + 0.5,
                            "{decor:?} {l}×{h}, place {} sur {n}: {r:?}",
                            i + 1
                        );
                    }
                }
            }
        }
    }

    /// À la taille des maquettes, dix personnes tiennent sans bandes autour du décor.
    #[test]
    fn dix_personnes_sans_reculer() {
        for decor in [Decor::Salon, Decor::Campement] {
            let cadre = recadrer(decor, 1120., 516., places(decor).iter().copied());
            let d = cadre.decor();
            assert!(d.x <= 0.01 && d.x + d.l >= 1119.99, "{decor:?} {d:?}");
        }
    }
}
