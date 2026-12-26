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

/// Point sous lequel pend l'étiquette : le haut de la tête, relevé sur les maquettes.
pub(crate) fn etiquette(decor: Decor, place: &Place) -> (f32, f32) {
    let hauteur = match decor {
        Decor::Salon => 1.93,
        Decor::Campement => 1.89,
    };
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

/// Le décor couvre la vue. En hauteur, le milieu de la bande visible sur les
/// maquettes (1120 × 516) reste au milieu, sans découvrir de bord.
// shortcut: une vue bien plus large que 2,3:1 coupe les têtes, à revoir si une disposition le permet.
pub(crate) fn recadrer(decor: Decor, largeur: f32, hauteur: f32) -> Recadrage {
    let [dl, dh] = DECORS.taille;
    let echelle = (largeur / dl).max(hauteur / dh);
    // Décalage des maquettes (0,245 et 0,28 de la hauteur) plus la demi-bande.
    let milieu = match decor {
        Decor::Salon => 0.5547,
        Decor::Campement => 0.5897,
    };
    let y = (hauteur / 2. - milieu * dh * echelle).max(hauteur - dh * echelle).min(0.);
    Recadrage { x: (largeur - dl * echelle) / 2., y, echelle }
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
        let salon = recadrer(Decor::Salon, 1120., 516.);
        assert!((salon.y + 204.).abs() < 1., "{}", salon.y);
        let camp = recadrer(Decor::Campement, 1120., 516.);
        assert!((camp.y + 233.4).abs() < 1., "{}", camp.y);
    }

    #[test]
    fn le_decor_couvre_toujours_la_vue() {
        for (l, h) in [(1120., 516.), (400., 900.), (2000., 400.), (1120., 812.)] {
            let d = recadrer(Decor::Salon, l, h).decor();
            assert!(d.x <= 0.01 && d.y <= 0.01, "{l} {h}");
            assert!(d.x + d.l >= l - 0.01 && d.y + d.h >= h - 0.01, "{l} {h}");
        }
    }

    /// Aux dimensions des maquettes, personne n'est assis hors champ.
    #[test]
    fn tous_les_visages_sont_dans_le_cadre() {
        for decor in [Decor::Salon, Decor::Campement] {
            let cadre = recadrer(decor, 1120., 516.);
            for (i, p) in places(decor).iter().enumerate() {
                // Du haut du crâne au menton.
                let tete = cadre.appliquer(Rect {
                    x: p.x,
                    y: p.y - 1.5 * p.echelle,
                    l: 0.,
                    h: 0.9 * p.echelle,
                });
                assert!(
                    tete.y >= 0. && tete.y + tete.h <= 516.,
                    "{decor:?} place {}: {tete:?}",
                    i + 1
                );
            }
        }
    }
}
