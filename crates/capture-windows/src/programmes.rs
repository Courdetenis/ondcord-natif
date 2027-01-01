//! Les programmes ouverts : nom, chemin et heure de lancement.
//!
//! `sysinfo` ouvre chaque processus avec le droit de lire sa mémoire, ce qu'un anti-triche peut
//! prendre pour une attaque. Ici, seulement `PROCESS_QUERY_LIMITED_INFORMATION`.

use crate::{
    ecran,
    systeme::{erreur, texte},
};
use anyhow::{Context, Result};
use media_api::{ListeProgrammes, Programme, Resultat};
use std::{collections::HashMap, ffi::c_void, os::windows::ffi::OsStrExt, path::Path};
use windows::{
    Win32::{
        Foundation::{CloseHandle, FILETIME},
        Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            Threading::{
                GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
        },
    },
    core::{HSTRING, PCWSTR, PWSTR},
};

#[derive(Default)]
pub struct Programmes(Vec<Programme>);

/// Numéro et nom de chaque processus.
fn lister() -> Result<Vec<(u32, String)>> {
    let mut trouves = Vec::new();
    // SAFETY: la photo est à nous et refermée une fois. La structure est locale, sa taille remplie.
    unsafe {
        let photo = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).context("processus")?;
        let mut p =
            PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut suite = Process32FirstW(photo, &mut p);
        while suite.is_ok() {
            trouves.push((p.th32ProcessID, texte(&p.szExeFile)));
            suite = Process32NextW(photo, &mut p);
        }
        let _ = CloseHandle(photo);
    }
    Ok(trouves)
}

/// Un refus laisse le chemin et l'heure vides : le nom suffit alors.
fn decrire(pid: u32, nom: String) -> Programme {
    let mut programme = Programme { pid, nom, ..Programme::default() };
    // SAFETY: le droit demandé ne donne accès ni à la mémoire ni aux fils du programme. Les sorties
    // sont locales, la taille passée est la leur, et la poignée est refermée une fois.
    unsafe {
        let Ok(processus) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return programme;
        };
        let (mut chemin, mut taille) = ([0u16; 1024], 1024);
        let sortie = PWSTR(chemin.as_mut_ptr());
        if QueryFullProcessImageNameW(processus, PROCESS_NAME_WIN32, sortie, &mut taille).is_ok() {
            programme.chemin = Some(texte(&chemin).into());
        }
        let [mut debut, mut fin, mut noyau, mut code] = [FILETIME::default(); 4];
        if GetProcessTimes(processus, &mut debut, &mut fin, &mut noyau, &mut code).is_ok() {
            let cent_ns = i64::from(debut.dwHighDateTime) << 32 | i64::from(debut.dwLowDateTime);
            // Windows compte depuis 1601.
            programme.lance_le = Some(cent_ns / 10_000 - 11_644_473_600_000);
        }
        let _ = CloseHandle(processus);
    }
    programme
}

impl ListeProgrammes for Programmes {
    fn relever(&mut self) -> Resultat<&[Programme]> {
        let liste = lister().map_err(erreur)?;
        let mut connus: HashMap<_, _> =
            std::mem::take(&mut self.0).into_iter().map(|p| (p.pid, p)).collect();
        // Les numéros 0 et 4 sont Windows lui-même.
        self.0 = liste
            .into_iter()
            .filter(|(pid, _)| *pid > 4)
            .map(|(pid, nom)| match connus.remove(&pid) {
                Some(connu) if connu.nom == nom => connu,
                _ => decrire(pid, nom),
            })
            .collect();
        Ok(&self.0)
    }

    fn avec_fenetre(&mut self) -> Resultat<Vec<Programme>> {
        let fenetres = ecran::processus_des_fenetres().map_err(erreur)?;
        Ok(self.relever()?.iter().filter(|p| fenetres.contains(&p.pid)).cloned().collect())
    }

    fn produit(&self, chemin: &Path) -> Option<String> {
        let chemin: Vec<u16> = chemin.as_os_str().encode_wide().chain([0]).collect();
        let chemin = PCWSTR(chemin.as_ptr());
        // SAFETY: le chemin finit par un zéro. Les pointeurs rendus visent `infos`, vivant jusqu'au
        // bout, et leur longueur est celle que Windows annonce.
        unsafe {
            let taille = GetFileVersionInfoSizeW(chemin, None);
            if taille == 0 {
                return None;
            }
            // Par blocs de huit octets : les structures lues dedans sont alignées.
            let mut infos = vec![0u64; (taille as usize).div_ceil(8)];
            GetFileVersionInfoW(chemin, None, taille, infos.as_mut_ptr().cast()).ok()?;
            // `unite` : Windows compte les textes en caractères, le reste en octets. Un fichier
            // abîmé peut annoncer plus que ce qu'il contient.
            let fin = infos.as_ptr_range().end.cast::<u8>();
            let lire = |cle: &str, unite: usize| {
                let (mut debut, mut longueur) = (std::ptr::null_mut::<c_void>(), 0);
                let cle = HSTRING::from(cle);
                VerQueryValueW(infos.as_ptr().cast(), &cle, &mut debut, &mut longueur)
                    .as_bool()
                    .then_some((debut, longueur as usize))
                    .filter(|(debut, longueur)| {
                        let place = (fin as usize).saturating_sub(debut.addr());
                        !debut.is_null() && *longueur > 0 && longueur * unite <= place
                    })
            };
            let (langues, octets) = lire("\\VarFileInfo\\Translation", 1)?;
            let langues = std::slice::from_raw_parts(langues.cast::<[u16; 2]>(), octets / 4);
            langues.iter().find_map(|[langue, page]| {
                let cle = format!("\\StringFileInfo\\{langue:04x}{page:04x}\\ProductName");
                let (debut, longueur) = lire(&cle, 2)?;
                let nom = texte(std::slice::from_raw_parts(debut.cast::<u16>(), longueur));
                Some(nom.trim().to_owned()).filter(|nom| !nom.is_empty())
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn se_trouve_lui_meme() {
        let mut liste = Programmes::default();
        let moi = |l: &[Programme]| l.iter().find(|p| p.pid == std::process::id()).cloned();
        let vu = moi(liste.relever().unwrap()).unwrap();
        assert_eq!(vu.chemin, std::env::current_exe().ok());
        let maintenant =
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()
                as i64;
        assert!((0..600_000).contains(&(maintenant - vu.lance_le.unwrap())));
        // Le second relevé rend la même chose, sans rien redemander.
        assert_eq!(moi(liste.relever().unwrap()), Some(vu));
    }

    #[test]
    fn nom_du_produit() {
        let liste = Programmes::default();
        let nom = liste.produit(Path::new("C:\\Windows\\explorer.exe")).unwrap();
        assert!(nom.contains("Windows"), "{nom}");
        assert_eq!(liste.produit(Path::new("C:\\rien.exe")), None);
    }
}
