//! Réglages de l'application (maquettes 07 et 20).

use gpui_kit::{Context, Entity, Window, prelude::*};

use crate::{
    ecrans::{Scene, a_faire},
    etat::{Ecran, Etat, PageReglages},
};

pub struct Reglages {
    _etat: Entity<Etat>,
}

impl Reglages {
    pub fn new(etat: Entity<Etat>, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { _etat: etat }
    }
}

impl Render for Reglages {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("Reglages", cx)
    }
}

pub fn scenes() -> Vec<Scene> {
    vec![
        Scene {
            nom: "07-voix",
            clair: false,
            preparer: |etat, cx| etat.aller(Ecran::Reglages(PageReglages::VoixEtSon), cx),
            clics: &[],
        },
        Scene {
            nom: "20-apparence",
            clair: false,
            preparer: |etat, cx| etat.aller(Ecran::Reglages(PageReglages::Apparence), cx),
            clics: &[],
        },
    ]
}
