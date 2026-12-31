//! Le rendu 3D, partagé par toute l'application : une seule carte graphique ouverte.
use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use scene3d::{
    gpu::{Qualite, Rendu},
    graphe::Vue,
};

enum Etat {
    Absent,
    Ouvert(Box<Rendu>),
    /// Aucune carte compatible : inutile de réessayer.
    Refuse(String),
}
static MOTEUR: Mutex<Etat> = Mutex::new(Etat::Absent);
/// Modèles jetés par le fil d'affichage, oubliés au rendu suivant pour ne jamais l'attendre.
static A_OUBLIER: Mutex<Vec<u64>> = Mutex::new(Vec::new());

fn prend<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn oublie(ids: impl IntoIterator<Item = u64>) {
    prend(&A_OUBLIER).extend(ids);
}

/// Attend son tour puis dessine. Hors du fil d'affichage seulement.
pub fn avec<T>(f: impl FnOnce(&mut Rendu) -> Result<T, String>) -> Result<T, String> {
    let mut moteur = prend(&MOTEUR);
    if let Etat::Absent = *moteur {
        *moteur = match Rendu::new() {
            // Un rendu logiciel occuperait tout le processeur : une image fixe vaut mieux.
            Ok(r) if r.logiciel() => Etat::Refuse(format!("{} sans carte graphique", r.carte())),
            Ok(r) => Etat::Ouvert(Box::new(r)),
            Err(e) => Etat::Refuse(e),
        };
    }
    match &mut *moteur {
        Etat::Ouvert(r) => {
            for id in prend(&A_OUBLIER).drain(..) {
                r.oublie(id);
            }
            f(r)
        }
        Etat::Refuse(e) => Err(e.clone()),
        Etat::Absent => Err("Moteur 3D absent".into()),
    }
}

/// Dessine la scène vivante à cette qualité. Rend aussi le temps passé, sans l'attente du tour.
pub fn scene(vue: &Vue, taille: [u32; 2], qualite: Qualite) -> Result<(Vec<u8>, Duration), String> {
    avec(|r| {
        let debut = Instant::now();
        r.qualite = qualite;
        let pixels = r.image(vue, taille);
        // Les portraits, dessinés une fois, restent toujours au mieux.
        r.qualite = Qualite::default();
        Ok((pixels?, debut.elapsed()))
    })
}
