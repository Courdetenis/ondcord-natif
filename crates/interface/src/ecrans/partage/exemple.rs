//! Ce que le média fournira : les sources, l'état du flux, l'incrustation du jeu.

use std::sync::{Arc, LazyLock};

use gpui_kit::{Global, Image, ImageFormat, ImageSource, SharedString};
use media_api::ModeSon;

use super::lancer::{Source, Vignette};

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

pub(super) fn image_du_jeu() -> ImageSource {
    png!("exemples/course.png")
}

pub(super) fn sources() -> Vec<Source> {
    let source = |nom: &str, vignette| Source {
        id: String::new(),
        nom: SharedString::new(nom),
        son: ModeSon::Application { processus: 0 },
        vignette,
    };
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
