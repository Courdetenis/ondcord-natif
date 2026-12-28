//! Écrans et fenêtres : liste, aperçu et capture par ScreenCaptureKit.

use crate::systeme::{Passe, REPONSE, Veille, attendre, contenu, erreur, image, issue};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use media_api::*;
use objc2::{
    AllocAnyThread, DefinedClass, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, ProtocolObject},
};
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{
    CGWindowListCopyWindowInfo, CGWindowListOption, kCGDisplayStreamYCbCrMatrix_ITU_R_709_2,
};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange;
use objc2_foundation::{NSArray, NSDictionary, NSError, NSNumber, NSObjectProtocol, NSString};
use objc2_screen_capture_kit::*;
use std::sync::{Arc, Mutex, PoisonError, mpsc};

fn verrou<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

enum Cible {
    Ecran(Retained<SCDisplay>),
    Fenetre(Retained<SCWindow>),
}

/// Écrans, puis fenêtres, celle du dessus en premier.
fn sources() -> Resultat<Vec<(Cible, SourceEcran)>> {
    let contenu = contenu()?;
    // SAFETY: lectures simples sur des objets vivants.
    unsafe {
        let ecrans = contenu.displays();
        let seul = ecrans.len() == 1;
        let ecrans = ecrans.iter().enumerate().map(|(n, ecran)| {
            let nom = if seul { "Écran entier".into() } else { format!("Écran {}", n + 1) };
            let id = format!("ecran:{}", ecran.displayID());
            (Cible::Ecran(ecran), SourceEcran { id, nom, genre: GenreSource::Ecran })
        });
        let fenetres = contenu.windows();
        let fenetres = fenetres.iter().filter_map(|fenetre| {
            let programme = fenetre.owningApplication()?;
            let (cadre, processus) = (fenetre.frame().size, programme.processID() as u32);
            // Ni les menus, ni les petites fenêtres de service, ni les nôtres.
            if fenetre.windowLayer() != 0
                || cadre.width < 100.
                || cadre.height < 60.
                || processus == std::process::id()
            {
                return None;
            }
            let titre = fenetre.title().map(|t| t.to_string()).filter(|t| !t.is_empty());
            let nom = titre.unwrap_or_else(|| programme.applicationName().to_string());
            let genre = GenreSource::Fenetre { processus: Some(processus) };
            let id = format!("fenetre:{}", fenetre.windowID());
            Some((Cible::Fenetre(fenetre), SourceEcran { id, nom, genre }))
        });
        Ok(ecrans.chain(fenetres).collect())
    }
}

fn trouver(id: &str) -> Resultat<(Cible, SourceEcran)> {
    sources()?.into_iter().find(|(_, s)| s.id == id).ok_or(ErreurMedia::Introuvable)
}

/// Le filtre du système, et la taille de la source en pixels.
fn filtrer(cible: &Cible) -> (Retained<SCContentFilter>, (u32, u32)) {
    // SAFETY: objets rendus par le système, encore vivants.
    unsafe {
        let filtre = match cible {
            Cible::Ecran(ecran) => SCContentFilter::initWithDisplay_excludingWindows(
                SCContentFilter::alloc(),
                ecran,
                &NSArray::new(),
            ),
            Cible::Fenetre(fenetre) => {
                SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), fenetre)
            }
        };
        let (cadre, echelle) = (filtre.contentRect().size, f64::from(filtre.pointPixelScale()));
        let taille = ((cadre.width * echelle) as u32, (cadre.height * echelle) as u32);
        (filtre, taille)
    }
}

/// Taille de la source ramenée dans `max` sans la grossir, en nombres pairs, jamais moins de
/// 256 x 144 : les encodeurs refusent les images trop petites.
fn taille_sortie(source: (u32, u32), max: (u32, u32)) -> (u32, u32) {
    let (l, h) = (f64::from(source.0.max(1)), f64::from(source.1.max(1)));
    let rapport = (f64::from(max.0) / l).min(f64::from(max.1) / h).min(1.);
    let pair = |v: f64, min: u32| ((v * rapport).round() as u32 & !1).max(min);
    (pair(l, 256), pair(h, 144))
}

fn regler(
    taille: (u32, u32),
    images_par_seconde: u32,
    curseur: bool,
) -> Retained<SCStreamConfiguration> {
    // SAFETY: valeurs permises par la documentation ; constantes du système.
    unsafe {
        let reglages = SCStreamConfiguration::new();
        reglages.setWidth(taille.0 as usize);
        reglages.setHeight(taille.1 as usize);
        reglages.setScalesToFit(true);
        reglages.setPixelFormat(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange);
        // Comme `rendu-video` et l'encodeur : BT.709, plage limitée.
        reglages.setColorMatrix(kCGDisplayStreamYCbCrMatrix_ITU_R_709_2);
        reglages.setMinimumFrameInterval(CMTime::new(1, images_par_seconde.max(1) as i32));
        reglages.setShowsCursor(curseur);
        // Une image à l'encodeur, une en attente, une répétée quand l'écran est immobile.
        reglages.setQueueDepth(6);
        reglages
    }
}

/// Taille actuelle de la source, en pixels, jointe à chaque image.
fn taille_jointe(tampon: &CMSampleBuffer) -> Option<(u32, u32)> {
    // SAFETY: le système joint un tableau de dictionnaires dont les clés sont des chaînes.
    unsafe {
        let jointes = tampon.sample_attachments_array(false)?;
        let jointes: *const NSArray<NSDictionary<NSString, AnyObject>> =
            CFRetained::as_ptr(&jointes).as_ptr().cast_const().cast();
        let jointes = (*jointes).firstObject()?;
        let nombre = |o: Retained<AnyObject>| o.downcast::<NSNumber>().ok().map(|n| n.as_f64());
        let echelle = nombre(jointes.objectForKey(SCStreamFrameInfoScaleFactor)?)?;
        let cadre = jointes.objectForKey(SCStreamFrameInfoScreenRect)?;
        let cadre = cadre.downcast::<NSDictionary>().ok()?;
        let cote = |nom: &str| {
            let valeur = cadre.objectForKey(&NSString::from_str(nom))?;
            Some((nombre(valeur)? * echelle) as u32)
        };
        Some((cote("Width")?, cote("Height")?))
    }
}

struct Suivi {
    recepteur: Mutex<Option<RecepteurImages>>,
    taille: Mutex<(u32, u32)>,
    reglages: ReglagesCapture,
}

impl Suivi {
    /// Une seule fois : rien ne suit la fin.
    fn terminer(&self) {
        if let Some(mut recepteur) = verrou(&self.recepteur).take() {
            recepteur(EvenementCapture::Terminee);
        }
    }

    fn image(&self, flux: &SCStream, tampon: &CMSampleBuffer) {
        // SAFETY: tampon vivant pendant l'appel. Sans image : l'écran n'a pas changé.
        let Some(pixels) = (unsafe { tampon.image_buffer() }) else { return };
        // Une fenêtre redimensionnée change la taille de sortie, sinon macOS ajoute des bandes.
        if let Some(source) = taille_jointe(tampon) {
            let r = &self.reglages;
            let voulue = taille_sortie(source, (r.largeur_max, r.hauteur_max));
            let mut taille = verrou(&self.taille);
            if *taille != voulue {
                *taille = voulue;
                let neufs = regler(voulue, r.images_par_seconde, r.curseur);
                // SAFETY: flux vivant pendant l'appel ; un échec garde l'ancienne taille.
                unsafe { flux.updateConfiguration_completionHandler(&neufs, None) };
            }
        }
        if let Some(recepteur) = verrou(&self.recepteur).as_mut()
            && let Some(image) = image(pixels, self.reglages.en_memoire)
        {
            recepteur(EvenementCapture::Image(image));
        }
    }
}

define_class!(
    // SAFETY: NSObject n'impose rien à ses sous-classes, et celle-ci n'a pas de `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "OndCordSortieEcran"]
    #[ivars = Arc<Suivi>]
    struct Sortie;

    unsafe impl NSObjectProtocol for Sortie {}

    unsafe impl SCStreamOutput for Sortie {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn recevoir(&self, flux: &SCStream, tampon: &CMSampleBuffer, genre: SCStreamOutputType) {
            if genre == SCStreamOutputType::Screen {
                self.ivars().image(flux, tampon);
            }
        }
    }

    unsafe impl SCStreamDelegate for Sortie {
        #[unsafe(method(stream:didStopWithError:))]
        fn arrete(&self, _flux: &SCStream, _erreur: &NSError) {
            self.ivars().terminer();
        }
    }
);

impl Sortie {
    fn nouvelle(suivi: Arc<Suivi>) -> Retained<Self> {
        let objet = Self::alloc().set_ivars(suivi);
        // SAFETY: `init` de NSObject.
        unsafe { msg_send![super(objet), init] }
    }
}

struct EnCours {
    flux: Passe<Retained<SCStream>>,
    suivi: Arc<Suivi>,
    /// macOS ne garde pas le délégué.
    _sortie: Passe<Retained<Sortie>>,
    _veille: Option<Veille>,
}

#[derive(Default)]
pub struct Capture(Option<EnCours>);

impl CaptureEcran for Capture {
    fn choix_source(&self) -> ChoixSource {
        ChoixSource::Application
    }

    fn lister(&self) -> Resultat<Vec<SourceEcran>> {
        Ok(sources()?.into_iter().map(|(_, source)| source).collect())
    }

    fn apercu(&self, source: &str) -> Resultat<ImageVideo> {
        let (cible, _) = trouver(source)?;
        let (filtre, taille) = filtrer(&cible);
        let reglages = regler(taille_sortie(taille, (640, 360)), 1, false);
        let (envoi, reponse) = mpsc::channel();
        let suite = RcBlock::new(move |tampon: *mut CMSampleBuffer, e: *mut NSError| {
            // SAFETY: pointeurs nuls ou vivants pendant l'appel.
            let resultat = unsafe {
                issue(e).and_then(|()| {
                    let pixels = tampon.as_ref().and_then(|t| t.image_buffer());
                    pixels.and_then(|p| image(p, true)).ok_or(ErreurMedia::Introuvable)
                })
            };
            let _ = envoi.send(resultat);
        });
        // SAFETY: le système retient le filtre, les réglages et le bloc.
        unsafe {
            SCScreenshotManager::captureSampleBufferWithFilter_configuration_completionHandler(
                &filtre,
                &reglages,
                Some(&suite),
            );
        }
        reponse.recv_timeout(REPONSE).map_err(|_| ErreurMedia::Introuvable)?
    }

    fn demarrer(
        &mut self,
        reglages: ReglagesCapture,
        recepteur: RecepteurImages,
    ) -> Resultat<SourceEcran> {
        self.arreter();
        let voulue = reglages.source.as_deref().ok_or(ErreurMedia::Introuvable)?;
        let (cible, source) = trouver(voulue)?;
        let (filtre, taille) = filtrer(&cible);
        let taille = taille_sortie(taille, (reglages.largeur_max, reglages.hauteur_max));
        let configuration = regler(taille, reglages.images_par_seconde, reglages.curseur);
        let suivi = Arc::new(Suivi {
            recepteur: Mutex::new(Some(recepteur)),
            taille: Mutex::new(taille),
            reglages,
        });
        let sortie = Sortie::nouvelle(suivi.clone());
        // SAFETY: la file est en série, et `EnCours` garde le délégué autant que le flux.
        let flux = unsafe {
            let flux = SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &filtre,
                &configuration,
                Some(ProtocolObject::from_ref(&*sortie)),
            );
            flux.addStreamOutput_type_sampleHandlerQueue_error(
                ProtocolObject::from_ref(&*sortie),
                SCStreamOutputType::Screen,
                Some(&DispatchQueue::new("ondcord-ecran", None)),
            )
            .map_err(|e| erreur(&e))?;
            flux
        };
        // SAFETY: flux vivant, le système retient le bloc.
        attendre(|suite| unsafe { flux.startCaptureWithCompletionHandler(Some(suite)) })?;
        // Une fenêtre fermée arrête les images sans que macOS le dise toujours.
        let veille = match &cible {
            Cible::Ecran(_) => None,
            // SAFETY: lecture d'un numéro.
            Cible::Fenetre(fenetre) => Some((unsafe { fenetre.windowID() }, suivi.clone())),
        }
        .map(|(id, suivi)| Veille::lancer(move || existe(id), move || suivi.terminer()));
        self.0 =
            Some(EnCours { flux: Passe(flux), suivi, _sortie: Passe(sortie), _veille: veille });
        Ok(source)
    }

    fn arreter(&mut self) {
        let Some(en_cours) = self.0.take() else { return };
        // Attend l'image en cours ; ensuite, plus rien n'arrive.
        *verrou(&en_cours.suivi.recepteur) = None;
        // SAFETY: flux vivant. Un flux déjà arrêté rend une erreur sans conséquence.
        let _ = attendre(|suite| unsafe {
            en_cours.flux.0.stopCaptureWithCompletionHandler(Some(suite));
        });
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.arreter();
    }
}

fn existe(fenetre: u32) -> bool {
    let seule = CGWindowListOption::OptionIncludingWindow;
    CGWindowListCopyWindowInfo(seule, fenetre).is_none_or(|liste| liste.count() > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tailles() {
        let max = (1920, 1080);
        for (source, sortie) in [
            (max, max),
            ((3024, 1964), (1662, 1080)),
            ((1080, 1920), (608, 1080)),
            ((1281, 721), (1280, 720)),
            ((0, 0), (256, 144)),
        ] {
            assert_eq!(taille_sortie(source, max), sortie, "{source:?}");
        }
    }
}
