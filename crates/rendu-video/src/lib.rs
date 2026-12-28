//! Affichage des images vidéo dans GPUI.

mod couleurs;

use gpui_kit::{prelude::*, *};
use image::{Frame, RgbaImage};
use media_api::{ContenuImage, ImageVideo};
use std::sync::Arc;

/// Affiche une suite d'images dans GPUI, sans correctif de GPUI : chaque image est recopiée,
/// l'ancienne est rendue à GPUI.
#[derive(Default)]
pub struct Ecran {
    courante: Option<Arc<RenderImage>>,
}

impl Ecran {
    /// Remplace l'image affichée. La vue qui montre [`Ecran::element`] doit se redessiner ensuite.
    ///
    /// Seulement des images en mémoire centrale, ce que rend toujours la crate `video` : les autres
    /// sont ignorées.
    pub fn presenter(&mut self, image: ImageVideo, window: &mut Window, cx: &mut App) {
        // Les images de la carte graphique n'existent que sous un système à la fois.
        #[allow(irrefutable_let_patterns)]
        let ContenuImage::Nv12(nv12) = &image.contenu else { return };
        if !couleurs::complete(nv12, image.largeur, image.hauteur) {
            return;
        }
        // Avant de convertir : l'ancienne et la neuve ne tiennent jamais ensemble en mémoire.
        self.vider(window, cx);
        let Some(pixels) = couleurs::vers_bgra(nv12, image.largeur, image.hauteur) else { return };
        let Some(pixels) = RgbaImage::from_raw(image.largeur, image.hauteur, pixels) else {
            return;
        };
        self.courante = Some(Arc::new(RenderImage::new(vec![Frame::new(pixels)])));
    }

    /// L'image entière, centrée dans la place donnée par le parent, sans déformation.
    pub fn element(&self, rayon: Pixels) -> impl IntoElement + use<> {
        let image = self.courante.clone();
        let peindre = move |place: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
            let Some(image) = image else { return };
            if place.size.width <= Pixels::ZERO || place.size.height <= Pixels::ZERO {
                return;
            }
            let cadre = ObjectFit::Contain.get_bounds(place, image.size(0));
            // Échec seulement si la carte graphique n'a plus de place : l'image suivante réessaie.
            let _ = window.paint_image(cadre, cadre, rayon.into(), image, 0, false);
        };
        canvas(|_, _, _| (), peindre).size_full()
    }

    /// N'affiche plus rien et rend la mémoire.
    pub fn vider(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(ancienne) = self.courante.take() {
            cx.drop_image(ancienne, Some(window));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Sinon, `test` désigne la macro de GPUI.
    use core::prelude::v1::test;
    use media_api::factice::image_test;

    struct Vue(Ecran);

    impl Render for Vue {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.0.element(px(8.)))
        }
    }

    #[test]
    fn chaque_image_rend_la_precedente() {
        let mut cx = TestAppContext::single();
        let (vue, cx) = cx.add_window_view(|_, _| Vue(Ecran::default()));
        let mut anciennes: Vec<Arc<RenderImage>> = Vec::new();
        for tour in 0..5 {
            vue.update_in(cx, |vue, window, cx| {
                vue.0.presenter(image_test(64, 36, tour, 0), window, cx);
                anciennes.extend(vue.0.courante.clone());
                cx.notify();
            });
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
        let gardees = |cx: &mut VisualTestContext, images: &[Arc<RenderImage>]| {
            cx.update(|window, _| images.iter().filter(|i| window.has_image_atlas_entry(i)).count())
        };
        assert_eq!(gardees(cx, &anciennes), 1);
        vue.update_in(cx, |vue, window, cx| {
            vue.0.vider(window, cx);
            cx.notify();
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(gardees(cx, &anciennes), 0);
    }

    #[test]
    fn les_pixels_de_la_precedente_sont_deja_rendus() {
        let mut cx = TestAppContext::single();
        let (vue, cx) = cx.add_window_view(|_, _| Vue(Ecran::default()));
        let presenter = |cx: &mut VisualTestContext, image: ImageVideo| {
            vue.update_in(cx, |vue, window, cx| {
                vue.0.presenter(image, window, cx);
                cx.notify();
            });
            cx.update(|window, cx| window.draw(cx).clear(cx));
            vue.read_with(cx, |vue, _| vue.0.courante.as_ref().map(Arc::downgrade)).unwrap()
        };
        let premiere = presenter(cx, image_test(64, 36, 0, 0));
        // Seul `Ecran` garde les pixels : les lâcher les libère vraiment.
        assert_eq!(premiere.strong_count(), 1);
        // Une image incomplète laisse la précédente à l'écran.
        let incomplete = ImageVideo { hauteur: 72, ..image_test(64, 36, 1, 0) };
        assert!(presenter(cx, incomplete).ptr_eq(&premiere));
        presenter(cx, image_test(64, 36, 2, 0));
        assert_eq!(premiere.strong_count(), 0);
    }

    /// À lancer seul : le pic de mémoire du processus est la mesure.
    #[test]
    #[ignore = "mesure"]
    fn memoire_images() {
        let mut cx = TestAppContext::single();
        let (vue, cx) = cx.add_window_view(|_, _| Vue(Ecran::default()));
        let image = image_test(1920, 1080, 0, 0);
        let depart = std::time::Instant::now();
        for _ in 0..120 {
            vue.update_in(cx, |vue, window, cx| {
                vue.0.presenter(image.clone(), window, cx);
                cx.notify();
            });
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
        println!("{:.2} ms par image 1080p", depart.elapsed().as_secs_f32() / 0.12);
    }
}
