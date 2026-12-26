//! Soundboard du salon vocal et ajout de son (maquettes 02 et 03).

use gpui_kit::{Context, Entity, Window, prelude::*};

use crate::{
    ecrans::{Scene, a_faire},
    etat::{Ecran, Etat, Superposition},
    exemple::LE_CANAPE,
};

pub struct Soundboard {
    _etat: Entity<Etat>,
}

impl Soundboard {
    pub fn new(etat: Entity<Etat>, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { _etat: etat }
    }
}

impl Render for Soundboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("Soundboard", cx)
    }
}

pub struct AjoutSon {
    _etat: Entity<Etat>,
}

impl AjoutSon {
    pub fn new(etat: Entity<Etat>, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { _etat: etat }
    }
}

impl Render for AjoutSon {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("AjoutSon", cx)
    }
}

pub fn scenes() -> Vec<Scene> {
    vec![Scene {
        nom: "03-ajout-son",
        clair: false,
        preparer: |etat, cx| {
            etat.aller(Ecran::Vocal(LE_CANAPE), cx);
            etat.ouvrir(Superposition::AjoutSon, cx);
        },
        clics: &[],
    }]
}
