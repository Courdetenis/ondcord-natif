//! Ce que le registre de Windows dit des jeux. Lecture seule.

use std::path::{Path, PathBuf};

use windows_registry::{CURRENT_USER, Key, LOCAL_MACHINE};

use crate::{Sources, normal};

pub fn sources() -> Sources {
    let steam = CURRENT_USER.open(r"Software\Valve\Steam").and_then(|c| c.get_string("SteamPath"));
    let epic = LOCAL_MACHINE
        .open(r"SOFTWARE\WOW6432Node\Epic Games\EpicGamesLauncher")
        .and_then(|c| c.get_string("AppDataPath"))
        .map(PathBuf::from)
        .ok()
        .or_else(|| {
            let donnees = PathBuf::from(std::env::var_os("ProgramData")?);
            Some(donnees.join(r"Epic\EpicGamesLauncher\Data"))
        });
    Sources {
        steam: steam.ok().map(PathBuf::from).into_iter().collect(),
        epic: epic.map(|d| d.join("Manifests")).into_iter().collect(),
        registre: true,
    }
}

fn enfants(racine: &Key, chemin: &str) -> Vec<(String, Key)> {
    let Ok(cle) = racine.open(chemin) else { return Vec::new() };
    let Ok(noms) = cle.keys() else { return Vec::new() };
    noms.filter_map(|nom| Some((nom.clone(), cle.open(&nom).ok()?))).collect()
}

/// Numéro, nom et dossier des jeux GOG.
pub fn gog() -> Vec<(String, String, PathBuf)> {
    enfants(LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\GOG.com\Games")
        .into_iter()
        // Une extension dépend du jeu, dans le même dossier.
        .filter(|(_, c)| c.get_string("dependsOn").unwrap_or_default().is_empty())
        .filter_map(|(numero, cle)| {
            let (nom, dossier) = (cle.get_string("gameName").ok()?, cle.get_string("path").ok()?);
            Some((numero, nom, dossier.into()))
        })
        .collect()
}

/// Les programmes que Windows a reconnus comme des jeux, en chemins normaux.
pub fn windows() -> Vec<String> {
    enfants(CURRENT_USER, r"System\GameConfigStore\Children")
        .into_iter()
        .filter_map(|(_, cle)| cle.get_string("MatchedExeFullPath").ok())
        .map(|chemin| normal(Path::new(&chemin)))
        .collect()
}
