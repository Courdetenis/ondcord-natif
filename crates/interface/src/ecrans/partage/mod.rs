//! Lancer et regarder un partage d'écran (maquettes 04 et 05).

mod exemple;
mod lancer;
mod petit;
mod spectateur;

use gpui_kit::{App, Context};

use self::exemple::Simulation;
pub(crate) use self::lancer::texte_du_son;
pub(crate) use self::petit::PetitLecteur;
pub(crate) use self::spectateur::qualite;
pub use self::{lancer::LancerPartage, spectateur::Spectateur};
use crate::{
    ecrans::Scene,
    etat::{Ecran, Etat, Superposition},
    exemple::{LE_CANAPE, NONO},
};

fn simulation(cx: &mut App) -> Option<Simulation> {
    cx.has_global::<Simulation>().then(|| cx.remove_global::<Simulation>())
}

fn regarder(etat: &mut Etat, simulation: Option<Simulation>, cx: &mut Context<Etat>) {
    if let Some(simulation) = simulation {
        cx.set_global(simulation);
    }
    etat.aller(Ecran::Partage(LE_CANAPE, NONO), cx);
}

fn lancement(etat: &mut Etat, simulation: Simulation, cx: &mut Context<Etat>) {
    cx.set_global(simulation);
    etat.aller(Ecran::Vocal(LE_CANAPE), cx);
    etat.ouvrir(Superposition::LancerPartage, cx);
}

pub fn scenes() -> Vec<Scene> {
    let scene = |nom, clair, preparer, clics| Scene { nom, clair, preparer, clics };
    vec![
        scene("05-partage", false, |e, cx| regarder(e, None, cx), &[]),
        scene("05-partage-clair", true, |e, cx| regarder(e, None, cx), &[]),
        scene("05-partage-demarre", false, |e, cx| regarder(e, Some(Simulation::Demarre), cx), &[]),
        scene(
            "05-partage-termine",
            false,
            |e, cx| {
                for p in e.presents.iter_mut().filter(|p| p.id == NONO) {
                    p.partage = false;
                }
                regarder(e, None, cx);
            },
            &[],
        ),
        scene(
            "05-partage-faible",
            false,
            |e, cx| regarder(e, Some(Simulation::ConnexionFaible), cx),
            &[],
        ),
        // Le bouton « Image dans l'image ».
        scene("05-partage-incruste", false, |e, cx| regarder(e, None, cx), &[(1365., 853.)]),
        scene("04-lancer-partage", false, |e, cx| lancement(e, Simulation::Vignettes, cx), &[]),
        scene(
            "04-lancer-partage-clair",
            true,
            |e, cx| lancement(e, Simulation::Vignettes, cx),
            &[],
        ),
        scene("04-lancer-partage-linux", false, |e, cx| lancement(e, Simulation::Systeme, cx), &[]),
        scene(
            "04-lancer-partage-vide",
            false,
            |e, cx| lancement(e, Simulation::AucuneFenetre, cx),
            &[],
        ),
        scene(
            "04-lancer-partage-logiciel",
            false,
            |e, cx| lancement(e, Simulation::EncodageLogiciel, cx),
            &[],
        ),
        scene(
            "04-lancer-partage-en-cours",
            false,
            |e, cx| {
                e.montrer_partage(true, cx);
                lancement(e, Simulation::Vignettes, cx);
            },
            &[],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, TestAppContext};

    use super::*;

    /// L'application se figeait : le petit lecteur se prévenait lui-même sans fin.
    #[gpui_kit::test]
    fn un_partage_fini_ferme_le_petit_lecteur(cx: &mut TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let etat = cx.new(|_| crate::exemple::etat());
        etat.update(cx, |e, _| e.petit = Some((LE_CANAPE, NONO)));
        let (_petit, cx) = cx.add_window_view(|window, cx| {
            PetitLecteur::new(etat.clone(), (LE_CANAPE, NONO), window, cx)
        });
        etat.update(cx, |e, cx| {
            e.presents.iter_mut().for_each(|p| p.partage = false);
            cx.notify();
        });
        assert_eq!(etat.read_with(cx, |e, _| e.petit), None);
    }

    #[gpui_kit::test]
    fn exemple_partager_met_a_jour_l_appel_et_ma_presence(cx: &mut TestAppContext) {
        let etat = cx.new(|_| crate::exemple::etat());
        for actif in [true, false] {
            etat.update(cx, |e, cx| e.montrer_partage(actif, cx));
            etat.read_with(cx, |e, _| {
                let moi = e.presents.iter().find(|p| p.id == e.moi).map(|p| p.partage);
                assert_eq!((e.appel.partage, moi), (actif, Some(actif)));
            });
        }
    }
}
