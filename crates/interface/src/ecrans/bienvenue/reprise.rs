//! Une inscription interrompue reprend où elle en était : l'étape et les champs dans les
//! préférences, le jeton d'attente dans le trousseau, le mot de passe nulle part.

use std::sync::Arc;

use client_reseau::Trousseau;
use gpui_kit::{App, Entity, Global, Task};
use protocole::{Horodatage, Secret};
use serde::{Deserialize, Serialize};

use crate::{
    etat::{Ecran, Etape, Etat},
    preferences::{modifier, preferences},
};

const CLE: &str = "inscription";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct InscriptionEnCours {
    pub etape: Etape,
    pub adresse: String,
    pub invitation: String,
    pub pseudo: String,
    pub email: String,
    /// Fin du code envoyé par courriel.
    pub expire_le: Horodatage,
}

/// Absent dans les essais et les photos : le jeton n'est alors gardé nulle part.
struct Coffre(Arc<dyn Trousseau>);

impl Global for Coffre {}

/// Au lancement de la vraie application seulement.
pub(crate) fn ranger_dans(trousseau: Arc<dyn Trousseau>, cx: &mut App) {
    cx.set_global(Coffre(trousseau));
}

pub(super) fn garder_jeton(jeton: Option<Secret>, cx: &App) {
    let Some(coffre) = cx.try_global::<Coffre>().map(|c| c.0.clone()) else { return };
    cx.background_executor()
        .spawn(async move {
            let fait = match jeton {
                Some(jeton) => coffre.ecrire(CLE, &jeton.0),
                None => coffre.effacer(CLE),
            };
            if let Err(erreur) = fait {
                eprintln!("jeton d'inscription : le trousseau ne répond pas : {erreur}");
            }
        })
        .detach();
}

pub(super) fn jeton_garde(cx: &App) -> Task<Option<Secret>> {
    let coffre = cx.try_global::<Coffre>().map(|c| c.0.clone());
    cx.background_executor().spawn(async move {
        coffre?.lire(CLE).ok().flatten().filter(|j| !j.is_empty()).map(Secret)
    })
}

/// Rouvre l'inscription en cours s'il n'y a pas de session, puis note chaque étape franchie.
pub(crate) fn brancher(etat: &Entity<Etat>, cx: &mut App) {
    if let Some(gardee) = preferences(cx).inscription
        && etat.read(cx).ecran == Ecran::Connexion
        && gardee.etape <= Etape::Courriel
    {
        etat.update(cx, |etat, cx| etat.aller(Ecran::Bienvenue(gardee.etape), cx));
    }
    let mut vu = None;
    cx.observe(etat, move |etat, cx| {
        let ecran = etat.read(cx).ecran;
        if vu.replace(ecran) != Some(ecran) {
            noter(ecran, cx);
        }
    })
    .detach();
}

fn noter(ecran: Ecran, cx: &mut App) {
    let gardee = preferences(cx).inscription;
    let avant = gardee.as_ref().map(|i| i.etape);
    let apres = match ecran {
        Ecran::Ouverture => return,
        // Sans trousseau, la personne se reconnecte puis reprend son bonhomme.
        Ecran::Connexion if avant > Some(Etape::Courriel) => return,
        // Le compte existe : ses champs ne servent plus.
        Ecran::Bienvenue(etape) if etape > Etape::Courriel => {
            Some(InscriptionEnCours { etape, ..Default::default() })
        }
        Ecran::Bienvenue(etape) => Some(InscriptionEnCours { etape, ..gardee.unwrap_or_default() }),
        _ => None,
    };
    if avant == Some(Etape::Courriel) && ecran != Ecran::Bienvenue(Etape::Courriel) {
        garder_jeton(None, cx);
    }
    modifier(cx, |p| p.inscription = apres);
}

/// Où reprendre une fois la session ouverte, si le parcours n'était pas fini.
pub(crate) fn suite(cx: &App) -> Option<Ecran> {
    let etape = preferences(cx).inscription?.etape;
    Some(Ecran::Bienvenue(if etape <= Etape::Courriel { Etape::Couleur } else { etape }))
}
