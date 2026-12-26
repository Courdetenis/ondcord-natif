//! Morceaux partagés par la colonne, la page Amis, le profil et la carte.

use gpui_kit::{
    App, BoxShadow, ElementId, Entity, FontWeight, Hsla, ImageSource, Pixels, SharedString, Window,
    base::Button, div, prelude::*, px,
};
use protocole::{IdUtilisateur, Presence};

use super::{exemple, relations::relations};
use crate::{
    composants::*,
    etat::{Ecran, Etat, statut},
    jetons::{self, e},
    theme::{Couleurs, couleurs, filet_interieur},
};

/// Avatar avec son point de statut détouré sur `fond`.
pub(super) fn avatar(
    etat: &Entity<Etat>,
    qui: IdUtilisateur,
    taille: Pixels,
    fond: Option<Hsla>,
    window: &Window,
    cx: &mut App,
) -> Avatar {
    let (image, presence) = etat.update(cx, |e, _| {
        (e.avatar(qui, taille, false, window), e.utilisateur(qui).map(|u| u.presence))
    });
    let avatar = Avatar::new(taille, image);
    match (fond, presence) {
        (Some(fond), Some(presence)) => avatar.statut(statut(presence)).sur(fond),
        _ => avatar,
    }
}

/// Le bonhomme de la personne sur son fond, en grand.
pub(super) fn portrait(
    etat: &Entity<Etat>,
    qui: IdUtilisateur,
    taille: Pixels,
    window: &Window,
    cx: &mut App,
) -> Option<ImageSource> {
    let b = etat.read(cx).utilisateur(qui)?.bonhomme;
    let pixels = (f32::from(taille) * window.scale_factor()).ceil() as u32;
    crate::ecrans::createur::calques::profil(&b, pixels, cx).map(ImageSource::Render)
}

/// Ce que la personne fait, en une ligne.
pub(super) fn activite(etat: &Etat, qui: IdUtilisateur) -> SharedString {
    let Some(u) = etat.utilisateur(qui) else { return "".into() };
    let present = etat.presents.iter().find(|p| p.id == qui);
    if let Some(p) = present.filter(|_| u.presence == Presence::EnLigne) {
        if let Some(jeu) = exemple::partage(qui).filter(|_| p.partage) {
            return format!("Partage {jeu}").into();
        }
        if p.enceintes {
            return "En vocal, sur enceintes".into();
        }
        if let Some(salon) = etat.salon(p.salon) {
            return format!("En vocal dans {}", salon.nom).into();
        }
    }
    u.activite.clone().unwrap_or_else(|| nom_presence(u.presence).into()).into()
}

pub(super) fn nom_presence(presence: Presence) -> &'static str {
    match presence {
        Presence::EnLigne => "En ligne",
        Presence::Absent => "Absent",
        Presence::NePasDeranger => "Ne pas déranger",
        Presence::Invisible | Presence::HorsLigne => "Hors ligne",
    }
}

pub(super) fn description(etat: &Etat, qui: IdUtilisateur) -> SharedString {
    match etat.utilisateur(qui) {
        Some(u) if !u.description.is_empty() => u.description.clone().into(),
        _ => exemple::description(qui).into(),
    }
}

pub(super) fn ecrire_a(etat: &Entity<Etat>, qui: IdUtilisateur, cx: &mut App) {
    etat.update(cx, |e, cx| {
        // La carte de profil se ferme même si la conversation est déjà ouverte.
        e.fermer(cx);
        e.aller(Ecran::Prive(qui), cx);
    });
}

pub(super) fn appeler(etat: &Entity<Etat>, qui: IdUtilisateur, cx: &mut App) {
    relations(etat, cx).update(cx, |r, cx| {
        r.appel = Some(qui);
        cx.notify();
    });
    ecrire_a(etat, qui, cx);
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Ton {
    Neutre,
    /// Le bouton jaune du profil.
    Voix,
}

/// Bouton aux tailles que [`Bouton`] ne propose pas : 44 px du champ, couleurs du profil.
pub(super) fn bouton(
    id: impl Into<ElementId>,
    nom: impl Into<SharedString>,
    ton: Ton,
    hauteur: Pixels,
    c: Couleurs,
) -> Button {
    let (fond, texte, filet): (Hsla, Hsla, Vec<BoxShadow>) = match ton {
        Ton::Neutre => (c.b4, c.texte, filet_interieur(c.filet, px(1.))),
        Ton::Voix => (c.voix, c.sur_accent, filet_interieur(c.blanc.opacity(0.5), px(1.5))),
    };
    let halo = c.focus();
    Button::new(id)
        .accessibility_label(nom)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(e(2.))
        .h(hauteur)
        .rounded(jetons::RAYON_CONTROLE)
        .bg(fond)
        .text_color(texte)
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .shadow(filet)
        .cursor_pointer()
        .hover(|s| s.opacity(0.92))
        .focus_visible(|s| s.shadow(halo))
}

/// Texte centré d'une liste vide.
pub(super) fn vide(titre: &'static str, aide: &'static str, cx: &App) -> impl IntoElement + use<> {
    let c = couleurs(cx);
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(e(1.))
        .py(e(10.))
        .child(div().titre(jetons::TITRE_16).child(titre))
        .child(div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.discret).child(aide))
}
