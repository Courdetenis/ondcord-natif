//! Le jeu en cours : le reconnaître sur ce PC, le dire aux amis, lire le leur.
//!
//! Seuls le nom et l'heure de lancement partent. La liste des programmes, les chemins et les jeux
//! masqués restent ici, et ne vont dans aucun journal.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::Duration,
};

use ::jeux::{Detecteur, Jeu, Origine, Sources};
use futures::{
    StreamExt as _,
    channel::mpsc::{UnboundedSender, unbounded},
    future::{Either, select},
};
use gpui_kit::{App, Context, SharedString, Task};
use media_api::ListeProgrammes;
use protocole::{Horodatage, MessageClient, Utilisateur};
use serde::{Deserialize, Serialize};

use crate::{
    composants::Activite,
    dates,
    etat::Etat,
    preferences::{Preferences, modifier, preferences},
};

#[cfg(target_os = "linux")]
use capture_linux::programmes;
#[cfg(target_os = "macos")]
use capture_macos::programmes;
#[cfg(windows)]
use capture_windows::programmes;

/// Entre deux relevés des programmes ouverts.
const RELEVE: Duration = Duration::from_secs(10);

/// Une application d'avant l'Alpha 0.6.1 montre la phrase entière ; celle-ci met une manette à la
/// place.
const PHRASE: &str = "Joue à ";

/// Le jeu de quelqu'un, tel que le serveur le donne.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EnCours {
    pub nom: SharedString,
    /// Absent : son application ou le serveur ne le dit pas.
    pub depuis: Option<Horodatage>,
}

impl EnCours {
    /// Rien si l'activité n'est pas un jeu.
    pub fn de(qui: &Utilisateur) -> Option<Self> {
        let nom = qui.activite.as_deref()?.strip_prefix(PHRASE)?.trim();
        let depuis = qui.activite_depuis;
        (!nom.is_empty()).then(|| Self { nom: nom.to_owned().into(), depuis })
    }

    /// « Turbo Colline, 42 min ».
    pub fn en_texte(&self) -> String {
        match self.depuis {
            Some(depuis) => format!("{}, {}", self.nom, dates::ecoule(depuis)),
            None => self.nom.to_string(),
        }
    }
}

/// Un jeu déjà vu sur ce PC, ou ajouté à la main.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct JeuVu {
    pub id: String,
    pub nom: String,
    /// Choisi par la personne.
    #[serde(default)]
    pub surnom: Option<String>,
    pub origine: Origine,
    pub vu_le: Horodatage,
    #[serde(default)]
    pub masque: bool,
    /// Ce n'est pas un jeu : plus jamais montré, même relancé.
    #[serde(default)]
    pub retire: bool,
    /// Le programme, pour un jeu ajouté à la main.
    #[serde(default)]
    pub programme: Option<String>,
}

impl JeuVu {
    pub fn nom(&self) -> &str {
        self.surnom.as_deref().unwrap_or(&self.nom)
    }
}

#[derive(Default)]
pub(crate) struct Jeux {
    /// Le dernier lancé d'abord. Absent : pas encore de relevé.
    pub ouverts: Option<Vec<Jeu>>,
    /// Ce que le serveur sait, une fois dit.
    annonce: Option<Option<(String, Horodatage)>>,
    /// Ceux de ces programmes qui sont des jeux, masqués compris. Pour la surcouche, jamais envoyé.
    programmes: HashSet<u32>,
    reveil: Option<UnboundedSender<()>>,
    _releve: Option<Task<()>>,
}

impl Jeux {
    pub fn est_ouvert(&self, id: &str) -> bool {
        self.ouverts.iter().flatten().any(|j| j.id == id)
    }

    pub fn est_un_jeu(&self, pid: u32) -> bool {
        self.programmes.contains(&pid)
    }

    /// Relève tout de suite, sans attendre le prochain tour.
    pub fn reveiller(&self) {
        if let Some(reveil) = &self.reveil {
            let _ = reveil.unbounded_send(());
        }
    }

    /// Une autre session commence : le serveur ne sait plus rien.
    pub fn nouvelle_session(self) -> Self {
        Self { annonce: None, ..self }
    }
}

/// Le jeu à montrer : le dernier lancé qui n'est ni masqué, ni retiré.
fn a_montrer(ouverts: &[Jeu], p: &Preferences) -> Option<(String, Horodatage)> {
    ouverts.iter().find_map(|jeu| {
        let vu = p.jeux.iter().find(|v| v.id == jeu.id)?;
        (!vu.masque && !vu.retire).then(|| (vu.nom().to_owned(), jeu.lance_le))
    })
}

/// Un relevé, hors du fil de l'interface.
struct Releve {
    liste: Box<dyn ListeProgrammes>,
    /// Lit le nom inscrit dans un fichier pendant que l'autre prête sa liste.
    lecteur: Box<dyn ListeProgrammes>,
    detecteur: Detecteur,
}

impl Releve {
    /// Les jeux ouverts, et leurs programmes. Rien si le système refuse sa liste.
    fn faire(&mut self, connus: &[JeuVu]) -> Option<(Vec<Jeu>, HashSet<u32>)> {
        let programmes = self.liste.relever().ok()?;
        let ajoutes: Vec<_> = connus.iter().filter_map(|j| j.programme.clone()).collect();
        let produit = |chemin: &Path| self.lecteur.produit(chemin);
        let ouverts = self.detecteur.relever(programmes, &ajoutes, &produit, dates::maintenant());
        let retire = |id: &str| connus.iter().any(|j| j.retire && j.id == id);
        let jeux = self.detecteur.programmes().filter(|(_, id)| !retire(id));
        Some((ouverts, jeux.map(|(pid, _)| pid).collect()))
    }
}

impl Etat {
    /// Dans la liste des membres : le jeu, sinon le statut, sinon le vocal.
    pub(crate) fn activite(&self, qui: &Utilisateur) -> Option<Activite> {
        if let Some(jeu) = EnCours::de(qui) {
            return Some(Activite::Jeu(jeu, None));
        }
        let vocal = || {
            let present = self.presents.iter().find(|p| p.id == qui.id)?;
            Some(if present.enceintes { "En vocal, sur enceintes" } else { "En vocal" }.to_owned())
        };
        let texte = qui.activite.clone().or_else(|| qui.statut.clone()).or_else(vocal)?;
        Some(Activite::Texte(texte.into()))
    }

    /// Relève les jeux jusqu'à la fin, fenêtre réduite comprise.
    pub(crate) fn suivre_les_jeux(&mut self, sources: Sources, cx: &mut Context<Self>) {
        let (reveil, mut reveils) = unbounded();
        self.jeux.reveil = Some(reveil);
        self.jeux._releve = Some(cx.spawn(async move |etat, cx| {
            let (liste, lecteur) = (programmes(), programmes());
            let mut releve = Releve { liste, lecteur, detecteur: Detecteur::new(sources) };
            loop {
                let p = cx.update(|cx| preferences(cx));
                let Ok(surcouche) = etat.read_with(cx, |etat, _| etat.surcouche.suivie) else {
                    return;
                };
                // La surcouche en a besoin même quand je ne montre rien à mes amis.
                if p.montrer_jeux || surcouche {
                    let travail = async move {
                        let trouves = releve.faire(&p.jeux);
                        (releve, trouves)
                    };
                    let (rendu, trouves) = cx.background_executor().spawn(travail).await;
                    releve = rendu;
                    let recevoir = |etat: &mut Etat, cx: &mut Context<Etat>| {
                        if let Some((ouverts, programmes)) = trouves {
                            etat.programmes_des_jeux(programmes, cx);
                            etat.jeux_ouverts(ouverts, cx);
                        }
                    };
                    if etat.update(cx, recevoir).is_err() {
                        return;
                    }
                } else {
                    releve.detecteur.oublier();
                }
                let attente = cx.background_executor().timer(RELEVE);
                match select(attente, reveils.next()).await {
                    Either::Right((None, _)) => return,
                    Either::Left(_) | Either::Right(_) => {}
                }
            }
        }));
    }

    pub(crate) fn programmes_des_jeux(&mut self, programmes: HashSet<u32>, cx: &mut Context<Self>) {
        if self.jeux.programmes != programmes {
            self.jeux.programmes = programmes;
            cx.notify();
        }
    }

    fn jeux_ouverts(&mut self, ouverts: Vec<Jeu>, cx: &mut Context<Self>) {
        // Coupé pendant le relevé, ou rien de neuf : rien à redessiner.
        if !preferences(cx).montrer_jeux || self.jeux.ouverts.as_ref() == Some(&ouverts) {
            return;
        }
        let avant = self.jeux.ouverts.replace(ouverts.clone()).unwrap_or_default();
        let maintenant = dates::maintenant();
        modifier(cx, |p| {
            for jeu in avant.iter().chain(&ouverts) {
                match p.jeux.iter_mut().find(|v| v.id == jeu.id) {
                    Some(vu) => vu.vu_le = maintenant,
                    None => p.jeux.push(JeuVu {
                        id: jeu.id.clone(),
                        nom: jeu.nom.clone(),
                        surnom: None,
                        origine: jeu.origine,
                        vu_le: maintenant,
                        masque: false,
                        retire: false,
                        programme: None,
                    }),
                }
            }
        });
        self.annoncer_jeu(cx);
        cx.notify();
    }

    /// Dit au serveur ce qui a changé. Après une coupure, `client-reseau` le redit seul.
    pub(crate) fn annoncer_jeu(&mut self, cx: &mut Context<Self>) {
        let p = preferences(cx);
        let voulu = match &self.jeux.ouverts {
            _ if !p.montrer_jeux => None,
            Some(ouverts) => a_montrer(ouverts, &p),
            None => return,
        };
        // Sans liaison, même coupée, il n'y a pas de session à qui le dire.
        let Some(client) = self.client.as_ref().filter(|_| self.liaison.is_some()) else { return };
        if self.jeux.annonce.as_ref() == Some(&voulu) {
            return;
        }
        client.signaler(MessageClient::Activite {
            activite: voulu.as_ref().map(|(nom, _)| format!("{PHRASE}{nom}")),
            activite_depuis: voulu.as_ref().map(|(_, depuis)| *depuis),
        });
        self.jeux.annonce = Some(voulu);
    }

    /// Ce que mes amis voient en ce moment.
    pub(crate) fn mon_jeu(&self, cx: &App) -> Option<EnCours> {
        let p = preferences(cx);
        let ouverts = self.jeux.ouverts.as_deref().filter(|_| p.montrer_jeux)?;
        let (nom, depuis) = a_montrer(ouverts, &p)?;
        Some(EnCours { nom: nom.into(), depuis: Some(depuis) })
    }

    /// Change les réglages des jeux. L'effet chez les autres est immédiat.
    pub(crate) fn regler_jeux(
        &mut self,
        changer: impl FnOnce(&mut Preferences),
        cx: &mut Context<Self>,
    ) {
        modifier(cx, changer);
        if !preferences(cx).montrer_jeux {
            self.jeux.ouverts = Some(Vec::new());
        }
        self.annoncer_jeu(cx);
        self.jeux.reveiller();
        cx.notify();
    }
}

/// Un programme à proposer dans « Ajouter un jeu ».
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Candidat {
    pub nom: SharedString,
    /// « VieuxChateau.exe, D:\Jeux ».
    pub detail: SharedString,
    pub chemin: String,
}

pub(crate) fn candidat(chemin: &Path, lecteur: &dyn ListeProgrammes) -> Candidat {
    let fichier = chemin.file_name().unwrap_or_default().to_string_lossy();
    // Le dossier aide à reconnaître un jeu, pas un logiciel installé à la place habituelle.
    let dossier = chemin.parent().map(|d| d.display().to_string());
    let dossier = dossier.filter(|d| !d.to_lowercase().contains("program files"));
    let detail = match dossier {
        Some(dossier) => format!("{fichier}, {dossier}"),
        None => fichier.into_owned(),
    };
    Candidat {
        nom: ::jeux::nom_du_programme(chemin, &|c| lecteur.produit(c)).into(),
        detail: detail.into(),
        chemin: chemin.to_string_lossy().into_owned(),
    }
}

/// Les programmes ouverts qu'une personne reconnaîtrait, sans ceux déjà ajoutés.
pub(crate) fn candidats(ajoutes: &[String]) -> Vec<Candidat> {
    let (mut liste, lecteur) = (programmes(), programmes());
    let mut ouverts = liste.avec_fenetre().unwrap_or_default();
    // Le dernier lancé d'abord : c'est celui qu'on vient chercher.
    ouverts.sort_by_key(|p| std::cmp::Reverse(p.lance_le));
    let mut chemins = Vec::new();
    for chemin in ouverts.into_iter().filter_map(|p| p.chemin) {
        if !chemins.contains(&chemin) && !ajoutes.iter().any(|a| Path::new(a) == chemin) {
            chemins.push(chemin);
        }
    }
    chemins.iter().map(|c| candidat(c, &*lecteur)).collect()
}

/// Le programme d'une application macOS, qui est un dossier.
fn programme_de(application: &Path) -> Option<PathBuf> {
    let interieur = application.join("Contents/MacOS");
    // Illisible s'il est en binaire : le programme porte alors souvent le nom de l'application.
    let infos = std::fs::read_to_string(application.join("Contents/Info.plist"));
    let declare = infos.ok().and_then(|infos| {
        let suite = infos.split_once("<key>CFBundleExecutable</key>")?.1;
        Some(suite.split_once("<string>")?.1.split_once("</string>")?.0.trim().to_owned())
    });
    let meme_nom = application.file_stem().map(|n| n.to_string_lossy().into_owned());
    let connu = [declare, meme_nom].into_iter().flatten().map(|n| interieur.join(n));
    connu.into_iter().find(|p| p.is_file()).or_else(|| {
        let fichiers = std::fs::read_dir(&interieur).ok()?.flatten().map(|f| f.path());
        // Le premier par ordre alphabétique : le système les donne dans n'importe quel ordre.
        fichiers.filter(|f| f.extension().is_none()).min()
    })
}

/// Le programme désigné par un fichier.
pub(crate) fn candidat_du_fichier(chemin: &Path) -> Candidat {
    let programme = programme_de(chemin);
    let choisi = candidat(programme.as_deref().unwrap_or(chemin), &*programmes());
    match programme {
        Some(_) => Candidat {
            nom: ::jeux::nom_du_programme(chemin, &|_| None).into(),
            detail: chemin.to_string_lossy().into_owned().into(),
            ..choisi
        },
        None => choisi,
    }
}

/// Ajoute, ou change le nom si ce programme y est déjà.
pub(crate) fn ajouter(p: &mut Preferences, chemin: String, nom: String) {
    let id = ::jeux::id_ajoute(&chemin);
    p.jeux.retain(|j| j.id != id);
    p.jeux.push(JeuVu {
        id,
        nom,
        surnom: None,
        origine: Origine::Ajoute,
        vu_le: dates::maintenant(),
        masque: false,
        retire: false,
        programme: Some(chemin),
    });
}

/// Un jeu ajouté garde son programme : Steam ou Windows le reconnaîtrait sinon à sa place.
pub(crate) fn retirer(p: &mut Preferences, id: &str) {
    for jeu in p.jeux.iter_mut().filter(|j| j.id == id) {
        jeu.retire = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jeu(id: &str, lance_le: i64) -> Jeu {
        let (id, nom) = (id.to_owned(), format!("Jeu {id}"));
        Jeu { id, nom, origine: Origine::Steam, lance_le }
    }

    fn vu(id: &str) -> JeuVu {
        JeuVu {
            id: id.into(),
            nom: format!("Jeu {id}"),
            surnom: None,
            origine: Origine::Steam,
            vu_le: 0,
            masque: false,
            retire: false,
            programme: None,
        }
    }

    #[test]
    fn masque_retire_et_renomme() {
        let ouverts = [jeu("b", 20), jeu("a", 10)];
        let mut p = Preferences { jeux: vec![vu("a"), vu("b")], ..Default::default() };
        assert_eq!(a_montrer(&ouverts, &p), Some(("Jeu b".into(), 20)));
        p.jeux[1].masque = true;
        p.jeux[0].surnom = Some("Mon jeu".into());
        assert_eq!(a_montrer(&ouverts, &p), Some(("Mon jeu".into(), 10)));
        retirer(&mut p, "a");
        assert_eq!(a_montrer(&ouverts, &p), None);
        assert_eq!(p.jeux.len(), 2);

        ajouter(&mut p, "/x/jeu".into(), "Ajouté".into());
        ajouter(&mut p, "/x/jeu".into(), "Renommé".into());
        let id = ::jeux::id_ajoute("/x/jeu");
        assert_eq!((p.jeux.len(), p.jeux[2].nom()), (3, "Renommé"));
        retirer(&mut p, &id);
        assert_eq!(a_montrer(&[jeu(&id, 1)], &p), None);
        assert_eq!(p.jeux[2].programme.as_deref(), Some("/x/jeu"));
        ajouter(&mut p, "/x/jeu".into(), "Remis".into());
        assert_eq!(a_montrer(&[jeu(&id, 1)], &p), Some(("Remis".into(), 1)));
    }

    #[test]
    fn programme_d_une_application_macos() {
        let app = std::env::temp_dir().join(format!("ondcord-{}/Jeu.app", std::process::id()));
        let interieur = app.join("Contents/MacOS");
        std::fs::create_dir_all(&interieur).unwrap();
        for fichier in ["a.dylib", "lanceur", "z"] {
            std::fs::write(interieur.join(fichier), "").unwrap();
        }
        assert_eq!(programme_de(&app), Some(interieur.join("lanceur")));
        let infos = "<key>CFBundleExecutable</key>\n\t<string>z</string>";
        std::fs::write(app.join("Contents/Info.plist"), infos).unwrap();
        assert_eq!(programme_de(&app), Some(interieur.join("z")));
        assert_eq!(programme_de(&interieur.join("z")), None);
        _ = std::fs::remove_dir_all(app.parent().unwrap());
    }

    /// Une heure de relevés d'affilée, sur les vrais programmes de ce PC. N'affiche que des nombres.
    #[cfg(windows)]
    #[test]
    #[ignore = "mesure"]
    fn cout() {
        let mut releve = Releve {
            liste: programmes(),
            lecteur: programmes(),
            detecteur: Detecteur::new(Sources::du_systeme()),
        };
        let memoire = || {
            let demande = format!("(Get-Process -Id {}).PrivateMemorySize64", std::process::id());
            let sortie = std::process::Command::new("powershell")
                .args(["-NoProfile", "-Command", &demande])
                .output();
            let texte = String::from_utf8_lossy(&sortie.unwrap().stdout).trim().to_owned();
            texte.parse::<f64>().unwrap_or(f64::NAN) / 1e6
        };
        let avant = memoire();
        let debut = std::time::Instant::now();
        releve.faire(&[]).unwrap();
        let premier = debut.elapsed();
        let debut = std::time::Instant::now();
        for _ in 0..360 {
            releve.faire(&[]).unwrap();
        }
        let un = debut.elapsed() / 360;
        let coeurs = std::thread::available_parallelism().unwrap().get() as f64;
        let part = un.as_secs_f64() / RELEVE.as_secs_f64() * 100.;
        println!(
            "premier {premier:?}, suivants {un:?} : {part:.4} % d'un cœur, {:.4} % du PC",
            part / coeurs
        );
        println!("mémoire : {avant:.1} Mo, puis {:.1} Mo", memoire());
    }
}
