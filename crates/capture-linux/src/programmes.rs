//! Les programmes ouverts, lus dans `/proc`.

use media_api::{ListeProgrammes, Programme, Resultat};
use std::{collections::HashMap, fs, os::unix::fs::MetadataExt as _, path::Path};

#[derive(Default)]
pub struct Programmes {
    ouverts: Vec<Programme>,
    /// Heure de démarrage de l'ordinateur, en millisecondes.
    demarrage: Option<i64>,
}

/// Nom court et heure de lancement, en centièmes de seconde depuis le démarrage.
fn stat(texte: &str) -> Option<(&str, i64)> {
    // Le nom peut contenir des espaces et des parenthèses : la dernière le ferme.
    let (debut, fin) = (texte.find('(')? + 1, texte.rfind(')')?);
    // Le 22e champ. Le noyau l'annonce toujours en centièmes de seconde aux programmes.
    let lance = texte.get(fin + 1..)?.split_whitespace().nth(19)?.parse().ok()?;
    Some((texte.get(debut..fin)?, lance))
}

fn numero_steam(environnement: &[u8]) -> Option<u32> {
    let valeur = environnement.split(|o| *o == 0).find_map(|v| v.strip_prefix(b"SteamAppId="))?;
    std::str::from_utf8(valeur).ok()?.parse().ok().filter(|n| *n != 0)
}

impl ListeProgrammes for Programmes {
    fn relever(&mut self) -> Resultat<&[Programme]> {
        let refus = |e: std::io::Error| crate::erreur(e.into());
        if self.demarrage.is_none() {
            let stat = fs::read_to_string("/proc/stat").map_err(refus)?;
            let secondes = stat.lines().find_map(|l| l.strip_prefix("btime ")?.trim().parse().ok());
            self.demarrage = secondes.map(|s: i64| s * 1000);
        }
        // SAFETY: rend un nombre, sans condition d'emploi.
        let moi = unsafe { libc::geteuid() };
        let mut connus: HashMap<_, _> =
            std::mem::take(&mut self.ouverts).into_iter().map(|p| (p.pid, p)).collect();
        for entree in fs::read_dir("/proc").map_err(refus)?.flatten() {
            let Some(pid) = entree.file_name().to_str().and_then(|n| n.parse().ok()) else {
                continue;
            };
            // Ceux des autres et du système ne sont pas des jeux.
            if entree.metadata().map(|m| m.uid()).ok() != Some(moi) {
                continue;
            }
            let dossier = entree.path();
            // Un programme fermé entre-temps.
            let Ok(texte) = fs::read(dossier.join("stat")) else { continue };
            let texte = String::from_utf8_lossy(&texte);
            let Some((nom, lance)) = stat(&texte) else { continue };
            let lance_le = self.demarrage.map(|d| d + lance * 10);
            let connu = connus.remove(&pid).filter(|p| p.nom == nom && p.lance_le == lance_le);
            self.ouverts.push(connu.unwrap_or_else(|| Programme {
                pid,
                nom: nom.to_owned(),
                chemin: fs::read_link(dossier.join("exe")).ok(),
                lance_le,
                steam: fs::read(dossier.join("environ")).ok().and_then(|e| numero_steam(&e)),
            }));
        }
        Ok(&self.ouverts)
    }

    /// Wayland ne dit pas qui a une fenêtre : tout ce qui ne vient pas du système.
    fn avec_fenetre(&mut self) -> Resultat<Vec<Programme>> {
        let systeme = ["/usr", "/bin", "/sbin", "/lib", "/opt/ondcord", "/nix/store"];
        // Wine ouvre tous les programmes Windows : l'ajouter donnerait le même nom à tous.
        let wine =
            |c: &Path| c.file_name().is_some_and(|n| n.to_string_lossy().starts_with("wine"));
        let ailleurs = |c: &Path| !wine(c) && !systeme.iter().any(|s| c.starts_with(s));
        let moi = std::process::id();
        let ouverts = self.relever()?.iter();
        Ok(ouverts
            .filter(|p| p.pid != moi && p.chemin.as_deref().is_some_and(ailleurs))
            .cloned()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_les_fichiers_du_noyau() {
        let suite = "S 1 1 1 0 -1 4194304 1 2 3 4 5 6 7 8 20 0 1 0 98765 1000 2";
        assert_eq!(stat(&format!("42 (jeu (beta) 2) {suite}")), Some(("jeu (beta) 2", 98765)));
        assert_eq!(stat("42 (jeu"), None);
        assert_eq!(numero_steam(b"A=1\0SteamAppId=2357570\0B=2"), Some(2_357_570));
        assert_eq!(numero_steam(b"SteamAppId=0"), None);
        assert_eq!(numero_steam(b"PATH=/usr/bin"), None);
    }

    #[test]
    fn se_trouve_lui_meme() {
        let mut liste = Programmes::default();
        let moi = |l: &[Programme]| l.iter().find(|p| p.pid == std::process::id()).cloned();
        let vu = moi(liste.relever().unwrap()).unwrap();
        assert_eq!(vu.chemin, std::env::current_exe().ok());
        assert!(vu.lance_le.is_some());
        assert_eq!(moi(liste.relever().unwrap()), Some(vu));
    }
}
