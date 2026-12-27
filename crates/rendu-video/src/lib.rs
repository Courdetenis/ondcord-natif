//! Affichage des images vidéo dans GPUI.

use gpui_kit::{prelude::*, *};
use media_api::ImageVideo;
use std::sync::Arc;

/// Affiche une suite d'images dans GPUI, sans correctif de GPUI : chaque image est recopiée,
/// l'ancienne est rendue à GPUI.
#[derive(Default)]
pub struct Ecran {
    courante: Option<Arc<RenderImage>>,
}

impl Ecran {
    /// Remplace l'image affichée. La vue qui montre [`Ecran::element`] doit se redessiner ensuite.
    pub fn presenter(&mut self, _image: ImageVideo, _window: &mut Window, _cx: &mut App) {}

    /// L'image entière, centrée dans la place donnée par le parent, sans déformation.
    pub fn element(&self, rayon: Pixels) -> impl IntoElement + use<> {
        div().size_full().children(
            self.courante
                .clone()
                .map(|image| img(image).size_full().object_fit(ObjectFit::Contain).rounded(rayon)),
        )
    }

    /// N'affiche plus rien et rend la mémoire.
    pub fn vider(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(ancienne) = self.courante.take() {
            cx.drop_image(ancienne, Some(window));
        }
    }
}
