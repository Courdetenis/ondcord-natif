//! Webcam par AVFoundation, en NV12.

use crate::systeme::{Passe, Veille, camera_autorisee, erreur, image};
use dispatch2::DispatchQueue;
use media_api::{CaptureWebcam, ErreurMedia, EvenementCapture, RecepteurImages, Resultat, Webcam};
use objc2::{
    AllocAnyThread, DefinedClass, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, ProtocolObject},
};
use objc2_av_foundation::*;
use objc2_core_media::CMSampleBuffer;
use objc2_core_video::{
    kCVPixelBufferPixelFormatTypeKey, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSObjectProtocol, NSString};
use std::{
    ptr,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

/// Un peu moins que 1/30 s : une caméra à 30 images par seconde n'est jamais parfaitement régulière.
const ECART: Duration = Duration::from_millis(28);

struct Suivi {
    recepteur: Option<RecepteurImages>,
    derniere: Option<Instant>,
}

type Partage = Arc<Mutex<Suivi>>;

fn terminer(suivi: &Partage) {
    let recepteur = suivi.lock().unwrap_or_else(PoisonError::into_inner).recepteur.take();
    if let Some(mut recepteur) = recepteur {
        recepteur(EvenementCapture::Terminee);
    }
}

define_class!(
    // SAFETY: NSObject n'impose rien à ses sous-classes, et celle-ci n'a pas de `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "OndCordSortieWebcam"]
    #[ivars = Partage]
    struct Sortie;

    unsafe impl NSObjectProtocol for Sortie {}

    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for Sortie {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn recevoir(
            &self,
            _sortie: &AVCaptureOutput,
            tampon: &CMSampleBuffer,
            _liaison: &AVCaptureConnection,
        ) {
            let mut suivi = self.ivars().lock().unwrap_or_else(PoisonError::into_inner);
            // Une caméra à 60 images par seconde est ramenée à 30.
            if suivi.derniere.is_some_and(|t| t.elapsed() < ECART) {
                return;
            }
            suivi.derniere = Some(Instant::now());
            // SAFETY: tampon vivant pendant l'appel.
            let pixels = unsafe { tampon.image_buffer() };
            if let Some(recepteur) = suivi.recepteur.as_mut()
                && let Some(image) = pixels.and_then(|p| image(p, true))
            {
                recepteur(EvenementCapture::Image(image));
            }
        }
    }
);

/// Intégrées, branchées, ou iPhone proche. La plus adaptée selon macOS en premier.
fn cameras() -> Vec<Retained<AVCaptureDevice>> {
    // SAFETY: constante du système ; lectures simples.
    unsafe {
        let Some(video) = AVMediaTypeVideo else { return Vec::new() };
        // Dépréciée, mais la seule à tout rendre sans nommer chaque genre de caméra.
        #[allow(deprecated)]
        let trouvees: Retained<NSArray<AVCaptureDevice>> =
            AVCaptureDevice::devicesWithMediaType(video);
        let mut trouvees: Vec<_> = trouvees.iter().collect();
        if let Some(premiere) = AVCaptureDevice::defaultDeviceWithMediaType(video) {
            trouvees.sort_by_key(|c| c.uniqueID() != premiere.uniqueID());
        }
        trouvees
    }
}

struct EnCours {
    session: Passe<Retained<AVCaptureSession>>,
    suivi: Partage,
    _sortie: Passe<Retained<Sortie>>,
    _veille: Veille,
}

#[derive(Default)]
pub struct Capture(Option<EnCours>);

impl CaptureWebcam for Capture {
    fn lister(&self) -> Resultat<Vec<Webcam>> {
        let decrire = |c: Retained<AVCaptureDevice>| {
            // SAFETY: lectures simples.
            unsafe { Webcam { id: c.uniqueID().to_string(), nom: c.localizedName().to_string() } }
        };
        Ok(cameras().into_iter().map(decrire).collect())
    }

    fn demarrer(&mut self, webcam: Option<String>, recepteur: RecepteurImages) -> Resultat<()> {
        self.arreter();
        if !camera_autorisee() {
            return Err(ErreurMedia::Refuse);
        }
        let camera = cameras()
            .into_iter()
            // SAFETY: lecture simple.
            .find(|c| webcam.as_ref().is_none_or(|id| unsafe { c.uniqueID() }.to_string() == *id))
            .ok_or(ErreurMedia::Introuvable)?;
        let suivi = Arc::new(Mutex::new(Suivi { recepteur: Some(recepteur), derniere: None }));
        // SAFETY: `init` de NSObject.
        let delegue: Retained<Sortie> =
            unsafe { msg_send![super(Sortie::alloc().set_ivars(suivi.clone())), init] };
        let impossible = || ErreurMedia::Systeme("cette caméra ne s'ouvre pas".into());
        // SAFETY: chaque ajout est vérifié avant, comme AVFoundation l'exige ; la file est en série et
        // `EnCours` garde le délégué autant que la session.
        let session = unsafe {
            let session = AVCaptureSession::new();
            let entree = AVCaptureDeviceInput::deviceInputWithDevice_error(&camera)
                .map_err(|e| erreur(&e))?;
            if !session.canAddInput(&entree) {
                return Err(impossible());
            }
            session.addInput(&entree);
            for taille in [AVCaptureSessionPreset1280x720, AVCaptureSessionPreset640x480] {
                if session.canSetSessionPreset(taille) {
                    session.setSessionPreset(taille);
                    break;
                }
            }
            let sortie = AVCaptureVideoDataOutput::new();
            let nom: *const NSString = ptr::from_ref(kCVPixelBufferPixelFormatTypeKey).cast();
            let format = NSNumber::new_u32(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange);
            let format: &AnyObject = &format;
            sortie.setVideoSettings(Some(&NSDictionary::from_slices(&[&*nom], &[format])));
            sortie.setAlwaysDiscardsLateVideoFrames(true);
            sortie.setSampleBufferDelegate_queue(
                Some(ProtocolObject::from_ref(&*delegue)),
                Some(&DispatchQueue::new("ondcord-webcam", None)),
            );
            if !session.canAddOutput(&sortie) {
                return Err(impossible());
            }
            session.addOutput(&sortie);
            session.startRunning();
            if !session.isRunning() {
                return Err(impossible());
            }
            session
        };
        let (branchee, perdue) = (Passe(camera), suivi.clone());
        let veille = Veille::lancer(
            move || {
                let branchee = &branchee;
                // SAFETY: lecture simple, permise de tout fil.
                unsafe { branchee.0.isConnected() }
            },
            move || terminer(&perdue),
        );
        self.0 = Some(EnCours {
            session: Passe(session),
            suivi,
            _sortie: Passe(delegue),
            _veille: veille,
        });
        Ok(())
    }

    fn arreter(&mut self) {
        let Some(en_cours) = self.0.take() else { return };
        en_cours.suivi.lock().unwrap_or_else(PoisonError::into_inner).recepteur = None;
        // SAFETY: session vivante. Bloque jusqu'à l'extinction de la caméra.
        unsafe { en_cours.session.0.stopRunning() };
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.arreter();
    }
}
