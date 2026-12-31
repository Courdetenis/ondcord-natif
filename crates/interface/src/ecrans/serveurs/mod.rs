//! Créer un serveur, un salon, une invitation, et réglages de serveur (maquette 08).

mod categorie;
mod choix;
mod colonne;
mod confirmation;
mod exemple;
mod invitation;
mod menus;
mod notifications;
mod nouveau_salon;
mod nouveau_serveur;
mod operations;
mod reglages;

pub use categorie::NomCategorie;
pub(crate) use colonne::{colonne, rail};
pub use confirmation::Confirmation;
pub use invitation::Inviter;
pub(crate) use menus::tout_lire;
pub use nouveau_salon::CreerSalon;
pub use nouveau_serveur::CreerServeur;
pub(crate) use operations::{lire_autocollant, nom_autocollant};
pub use reglages::ReglagesServeur;

use crate::{
    ecrans::Scene,
    etat::{Confirmer, Ecran, Etat, Present, Superposition},
    exemple::{CANAPES, FEU, GENERAL, INES, LE_CAMP, MARLO},
};
use client_reseau::Reponse;
use gpui_kit::{App, Context, Entity};
use protocole::{Categorie, Cible, IdCategorie, IdSalon};

/// Lance une action hors d'une fenêtre ; l'échec s'affiche en haut de l'application.
pub(crate) fn envoyer<T: 'static>(
    etat: &Entity<Etat>,
    demande: Reponse<T>,
    cx: &mut App,
    reussi: impl FnOnce(&mut Etat, T) + 'static,
) {
    etat.update(cx, |_, cx| {
        cx.spawn(async move |etat, cx| {
            let reponse = demande.await;
            _ = etat.update(cx, |etat, cx| {
                match reponse {
                    Ok(valeur) => reussi(etat, valeur),
                    Err(echec) => etat.avis = Some(echec.message.into()),
                }
                cx.notify();
            });
        })
        .detach();
    });
}

fn creation(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.aller(Ecran::Texte(GENERAL), cx);
    etat.ouvrir(Superposition::CreerServeur, cx);
}

fn salon(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.aller(Ecran::Texte(GENERAL), cx);
    etat.ouvrir(Superposition::CreerSalon, cx);
}

fn general(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.aller(Ecran::Texte(GENERAL), cx);
}

/// La maquette 37 : deux personnes autour du feu, des mentions qui attendent.
fn campement(etat: &mut Etat, cx: &mut Context<Etat>) {
    general(etat, cx);
    if let Some(serveur) = etat.serveurs.iter_mut().find(|s| s.id == FEU) {
        serveur.nom = "Le Campement".into();
    }
    if let Some(salon) = etat.salons.iter_mut().find(|s| s.id == LE_CAMP) {
        salon.nom = "Autour du feu".into();
    }
    if let Some(ici) = etat.presents.first().cloned() {
        for id in [MARLO, INES] {
            etat.presents.push(Present { id, salon: LE_CAMP, ..ici.clone() });
        }
    }
    etat.non_lus.retain(|(salon, _)| *salon != IdSalon(8));
    etat.non_lus.push((IdSalon(8), 12));
    etat.mentions = vec![(IdSalon(8), 5)];
}

fn salon_vocal(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.aller(Ecran::Texte(GENERAL), cx);
    etat.ouvrir(Superposition::CreerSalonDans(None, true), cx);
}

fn quitter(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.aller(Ecran::Texte(GENERAL), cx);
    etat.ouvrir(Superposition::Confirmer(Confirmer::Quitter(CANAPES)), cx);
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

/// Deux catégories, dont une repliée ; « clips » en silence.
fn categories(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.aller(Ecran::Texte(GENERAL), cx);
    for (id, nom) in [(1, "Jeux"), (2, "Divers")] {
        let (id, position) = (IdCategorie(id), id as u32);
        etat.categories.push(Categorie { id, serveur: CANAPES, nom: nom.into(), position });
    }
    for salon in etat.salons.iter_mut().filter(|s| s.serveur == CANAPES) {
        salon.categorie = match salon.id.0 {
            2 | 3 => Some(IdCategorie(1)),
            6 | 7 => Some(IdCategorie(2)),
            _ => None,
        };
    }
    let mut reglage = etat.reglage(Cible::Salon(IdSalon(2)));
    reglage.silence_jusqu_a = Some(i64::MAX);
    etat.reglages.push(reglage);
}

pub fn scenes() -> Vec<Scene> {
    let scene = |nom, clair, preparer, clics| Scene { nom, clair, preparer, clics };
    vec![
        scene("21-menu-serveur", false, general, &[(195., 112.), (171., 306.)]),
        scene("21-menu-serveur-clair", true, general, &[(195., 112.), (171., 306.)]),
        scene("36-menu-salon", false, general, &[(-214., 176.), (300., 236.)]),
        scene("36-menu-salon-clair", true, general, &[(-214., 176.), (300., 236.)]),
        scene("36-categories", false, categories, &[]),
        scene("36-menu-categorie", false, categories, &[(-100., 470.)]),
        scene("36-fermeture", false, categories, &[(-100., 470.), (700., 500.)]),
        scene("37-infobulle-serveur", false, campement, &[(36., -193.)]),
        scene("37-infobulle-serveur-clair", true, campement, &[(36., -193.)]),
        scene("40-creer-un-salon", false, salon_vocal, &[]),
        scene("40-creer-un-salon-clair", true, salon_vocal, &[]),
        scene("38-confirmer-quitter", false, quitter, &[]),
        scene("08-creation-serveur", false, creation, COCHER),
        scene("08-creation-serveur-clair", true, creation, COCHER),
        scene("08-creation-serveur-erreur", false, creation, &[(693., 748.)]),
        scene("08-rejoindre", false, creation, REJOINDRE),
        scene("08-creation-salon", false, salon, &[]),
        scene("08-creation-salon-clair", true, salon, &[]),
        scene("08-inviter", false, inviter, &[]),
        scene("08-inviter-clair", true, inviter, &[]),
        scene("38-inviter-expire", false, inviter, &[(590., 653.)]),
        scene("08-serveur-ensemble", false, reglages, &[]),
        scene("08-serveur-ensemble-clair", true, reglages, &[]),
        scene("08-serveur-salons", false, reglages, &[(124., 192.)]),
        scene("08-serveur-membres", false, reglages, &[(124., 232.)]),
        scene("39-membres", false, reglages, &[(124., 232.)]),
        scene("39-membres-role", false, reglages, &[(124., 232.), (1264., 322.)]),
        scene("39-membres-clair", true, reglages, &[(124., 232.)]),
        scene("39-bannis", false, reglages, &[(124., 392.)]),
        scene("08-serveur-invitations", false, reglages, &[(124., 352.)]),
        scene("08-serveur-soundboard", false, reglages, &[(124., 312.)]),
        scene("08-serveur-autocollants", false, reglages, &[(124., 272.)]),
        scene("08-serveur-supprimer", false, reglages, &[(124., 448.)]),
    ]
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use gpui_kit::{AppContext as _, Modifiers, TestAppContext, base::Root, point, px};
    use protocole::IdUtilisateur;

    use super::*;
    use crate::{
        application::Application,
        composants::menu::{self, Entree, Menu},
    };

    #[cfg(target_os = "linux")]
    #[gpui_kit::test]
    #[ignore = "mesure en version optimisée, seul dans le processus"]
    fn cent_allers_retours_entre_salons(cx: &mut TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).expect("initialisation"));
        let mut vue = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let application = cx.new(Application::exemple);
            vue = Some(application.clone());
            Root::new(application, window, cx)
        });
        let etat = cx.read(|cx| vue.expect("application").read(cx).etat.clone());
        for tour in 0..=100 {
            for salon in [protocole::IdSalon(2), GENERAL] {
                let cible = Ecran::Texte(salon);
                etat.update(cx, |e, cx| e.aller(cible, cx));
                cx.run_until_parked();
                cx.executor().advance_clock(crate::composants::mouvement::OUVERTURE);
                cx.run_until_parked();
                assert_eq!(cx.read(|cx| etat.read(cx).ecran), cible);
            }
            if tour % 10 == 0 {
                let etat = std::fs::read_to_string("/proc/self/status").expect("état du processus");
                let fd = std::fs::read_dir("/proc/self/fd").expect("descripteurs").count();
                println!("tour {tour} fd {fd}");
                for ligne in etat.lines().filter(|l| {
                    l.starts_with("VmRSS:") || l.starts_with("VmSwap:") || l.starts_with("Threads:")
                }) {
                    println!("{ligne}");
                }
            }
        }
    }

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

    #[gpui_kit::test]
    fn choisir_les_personnes_d_un_salon_prive(cx: &mut TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).expect("initialisation"));
        let mut vue = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let application = cx.new(Application::exemple);
            vue = Some(application.clone());
            Root::new(application, window, cx)
        });
        let etat = cx.read(|cx| vue.expect("application").read(cx).etat.clone());
        etat.update(cx, salon);
        cx.run_until_parked();
        cx.simulate_input("Secret");
        // Menu ouvert par-dessus la fenêtre : la fenêtre doit rester, le choix s'enregistrer.
        let ouvert = |cx: &mut gpui_kit::VisualTestContext| {
            cx.run_until_parked();
            cx.update(|window, cx| Menu::de(window, cx).read(cx).est_ouvert())
        };
        cx.update(|window, cx| {
            let entrees = vec![Entree::action("Zélie", |_, _| {})];
            menu::ouvrir(point(px(20.), px(20.)), entrees, window, cx);
        });
        assert!(ouvert(cx));
        cx.simulate_keystrokes("down enter");
        assert!(!ouvert(cx));
        assert_eq!(cx.read(|cx| etat.read(cx).superposition), Some(Superposition::CreerSalon));
        // Viser le contenu de la modale, pas seulement le voile dans un coin.
        let centre = cx.update(|window, _| {
            let taille = window.viewport_size();
            point(taille.width / 2., taille.height / 2.)
        });
        let choix = std::rc::Rc::new(std::cell::Cell::new(0));
        for n in 1..=100 {
            let suivi = choix.clone();
            cx.update(|window, cx| {
                let entrees = vec![Entree::action("Nono", move |_, _| suivi.set(suivi.get() + 1))];
                menu::ouvrir(centre, entrees, window, cx);
            });
            assert!(ouvert(cx));
            cx.simulate_click(centre + point(px(40.), px(24.)), Modifiers::default());
            assert!(!ouvert(cx));
            assert_eq!(choix.get(), n);
            assert_eq!(cx.read(|cx| etat.read(cx).superposition), Some(Superposition::CreerSalon));
        }
        cx.simulate_keystrokes("escape");
        cx.executor().advance_clock(crate::composants::mouvement::FERMETURE);
        cx.run_until_parked();
        assert_eq!(cx.read(|cx| etat.read(cx).superposition), None);
    }
}
