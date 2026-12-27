//! Une source d'images et une caméra sans matériel, pilotées par les essais.

use crate::verrou;
use media_api::factice::{CaptureSonFactice, EncodeurFactice, image_test};
use media_api::*;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub fn capture_ecran() -> Box<dyn CaptureEcran> {
    Box::new(Mire::default())
}

pub fn capture_son() -> Box<dyn CaptureSonSysteme> {
    Box::new(CaptureSonFactice::default())
}

pub fn encodeur() -> Resultat<Box<dyn Encodeur>> {
    match verrou(&PANNE).take() {
        None => Err(ErreurMedia::NonPrisEnCharge("aucun encodeur matériel".into())),
        Some(panne) => Ok(Box::new(EnPanne { panne, images: 0, dedans: Default::default() })),
    }
}

/// Le prochain encodeur « matériel » et comment il casse.
pub static PANNE: Mutex<Option<Panne>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Panne {
    AuReglage,
    ApresImages(u32),
    Muet,
}

struct EnPanne {
    panne: Panne,
    images: u32,
    dedans: EncodeurFactice,
}

impl Encodeur for EnPanne {
    fn infos(&self) -> InfosEncodeur {
        InfosEncodeur { nom: "Carte d'essai".into(), materiel: true }
    }

    fn configurer(&mut self, reglages: ReglagesEncodage) -> Resultat<()> {
        if self.panne == Panne::AuReglage {
            return Err(ErreurMedia::Systeme("réglage refusé".into()));
        }
        self.dedans.configurer(reglages)
    }

    fn encoder(&mut self, image: &ImageVideo) -> Resultat<Option<ImageEncodee>> {
        self.images += 1;
        match self.panne {
            Panne::ApresImages(n) if self.images > n => {
                Err(ErreurMedia::Systeme("carte perdue".into()))
            }
            Panne::Muet => Ok(None),
            _ => self.dedans.encoder(image),
        }
    }

    fn demander_image_cle(&mut self) {
        self.dedans.demander_image_cle();
    }

    fn changer_debit(&mut self, bits_s: u32) -> Resultat<()> {
        self.dedans.changer_debit(bits_s)
    }
}

pub fn webcam() -> Box<dyn CaptureWebcam> {
    Box::new(Mire::default())
}

/// Largeur de la fenêtre partagée, en 16/9. Zéro : elle est fermée.
pub static LARGEUR: AtomicU32 = AtomicU32::new(1920);
/// Des images impossibles à compresser : l'encodeur prend tout le débit qu'on lui laisse.
pub static BRUIT: AtomicBool = AtomicBool::new(false);
pub static IMMOBILE: AtomicBool = AtomicBool::new(false);
/// Millisecondes de plus pour retirer une piste, comme sur un réseau lent.
pub static LENTEUR: AtomicU64 = AtomicU64::new(0);
pub fn ralentir() {
    std::thread::sleep(Duration::from_millis(LENTEUR.load(Relaxed)));
}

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
                        if BRUIT.load(Relaxed) {
                            images.iter_mut().enumerate().for_each(|(i, m)| brouiller(m, i as u32));
                        }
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

fn brouiller(image: &mut ImageVideo, graine: u32) {
    let ContenuImage::Nv12(nv12) = &image.contenu else { return };
    let mut nv12 =
        Nv12 { y: nv12.y.clone(), pas_y: nv12.pas_y, uv: nv12.uv.clone(), pas_uv: nv12.pas_uv };
    let mut x = 0x9E37_79B9 ^ (graine + 1);
    for octet in nv12.y.iter_mut() {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        *octet = (*octet / 2).wrapping_add((x >> 26) as u8);
    }
    image.contenu = ContenuImage::Nv12(Arc::new(nv12));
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
