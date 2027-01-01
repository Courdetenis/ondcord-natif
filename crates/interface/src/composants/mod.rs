//! Composants communs : comportement de `gpui-base`, apparence des maquettes.

mod appel;
mod avatar;
mod bouton;
mod champ;
mod commandes;
mod conteneurs;
mod image;
mod jeu;
mod liste;
pub mod menu;
mod message;
mod modale;
pub(crate) mod mouvement;
mod navigation;
mod parcours;
mod saisie;

pub(crate) use appel::bandeau_appel;
pub use appel::*;
pub use avatar::*;
pub use bouton::*;
pub use champ::*;
pub use commandes::*;
pub use conteneurs::*;
pub(crate) use image::ImageAnimee;
pub(crate) use jeu::*;
pub use liste::*;
pub use message::*;
pub use modale::*;

pub(crate) fn initialiser(cx: &mut App) {
    modale::initialiser(cx);
    liste::initialiser(cx);
}
pub use navigation::*;
pub use parcours::*;
pub use saisie::*;

/// Rappel d'un composant quand la personne change sa valeur.
pub(crate) type Changement<T> = std::rc::Rc<dyn Fn(T, &mut gpui_kit::Window, &mut App)>;

use gpui_kit::{
    App, Div, FontFeatures, FontWeight, Hsla, Pixels, Rems, Styled as _, Svg, div, rems, svg,
};

use crate::{jetons, ressources, theme::couleurs};

/// Styles de texte des maquettes.
pub trait Typo: gpui_kit::Styled + Sized {
    /// Taille et interligne, par exemple [`jetons::TEXTE_SECONDAIRE`].
    fn taille(self, (taille, ligne): (Pixels, Pixels)) -> Self {
        self.text_size(a_l_echelle(taille)).line_height(a_l_echelle(ligne))
    }

    /// Bricolage Grotesque 750, largeur 84 % : titres, pseudos, noms de serveur.
    fn titre(self, taille: (Pixels, Pixels)) -> Self {
        self.font_family(ressources::TITRE).font_weight(FontWeight(750.)).taille(taille)
    }

    /// Bricolage Grotesque 800, largeur 78 % : étiquettes jaunes et grands titres du parcours.
    fn titre_etroit(self, taille: (Pixels, Pixels)) -> Self {
        self.font_family(ressources::TITRE_ETROIT)
            .font_weight(FontWeight::EXTRA_BOLD)
            .taille(taille)
    }
}

impl<T: gpui_kit::Styled> Typo for T {}

/// Une hauteur de texte des maquettes, suivie de la taille choisie dans les réglages : la fenêtre
/// donne au `rem` 16 px, plus ou moins ce choix.
pub fn a_l_echelle(hauteur: Pixels) -> Rems {
    rems(hauteur / jetons::REM)
}

/// Racine d'un écran : police, taille, couleur et chiffres à largeur fixe.
pub fn racine(cx: &App) -> Div {
    div()
        .font_family(ressources::TEXTE)
        .font_features(FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
        .taille(jetons::TEXTE)
        .text_color(couleurs(cx).texte)
}

/// Icône Phosphor `regular`, 18 px. La couleur ne s'hérite pas : elle est toujours donnée.
pub fn icone(nom: &str, couleur: Hsla) -> Svg {
    dessin(format!("icones/regular/{nom}.svg"), couleur)
}

/// Version `fill`, pour l'élément sélectionné.
pub fn icone_pleine(nom: &str, couleur: Hsla) -> Svg {
    dessin(format!("icones/fill/{nom}-fill.svg"), couleur)
}

/// L'onde du logo.
pub fn logo(taille: Pixels, couleur: Hsla) -> Svg {
    dessin("logo/onde.svg".into(), couleur).size(taille)
}

fn dessin(chemin: String, couleur: Hsla) -> Svg {
    svg().path(chemin).size(jetons::ICONE).flex_none().text_color(couleur)
}
