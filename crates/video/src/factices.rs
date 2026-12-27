//! Une source d'images et une caméra sans matériel, pilotées par les essais.

use media_api::factice::{CaptureSonFactice, image_test};
use media_api::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub fn capture_ecran() -> Box<dyn CaptureEcran> {
    Box::new(Mire::default())
}

pub fn capture_son() -> Box<dyn CaptureSonSysteme> {
    Box::new(CaptureSonFactice::default())
}

pub fn encodeur() -> Resultat<Box<dyn Encodeur>> {
    Err(ErreurMedia::NonPrisEnCharge("aucun encodeur matériel".into()))
}

pub fn webcam() -> Box<dyn CaptureWebcam> {
    Box::new(Mire::default())
}

/// Largeur de la fenêtre partagée, en 16/9. Zéro : elle est fermée.
pub static LARGEUR: AtomicU32 = AtomicU32::new(1920);
pub static IMMOBILE: AtomicBool = AtomicBool::new(false);
/// Captures et caméras ouvertes.
pub static OUVERTES: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
struct Mire(Option<(Arc<AtomicBool>, JoinHandle<()>)>);

impl Mire {
    fn lancer(&mut self, ips: u32, largeur: fn() -> u32, mut recepteur: RecepteurImages) {
        self.stopper();
        let fini = Arc::new(AtomicBool::new(false));
        OUVERTES.fetch_add(1, Relaxed);
        let fil = std::thread::spawn({
            let fini = fini.clone();
            move || {
                let depart = Instant::now();
                // Dessinées une fois : la mire ne doit rien coûter pendant une mesure.
                let (mut images, mut taille) = (Vec::new(), 0);
                for tour in 0.. {
                    let l = largeur();
                    if fini.load(Relaxed) {
                        return;
                    }
                    if l == 0 {
                        return recepteur(EvenementCapture::Terminee);
                    }
                    if l != taille {
                        images = (0..60).map(|i| image_test(l, l * 9 / 16, i * 4, 0)).collect();
                        taille = l;
                    }
                    if tour == 0 || !IMMOBILE.load(Relaxed) {
                        let image: &ImageVideo = &images[tour as usize % images.len()];
                        recepteur(EvenementCapture::Image(image.clone()));
                    }
                    let prochaine = depart + Duration::from_secs(1) * (tour + 1) / ips;
                    std::thread::sleep(prochaine.saturating_duration_since(Instant::now()));
                }
            }
        });
        self.0 = Some((fini, fil));
    }

    fn stopper(&mut self) {
        if let Some((fini, fil)) = self.0.take() {
            fini.store(true, Relaxed);
            let _ = fil.join();
            OUVERTES.fetch_sub(1, Relaxed);
        }
    }
}

impl CaptureEcran for Mire {
    fn choix_source(&self) -> ChoixSource {
        ChoixSource::Application
    }

    fn lister(&self) -> Resultat<Vec<SourceEcran>> {
        Ok(vec![SourceEcran { id: "mire".into(), nom: "Mire".into(), genre: GenreSource::Ecran }])
    }

    fn apercu(&self, _source: &str) -> Resultat<ImageVideo> {
        Ok(image_test(320, 180, 0, 0))
    }

    fn demarrer(
        &mut self,
        reglages: ReglagesCapture,
        recepteur: RecepteurImages,
    ) -> Resultat<SourceEcran> {
        self.lancer(reglages.images_par_seconde, || LARGEUR.load(Relaxed), recepteur);
        CaptureEcran::lister(self)?.pop().ok_or(ErreurMedia::Introuvable)
    }

    fn arreter(&mut self) {
        self.stopper();
    }
}

impl CaptureWebcam for Mire {
    fn lister(&self) -> Resultat<Vec<Webcam>> {
        Ok(vec![Webcam { id: "mire".into(), nom: "Mire".into() }])
    }

    fn demarrer(&mut self, webcam: Option<String>, recepteur: RecepteurImages) -> Resultat<()> {
        if webcam.is_some_and(|id| id != "mire") {
            return Err(ErreurMedia::Introuvable);
        }
        self.lancer(30, || 1280, recepteur);
        Ok(())
    }

    fn arreter(&mut self) {
        self.stopper();
    }
}
