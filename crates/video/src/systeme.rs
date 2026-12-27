//! Le seul endroit qui choisit les crates de capture.

#[cfg(test)]
pub use crate::factices::{capture_ecran, capture_son, encodeur, webcam};
#[cfg(all(windows, not(test)))]
pub use capture_windows::{capture_ecran, capture_son, encodeur, webcam};
#[cfg(all(target_os = "linux", not(test)))]
pub use provisoire::*;

// shortcut: rien ne se capture sous Linux, à remplacer par `capture-linux` quand elle est fusionnée
#[cfg(all(target_os = "linux", not(test)))]
mod provisoire {
    use media_api::{factice::*, *};

    pub fn capture_ecran() -> Box<dyn CaptureEcran> {
        Box::new(CaptureEcranFactice::default())
    }
    pub fn capture_son() -> Box<dyn CaptureSonSysteme> {
        Box::new(CaptureSonFactice::default())
    }
    pub fn encodeur() -> Resultat<Box<dyn Encodeur>> {
        Err(ErreurMedia::NonPrisEnCharge("capture-linux n'est pas branchée".into()))
    }
    pub fn webcam() -> Box<dyn CaptureWebcam> {
        Box::new(Absente)
    }

    struct Absente;
    impl CaptureWebcam for Absente {
        fn lister(&self) -> Resultat<Vec<Webcam>> {
            Ok(Vec::new())
        }
        fn demarrer(&mut self, _: Option<String>, _: RecepteurImages) -> Resultat<()> {
            Err(ErreurMedia::Introuvable)
        }
        fn arreter(&mut self) {}
    }
}
