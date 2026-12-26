//! Créer un serveur, un salon, une invitation, et réglages de serveur (maquette 08).

use gpui_kit::{Context, Entity, Window, prelude::*};
use protocole::IdServeur;

use crate::{
    ecrans::{Scene, a_faire},
    etat::{Ecran, Etat, Superposition},
    exemple::GENERAL,
};

pub struct CreerServeur {
    _etat: Entity<Etat>,
}

impl CreerServeur {
    pub fn new(etat: Entity<Etat>, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { _etat: etat }
    }
}

impl Render for CreerServeur {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("CreerServeur", cx)
    }
}

pub struct CreerSalon {
    _etat: Entity<Etat>,
}

impl CreerSalon {
    pub fn new(etat: Entity<Etat>, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { _etat: etat }
    }
}

impl Render for CreerSalon {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("CreerSalon", cx)
    }
}

pub struct Inviter {
    _etat: Entity<Etat>,
}

impl Inviter {
    pub fn new(etat: Entity<Etat>, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { _etat: etat }
    }
}

impl Render for Inviter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("Inviter", cx)
    }
}

pub struct ReglagesServeur {
    _etat: Entity<Etat>,
}

impl ReglagesServeur {
    pub fn new(
        etat: Entity<Etat>,
        _serveur: IdServeur,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Self {
        Self { _etat: etat }
    }
}

impl Render for ReglagesServeur {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("ReglagesServeur", cx)
    }
}

pub fn scenes() -> Vec<Scene> {
    vec![Scene {
        nom: "08-creation-serveur",
        clair: false,
        preparer: |etat, cx| {
            etat.aller(Ecran::Texte(GENERAL), cx);
            etat.ouvrir(Superposition::CreerServeur, cx);
        },
        clics: &[],
    }]
}
