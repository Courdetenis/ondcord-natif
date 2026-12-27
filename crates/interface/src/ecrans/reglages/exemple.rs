//! Données d'exemple des réglages, pour les photos et les essais.

use protocole::IdUtilisateur;

pub(super) const MICROS: [&str; 3] =
    ["Interface USB, entrée 1", "Micro du casque", "Micro intégré"];
pub(super) const SORTIES: [&str; 3] = ["Casque USB", "Enceintes du bureau", "Sortie HDMI"];
pub(super) const CAMERAS: [&str; 2] = ["Webcam HD USB, 1080p", "Caméra virtuelle"];
pub(super) const BLOQUES: [IdUtilisateur; 1] = [crate::exemple::TIM];
pub(super) const SONS: usize = 21;
/// Consommation relevée dans la page Performances.
pub(super) const MESURES: [(&str, &str); 5] = [
    ("Processeur", "3 %"),
    ("Mémoire", "214 Mo"),
    ("Carte graphique", "6 %"),
    ("Latence", "18 ms"),
    ("Encodeur actif", "Carte graphique, H.264"),
];
pub(super) const RACCOURCIS: [(&str, Option<&str>); 5] = [
    ("Couper le micro", Some("Ctrl+Maj+M")),
    ("Couper le son", Some("Ctrl+Maj+D")),
    ("Parler (appui maintenu)", Some("Verr. maj")),
    ("Jouer le premier son", Some("Alt+1")),
    ("Partager l'écran", None),
];

/// Nombre de barres des courbes de la maquette 07.
pub(super) const BARRES: usize = 155;

/// Voix simulée, de 0 à 1 : la formule de `maquettes/html/gen.mjs`.
fn voix(i: usize, phase: f32) -> f32 {
    let i = i as f32;
    let enveloppe = (i * 0.085 + phase).sin().max(0.).powf(1.5);
    enveloppe * (0.35 + 0.65 * ((i * 1.7 + phase).sin() * (i * 0.6).cos()).abs())
}

/// Barre du micro : sa hauteur, et vrai si c'est surtout le retour des enceintes.
pub(super) fn micro(i: usize) -> (f32, bool) {
    let (moi, retour) = (voix(i, 0.), voix(i, 2.6));
    ((moi * 0.9 + retour * 0.62 + 0.03).min(1.), retour > moi * 0.8 + 0.02)
}

/// Barre entendue par les amis : sa hauteur, et vrai si c'est de la voix.
pub(super) fn amis(i: usize) -> (f32, bool) {
    let parle = voix(i, 0.) * 0.9 > voix(i, 2.6) * 0.8;
    (if parle { voix(i, 0.) * 0.9 + 0.02 } else { 0.02 }, parle)
}

/// Prise à la place du choix de fichier.
pub(super) const PHOTO: &[u8] = include_bytes!("../../../../../assets/exemples/course.png");
