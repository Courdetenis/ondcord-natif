//! Mouvements de l'interface : courts, joués une fois, jamais en boucle au repos. « Réduire les
//! animations » les coupe tous : GPUI rend alors directement l'état final.

use std::time::{Duration, Instant};

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, Div, ElementId, Pixels, SpringAnimation,
    SpringConfig, Styled, div, ease_out_quint, prelude::*, px,
};

/// Ouverture d'une fenêtre ou d'un panneau (`docs/02-design.md`).
pub(crate) const OUVERTURE: Duration = Duration::from_millis(200);
/// Menus et petites bulles.
const MENU: Duration = Duration::from_millis(150);

/// Vif, avec à peine de rebond : interrupteurs, repères.
const VIF: SpringConfig = SpringConfig::new(700., 42., 1.);

/// Apparaît en fondu en glissant de `ecart` : positif vers le haut, négatif vers le bas.
fn glisser<T: Styled + IntoElement + 'static>(
    element: T,
    id: impl Into<ElementId>,
    duree: Duration,
    ecart: f32,
) -> impl IntoElement {
    let animation = Animation::new(duree).with_easing(ease_out_quint());
    element.with_animation(id, animation, move |element, t| {
        element.opacity(t).top(px(ecart * (1. - t)))
    })
}

/// Une page, un panneau posé dans l'écran. Rejoué quand `id` change.
pub(crate) fn entree<T: Styled + IntoElement + 'static>(
    element: T,
    id: impl Into<ElementId>,
) -> impl IntoElement {
    glisser(element, id, OUVERTURE, 8.)
}

/// Un menu qui s'ouvre vers le bas.
pub(crate) fn menu<T: Styled + IntoElement + 'static>(element: T) -> impl IntoElement {
    glisser(element, "ouverture-menu", MENU, -6.)
}

/// Un panneau placé au-dessus de son parent par `bottom_full`, qui monte en s'ouvrant.
pub(crate) fn panneau(element: AnyElement, id: impl Into<ElementId>) -> impl IntoElement {
    glisser(div().absolute().left_0().w_full().child(element), id, OUVERTURE, 12.)
}

/// Un message qui vient d'arriver.
pub(crate) fn message(element: AnyElement, id: i64) -> impl IntoElement {
    glisser(div().w_full().child(element), ("arrivee", id as u64), OUVERTURE, 14.)
}

/// Une valeur qui rejoint sa cible par un ressort, sans bouger au premier dessin.
pub(crate) fn ressort(
    id: impl Into<ElementId>,
    cible: bool,
    element: Div,
    poser: impl FnOnce(Div, f32) -> Div + 'static,
) -> impl IntoElement {
    let cible = if cible { 1. } else { 0. };
    element.with_spring(id, SpringAnimation::new(VIF).to(cible), poser)
}

/// Avancée de 0 à 1 d'une ouverture commencée à `debut`, pour ce qui ne s'enveloppe pas.
pub(crate) fn avancee(debut: Instant, cx: &App) -> f32 {
    if cx.reduce_motion() {
        return 1.;
    }
    let passe = cx.background_executor().now().saturating_duration_since(debut);
    ease_out_quint()((passe.as_secs_f32() / OUVERTURE.as_secs_f32()).min(1.))
}

/// Rien de visible : redessine la vue le temps de l'[`avancee`], puis se tait.
pub(crate) fn battement() -> impl IntoElement {
    div().absolute().size(Pixels::ZERO).with_animation(
        "ouverture",
        Animation::new(OUVERTURE),
        |d, _| d,
    )
}
