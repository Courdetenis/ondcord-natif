//! Ce que Steam, Epic Games et GOG ont installé, lu dans leurs fichiers.

use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde::Deserialize;

use crate::{Origine, connus::OUTILS_STEAM, nom_propre, normal, vdf};

/// Un fichier de lanceur pèse quelques kilo-octets.
const TAILLE_MAX: u64 = 4 << 20;

/// Le registre ne dit pas quand il change : il se relit une fois par minute.
#[cfg(windows)]
const ENTRE_REGISTRES: u32 = 6;

/// Où lire. Les essais donnent de faux dossiers.
#[derive(Debug, Clone, Default)]
pub struct Sources {
    /// Dossiers où Steam est installé.
    pub steam: Vec<PathBuf>,
    /// Dossiers des manifestes `.item`.
    pub epic: Vec<PathBuf>,
    /// GOG et la liste de Windows.
    pub registre: bool,
}

impl Sources {
    /// Les vrais lanceurs de cet ordinateur.
    pub fn du_systeme() -> Self {
        #[cfg(windows)]
        {
            crate::registre::sources()
        }
        #[cfg(not(windows))]
        {
            let Some(maison) = std::env::var_os("HOME").map(PathBuf::from) else {
                return Self::default();
            };
            let dans = |liste: &[&str]| liste.iter().map(|d| maison.join(d)).collect();
            if cfg!(target_os = "macos") {
                return Self {
                    steam: dans(&["Library/Application Support/Steam"]),
                    epic: dans(&[
                        "Library/Application Support/Epic/EpicGamesLauncher/Data/Manifests",
                    ]),
                    registre: false,
                };
            }
            // Le paquet de la distribution, Flatpak, puis Snap.
            let steam = dans(&[
                ".local/share/Steam",
                ".steam/steam",
                ".steam/debian-installation",
                ".var/app/com.valvesoftware.Steam/.local/share/Steam",
                "snap/steam/common/.local/share/Steam",
            ]);
            Self { steam, epic: Vec::new(), registre: false }
        }
    }
}

#[derive(Debug)]
pub struct Installe {
    pub id: String,
    pub nom: String,
    pub origine: Origine,
    /// Faux : un outil, reconnu pour être écarté.
    pub jeu: bool,
    /// Normal, fini par `/`.
    dossier: String,
    steam: Option<u32>,
}

#[derive(Debug)]
pub struct Bibliotheque {
    sources: Sources,
    lue: bool,
    installes: Vec<Installe>,
    /// Programmes que Windows tient pour des jeux, en chemins normaux.
    pub windows: Vec<String>,
    /// Les fichiers suivis et leur date, au dernier passage.
    suivis: Vec<(PathBuf, Option<SystemTime>)>,
    #[cfg(windows)]
    registre: Option<(u32, Vec<Installe>)>,
}

impl Bibliotheque {
    pub fn new(sources: Sources) -> Self {
        Self {
            sources,
            lue: false,
            installes: Vec::new(),
            windows: Vec::new(),
            suivis: Vec::new(),
            #[cfg(windows)]
            registre: None,
        }
    }

    /// Relit ce qui a changé. Vrai si quelque chose a pu bouger.
    pub fn relire(&mut self) -> bool {
        let registre = self.relire_registre();
        let meme = self.suivis.iter().all(|(c, d)| date(c) == *d);
        if std::mem::replace(&mut self.lue, true) && meme && !registre {
            return false;
        }
        self.installes.clear();
        self.suivis.clear();
        for racine in self.sources.steam.clone() {
            self.lire_steam(&racine);
        }
        for dossier in self.sources.epic.clone() {
            self.suivre(&dossier);
            self.installes.extend(fichiers(&dossier, "", ".item").iter().filter_map(|f| epic(f)));
        }
        #[cfg(windows)]
        if let Some((_, gog)) = &self.registre {
            self.installes.extend(gog.iter().map(|i| Installe {
                id: i.id.clone(),
                nom: i.nom.clone(),
                dossier: i.dossier.clone(),
                ..*i
            }));
        }
        true
    }

    #[cfg(not(windows))]
    fn relire_registre(&mut self) -> bool {
        false
    }

    /// Vrai si GOG ou la liste de Windows a changé.
    #[cfg(windows)]
    fn relire_registre(&mut self) -> bool {
        if !self.sources.registre {
            return false;
        }
        if let Some((passages, _)) = &mut self.registre {
            *passages += 1;
            if *passages < ENTRE_REGISTRES {
                return false;
            }
        }
        let gog: Vec<_> = crate::registre::gog()
            .into_iter()
            .filter_map(|(numero, nom, dossier)| {
                installe(format!("gog:{numero}"), &nom, Origine::Gog, &dossier)
            })
            .collect();
        let windows = crate::registre::windows();
        let dossiers = |l: &[Installe]| l.iter().map(|i| i.dossier.clone()).collect::<Vec<_>>();
        let avant = self.registre.as_ref().map(|(_, g)| dossiers(g));
        let change = avant != Some(dossiers(&gog)) || windows != self.windows;
        self.registre = Some((0, gog));
        self.windows = windows;
        change
    }

    fn suivre(&mut self, chemin: &Path) {
        self.suivis.push((chemin.to_owned(), date(chemin)));
    }

    fn lire_steam(&mut self, racine: &Path) {
        let liste = racine.join("steamapps/libraryfolders.vdf");
        self.suivre(&liste);
        let mut bibliotheques = vec![racine.to_owned()];
        if let Some(texte) = lire(&liste)
            && let Some(bloc) = vdf::lire(&texte).bloc("libraryfolders")
        {
            // Avant 2021, le numéro du disque donnait directement le chemin.
            bibliotheques.extend(bloc.0.iter().filter_map(|(cle, valeur)| match valeur {
                vdf::Valeur::Bloc(b) => b.texte("path").map(PathBuf::from),
                vdf::Valeur::Texte(t) => cle.parse::<u32>().ok().map(|_| PathBuf::from(t)),
            }));
        }
        for bibliotheque in bibliotheques {
            let dossier = bibliotheque.join("steamapps");
            // Le même dossier, par un lien ou par la liste.
            let dossier = fs::canonicalize(&dossier).unwrap_or(dossier);
            if self.suivis.iter().any(|(c, _)| *c == dossier) {
                continue;
            }
            // Steam remplace ses fichiers : la date du dossier change avec eux.
            self.suivre(&dossier);
            for fichier in fichiers(&dossier, "appmanifest_", ".acf") {
                self.installes.extend(steam(&dossier, &fichier));
            }
        }
    }

    /// Ce qui est installé là où se trouve ce programme. `chemin` est normal.
    pub fn dans(&self, chemin: &str) -> Option<&Installe> {
        let trouves = self.installes.iter().filter(|i| chemin.starts_with(&i.dossier));
        trouves.max_by_key(|i| i.dossier.len())
    }

    pub fn steam(&self, numero: u32) -> Option<&Installe> {
        self.installes.iter().find(|i| i.steam == Some(numero) && i.jeu)
    }
}

fn date(chemin: &Path) -> Option<SystemTime> {
    fs::metadata(chemin).and_then(|m| m.modified()).ok()
}

/// Un octet illisible devient `�` : le reste du fichier sert quand même.
fn lire(chemin: &Path) -> Option<String> {
    if fs::metadata(chemin).ok()?.len() > TAILLE_MAX {
        return None;
    }
    Some(String::from_utf8_lossy(&fs::read(chemin).ok()?).into_owned())
}

fn fichiers(dossier: &Path, debut: &str, fin: &str) -> Vec<PathBuf> {
    let entrees = fs::read_dir(dossier).into_iter().flatten().flatten();
    let bon = |nom: &str| nom.starts_with(debut) && nom.ends_with(fin);
    entrees.filter(|e| e.file_name().to_str().is_some_and(bon)).map(|e| e.path()).collect()
}

fn installe(id: String, nom: &str, origine: Origine, dossier: &Path) -> Option<Installe> {
    let nom = nom_propre(nom);
    // Un jeu à la racine d'un disque lui attribuerait tout le disque.
    if nom.is_empty() || !dossier.is_absolute() || dossier.file_name().is_none() {
        return None;
    }
    let dossier = format!("{}/", normal(dossier).trim_end_matches('/'));
    Some(Installe { id, nom, origine, jeu: true, dossier, steam: None })
}

fn steam(steamapps: &Path, fichier: &Path) -> Option<Installe> {
    let lu = vdf::lire(&lire(fichier)?);
    let etat = lu.bloc("AppState")?;
    let numero: u32 = etat.texte("appid")?.parse().ok()?;
    let (nom, dossier) = (etat.texte("name")?, etat.texte("installdir")?);
    // Un seul dossier, jamais un chemin qui sortirait de `common`.
    if dossier.is_empty() || dossier.contains(['/', '\\', ':']) || dossier.starts_with('.') {
        return None;
    }
    let dossier = steamapps.join("common").join(dossier);
    let trouve = installe(format!("steam:{numero}"), nom, Origine::Steam, &dossier)?;
    let minuscules = nom.to_lowercase();
    let jeu = !OUTILS_STEAM.iter().any(|o| minuscules.starts_with(o));
    Some(Installe { jeu, steam: Some(numero), ..trouve })
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Manifeste {
    app_name: String,
    display_name: String,
    install_location: PathBuf,
    #[serde(default)]
    main_game_app_name: String,
    #[serde(default)]
    app_categories: Vec<String>,
}

fn epic(fichier: &Path) -> Option<Installe> {
    let m: Manifeste = serde_json::from_str(&lire(fichier)?).ok()?;
    let extension = !m.main_game_app_name.is_empty() && m.main_game_app_name != m.app_name;
    // Unreal Engine et les logiciels passent par le même magasin.
    let autre = !m.app_categories.is_empty() && !m.app_categories.iter().any(|c| c == "games");
    if extension || autre {
        return None;
    }
    installe(format!("epic:{}", m.app_name), &m.display_name, Origine::Epic, &m.install_location)
}
