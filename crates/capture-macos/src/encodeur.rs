//! H.264 par VideoToolbox, une image à la fois.

use crate::systeme::Tampon;
use media_api::{
    ContenuImage, Encodeur, ErreurMedia, ImageEncodee, ImageVideo, InfosEncodeur, ReglagesEncodage,
    Resultat,
};
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_media::{
    CMSampleBuffer, CMTime, CMVideoFormatDescriptionGetH264ParameterSetAtIndex,
    kCMSampleAttachmentKey_NotSync, kCMVideoCodecType_H264,
};
use objc2_core_video::{
    kCVImageBufferColorPrimaries_ITU_R_709_2, kCVImageBufferTransferFunction_ITU_R_709_2,
    kCVImageBufferYCbCrMatrix_ITU_R_709_2,
};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString};
use objc2_video_toolbox::*;
use std::{
    ffi::c_void,
    ptr::{self, NonNull},
    sync::{Mutex, PoisonError},
};

/// Ce que VideoToolbox a rendu pour l'image en cours : octets Annex B, et vrai pour une image clé.
type Casier = Mutex<Option<Resultat<(Vec<u8>, bool)>>>;

struct Session {
    session: CFRetained<VTCompressionSession>,
    /// Adresse stable : VideoToolbox écrit dedans.
    casier: Box<Casier>,
    materiel: bool,
}

// SAFETY: une session s'utilise d'un fil à la fois, ce que `&mut self` garantit ; le casier a son
// propre verrou.
unsafe impl Send for Session {}

impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: session vivante. Ensuite, VideoToolbox n'écrit plus dans le casier.
        unsafe { self.session.invalidate() };
    }
}

#[derive(Default)]
pub struct EncodeurMac {
    session: Option<Session>,
    cle: bool,
}

fn verifier(etat: i32, quoi: &str) -> Resultat<()> {
    if etat == 0 { Ok(()) } else { Err(ErreurMedia::Systeme(format!("{quoi} : erreur {etat}"))) }
}

unsafe extern "C-unwind" fn recevoir(
    casier: *mut c_void,
    _: *mut c_void,
    etat: i32,
    _: VTEncodeInfoFlags,
    tampon: *mut CMSampleBuffer,
) {
    // SAFETY: `casier` vit autant que la session ; `tampon` est nul ou vivant pendant l'appel.
    let (casier, tampon) = unsafe { (&*casier.cast::<Casier>(), tampon.as_ref()) };
    // Sans tampon ni erreur, l'encodeur a sauté cette image.
    let resultat = match (verifier(etat, "encodage"), tampon) {
        (Err(e), _) => Some(Err(e)),
        (Ok(()), None) => None,
        (Ok(()), Some(tampon)) => Some(lire(tampon)),
    };
    *casier.lock().unwrap_or_else(PoisonError::into_inner) = resultat;
}

fn lire(tampon: &CMSampleBuffer) -> Resultat<(Vec<u8>, bool)> {
    let vide = || ErreurMedia::Systeme("image encodée vide".into());
    // SAFETY: tampon vivant ; les tailles viennent du système et bornent chaque copie.
    unsafe {
        // Absente ou fausse : l'image se décode seule.
        let cle = tampon.sample_attachments_array(false).is_none_or(|jointes| {
            let jointes: *const NSArray<NSDictionary<NSString, AnyObject>> =
                CFRetained::as_ptr(&jointes).as_ptr().cast_const().cast();
            let nom: *const NSString = ptr::from_ref(kCMSampleAttachmentKey_NotSync).cast();
            let dependante = (*jointes).firstObject().and_then(|j| j.objectForKey(&*nom));
            !dependante.and_then(|v| v.downcast::<NSNumber>().ok()).is_some_and(|v| v.as_bool())
        });
        let mut octets = Vec::new();
        if cle {
            let format = tampon.format_description().ok_or_else(vide)?;
            let mut nombre = 1;
            let mut rang = 0;
            while rang < nombre {
                let (mut debut, mut taille) = (ptr::null(), 0);
                let etat = CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                    &format,
                    rang,
                    &mut debut,
                    &mut taille,
                    &mut nombre,
                    ptr::null_mut(),
                );
                verifier(etat, "SPS et PPS")?;
                octets.extend([0, 0, 0, 1]);
                octets.extend(std::slice::from_raw_parts(debut, taille));
                rang += 1;
            }
        }
        let bloc = tampon.data_buffer().ok_or_else(vide)?;
        let (avant, taille) = (octets.len(), bloc.data_length());
        octets.resize(avant + taille, 0);
        if let Some(vers) = NonNull::new(octets[avant..].as_mut_ptr()) {
            verifier(bloc.copy_data_bytes(0, taille, vers.cast()), "lecture")?;
        }
        vers_annex_b(&mut octets[avant..]).ok_or_else(vide)?;
        Ok((octets, cle))
    }
}

/// VideoToolbox met la taille de chaque unité devant elle, sur quatre octets : la place exacte d'un
/// code de départ.
fn vers_annex_b(mut octets: &mut [u8]) -> Option<()> {
    if octets.is_empty() {
        return None;
    }
    while !octets.is_empty() {
        let (tete, suite) = octets.split_first_chunk_mut::<4>()?;
        let taille = u32::from_be_bytes(*tete) as usize;
        *tete = [0, 0, 0, 1];
        octets = suite.get_mut(taille..)?;
    }
    Some(())
}

impl Session {
    fn poser(&self, nom: &CFString, valeur: &CFType) -> Resultat<()> {
        // SAFETY: session vivante, clé et valeur du type attendu.
        let etat = unsafe { VTSessionSetProperty(&self.session, nom, Some(valeur)) };
        verifier(etat, &nom.to_string())
    }

    fn debit(&self, bits_s: u32) -> Resultat<()> {
        // SAFETY: constante du système.
        let moyen = unsafe { kVTCompressionPropertyKey_AverageBitRate };
        self.poser(moyen, &CFNumber::new_i32(bits_s.min(i32::MAX as u32) as i32))?;
        // Une seconde ne dépasse pas la moyenne de moitié : le réseau suit sans à-coup.
        let limites: Retained<NSArray<NSNumber>> = NSArray::from_retained_slice(&[
            NSNumber::new_u32(bits_s / 8 / 2 * 3),
            NSNumber::new_u32(1),
        ]);
        // SAFETY: NSArray et CFArray sont le même objet ; il vit pendant l'appel.
        let limites = unsafe { &*Retained::as_ptr(&limites).cast::<CFType>() };
        // SAFETY: constante du système.
        let _ = self.poser(unsafe { kVTCompressionPropertyKey_DataRateLimits }, limites);
        Ok(())
    }

    fn ouvrir(r: ReglagesEncodage) -> Resultat<Self> {
        let casier = Box::<Casier>::default();
        let mut brute = ptr::null_mut();
        // SAFETY: le casier garde son adresse et vit plus longtemps que la session.
        let etat = unsafe {
            VTCompressionSession::create(
                None,
                r.largeur as i32,
                r.hauteur as i32,
                kCMVideoCodecType_H264,
                None,
                None,
                None,
                Some(recevoir),
                ptr::from_ref(&*casier).cast_mut().cast(),
                NonNull::from(&mut brute),
            )
        };
        verifier(etat, "VideoToolbox")?;
        let session = NonNull::new(brute).ok_or(ErreurMedia::Introuvable)?;
        // SAFETY: `create` rend une session qui nous appartient.
        let session = unsafe { CFRetained::from_raw(session) };
        let mut neuve = Self { session, casier, materiel: false };
        let (vrai, faux) = (CFBoolean::new(true), CFBoolean::new(false));
        // SAFETY: constantes du système.
        unsafe {
            neuve.poser(kVTCompressionPropertyKey_RealTime, vrai)?;
            // Pas de B-frame : aucune image n'en attend une autre.
            neuve.poser(kVTCompressionPropertyKey_AllowFrameReordering, faux)?;
            neuve.poser(
                kVTCompressionPropertyKey_ProfileLevel,
                kVTProfileLevel_H264_High_AutoLevel,
            )?;
            // Les images clés viennent des demandes. Une heure : jamais d'elles-mêmes.
            let rare = CFNumber::new_i32((r.images_par_seconde * 3600) as i32);
            neuve.poser(kVTCompressionPropertyKey_MaxKeyFrameInterval, &rare)?;
            // Le reste améliore l'image : un refus ne compte pas.
            let cadence = CFNumber::new_i32(r.images_par_seconde as i32);
            for (nom, valeur) in [
                (kVTCompressionPropertyKey_ExpectedFrameRate, &*cadence as &CFType),
                (
                    kVTCompressionPropertyKey_ColorPrimaries,
                    kCVImageBufferColorPrimaries_ITU_R_709_2,
                ),
                (
                    kVTCompressionPropertyKey_TransferFunction,
                    kCVImageBufferTransferFunction_ITU_R_709_2,
                ),
                (kVTCompressionPropertyKey_YCbCrMatrix, kCVImageBufferYCbCrMatrix_ITU_R_709_2),
            ] {
                let _ = neuve.poser(nom, valeur);
            }
            neuve.debit(r.debit_bits_s)?;
            verifier(neuve.session.prepare_to_encode_frames(), "préparation")?;
            let mut valeur: *const CFBoolean = ptr::null();
            VTSessionCopyProperty(
                &neuve.session,
                kVTCompressionPropertyKey_UsingHardwareAcceleratedVideoEncoder,
                None,
                (&raw mut valeur).cast(),
            );
            let valeur = NonNull::new(valeur.cast_mut()).map(|v| CFRetained::from_raw(v));
            neuve.materiel = valeur.is_some_and(|v| v.as_bool());
        }
        Ok(neuve)
    }
}

impl Encodeur for EncodeurMac {
    fn infos(&self) -> InfosEncodeur {
        InfosEncodeur {
            nom: "VideoToolbox".into(),
            materiel: self.session.as_ref().is_some_and(|s| s.materiel),
        }
    }

    fn configurer(&mut self, reglages: ReglagesEncodage) -> Resultat<()> {
        self.session = None;
        self.session = Some(Session::ouvrir(reglages)?);
        self.cle = true;
        Ok(())
    }

    fn encoder(&mut self, image: &ImageVideo) -> Resultat<Option<ImageEncodee>> {
        let pas_pret = || ErreurMedia::Systeme("encodeur non configuré".into());
        let s = self.session.as_ref().ok_or_else(pas_pret)?;
        let ContenuImage::PixelBuffer(tampon) = &image.contenu else {
            return Err(ErreurMedia::NonPrisEnCharge("image en mémoire centrale".into()));
        };
        let tampon = tampon
            .downcast_ref::<Tampon>()
            .ok_or_else(|| ErreurMedia::NonPrisEnCharge("image inconnue".into()))?;
        let options = std::mem::take(&mut self.cle).then(|| {
            // SAFETY: constante du système.
            let nom = unsafe { kVTEncodeFrameOptionKey_ForceKeyFrame };
            CFDictionary::from_slices(&[nom], &[CFBoolean::new(true)])
        });
        // SAFETY: le tampon vit pendant l'appel et VideoToolbox le retient ensuite. L'attente de la
        // fin remplit le casier avant de le lire.
        // shortcut: attend chaque image, assez rapide pour du 1080p à 60 ; à rendre asynchrone au-delà.
        unsafe {
            let instant = CMTime::new(image.horodatage_us, 1_000_000);
            let etat = s.session.encode_frame(
                &tampon.0,
                instant,
                CMTime::new(0, 0),
                options.as_deref().map(|o| o.as_opaque()),
                ptr::null_mut(),
                ptr::null_mut(),
            );
            verifier(etat, "encodage")?;
            verifier(s.session.complete_frames(instant), "fin d'encodage")?;
        }
        let rendu = s.casier.lock().unwrap_or_else(PoisonError::into_inner).take();
        let Some((donnees, cle)) = rendu.transpose()? else { return Ok(None) };
        Ok(Some(ImageEncodee { donnees, horodatage_us: image.horodatage_us, cle }))
    }

    fn demander_image_cle(&mut self) {
        self.cle = true;
    }

    fn changer_debit(&mut self, bits_s: u32) -> Resultat<()> {
        self.session.as_ref().map_or(Ok(()), |s| s.debit(bits_s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::systeme::Passe;
    use objc2_core_video::{CVPixelBufferCreate, kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange};
    use std::sync::Arc;

    #[test]
    fn tailles_remplacees_par_des_codes_de_depart() {
        let mut deux = [0, 0, 0, 2, 7, 8, 0, 0, 0, 1, 9];
        assert!(vers_annex_b(&mut deux).is_some());
        assert_eq!(deux, [0, 0, 0, 1, 7, 8, 0, 0, 0, 1, 9]);
        assert!(vers_annex_b(&mut [0, 0, 0, 9, 1]).is_none(), "taille qui déborde");
        assert!(vers_annex_b(&mut []).is_none());
    }

    #[test]
    fn encode_et_repond_aux_demandes_de_cle() {
        let mut encodeur = EncodeurMac::default();
        let reglages = ReglagesEncodage {
            largeur: 1280,
            hauteur: 720,
            images_par_seconde: 60,
            debit_bits_s: 4_000_000,
        };
        encodeur.configurer(reglages).unwrap();
        eprintln!("{:?}", encodeur.infos());
        let mut cles = vec![];
        // La dernière image a une autre taille : une fenêtre en cours de redimensionnement.
        for (n, taille) in [(1, 1280), (2, 1280), (3, 1280), (4, 1280), (5, 960)] {
            let mut brut = ptr::null_mut();
            // SAFETY: écrit un pointeur local ; le tampon rendu nous appartient.
            let tampon = unsafe {
                let etat = CVPixelBufferCreate(
                    None,
                    taille,
                    720,
                    kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
                    None,
                    NonNull::from(&mut brut),
                );
                assert_eq!(etat, 0);
                CFRetained::from_raw(NonNull::new(brut).unwrap())
            };
            let image = ImageVideo {
                largeur: taille as u32,
                hauteur: 720,
                horodatage_us: n * 16_667,
                contenu: ContenuImage::PixelBuffer(Arc::new(Passe(tampon))),
                garde: None,
            };
            if n == 3 {
                encodeur.demander_image_cle();
                encodeur.changer_debit(2_000_000).unwrap();
            }
            let encodee = encodeur.encoder(&image).unwrap().expect("une image par appel");
            assert_eq!(encodee.donnees[..4], [0, 0, 0, 1]);
            assert_eq!(encodee.donnees[4] & 0x1f == 7, encodee.cle, "SPS devant une image clé");
            assert_eq!(encodee.horodatage_us, n * 16_667);
            cles.push(encodee.cle);
        }
        assert_eq!(cles[..4], [true, false, true, false]);
    }
}
