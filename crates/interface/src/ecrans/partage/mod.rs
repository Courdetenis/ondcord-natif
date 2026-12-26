//! Lancer et regarder un partage d'écran (maquettes 04 et 05).

use gpui_kit::{Context, Entity, Window, prelude::*};
use protocole::{IdSalon, IdUtilisateur};

use crate::{
    ecrans::{Scene, a_faire},
    etat::{Ecran, Etat, Superposition},
    exemple::{LE_CANAPE, NONO},
};

pub struct Spectateur {
    _etat: Entity<Etat>,
}

impl Spectateur {
    pub fn new(
        etat: Entity<Etat>,
        _salon: IdSalon,
        _qui: IdUtilisateur,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Self {
        Self { _etat: etat }
    }
}

impl Render for Spectateur {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("Spectateur", cx)
    }
}

pub struct LancerPartage {
    _etat: Entity<Etat>,
}

impl LancerPartage {
    pub fn new(etat: Entity<Etat>, _: &mut Window, _: &mut Context<Self>) -> Self {
        Self { _etat: etat }
    }
}

impl Render for LancerPartage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        a_faire("LancerPartage", cx)
    }
}

pub fn scenes() -> Vec<Scene> {
    vec![
        Scene {
            nom: "05-partage",
            clair: false,
            preparer: |etat, cx| etat.aller(Ecran::Partage(LE_CANAPE, NONO), cx),
            clics: &[],
        },
        Scene {
            nom: "04-lancer-partage",
            clair: false,
            preparer: |etat, cx| {
                etat.aller(Ecran::Vocal(LE_CANAPE), cx);
                etat.ouvrir(Superposition::LancerPartage, cx);
            },
            clics: &[],
        },
    ]
}
