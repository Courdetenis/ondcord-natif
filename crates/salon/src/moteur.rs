//! Le rendu 3D, partagé par toute l'application : une seule carte graphique ouverte.
use std::sync::{Mutex, MutexGuard, PoisonError};

use scene3d::gpu::Rendu;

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
