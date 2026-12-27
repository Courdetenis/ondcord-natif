//! Une image, qui bouge si elle en contient plusieurs.

use std::{sync::Arc, time::Duration};

use gpui_kit::{
    App, Corners, ImageSource, ObjectFit, Pixels, RenderImage, Task, Window, canvas, div, img,
    prelude::*,
};

use crate::theme::couleurs;

/// Remplit sa place. GPUI redessinerait toute la vue à la fréquence de l'écran pour un GIF ; ici, la
/// vue se réveille à la durée de chaque image, et jamais fenêtre réduite.
#[derive(IntoElement)]
pub(crate) struct ImageAnimee {
    source: ImageSource,
    rayon: Pixels,
    cadrage: ObjectFit,
}

impl ImageAnimee {
    pub fn new(source: ImageSource, rayon: Pixels, cadrage: ObjectFit) -> Self {
        Self { source, rayon, cadrage }
    }
}

struct Lecture {
    image: Arc<RenderImage>,
    rang: usize,
    reveil: Option<Task<()>>,
}

fn rang(image: &Arc<RenderImage>, window: &mut Window, cx: &mut App) -> usize {
    let debut = || Lecture { image: image.clone(), rang: 0, reveil: None };
    let lecture = window.use_keyed_state("lecture", cx, |_, _| debut());
    let bouge = window.is_visible() && !cx.reduce_motion();
    lecture.update(cx, |lecture, cx| {
        if !Arc::ptr_eq(&lecture.image, image) {
            *lecture = debut();
        }
        if !bouge {
            lecture.reveil = None;
        } else if lecture.reveil.is_none() {
            let duree = Duration::from(image.delay(lecture.rang));
            lecture.reveil = Some(cx.spawn(async move |lecture, cx| {
                cx.background_executor().timer(duree).await;
                let _ = lecture.update(cx, |lecture, cx| {
                    lecture.rang = (lecture.rang + 1) % lecture.image.frame_count();
                    lecture.reveil = None;
                    cx.notify();
                });
            }));
        }
        lecture.rang
    })
}

impl RenderOnce for ImageAnimee {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { source, rayon, cadrage } = self;
        if let ImageSource::Render(image) = &source
            && image.frame_count() > 1
        {
            let (image, rang) = (image.clone(), rang(image, window, cx));
            let peindre = move |place, (), window: &mut Window, _: &mut App| {
                let cadre = cadrage.get_bounds(place, image.size(rang));
                let _ = window.paint_image(place, cadre, Corners::all(rayon), image, rang, false);
            };
            return canvas(|_, _, _| (), peindre).size_full().into_any_element();
        }
        let gris = couleurs(cx).b3;
        let attente = move || div().size_full().rounded(rayon).bg(gris).into_any_element();
        img(source)
            // Sans identifiant, GPUI n'anime pas les GIF d'exemple.
            .id("image")
            .size_full()
            .rounded(rayon)
            .object_fit(cadrage)
            .with_loading(attente)
            .with_fallback(attente)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Context, TestAppContext, WindowVisibility, px};
    use image::{Delay, Frame, RgbaImage};

    use super::*;

    struct Vue(Arc<RenderImage>, usize);

    impl Render for Vue {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.1 += 1;
            let image = ImageSource::Render(self.0.clone());
            div().size_full().child(ImageAnimee::new(image, px(0.), ObjectFit::Cover))
        }
    }

    /// Dix images par seconde font dix dessins, pas soixante, même derrière un jeu, et aucun fenêtre réduite.
    #[gpui_kit::test]
    fn un_gif_ne_redessine_qu_a_chaque_image(cx: &mut TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let image = |_| {
            let duree = Delay::from_numer_denom_ms(100, 1);
            Frame::from_parts(RgbaImage::new(4, 4), 0, 0, duree)
        };
        let gif = Arc::new(RenderImage::new((0..3).map(image).collect::<Vec<_>>()));
        let (vue, cx) = cx.add_window_view(|_, _| Vue(gif, 0));
        cx.update(|window, _| window.activate_window());
        let dessins = |cx: &mut gpui_kit::VisualTestContext| {
            cx.run_until_parked();
            let avant = vue.read_with(cx, |v, _| v.1);
            for _ in 0..100 {
                cx.executor().advance_clock(Duration::from_millis(10));
                cx.run_until_parked();
            }
            vue.read_with(cx, |v, _| v.1) - avant
        };
        let devant = dessins(cx);
        assert!((9..=11).contains(&devant), "{devant} dessins en une seconde");
        cx.deactivate_window();
        let derriere = dessins(cx);
        assert!((9..=11).contains(&derriere), "{derriere} dessins derrière un jeu");
        cx.simulate_visibility_change(WindowVisibility::Hidden);
        // L'application redessine aussi à ce moment-là : l'image s'arrête à ce dessin.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(dessins(cx) <= 1, "réduite");
        assert_eq!(dessins(cx), 0, "réduite");
        cx.simulate_visibility_change(WindowVisibility::Visible);
        cx.update(|window, _| window.refresh());
        assert!(dessins(cx) >= 9, "reprend");
    }
}
