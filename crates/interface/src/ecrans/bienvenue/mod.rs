//! Connexion, création du compte, micro, webcam et fin du parcours (maquettes 11, 15, 16, 17).

use gpui_kit::{Context, Entity, Window, prelude::*};

use crate::{
    ecrans::{Scene, a_faire},
    etat::{Ecran, Etape, Etat},
};

pub struct Connexion {
    _etat: Entity<Etat>,
}

impl Connexion {
    pub fn new(etat: Entity<Etat>, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { _etat: etat }
    }
}

impl Render for Connexion {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("Connexion", cx)
    }
}

pub struct Bienvenue {
    _etat: Entity<Etat>,
}

impl Bienvenue {
    pub fn new(etat: Entity<Etat>, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { _etat: etat }
    }
}

impl Render for Bienvenue {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("Bienvenue", cx)
    }
}

pub fn scenes() -> Vec<Scene> {
    vec![
        Scene {
            nom: "11-bienvenue",
            clair: false,
            preparer: |etat, cx| etat.aller(Ecran::Bienvenue(Etape::Compte), cx),
            clics: &[],
        },
        Scene {
            nom: "15-micro",
            clair: false,
            preparer: |etat, cx| etat.aller(Ecran::Bienvenue(Etape::Micro), cx),
            clics: &[],
        },
        Scene {
            nom: "16-webcam",
            clair: false,
            preparer: |etat, cx| etat.aller(Ecran::Bienvenue(Etape::Webcam), cx),
            clics: &[],
        },
        Scene {
            nom: "17-pret",
            clair: false,
            preparer: |etat, cx| etat.aller(Ecran::Bienvenue(Etape::Pret), cx),
            clics: &[],
        },
    ]
}
