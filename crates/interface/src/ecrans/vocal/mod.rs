//! Salon vocal, vues Salon et Grille (maquettes 02, 09, 18, 19).

use gpui_kit::{Context, Entity, Window, prelude::*};
use protocole::IdSalon;

use crate::{
    ecrans::{Scene, a_faire},
    etat::{Ecran, Etat},
    exemple::LE_CANAPE,
};

pub struct Vocal {
    _etat: Entity<Etat>,
}

impl Vocal {
    pub fn new(etat: Entity<Etat>, _salon: IdSalon, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { _etat: etat }
    }
}

impl Render for Vocal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("Vocal", cx)
    }
}

pub fn scenes() -> Vec<Scene> {
    vec![Scene {
        nom: "02-vocal",
        clair: false,
        preparer: |etat, cx| etat.aller(Ecran::Vocal(LE_CANAPE), cx),
        clics: &[],
    }]
}
