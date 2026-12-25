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

pub trait Notifications: Send {
    fn afficher(&mut self, notification: Notification) -> Resultat<()>;
    fn retirer(&mut self, cle: &str);
}
