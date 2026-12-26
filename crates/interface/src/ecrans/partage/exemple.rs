//! Ce que le média fournira : les sources, l'état du flux, l'incrustation du jeu.

use std::sync::{Arc, LazyLock};

use gpui_kit::{Global, Image, ImageFormat, ImageSource};

// `etat::png!` résout son chemin depuis le fichier appelant : inutilisable dans un sous-dossier.
macro_rules! png {
    ($chemin:literal) => {{
        static IMAGE: LazyLock<Arc<Image>> = LazyLock::new(|| {
            let octets =
                include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/", $chemin));
            Arc::new(Image::from_bytes(ImageFormat::Png, octets.to_vec()))
        });
        ImageSource::Image(IMAGE.clone())
    }};
}

/// Vignette d'une source à partager.
#[derive(Clone)]
pub(super) enum Vignette {
    Image(ImageSource),
    /// Fenêtre de texte, dessinée.
    Lignes,
}

pub(super) struct Source {
    pub nom: &'static str,
    pub vignette: Vignette,
}

pub(super) fn image_du_jeu() -> ImageSource {
    png!("exemples/course.png")
}

pub(super) fn sources() -> Vec<Source> {
    let source = |nom, vignette| Source { nom, vignette };
    vec![
        source("Turbo Colline", Vignette::Image(image_du_jeu())),
        source("Navigateur", Vignette::Lignes),
        source("Éditeur de code", Vignette::Lignes),
        source("Écran entier", Vignette::Image(png!("partage/ecran-entier.png"))),
    ]
}

/// Texte affiché par le jeu, par-dessus son image.
pub(super) const RANG: &str = "2e sur 8";
pub(super) const TOUR: &str = "Tour 3 sur 5";
pub(super) const VITESSE: &str = "187 km/h";

/// Cas que seuls le média ou le système produiront. Posé par une scène, lu une fois.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Simulation {
    /// La maquette 04, même sous Wayland.
    Vignettes,
    /// Le système choisit la source.
    Systeme,
    AucuneFenetre,
    EncodageLogiciel,
    Demarre,
    ConnexionFaible,
}

impl Global for Simulation {}
