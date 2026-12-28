//! Ce que partagent les autres modules.

use block2::RcBlock;
use media_api::{ContenuImage, ErreurMedia, ImageVideo, Nv12, Resultat};
use objc2::{rc::Retained, runtime::Bool};
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureDevice, AVMediaType, AVMediaTypeAudio, AVMediaTypeVideo,
};
use objc2_core_foundation::CFRetained;
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
    CVPixelBufferGetHeight, CVPixelBufferGetWidth, CVPixelBufferLockBaseAddress,
    CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
};
use objc2_foundation::NSError;
use objc2_screen_capture_kit::{SCShareableContent, SCStreamErrorCode};
use std::{
    sync::{
        Arc, Once,
        mpsc::{self, RecvTimeoutError, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// Le temps de répondre à une demande d'accord du système.
const ACCORD: Duration = Duration::from_secs(120);
/// macOS peut oublier d'appeler la suite d'une demande.
pub const REPONSE: Duration = Duration::from_secs(10);

/// Un objet du système confié à un autre fil.
pub struct Passe<T>(pub T);

// SAFETY: réservé aux objets de ScreenCaptureKit, d'AVFoundation, de CoreVideo, de CoreFoundation et
// de UserNotifications gardés ici : leur compteur de références est atomique, et chacun n'est
// modifié que par un fil à la fois.
unsafe impl<T> Send for Passe<T> {}
// SAFETY: voir `Send` ; partagés, ils ne sont que lus.
unsafe impl<T> Sync for Passe<T> {}

/// `CVPixelBuffer` NV12 resté dans la carte graphique.
pub type Tampon = Passe<CFRetained<CVPixelBuffer>>;

pub fn erreur(e: &NSError) -> ErreurMedia {
    if e.code() == SCStreamErrorCode::UserDeclined.0 {
        return ErreurMedia::Refuse;
    }
    ErreurMedia::Systeme(e.localizedDescription().to_string())
}

/// Erreur rendue à la suite d'une demande. Nulle : tout va bien.
///
/// # Safety
/// `e` est nul ou désigne une erreur vivante.
pub unsafe fn issue(e: *mut NSError) -> Resultat<()> {
    // SAFETY: promis par l'appelant.
    unsafe { e.as_ref() }.map_or(Ok(()), |e| Err(erreur(e)))
}

/// Écrans, fenêtres et programmes visibles. La première fois, macOS demande l'accord de la personne.
pub fn contenu() -> Resultat<Retained<SCShareableContent>> {
    let (envoi, reponse) = mpsc::channel();
    let suite = RcBlock::new(move |contenu: *mut SCShareableContent, e: *mut NSError| {
        // SAFETY: le système passe deux pointeurs nuls ou vivants pendant l'appel.
        let resultat = unsafe {
            issue(e)
                .and_then(|()| Retained::retain(contenu).map(Passe).ok_or(ErreurMedia::Introuvable))
        };
        let _ = envoi.send(resultat);
    });
    // SAFETY: le bloc est `Send` par ce qu'il contient, et le système le retient.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            true, true, &suite,
        );
    }
    Ok(reponse.recv_timeout(ACCORD).map_err(|_| ErreurMedia::Refuse)??.0)
}

/// Attend la réponse d'une demande dont la suite ne reçoit qu'une erreur.
pub fn attendre(demande: impl FnOnce(&block2::DynBlock<dyn Fn(*mut NSError)>)) -> Resultat<()> {
    let (envoi, reponse) = mpsc::channel();
    let suite = RcBlock::new(move |e: *mut NSError| {
        // SAFETY: nul ou vivant pendant l'appel.
        let _ = envoi.send(unsafe { issue(e) });
    });
    demande(&suite);
    reponse.recv_timeout(REPONSE).map_err(|_| ErreurMedia::Systeme("macOS ne répond pas".into()))?
}

fn demander(genre: &AVMediaType, suite: impl Fn(bool) + 'static) {
    let suite = RcBlock::new(move |oui: Bool| suite(oui.as_bool()));
    // SAFETY: genre connu ; le système retient le bloc.
    unsafe { AVCaptureDevice::requestAccessForMediaType_completionHandler(genre, &suite) };
}

/// Vrai si le micro est permis. Pose la question la première fois, sans attendre la réponse.
pub fn micro_autorise() -> bool {
    static DEMANDE: Once = Once::new();
    // SAFETY: constante du système, présente depuis macOS 10.7.
    let Some(audio) = (unsafe { AVMediaTypeAudio }) else { return true };
    // SAFETY: genre connu.
    let etat = unsafe { AVCaptureDevice::authorizationStatusForMediaType(audio) };
    if etat == AVAuthorizationStatus::NotDetermined {
        DEMANDE.call_once(|| demander(audio, |_| ()));
    }
    etat == AVAuthorizationStatus::Authorized
}

/// Attend l'accord pour la caméra.
pub fn camera_autorisee() -> bool {
    // SAFETY: constante du système.
    let Some(video) = (unsafe { AVMediaTypeVideo }) else { return false };
    // SAFETY: genre connu.
    match unsafe { AVCaptureDevice::authorizationStatusForMediaType(video) } {
        AVAuthorizationStatus::Authorized => true,
        AVAuthorizationStatus::NotDetermined => {
            let (envoi, reponse) = mpsc::channel();
            demander(video, move |oui| _ = envoi.send(oui));
            reponse.recv_timeout(ACCORD).unwrap_or(false)
        }
        _ => false,
    }
}

/// Horloge monotone, en microsecondes.
pub fn horloge() -> i64 {
    static DEPART: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
    DEPART.elapsed().as_micros() as i64
}

/// L'image telle quelle, ou recopiée en mémoire centrale.
pub fn image(tampon: CFRetained<CVPixelBuffer>, en_memoire: bool) -> Option<ImageVideo> {
    let largeur = CVPixelBufferGetWidth(&tampon) as u32;
    let hauteur = CVPixelBufferGetHeight(&tampon) as u32;
    let contenu = if en_memoire {
        ContenuImage::Nv12(Arc::new(copier(&tampon, hauteur as usize)?))
    } else {
        ContenuImage::PixelBuffer(Arc::new(Passe(tampon)))
    };
    Some(ImageVideo { largeur, hauteur, horodatage_us: horloge(), contenu, garde: None })
}

fn copier(tampon: &CVPixelBuffer, hauteur: usize) -> Option<Nv12> {
    let lecture = CVPixelBufferLockFlags::ReadOnly;
    // SAFETY: tampon vivant, rendu plus bas avec les mêmes options.
    if unsafe { CVPixelBufferLockBaseAddress(tampon, lecture) } != 0 {
        return None;
    }
    let plan = |rang: usize, lignes: usize| {
        let pas = CVPixelBufferGetBytesPerRowOfPlane(tampon, rang);
        let debut = CVPixelBufferGetBaseAddressOfPlane(tampon, rang).cast::<u8>();
        if debut.is_null() {
            return None;
        }
        // SAFETY: le plan verrouillé compte `lignes` lignes de `pas` octets.
        Some((unsafe { std::slice::from_raw_parts(debut, pas * lignes) }.to_vec(), pas as u32))
    };
    let plans = plan(0, hauteur).zip(plan(1, hauteur.div_ceil(2)));
    // SAFETY: suit le verrouillage réussi.
    unsafe { CVPixelBufferUnlockBaseAddress(tampon, lecture) };
    let ((y, pas_y), (uv, pas_uv)) = plans?;
    Some(Nv12 { y, pas_y, uv, pas_uv })
}

/// Regarde chaque seconde si une source existe encore. S'arrête avec cette valeur.
pub struct Veille(Option<(Sender<()>, JoinHandle<()>)>);

impl Veille {
    /// `perdue` est appelé une fois, quand `presente` devient faux.
    pub fn lancer(
        presente: impl Fn() -> bool + Send + 'static,
        perdue: impl FnOnce() + Send + 'static,
    ) -> Self {
        let (arret, ordre) = mpsc::channel();
        let fil = thread::spawn(move || {
            while ordre.recv_timeout(Duration::from_secs(1)) == Err(RecvTimeoutError::Timeout) {
                if !presente() {
                    return perdue();
                }
            }
        });
        Self(Some((arret, fil)))
    }
}

impl Drop for Veille {
    fn drop(&mut self) {
        if let Some((arret, fil)) = self.0.take() {
            drop(arret);
            let _ = fil.join();
        }
    }
}
