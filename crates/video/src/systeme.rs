//! Le seul endroit qui choisit les crates de capture.
// shortcut: implémentations factices, à remplacer par `capture-linux` et `capture-windows`

use media_api::*;

pub fn capture_ecran() -> Box<dyn CaptureEcran> {
    Box::new(factice::CaptureEcranFactice::default())
}

pub fn webcam() -> Box<dyn CaptureWebcam> {
    Box::new(WebcamFactice)
}

struct WebcamFactice;

impl CaptureWebcam for WebcamFactice {
    fn lister(&self) -> Resultat<Vec<Webcam>> {
        Ok(Vec::new())
    }
    fn demarrer(&mut self, _webcam: Option<String>, _recepteur: RecepteurImages) -> Resultat<()> {
        Err(ErreurMedia::Introuvable)
    }
    fn arreter(&mut self) {}
}
