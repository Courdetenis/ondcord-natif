//! Espaces, rayons et dimensions. Grille de 4 px ; valeurs de `maquettes/html/style.css`.

use gpui_kit::{Pixels, px};

/// `n` pas de la grille de 4 px.
pub fn e(n: f32) -> Pixels {
    px(n * 4.)
}

/// Le `rem` à la taille de texte des maquettes.
pub const REM: Pixels = px(16.);

pub const RAYON_LIGNE: Pixels = px(8.);
pub const RAYON_CONTROLE: Pixels = px(10.);
pub const RAYON_MODALE: Pixels = px(16.);
/// Sélecteur segmenté, étiquette de nom.
pub const RAYON_SEGMENT: Pixels = px(10.);
/// Segment d'un sélecteur, tuile d'icône.
pub const RAYON_PETIT: Pixels = px(7.);
/// Image de serveur, carte d'option, barre d'appel.
pub const RAYON_IMAGE: Pixels = px(12.);

pub const BARRE_TITRE: Pixels = px(36.);
pub const RAIL: Pixels = px(72.);
pub const COLONNE_SALONS: Pixels = px(248.);
pub const PANNEAU_DROIT: Pixels = px(272.);
pub const PANNEAU_PROFIL: Pixels = px(352.);
pub const ENTETE: Pixels = px(52.);

pub const ICONE: Pixels = px(18.);
pub const CONTROLE: Pixels = px(36.);
pub const CONTROLE_GRAND: Pixels = px(40.);
pub const CHAMP: Pixels = px(44.);

/// Tailles de texte et interlignes correspondants.
pub const TEXTE: (Pixels, Pixels) = (px(15.), px(22.));
pub const TEXTE_SECONDAIRE: (Pixels, Pixels) = (px(13.), px(18.));
pub const TEXTE_PASTILLE: (Pixels, Pixels) = (px(14.), px(20.));
pub const TITRE_16: (Pixels, Pixels) = (px(16.), px(24.));
pub const TITRE_18: (Pixels, Pixels) = (px(18.), px(24.));
pub const TITRE_20: (Pixels, Pixels) = (px(20.), px(28.));
pub const TITRE_28: (Pixels, Pixels) = (px(28.), px(36.));
pub const TITRE_36: (Pixels, Pixels) = (px(36.), px(42.));
/// Titre des écrans d'arrivée, et nom de la famille sur le grand perso.
pub const TITRE_44: (Pixels, Pixels) = (px(44.), px(46.));
pub const TITRE_48: (Pixels, Pixels) = (px(48.), px(56.));
/// Nom d'un onglet du créateur.
pub const TEXTE_ONGLET: (Pixels, Pixels) = (px(13.), px(16.));

/// Fond du sticker « Frais » (maquette 24) : aucun corps de bonhomme n'a ce citron pâle.
pub const STICKER_CITRON: u32 = 0xcdeb9b;
