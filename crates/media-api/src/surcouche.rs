//! Ce que la surcouche en jeu demande au système : quelle fenêtre est devant, et une petite fenêtre
//! posée par-dessus qui ne gêne rien.
//!
//! Rien n'entre dans le jeu : ni injection, ni accrochage à son rendu, ni lecture de sa mémoire. La
//! surcouche ne se cache pas non plus des captures d'écran.

use crate::{Fenetre, Resultat};

/// La fenêtre de devant. Ne quitte jamais le PC, et ne va dans aucun journal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Devant {
    pub pid: u32,
    /// Sa partie visible, sans cadre ni barre de titre.
    pub zone: Zone,
    /// Ce que vaut un pixel de maquette dans l'unité de `zone`, sur son écran : 1,5 pour 150 %.
    pub echelle: f32,
}

/// Dans l'unité du bureau : des pixels réels sous Windows et X11, des points sous macOS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Zone {
    pub x: i32,
    pub y: i32,
    pub largeur: i32,
    pub hauteur: i32,
}

/// Appelé depuis un fil du système. `None` : rien devant.
pub type RecepteurDevant = Box<dyn FnMut(Option<Devant>) + Send>;

pub trait Surcouche: Send {
    /// Faux si ce bureau ne permet pas de surcouche : GNOME sous Wayland.
    fn possible(&self) -> bool {
        true
    }
    /// Dit tout de suite quelle fenêtre est devant, puis à chaque changement signalé par le système.
    /// [`NonPrisEnCharge`](crate::ErreurMedia::NonPrisEnCharge) si le bureau ne permet pas de
    /// surcouche.
    fn suivre(&mut self, recepteur: RecepteurDevant) -> Resultat<()>;
    /// Signale aussi les déplacements et les changements de taille des fenêtres de ce programme.
    fn surveiller(&mut self, pid: Option<u32>);
    /// Laisse passer la souris et le clavier, interdit le focus, puis montre la fenêtre à cette place.
    /// À appeler du fil de la fenêtre, ouverte sans être montrée, et après [`Surcouche::suivre`].
    fn poser(&self, fenetre: &dyn Fenetre, zone: Zone) -> Resultat<()>;
    /// Déplace une fenêtre déjà posée, sans l'activer. À appeler du fil de la fenêtre. La place change
    /// peu après l'appel.
    fn placer(&self, fenetre: &dyn Fenetre, zone: Zone) -> Resultat<()>;
    /// Cache une fenêtre posée ; [`Surcouche::placer`] la remontre. Faux si ce bureau ne sait que la
    /// fermer. À appeler du fil de la fenêtre.
    fn cacher(&self, fenetre: &dyn Fenetre) -> Resultat<bool>;
}
