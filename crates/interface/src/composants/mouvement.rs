//! Mouvements de l'interface : courts, joués une fois, jamais en boucle au repos. « Réduire les
//! animations » les coupe tous : GPUI rend alors directement l'état final.

use std::time::{Duration, Instant};

use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, App, Div, ElementId, Hsla, ParentElement, Pixels,
    Rems, SharedString, SpringAnimation, SpringConfig, StatefulInteractiveElement, Styled, Window,
    div, ease_out_quint, prelude::*, px,
};

/// Ouverture d'une fenêtre ou d'un panneau (`docs/02-design.md`).
pub(crate) const OUVERTURE: Duration = Duration::from_millis(200);
/// Une fenêtre qui part, plus vite qu'elle n'est venue.
pub(crate) const FERMETURE: Duration = Duration::from_millis(120);
/// Menus et petites bulles.
const MENU: Duration = Duration::from_millis(150);
/// Un message qui se pose depuis le champ (`docs/09-animation.md`).
pub(crate) const ARRIVEE: Duration = Duration::from_millis(180);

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
    glisser(div().w_full().child(element), ("arrivee", id as u64), ARRIVEE, 14.)
}

/// Une carte posée en `absolute` : en fondu, sans toucher à sa place.
pub(crate) fn fondu<T: Styled + IntoElement + 'static>(element: T) -> impl IntoElement {
    element.with_animation("fondu", Animation::new(MENU), |d, t| d.opacity(t))
}

/// Une ligne qui en remplace une autre. `poser` donne l'opacité et l'écart, de 0 à 1.
pub(crate) fn passage(
    ligne: Div,
    id: impl Into<ElementId>,
    duree: Duration,
    poser: impl Fn(f32) -> (f32, f32) + 'static,
) -> impl IntoElement {
    let animation = Animation::new(duree).with_easing(ease_out_quint());
    ligne.with_animation(id, animation, move |d, t| {
        let (opacite, ecart) = poser(t);
        d.opacity(opacite).top(px(ecart))
    })
}

/// Prend ou rend sa hauteur en douceur.
pub(crate) fn hauteur(
    element: Div,
    id: impl Into<ElementId>,
    duree: Duration,
    hauteur: Rems,
    apparait: bool,
) -> impl IntoElement {
    let animation = Animation::new(duree).with_easing(ease_out_quint());
    element
        .with_animation(id, animation, move |d, t| d.h(hauteur * if apparait { t } else { 1. - t }))
}

/// Compte les changements de `valeur` après la première vue : 0, il n'y a rien à jouer.
fn compter<T: PartialEq>((avant, fois): &mut (Option<T>, u64), valeur: T) -> u64 {
    if avant.as_ref() != Some(&valeur) {
        *fois += u64::from(avant.is_some());
        *avant = Some(valeur);
    }
    *fois
}

/// [`compter`] gardé d'un dessin à l'autre sous `cle`. Sorti de l'écran, il repart de zéro.
pub(crate) fn changements<T: PartialEq + 'static>(
    cle: SharedString,
    valeur: T,
    window: &mut Window,
    cx: &mut App,
) -> u64 {
    let etat = window.use_keyed_state(ElementId::Name(cle), cx, |_, _| (None, 0));
    etat.update(cx, |etat, _| compter(etat, valeur))
}

/// L'émoji saute de `hauteur` puis se repose, à chaque nouveau `fois`.
pub(crate) fn saut(element: impl IntoElement, fois: u64, hauteur: Pixels) -> AnyElement {
    let element = div().relative().child(element);
    if fois == 0 {
        return element.into_any_element();
    }
    element
        .with_animation(("saut", fois), Animation::new(OUVERTURE), move |d, t| {
            d.top(-hauteur * (t * std::f32::consts::PI).sin())
        })
        .into_any_element()
}

/// Le nouveau compte roule à sa place, depuis le bas.
pub(crate) fn roule(element: impl IntoElement, fois: u64, hauteur: Pixels) -> AnyElement {
    let element = div().relative().child(element);
    if fois == 0 {
        return element.into_any_element();
    }
    let animation = Animation::new(MENU).with_easing(ease_out_quint());
    element
        .with_animation(("roule", fois), animation, move |d, t| {
            d.opacity(t).top(hauteur * (1. - t))
        })
        .into_any_element()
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

#[cfg(test)]
mod tests {
    #[test]
    fn seul_un_changement_fait_bouger() {
        let mut etat = (None, 0);
        assert_eq!(super::compter(&mut etat, 3), 0);
        assert_eq!(super::compter(&mut etat, 3), 0);
        assert_eq!(super::compter(&mut etat, 4), 1);
        assert_eq!(super::compter(&mut etat, 3), 2);
    }
}
