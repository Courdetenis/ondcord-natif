//! Amis, demandes, conversations privées et profil (maquette 06).

mod aller_a;
mod carte;
mod colonne;
mod commun;
mod exemple;
mod flottante;
mod page;
mod prive;
mod profil;
mod reception;
mod relations;
mod statut;

pub use aller_a::AllerA;
pub use carte::CarteProfil;
pub use page::Amis;
pub use prive::Prive;
pub use reception::Reception;
pub(crate) use relations::oublier;
pub use statut::MonStatut;

use gpui_kit::Context;
use protocole::Presence;

use crate::{
    ecrans::Scene,
    etat::{Ecran, Etat, Superposition},
    exemple::{ALEXIS, GENERAL, LE_CANAPE, ZELIE, en_jeu as exemple_en_jeu},
};

fn ouvrir_amis(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.aller(Ecran::Amis, cx);
}

fn ouvrir_prive(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.aller(Ecran::Prive(ZELIE), cx);
}

fn ouvrir_carte(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.aller(Ecran::Vocal(LE_CANAPE), cx);
    etat.ouvrir(Superposition::Profil(ZELIE), cx);
}

/// Le statut des maquettes 27 et 28.
fn ouvrir_general(etat: &mut Etat, cx: &mut Context<Etat>) {
    for (qui, statut) in [(ZELIE, "🏆 volant réparé, attention"), (ALEXIS, "🍕 Raclette en cours")]
    {
        if let Some(u) = etat.utilisateurs.iter_mut().find(|u| u.id == qui) {
            u.statut = Some(statut.into());
        }
    }
    etat.aller(Ecran::Texte(GENERAL), cx);
}

fn vider(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.amis.clear();
    etat.aller(Ecran::Amis, cx);
}

fn absents(etat: &mut Etat, cx: &mut Context<Etat>) {
    for u in &mut etat.utilisateurs {
        u.presence = Presence::HorsLigne;
    }
    etat.aller(Ecran::Amis, cx);
}

fn en_jeu(etat: &mut Etat, cx: &mut Context<Etat>) {
    exemple_en_jeu(etat);
    ouvrir_general(etat, cx);
}

fn amis_en_jeu(etat: &mut Etat, cx: &mut Context<Etat>) {
    exemple_en_jeu(etat);
    ouvrir_amis(etat, cx);
}

pub fn scenes() -> Vec<Scene> {
    let scene = |nom, clair, preparer, clics| Scene { nom, clair, preparer, clics };
    vec![
        scene("06-amis", false, ouvrir_amis, &[]),
        scene("06-amis-clair", true, ouvrir_amis, &[]),
        scene("06-amis-demandes", false, ouvrir_amis, &[(918., 62.)]),
        scene("06-amis-ajouter-erreur", false, ouvrir_amis, &[(1000., 62.), (970., 166.)]),
        scene("06-amis-en-ligne-vide", false, absents, &[(760., 62.)]),
        scene("06-amis-vide", false, vider, &[]),
        scene("06-amis-menu", false, ouvrir_amis, &[(1395., 552.)]),
        scene("06-amis-prive", false, ouvrir_prive, &[]),
        scene("06-amis-prive-clair", true, ouvrir_prive, &[]),
        scene("06-amis-carte", false, ouvrir_carte, &[]),
        scene("27-carte", false, ouvrir_general, &[(1290., 300.)]),
        scene("27-carte-clair", true, ouvrir_general, &[(1290., 300.)]),
        scene("59-profil-en-jeu", false, en_jeu, &[(1290., 300.)]),
        scene("59-profil-en-jeu-clair", true, en_jeu, &[(1290., 300.)]),
        scene("60-amis-en-jeu", false, amis_en_jeu, &[]),
        scene("60-amis-en-jeu-clair", true, amis_en_jeu, &[]),
        scene("28-mon-statut", false, ouvrir_general, &[(130., 872.), (230., 632.), (460., 640.)]),
        scene("28-mon-statut-clair", true, ouvrir_general, &[(130., 872.)]),
    ]
}
