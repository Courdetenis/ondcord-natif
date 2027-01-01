//! Avatar, anneau d'onde.

use std::{f32::consts::TAU, time::Duration};

use gpui_kit::{
    AnyElement, App, Context, ElementId, Hsla, ImageSource, ObjectFit, PathBuilder, Pixels, Render,
    Subscription, Task, Window, canvas, div, img, point, prelude::*, px,
};
use protocole::Recette;

use super::icone;
use crate::theme::{contour, couleurs};

/// Rayon de l'anneau et taille de sa boîte, pour un avatar de 100 unités de côté.
const RAYON: f32 = 60.;
const BOITE: f32 = 1.36;
/// Amplitude d'un cri, au niveau 1.
const AMPLITUDE_MAX: f32 = 7.;
/// Au plus 30 images par seconde.
const PERIODE: Duration = Duration::from_millis(34);

/// Rayon à l'angle `t` : `R + a · sin(12t) · (0,65 + 0,35 · sin(3t + phase))`.
fn rayon(amplitude: f32, phase: f32, t: f32) -> f32 {
    RAYON + amplitude * (12. * t).sin() * (0.65 + 0.35 * (3. * t + phase).sin())
}

/// L'onde d'une voix, `niveau` de 0 à 1, dans la couleur de l'ambiance.
fn anneau_voix(taille: Pixels, niveau: f32) -> impl IntoElement {
    Voix { taille, amplitude: niveau.clamp(0., 1.) * AMPLITUDE_MAX }
}

#[derive(IntoElement)]
struct Voix {
    taille: Pixels,
    amplitude: f32,
}

impl RenderOnce for Voix {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        anneau(self.taille, self.amplitude, couleurs(cx).anneau)
    }
}

/// L'onde autour d'un avatar de côté `taille`, à placer dans un parent `relative` de ce côté.
pub fn anneau(taille: Pixels, amplitude: f32, couleur: Hsla) -> impl IntoElement {
    let trait_ = if amplitude >= 5. {
        5.
    } else if taille < px(40.) {
        4.
    } else {
        3.5
    };
    onde(taille, amplitude, 1., trait_, couleur).when(amplitude <= 0., |d| d.invisible())
}

/// Le contour seul, même plat. `phase` le fait tourner ; `trait_` est en centièmes de `taille`.
pub(crate) fn onde(
    taille: Pixels,
    amplitude: f32,
    phase: f32,
    trait_: f32,
    couleur: Hsla,
) -> gpui_kit::Div {
    let unite = taille / 100.;
    let debord = taille * ((BOITE - 1.) / 2.);
    let trace = canvas(
        |_, _, _| (),
        move |boite, _, window, _| {
            let centre = boite.center();
            let mut chemin = PathBuilder::stroke(unite * trait_);
            for i in 0..=240 {
                let t = i as f32 / 240. * TAU;
                let r = unite * rayon(amplitude, phase, t);
                let p = point(centre.x + r * t.cos(), centre.y + r * t.sin());
                if i == 0 { chemin.move_to(p) } else { chemin.line_to(p) }
            }
            if let Ok(chemin) = chemin.build() {
                window.paint_path(chemin, couleur);
            }
        },
    )
    .size_full();
    div().absolute().left(-debord).top(-debord).size(taille * BOITE).child(trace)
}

/// Anneau vivant d'une personne en vocal. Une entité par personne, gardée par l'écran, qui lui
/// donne le niveau lu dans `MoteurAudio::niveau_personne`.
///
/// Ne redessine que si l'amplitude change, au plus 30 fois par seconde, jamais fenêtre masquée.
pub struct Onde {
    taille: Pixels,
    amplitude: f32,
    dessinee: f32,
    pause: Option<Task<()>>,
    rendus: usize,
    _visibilite: Subscription,
}

impl Onde {
    pub fn new(taille: Pixels, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let visibilite = cx.observe_window_visibility(window, |onde, etat, _, cx| {
            onde.actualiser(etat.is_visible(), cx);
        });
        Self {
            taille,
            amplitude: 0.,
            dessinee: 0.,
            pause: None,
            rendus: 0,
            _visibilite: visibilite,
        }
    }

    /// `niveau` de 0 à 1.
    pub fn regler(&mut self, niveau: f32, window: &Window, cx: &mut Context<Self>) {
        // Par quarts d'unité : le bruit d'un niveau stable ne redessine rien.
        self.amplitude = (niveau.clamp(0., 1.) * AMPLITUDE_MAX * 4.).round() / 4.;
        self.actualiser(window.is_visible(), cx);
    }

    fn actualiser(&mut self, visible: bool, cx: &mut Context<Self>) {
        if visible {
            self.publier(cx);
        } else {
            self.pause = None;
        }
    }

    /// Nombre de rendus depuis la création, pour les tests et les mesures.
    pub fn rendus(&self) -> usize {
        self.rendus
    }

    fn publier(&mut self, cx: &mut Context<Self>) {
        if self.pause.is_some() || self.amplitude == self.dessinee {
            return;
        }
        self.dessinee = self.amplitude;
        cx.notify();
        self.pause = Some(cx.spawn(async move |onde, cx| {
            cx.background_executor().timer(PERIODE).await;
            // L'entité peut avoir disparu : rien à faire alors.
            let _ = onde.update(cx, |onde, cx| {
                onde.pause = None;
                onde.publier(cx);
            });
        }));
    }
}

impl Render for Onde {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.rendus += 1;
        anneau(self.taille, self.dessinee, couleurs(cx).anneau)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Statut {
    EnLigne,
    Absent,
    /// Ne pas déranger.
    Occupe,
    HorsLigne,
}

/// Bonhomme cadré sur le visage, dans un cercle.
#[derive(IntoElement)]
pub struct Avatar {
    taille: Pixels,
    image: Option<ImageSource>,
    statut: Option<(Statut, Option<Hsla>)>,
    anneau: Option<AnyElement>,
    /// Le bonhomme qui parle, à la place de l'image fixe.
    parlant: Option<(ElementId, Recette)>,
}

impl Avatar {
    pub fn new(taille: Pixels, image: Option<ImageSource>) -> Self {
        Self { taille, image, statut: None, anneau: None, parlant: None }
    }

    /// La personne parle : sa bouche bouge et l'onde tourne. Ne pas l'appeler pour une photo.
    pub fn parle(mut self, id: impl Into<ElementId>, recette: Recette, niveau: f32) -> Self {
        if niveau > 0. {
            self.anneau = Some(anneau_voix(self.taille, niveau).into_any_element());
            self.parlant = Some((id.into(), recette));
        }
        self
    }

    pub fn statut(mut self, statut: Statut) -> Self {
        self.statut = Some((statut, None));
        self
    }

    /// Couleur du fond sous l'avatar, pour détourer le point de statut (`b1` sinon).
    pub fn sur(mut self, fond: Hsla) -> Self {
        if let Some((_, f)) = &mut self.statut {
            *f = Some(fond);
        }
        self
    }

    /// [`anneau`] fixe ou entité [`Onde`].
    pub fn anneau(mut self, anneau: impl IntoElement) -> Self {
        self.anneau = Some(anneau.into_any_element());
        self
    }
}

impl RenderOnce for Avatar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        div()
            .relative()
            .flex_none()
            .size(self.taille)
            .children(self.anneau)
            .child(match (self.parlant, self.image) {
                (Some((id, recette)), _) => {
                    salon::avatar(id, recette, true, self.taille).into_any_element()
                }
                (None, Some(source)) => img(source)
                    .size_full()
                    .rounded_full()
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
                (None, None) => div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size_full()
                    .rounded_full()
                    .bg(c.b3)
                    .child(icone("user-circle", c.discret).size(self.taille * 0.6))
                    .into_any_element(),
            })
            .when_some(self.statut, |d, (statut, fond)| {
                d.child(
                    div()
                        .absolute()
                        .right(-px(2.))
                        .bottom(-px(2.))
                        .size(px(12.))
                        .rounded_full()
                        .bg(match statut {
                            Statut::EnLigne => c.succes,
                            Statut::Absent => c.absent,
                            Statut::Occupe => c.danger,
                            Statut::HorsLigne => fond.unwrap_or(c.b1),
                        })
                        // Hors ligne : un anneau creux.
                        .when(statut == Statut::HorsLigne, |d| d.border_3().border_color(c.discret))
                        .shadow(vec![contour(fond.unwrap_or(c.b1), px(2.5))]),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Points relevés dans le tracé de `maquettes/html/10-design-system.html`.
    #[test]
    fn la_formule_suit_le_trace_de_la_maquette() {
        let t = 7.5f32.to_radians();
        let r = rayon(1.4, 1., t);
        assert!((68. + r * t.cos() - 128.57).abs() < 0.5);
        assert!((68. + r * t.sin() - 76.01).abs() < 1.7);
        assert_eq!(rayon(0., 1., 1.), RAYON);
    }
}
