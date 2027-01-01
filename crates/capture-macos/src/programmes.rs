//! Les programmes ouverts. Sous macOS, `sysinfo` demande au noyau la liste, les heures et les
//! arguments, d'où il tire le chemin. Rien d'autre n'est gardé, et la mémoire n'est jamais ouverte.

use media_api::{ListeProgrammes, Programme, Resultat};
use std::path::Path;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

#[derive(Default)]
pub struct Programmes {
    systeme: System,
    ouverts: Vec<Programme>,
}

impl ListeProgrammes for Programmes {
    fn relever(&mut self) -> Resultat<&[Programme]> {
        let voulu = ProcessRefreshKind::new().with_exe(UpdateKind::OnlyIfNotSet);
        self.systeme.refresh_processes_specifics(ProcessesToUpdate::All, voulu);
        self.ouverts = self
            .systeme
            .processes()
            .iter()
            .map(|(pid, p)| Programme {
                pid: pid.as_u32(),
                nom: p.name().to_string_lossy().into_owned(),
                chemin: p.exe().filter(|c| !c.as_os_str().is_empty()).map(Path::to_owned),
                lance_le: i64::try_from(p.start_time()).ok().filter(|s| *s > 0).map(|s| s * 1000),
                steam: None,
            })
            .collect();
        Ok(&self.ouverts)
    }

    /// Les applications, hors celles de macOS et leurs programmes d'aide.
    fn avec_fenetre(&mut self) -> Resultat<Vec<Programme>> {
        let moi = std::process::id();
        let application = |c: &Path| {
            let c = c.to_string_lossy();
            c.matches(".app/").count() == 1
                && !c.contains("/Frameworks/")
                && !c.starts_with("/System/")
        };
        let ouverts = self.relever()?.iter();
        Ok(ouverts
            .filter(|p| p.pid != moi && p.chemin.as_deref().is_some_and(application))
            .cloned()
            .collect())
    }
}
