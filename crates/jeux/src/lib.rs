//! Reconnaît le jeu ouvert sur cet ordinateur.
//!
//! Rien ici ne parle au système pour lister les programmes : la liste arrive de `media-api`. Dans le
//! doute, rien n'est reconnu : un jeu manqué vaut mieux qu'un logiciel de travail montré aux amis.
//! Aucun nom, aucun chemin ne va dans un journal.

mod connus;
mod lanceurs;
#[cfg(windows)]
mod registre;
mod vdf;

use std::{collections::HashMap, path::Path, sync::Arc};

use connus::{AUXILIAIRES, COMMUNS, CONNUS, LOGICIELS, VAGUES, WINE};
use lanceurs::{Bibliotheque, Installe};
use media_api::Programme;
use serde::{Deserialize, Serialize};

pub use lanceurs::Sources;

/// Relevés sans un jeu avant de le dire fermé : il ne clignote pas pendant un redémarrage.
const ABSENCES: u8 = 2;

/// Linux coupe là le nom court d'un programme.
const NOM_COURT: usize = 15;

/// Le serveur en accepte 128, « Joue à » compris.
const NOM_MAX: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origine {
    Ajoute,
    Steam,
    Epic,
    Gog,
    /// Notre liste.
    Connu,
    /// Windows l'avait reconnu.
    Windows,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Jeu {
    /// Le même d'une fois sur l'autre. Peut contenir un chemin : ne quitte pas le PC.
    pub id: String,
    pub nom: String,
    pub origine: Origine,
    /// En millisecondes depuis 1970.
    pub lance_le: i64,
}

#[derive(Debug, PartialEq, Eq)]
struct Identite {
    id: String,
    nom: String,
    origine: Origine,
}

type Examine = (String, Option<i64>, Option<Arc<Identite>>);

/// Garde les lanceurs lus et les jeux ouverts, d'un relevé à l'autre.
pub struct Detecteur {
    bibliotheque: Bibliotheque,
    ajoutes: Vec<String>,
    /// Programmes déjà examinés, par numéro, avec leur nom et leur heure.
    examines: HashMap<u32, Examine>,
    ouverts: Vec<(Jeu, u8)>,
}

/// Lit le nom du produit inscrit dans un programme.
pub type Produit<'a> = &'a dyn Fn(&Path) -> Option<String>;

impl Detecteur {
    pub fn new(sources: Sources) -> Self {
        Self {
            bibliotheque: Bibliotheque::new(sources),
            ajoutes: Vec::new(),
            examines: HashMap::new(),
            ouverts: Vec::new(),
        }
    }

    /// Les programmes du dernier relevé qui sont des jeux, avec l'identifiant du jeu.
    pub fn programmes(&self) -> impl Iterator<Item = (u32, &str)> {
        self.examines.iter().filter_map(|(pid, (.., i))| Some((*pid, i.as_ref()?.id.as_str())))
    }

    /// Plus de relevé pendant un moment : ce qui était ouvert ne l'est peut-être plus.
    pub fn oublier(&mut self) {
        self.ouverts.clear();
    }

    /// Les jeux ouverts, le dernier lancé d'abord. `ajoutes` : les programmes désignés par la
    /// personne.
    pub fn relever(
        &mut self,
        programmes: &[Programme],
        ajoutes: &[String],
        produit: Produit,
        maintenant: i64,
    ) -> Vec<Jeu> {
        let change = self.bibliotheque.relire();
        if change || self.ajoutes != ajoutes {
            self.ajoutes = ajoutes.to_vec();
            self.examines.clear();
        }
        let mut anciens = std::mem::take(&mut self.examines);
        let mut presents: Vec<Jeu> = Vec::new();
        for p in programmes {
            let connu = anciens
                .remove(&p.pid)
                .filter(|(nom, lance_le, _)| *nom == p.nom && *lance_le == p.lance_le);
            let (.., identite) = self.examines.entry(p.pid).or_insert(connu.unwrap_or_else(|| {
                let identite = identifier(p, &self.ajoutes, &self.bibliotheque, produit);
                (p.nom.clone(), p.lance_le, identite.map(Arc::new))
            }));
            let Some(identite) = identite else { continue };
            // Heure refusée : celle du premier relevé où on l'a vu.
            let lance_le = p.lance_le.unwrap_or_else(|| {
                let deja = self.ouverts.iter().find(|(j, _)| j.id == identite.id);
                deja.map_or(maintenant, |(j, _)| j.lance_le)
            });
            match presents.iter_mut().find(|j| j.id == identite.id) {
                // Plusieurs programmes pour un jeu : il a commencé avec le premier.
                Some(jeu) => jeu.lance_le = jeu.lance_le.min(lance_le),
                None => presents.push(Jeu {
                    id: identite.id.clone(),
                    nom: identite.nom.clone(),
                    origine: identite.origine,
                    lance_le,
                }),
            }
        }
        for (jeu, absences) in std::mem::take(&mut self.ouverts) {
            if absences + 1 < ABSENCES && presents.iter().all(|j| j.id != jeu.id) {
                self.ouverts.push((jeu, absences + 1));
            }
        }
        self.ouverts.extend(presents.into_iter().map(|j| (j, 0)));
        self.ouverts.sort_by_key(|(j, _)| std::cmp::Reverse(j.lance_le));
        self.ouverts.iter().map(|(j, _)| j.clone()).collect()
    }
}

/// Pour comparer deux chemins. Windows et macOS ne distinguent pas les majuscules.
fn normal(chemin: &Path) -> String {
    let texte = chemin.to_string_lossy();
    if cfg!(windows) {
        texte.trim_start_matches(r"\\?\").replace('\\', "/").to_lowercase()
    } else if cfg!(target_os = "macos") {
        texte.to_lowercase()
    } else {
        texte.into_owned()
    }
}

/// Un programme, reconnu par son chemin, ou par son nom si le chemin est refusé.
fn est(programme: &Programme, chemin: &str) -> bool {
    match &programme.chemin {
        Some(c) => normal(c) == chemin,
        None => chemin.rsplit('/').next() == Some(programme.nom.to_lowercase().as_str()),
    }
}

/// Sous Linux, un programme de Wine ne porte que le début de son nom.
fn porte(nom: &str, attendu: &str) -> bool {
    nom == attendu || nom.len() == NOM_COURT && attendu.starts_with(nom)
}

fn identifier(
    p: &Programme,
    ajoutes: &[String],
    bibliotheque: &Bibliotheque,
    produit: Produit,
) -> Option<Identite> {
    if let Some(chemin) = ajoutes.iter().find(|a| est(p, &normal(Path::new(a)))) {
        let nom = nom_du_programme(Path::new(chemin), produit);
        return Some(Identite { id: id_ajoute(chemin), nom, origine: Origine::Ajoute });
    }
    let nom = p.nom.to_lowercase();
    let auxiliaire = AUXILIAIRES.iter().any(|a| nom.contains(a));
    let installe =
        |i: &Installe| Identite { id: i.id.clone(), nom: i.nom.clone(), origine: i.origine };
    let chemin = p.chemin.as_deref().map(normal);
    if let Some(chemin) = &chemin
        && !auxiliaire
    {
        // Proton lance le jeu avec le programme de Wine, rangé ailleurs ou parmi les outils de Steam.
        let fichier = chemin.rsplit('/').next().unwrap_or_default();
        if let Some(trouve) = p.steam.and_then(|numero| bibliotheque.steam(numero))
            && fichier.starts_with("wine")
            && !WINE.iter().any(|w| porte(&nom, w) || fichier == *w)
        {
            return Some(installe(trouve));
        }
        if let Some(trouve) = bibliotheque.dans(chemin) {
            return trouve.jeu.then(|| installe(trouve));
        }
    }
    let minuscules = chemin.as_deref().unwrap_or_default().to_lowercase();
    if let Some(connu) = CONNUS.iter().find(|c| {
        c.programmes.iter().any(|n| porte(&nom, n))
            && (c.dossiers.is_empty() || c.dossiers.iter().any(|d| minuscules.contains(d)))
    }) {
        let (id, nom) = (format!("connu:{}", connu.id), connu.nom.to_owned());
        return Some(Identite { id, nom, origine: Origine::Connu });
    }
    let vu = bibliotheque.windows.iter().find(|c| est(p, c))?;
    if auxiliaire || logiciel(vu) {
        return None;
    }
    let chemin = p.chemin.as_deref().unwrap_or(Path::new(vu));
    let inscrit = produit(chemin).map(|n| nom_propre(&n)).filter(|n| !vague(n));
    Some(Identite {
        id: format!("windows:{}", sans_version(vu)),
        nom: inscrit.or_else(|| nom_du_dossier(chemin))?,
        origine: Origine::Windows,
    })
}

/// `editeur.jeu_1.2.3.0_x64__abc` change de nom à chaque mise à jour du Microsoft Store.
fn sans_version(chemin: &str) -> String {
    let version = |m: &str| m.contains('.') && m.chars().all(|c| c.is_ascii_digit() || c == '.');
    chemin.split('_').filter(|m| !version(m)).collect::<Vec<_>>().join("_")
}

/// Un logiciel que Windows a pris pour un jeu. `chemin` est normal.
fn logiciel(chemin: &str) -> bool {
    let fichier = chemin.rsplit('/').next().unwrap_or_default();
    let nom = fichier.strip_suffix(".exe").unwrap_or(fichier);
    LOGICIELS.contains(&nom)
        || chemin.contains(":/windows/")
        || chemin.contains("/microsoft office/")
        || chemin.contains("/jetbrains/")
}

fn vague(nom: &str) -> bool {
    let nom = nom.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    nom.chars().count() < 2
        || VAGUES.contains(&nom.as_str())
        || nom.contains("operating system")
        || nom.contains("unreal engine")
}

/// Le premier dossier qui dit quelque chose, en remontant : `Jeu/Binaries/Win64/x.exe` donne `Jeu`.
fn nom_du_dossier(chemin: &Path) -> Option<String> {
    let noms: Vec<_> = chemin.ancestors().skip(1).filter_map(Path::file_name).collect();
    for (rang, nom) in noms.iter().enumerate() {
        let nom = nom_propre(&nom.to_string_lossy());
        // Le dossier d'une personne porte souvent son vrai nom.
        let personne = noms.get(rang + 1).is_some_and(|n| {
            ["users", "home"].contains(&n.to_string_lossy().to_lowercase().as_str())
        });
        // Remonté trop haut : ce dossier range autre chose que le jeu.
        if personne || COMMUNS.contains(&nom.to_lowercase().as_str()) {
            return None;
        }
        if !vague(&nom) {
            return Some(nom);
        }
    }
    None
}

/// Identifiant d'un jeu ajouté à la main.
pub fn id_ajoute(chemin: &str) -> String {
    format!("ajoute:{}", normal(Path::new(chemin)))
}

/// Ce que la personne lira pour un programme quelconque : le nom du produit, sinon du fichier.
pub fn nom_du_programme(chemin: &Path, produit: Produit) -> String {
    let inscrit = produit(chemin).map(|n| nom_propre(&n)).filter(|n| !vague(n));
    inscrit.unwrap_or_else(|| nom_propre(&chemin.file_stem().unwrap_or_default().to_string_lossy()))
}

/// Sans marque déposée, sans caractère de contrôle, d'une longueur que le serveur accepte.
pub fn nom_propre(nom: &str) -> String {
    let nom = nom.replace(['™', '®', '©'], "");
    let mots: Vec<_> = nom.split(|c: char| c.is_whitespace() || c.is_control()).collect();
    let nom = mots.into_iter().filter(|m| !m.is_empty()).collect::<Vec<_>>().join(" ");
    nom.chars().take(NOM_MAX).collect::<String>().trim_end().to_owned()
}

#[cfg(test)]
mod essais;
