//! Créateur de bonhomme (maquettes 12 à 14).

use gpui_kit::{Context, Entity, Window, prelude::*};

use crate::{
    ecrans::{Scene, a_faire},
    etat::{Ecran, Etape, Etat},
};

pub struct Createur {
    _etat: Entity<Etat>,
}

impl Createur {
    pub fn new(etat: Entity<Etat>, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { _etat: etat }
    }
}

impl Render for Createur {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("Createur", cx)
    }
}

pub fn scenes() -> Vec<Scene> {
    vec![
        Scene {
            nom: "12-couleur",
            clair: false,
            preparer: |etat, cx| etat.aller(Ecran::Bienvenue(Etape::Couleur), cx),
            clics: &[],
        },
        Scene {
            nom: "13-visage",
            clair: false,
            preparer: |etat, cx| etat.aller(Ecran::Bienvenue(Etape::Visage), cx),
            clics: &[],
        },
        Scene {
            nom: "14-accessoires",
            clair: false,
            preparer: |etat, cx| etat.aller(Ecran::Bienvenue(Etape::Accessoires), cx),
            clics: &[],
        },
    ]
}
