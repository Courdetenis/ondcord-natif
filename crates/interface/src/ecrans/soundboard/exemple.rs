//! Données des maquettes 02 et 03, pour les photos.

use protocole::Geste;

use super::{Son, mesure::Volume};
use crate::theme::CouleurPad::{self, Ciel, Lavande, Menthe, Rose, Saumon, Soleil};

pub(super) fn sons() -> Vec<Son> {
    let liste: [(&str, &str, CouleurPad); 21] = [
        ("Décollage", "airplane", Ciel),
        ("Ding", "bell", Lavande),
        ("Meuh", "cow", Saumon),
        ("Victoire", "confetti", Menthe),
        ("Fail", "skull", Rose),
        ("Alerte", "siren", Soleil),
        ("Plouf", "drop", Ciel),
        ("Allô", "phone-call", Lavande),
        ("Mouette", "bird", Ciel),
        ("Klaxon", "car-profile", Lavande),
        ("Bouh", "ghost", Saumon),
        ("Suspense", "piano-keys", Menthe),
        ("Go go go", "rocket", Rose),
        ("Ouin", "baby", Soleil),
        ("Il est parti", "door-open", Ciel),
        ("Splotch", "egg-crack", Lavande),
        ("Tic tac", "clock-countdown", Ciel),
        ("Ba dum", "guitar", Lavande),
        ("Malaise", "microphone-stage", Saumon),
        ("À table", "cooking-pot", Menthe),
        ("Crac", "lightning", Rose),
    ];
    (0..)
        .zip(liste)
        .map(|(id, (nom, icone, couleur))| {
            let (duree_ms, reaction) = (1_500, reaction(nom));
            Son { id, nom: nom.into(), icone, couleur, reaction, duree_ms }
        })
        .collect()
}

/// Les réactions des sons d'exemple ; les autres n'en ont pas.
fn reaction(nom: &str) -> Option<Geste> {
    match nom {
        "Victoire" => Some(Geste::Gg),
        "Fail" | "Malaise" => Some(Geste::Facepalm),
        "Meuh" | "Ba dum" => Some(Geste::Rire),
        "Go go go" => Some(Geste::Danse),
        "Klaxon" | "Bouh" | "Alerte" | "Crac" => Some(Geste::Sursaut),
        _ => None,
    }
}

/// Courbe de « Kiwi joue Klaxon ».
pub(super) const COURBE_JOUE: [u8; 10] = [22, 77, 40, 25, 46, 33, 87, 41, 57, 68];

/// Fichier de la maquette 03.
pub(super) const FICHIER: &str = "trompette-triste.mp3";
pub(super) const DUREE: f32 = 8.0;
/// Découpe de la maquette : 144 et 378 points sur les 592 de la courbe.
pub(super) const DEBUT: f32 = 144. / 592. * DUREE;
pub(super) const FIN: f32 = 378. / 592. * DUREE;

/// Courbe du fichier, hauteurs en centièmes.
pub(super) const COURBE: [u8; 114] = [
    12, 71, 72, 29, 31, 31, 14, 15, 40, 51, 19, 62, 90, 51, 50, 98, 74, 20, 71, 65, 23, 30, 24, 15,
    19, 47, 54, 13, 71, 91, 44, 58, 98, 66, 27, 69, 57, 17, 26, 16, 18, 24, 55, 55, 17, 78, 91, 36,
    66, 96, 58, 33, 67, 49, 13, 22, 16, 20, 30, 62, 55, 25, 85, 89, 27, 72, 93, 49, 37, 62, 41, 13,
    16, 23, 20, 38, 69, 53, 34, 91, 86, 18, 76, 89, 41, 41, 57, 33, 14, 14, 29, 19, 45, 74, 50, 42,
    95, 81, 15, 80, 83, 32, 42, 50, 26, 14, 22, 35, 16, 54, 78, 45, 51, 98,
];

/// Courbe du fichier d'origine. Celle « Dans OndCord » en est la version baissée.
const ORIGINE: [u8; 55] = [
    20, 100, 100, 65, 88, 100, 99, 40, 100, 85, 26, 40, 24, 27, 36, 83, 83, 26, 100, 100, 53, 98,
    100, 87, 49, 100, 73, 20, 33, 24, 30, 46, 94, 83, 38, 100, 100, 40, 100, 100, 74, 56, 93, 61,
    20, 24, 34, 30, 56, 100, 80, 51, 100, 100, 27,
];
/// Hauteur « Dans OndCord » rapportée à l'origine : 9 dB de moins, à l'échelle de la maquette.
const BAISSE: f32 = 0.45;

pub(super) fn volume() -> Volume {
    let courbe = ORIGINE.map(|n| f32::from(n) / 100.).to_vec();
    Volume::exemple(courbe, -5., -9., BAISSE)
}
