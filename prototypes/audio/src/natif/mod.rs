//! Capture et lecture natives : PipeWire sous Linux, WASAPI sous Windows.

#[cfg(target_os = "linux")]
mod pipewire;
#[cfg(target_os = "linux")]
use pipewire as systeme;
#[cfg(windows)]
mod wasapi;
#[cfg(windows)]
use wasapi as systeme;

use anyhow::{Result, bail};

#[derive(Debug, Clone)]
pub struct Appareil {
    pub id: String,
    pub nom: String,
    pub defaut: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Appareils {
    pub micros: Vec<Appareil>,
    pub sorties: Vec<Appareil>,
}

/// Appelé dans le fil audio : ni verrou, ni allocation, ni journal.
/// Reçoit les échantillons et l'instant de `chaine::maintenant`.
pub type Recoit = Box<dyn FnMut(&[f32], i64) + Send>;
/// Appelé dans le fil audio : remplit des trames stéréo.
pub type Produit = Box<dyn FnMut(&mut [f32], i64) + Send>;

/// Ce qu'on ouvre. `None` à la place d'un identifiant : le périphérique par défaut.
#[derive(Default)]
pub struct Plan {
    /// Micro, mono.
    pub micro: Option<(Option<String>, Recoit)>,
    /// Tout ce que joue une sortie, stéréo : « monitor » PipeWire ou loopback WASAPI.
    pub reference: Option<(Option<String>, Recoit)>,
    pub sortie: Option<(Option<String>, Produit)>,
}

/// Les flux ouverts. Ils s'arrêtent quand cette valeur disparaît.
pub struct Flux(#[allow(dead_code, reason = "sert par son Drop")] systeme::Flux);

pub fn lister() -> Result<Appareils> {
    systeme::lister()
}

pub fn ouvrir(plan: Plan) -> Result<Flux> {
    // Initialise l’horloge avant les rappels temps réel.
    crate::chaine::maintenant();
    Ok(Flux(systeme::ouvrir(plan)?))
}

/// Retrouve un périphérique par son identifiant ou un morceau de son nom. Jamais de repli sur un
/// autre : un nom faux est une erreur.
pub fn choisir(liste: &[Appareil], demande: &Option<String>) -> Result<Option<String>> {
    let Some(demande) = demande else { return Ok(None) };
    if let Some(exact) = liste.iter().find(|a| a.id == *demande) {
        return Ok(Some(exact.id.clone()));
    }
    let cherche = demande.to_lowercase();
    let trouves: Vec<&Appareil> = liste
        .iter()
        .filter(|a| {
            a.nom.to_lowercase().contains(&cherche) || a.id.to_lowercase().contains(&cherche)
        })
        .collect();
    match trouves.as_slice() {
        [seul] => Ok(Some(seul.id.clone())),
        [] => bail!("aucun périphérique ne correspond à « {demande} »"),
        _ => bail!("plusieurs périphériques correspondent à « {demande} »"),
    }
}

/// Donne au fil courant la priorité d'un fil audio, si le système le permet.
pub fn prioriser() {
    systeme::prioriser();
}
