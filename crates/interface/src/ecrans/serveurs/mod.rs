//! Créer un serveur, un salon, une invitation, et réglages de serveur (maquette 08).

mod choix;
mod exemple;
mod invitation;
mod nouveau_salon;
mod nouveau_serveur;
mod operations;
mod reglages;

pub use invitation::Inviter;
pub use nouveau_salon::CreerSalon;
pub use nouveau_serveur::CreerServeur;
pub(crate) use operations::{lire_autocollant, nom_autocollant};
pub use reglages::ReglagesServeur;

use crate::{
    ecrans::Scene,
    etat::{Ecran, Etat, Superposition},
    exemple::{CANAPES, GENERAL},
};
use gpui_kit::Context;

fn creation(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.aller(Ecran::Texte(GENERAL), cx);
    etat.ouvrir(Superposition::CreerServeur, cx);
}

fn salon(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.aller(Ecran::Texte(GENERAL), cx);
    etat.ouvrir(Superposition::CreerSalon, cx);
}

fn inviter(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.aller(Ecran::Texte(GENERAL), cx);
    etat.ouvrir(Superposition::Inviter, cx);
}

fn reglages(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.aller(Ecran::Texte(GENERAL), cx);
    etat.aller(Ecran::ReglagesServeur(CANAPES), cx);
}

/// Cases de Nono et Zélie, comme sur la maquette.
const COCHER: &[(f32, f32)] = &[(757., 560.), (757., 604.)];
const REJOINDRE: &[(f32, f32)] = &[(730., 149.)];

pub fn scenes() -> Vec<Scene> {
    let scene = |nom, clair, preparer, clics| Scene { nom, clair, preparer, clics };
    vec![
        scene("08-creation-serveur", false, creation, COCHER),
        scene("08-creation-serveur-clair", true, creation, COCHER),
        scene("08-creation-serveur-erreur", false, creation, &[(693., 748.)]),
        scene("08-rejoindre", false, creation, REJOINDRE),
        scene("08-creation-salon", false, salon, &[]),
        scene("08-creation-salon-vocal", false, salon, &[(826., 392.)]),
        scene("08-creation-salon-clair", true, salon, &[]),
        scene("08-inviter", false, inviter, &[]),
        scene("08-inviter-clair", true, inviter, &[]),
        scene("08-serveur-ensemble", false, reglages, &[]),
        scene("08-serveur-ensemble-clair", true, reglages, &[]),
        scene("08-serveur-salons", false, reglages, &[(124., 147.)]),
        scene("08-serveur-membres", false, reglages, &[(124., 187.)]),
        scene("08-serveur-exclure", false, reglages, &[(124., 187.), (961., 266.)]),
        scene("08-serveur-invitations", false, reglages, &[(124., 227.)]),
        scene("08-serveur-soundboard", false, reglages, &[(124., 267.)]),
        scene("08-serveur-autocollants", false, reglages, &[(124., 307.)]),
        scene("08-serveur-supprimer", false, reglages, &[(124., 363.)]),
    ]
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use gpui_kit::{AppContext as _, TestAppContext, base::Root};
    use protocole::IdUtilisateur;

    use super::*;
    use crate::application::Application;

    #[gpui_kit::test]
    fn au_clavier(cx: &mut TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).expect("initialisation"));
        let mut vue = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let application = cx.new(Application::exemple);
            vue = Some(application.clone());
            Root::new(application, window, cx)
        });
        let etat = cx.read(|cx| vue.expect("application").read(cx).etat.clone());
        let lire = |cx: &mut gpui_kit::VisualTestContext| {
            cx.run_until_parked();
            cx.executor().advance_clock(crate::composants::mouvement::FERMETURE);
            cx.run_until_parked();
            cx.read(|cx| {
                let e = etat.read(cx);
                (
                    e.ecran,
                    e.superposition,
                    e.serveurs.len(),
                    e.utilisateur(IdUtilisateur(1)).is_some(),
                )
            })
        };

        // Créer un serveur : le champ a le focus, Entrée crée et ouvre son salon.
        etat.update(cx, creation);
        lire(cx);
        cx.simulate_input("Raclette");
        cx.simulate_keystrokes("enter");
        let (ecran, superposition, serveurs, _) = lire(cx);
        assert!(matches!(ecran, Ecran::Texte(_)) && superposition.is_none() && serveurs == 4);

        // Échap ferme chaque fenêtre.
        for preparer in [creation, salon, inviter] {
            etat.update(cx, preparer);
            lire(cx);
            cx.simulate_keystrokes("escape");
            assert_eq!(lire(cx).1, None);
        }

        // Échap quitte les réglages.
        etat.update(cx, reglages);
        lire(cx);
        cx.simulate_keystrokes("escape");
        assert_eq!(lire(cx).0, Ecran::Texte(GENERAL));
    }
}
