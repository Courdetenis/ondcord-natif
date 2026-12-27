//! Mouvements de l'interface : courts, joués une fois, jamais en boucle au repos. « Réduire les
//! animations » les coupe tous : GPUI rend alors directement l'état final.

use std::time::{Duration, Instant};

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, Div, ElementId, Hsla, ParentElement, Pixels,
    SpringAnimation, SpringConfig, StatefulInteractiveElement, Styled, Window, div, ease_out_quint,
    prelude::*, px,
};

/// Ouverture d'une fenêtre ou d'un panneau (`docs/02-design.md`).
pub(crate) const OUVERTURE: Duration = Duration::from_millis(200);
/// Une fenêtre qui part, plus vite qu'elle n'est venue.
pub(crate) const FERMETURE: Duration = Duration::from_millis(120);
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

/// La liste s’efface vers son point d’ouverture.
pub(crate) fn fermeture_menu<T: Styled + IntoElement + 'static>(element: T) -> impl IntoElement {
    element.with_animation("fermeture-menu", Animation::new(FERMETURE), |d, t| {
        d.opacity(1. - t).top(px(-4. * t))
    })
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

/// Fond de survol qui monte et descend en douceur. À poser avant les enfants : il reste dessous.
pub(crate) fn survol<B>(
    element: B,
    id: ElementId,
    rayon: Pixels,
    fond: Hsla,
    window: &mut Window,
    cx: &mut App,
) -> B
where
    B: Styled + ParentElement + StatefulInteractiveElement,
{
    let survole = window.use_keyed_state((id, "survol"), cx, |_, _| false);
    let dessus = *survole.read(cx);
    element
        .relative()
        .on_hover(move |dessus, _, cx| {
            survole.update(cx, |avant, cx| {
                if *avant != *dessus {
                    *avant = *dessus;
                    cx.notify();
                }
            });
        })
        .child(ressort(
            "survol",
            dessus,
            div().absolute().inset_0().rounded(rayon).bg(fond),
            |d, v| d.opacity(v.clamp(0., 1.)),
        ))
}

/// Avancée de 0 à 1 d'un mouvement commencé à `debut`, pour ce qui ne s'enveloppe pas.
pub(crate) fn avancee(debut: Instant, duree: Duration, cx: &App) -> f32 {
    if cx.reduce_motion() {
        return 1.;
    }
    let passe = cx.background_executor().now().saturating_duration_since(debut);
    ease_out_quint()((passe.as_secs_f32() / duree.as_secs_f32()).min(1.))
}

/// Rien de visible : redessine la vue le temps de l'[`avancee`], puis se tait.
pub(crate) fn battement(fermeture: bool) -> impl IntoElement {
    div().absolute().size(Pixels::ZERO).with_animation(
        ("battement", usize::from(fermeture)),
        Animation::new(if fermeture { FERMETURE } else { OUVERTURE }),
        |d, _| d,
    )
}
