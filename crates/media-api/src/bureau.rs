use std::path::{Path, PathBuf};

use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

use crate::Resultat;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raccourci {
    /// Par exemple `parler` ou `soundboard-1`.
    pub id: String,
    /// Texte montré par le système quand il demande l'accord.
    pub description: String,
    /// Écriture de GPUI, par exemple `alt-1`. Sous Wayland, seulement une suggestion.
    pub touches: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtatTouche {
    Appuyee,
    Relachee,
}

/// Identifiant du raccourci, puis état de la touche.
pub type RecepteurTouches = Box<dyn FnMut(&str, EtatTouche) + Send>;

pub trait RaccourcisGlobaux: Send {
    /// Remplace tous les raccourcis. [`NonPrisEnCharge`](crate::ErreurMedia::NonPrisEnCharge) si le
    /// bureau ne le permet pas : proposer alors la détection de voix.
    fn enregistrer(
        &mut self,
        raccourcis: Vec<Raccourci>,
        recepteur: RecepteurTouches,
    ) -> Resultat<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    /// Une notification de même clé remplace la précédente.
    pub cle: String,
    pub titre: String,
    pub corps: String,
}

/// La personne a cliqué sur une notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clic {
    /// Celle de [`Notification::cle`].
    pub cle: String,
    /// L'autorisation de passer devant, pour [`Notifications::mettre_devant`].
    pub jeton: Option<String>,
}

pub type RecepteurClics = Box<dyn FnMut(Clic) + Send>;

/// La fenêtre de l'application, vue par le système.
pub trait Fenetre: HasWindowHandle + HasDisplayHandle {}

impl<T: HasWindowHandle + HasDisplayHandle + ?Sized> Fenetre for T {}

pub trait Notifications: Send {
    /// À appeler avant la première notification. Appelé depuis un fil du système.
    fn sur_clic(&mut self, recepteur: RecepteurClics);
    fn afficher(&mut self, notification: Notification) -> Resultat<()>;
    fn retirer(&mut self, cle: &str);
    /// Met la fenêtre devant avec le jeton d'un clic. Faux si ce système n'en a pas besoin, ou n'a pas
    /// pu : demander alors à la fenêtre de s'activer elle-même. À appeler du fil de la fenêtre.
    fn mettre_devant(&self, _fenetre: &dyn Fenetre, _jeton: &str) -> bool {
        false
    }
}

/// Un programme ouvert sur cet ordinateur. Ne quitte jamais le PC, et ne va dans aucun journal.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Programme {
    pub pid: u32,
    /// Nom du fichier : `jeu.exe`.
    pub nom: String,
    /// Absent : le système l'a refusé.
    pub chemin: Option<PathBuf>,
    /// En millisecondes depuis 1970. Absent : refusé.
    pub lance_le: Option<i64>,
    /// Sous Linux, le numéro du jeu Steam qui l'a lancé.
    pub steam: Option<u32>,
}

/// Les programmes ouverts. Lit leur liste et leur chemin, jamais leur mémoire : un anti-triche
/// surveille qui la demande.
pub trait ListeProgrammes: Send {
    /// Ne redemande au système que ce qui concerne les programmes nouveaux.
    fn relever(&mut self) -> Resultat<&[Programme]>;
    /// Ceux qu'une personne reconnaîtrait : avec une fenêtre, si le système le dit.
    fn avec_fenetre(&mut self) -> Resultat<Vec<Programme>>;
    /// Nom du produit inscrit dans le fichier.
    fn produit(&self, _chemin: &Path) -> Option<String> {
        None
    }
}
