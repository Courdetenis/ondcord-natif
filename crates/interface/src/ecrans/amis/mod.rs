//! Amis, demandes, conversations privées et profil (maquette 06).

use gpui_kit::{Context, Entity, Window, prelude::*};
use protocole::IdUtilisateur;

use crate::{
    ecrans::{Scene, a_faire},
    etat::{Ecran, Etat},
};

pub struct Amis {
    _etat: Entity<Etat>,
}

impl Amis {
    pub fn new(etat: Entity<Etat>, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { _etat: etat }
    }
}

impl Render for Amis {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("Amis", cx)
    }
}

pub struct Prive {
    _etat: Entity<Etat>,
}

impl Prive {
    pub fn new(
        etat: Entity<Etat>,
        _avec: IdUtilisateur,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Self {
        Self { _etat: etat }
    }
}

impl Render for Prive {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("Prive", cx)
    }
}

pub struct CarteProfil {
    _etat: Entity<Etat>,
}

impl CarteProfil {
    pub fn new(
        etat: Entity<Etat>,
        _qui: IdUtilisateur,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Self {
        Self { _etat: etat }
    }
}

impl Render for CarteProfil {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("CarteProfil", cx)
    }
}

pub fn scenes() -> Vec<Scene> {
    vec![Scene {
        nom: "06-amis",
        clair: false,
        preparer: |etat, cx| etat.aller(Ecran::Amis, cx),
        clics: &[],
    }]
}
