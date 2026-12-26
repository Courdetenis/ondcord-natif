//! Salon texte (maquette 01).

use gpui_kit::{Context, Entity, Window, prelude::*};
use protocole::IdSalon;

use crate::{
    ecrans::{Scene, a_faire},
    etat::{Ecran, Etat},
    exemple::GENERAL,
};

pub struct Discussion {
    _etat: Entity<Etat>,
}

impl Discussion {
    pub fn new(etat: Entity<Etat>, _salon: IdSalon, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { _etat: etat }
    }
}

impl Render for Discussion {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("Discussion", cx)
    }
}

pub fn scenes() -> Vec<Scene> {
    vec![Scene {
        nom: "01-chat",
        clair: false,
        preparer: |etat, cx| etat.aller(Ecran::Texte(GENERAL), cx),
        clics: &[],
    }]
}
