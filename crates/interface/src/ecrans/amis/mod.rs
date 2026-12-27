//! Amis, demandes, conversations privées et profil (maquette 06).

mod carte;
mod colonne;
mod commun;
mod exemple;
mod page;
mod prive;
mod profil;
mod relations;

pub use carte::CarteProfil;
pub use page::Amis;
pub use prive::Prive;
pub(crate) use relations::oublier;

use gpui_kit::Context;
use protocole::Presence;

use crate::{
    ecrans::Scene,
    etat::{Ecran, Etat, Superposition},
    exemple::{LE_CANAPE, ZELIE},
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
    ]
}
