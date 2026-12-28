//! Son du Mac, par ScreenCaptureKit.

use crate::systeme::{Passe, attendre, contenu, erreur};
use dispatch2::DispatchQueue;
use media_api::{CaptureSonSysteme, ErreurMedia, ModeSon, RecepteurSon, Resultat};
use objc2::{
    AllocAnyThread, DefinedClass, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, ProtocolObject},
};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_foundation::{NSArray, NSError, NSObjectProtocol};
use objc2_screen_capture_kit::*;
use std::{
    ptr::{self, NonNull},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};

/// 10 ms en 48 kHz stéréo.
const BLOC: usize = 960;

/// Rassemble les échantillons en blocs de 10 ms, sans allouer.
struct Blocs {
    recepteur: RecepteurSon,
    bloc: [f32; BLOC],
    remplis: usize,
}

impl Blocs {
    fn ajouter(&mut self, trames: impl Iterator<Item = (f32, f32)>) {
        for (gauche, droite) in trames {
            self.bloc[self.remplis] = gauche;
            self.bloc[self.remplis + 1] = droite;
            self.remplis += 2;
            if self.remplis == BLOC {
                (self.recepteur)(&self.bloc);
                self.remplis = 0;
            }
        }
    }
}

struct Suivi {
    /// Vide une fois la capture arrêtée. Le fil audio n'attend jamais ce verrou.
    blocs: Mutex<Option<Blocs>>,
    vivant: AtomicBool,
}

/// Une liste de deux tampons au plus : macOS donne une voie par tampon.
#[repr(C)]
struct Liste {
    nombre: u32,
    tampons: [AudioBuffer; 2],
}

fn lire(tampon: &CMSampleBuffer, blocs: &mut Blocs) {
    let vide = AudioBuffer { mNumberChannels: 0, mDataByteSize: 0, mData: ptr::null_mut() };
    let mut liste = Liste { nombre: 0, tampons: [vide, vide] };
    let mut garde = ptr::null_mut();
    // SAFETY: `Liste` a la disposition d'un AudioBufferList de deux tampons, et sa taille est passée.
    let etat = unsafe {
        tampon.audio_buffer_list_with_retained_block_buffer(
            ptr::null_mut(),
            (&raw mut liste).cast::<AudioBufferList>(),
            size_of::<Liste>(),
            None,
            None,
            0,
            &mut garde,
        )
    };
    // SAFETY: le système nous confie ce bloc ; il porte les échantillons jusqu'à la fin de l'appel.
    let _garde = NonNull::new(garde).map(|g| unsafe { CFRetained::from_raw(g) });
    if etat != 0 {
        return;
    }
    let voie = |rang: usize| -> &[f32] {
        let t = &liste.tampons[rang];
        if rang >= liste.nombre as usize || t.mData.is_null() {
            return &[];
        }
        // SAFETY: ScreenCaptureKit rend des f32 alignés ; la taille vient du système.
        unsafe { std::slice::from_raw_parts(t.mData.cast(), t.mDataByteSize as usize / 4) }
    };
    match (liste.nombre, liste.tampons[0].mNumberChannels) {
        (2, _) => blocs.ajouter(voie(0).iter().copied().zip(voie(1).iter().copied())),
        (1, 2) => blocs.ajouter(voie(0).as_chunks::<2>().0.iter().map(|&[g, d]| (g, d))),
        _ => blocs.ajouter(voie(0).iter().map(|&v| (v, v))),
    }
}

define_class!(
    // SAFETY: NSObject n'impose rien à ses sous-classes, et celle-ci n'a pas de `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "OndCordSortieSon"]
    #[ivars = Arc<Suivi>]
    struct Sortie;

    unsafe impl NSObjectProtocol for Sortie {}

    unsafe impl SCStreamOutput for Sortie {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn recevoir(&self, _flux: &SCStream, tampon: &CMSampleBuffer, genre: SCStreamOutputType) {
            if genre == SCStreamOutputType::Audio
                && let Ok(mut blocs) = self.ivars().blocs.try_lock()
                && let Some(blocs) = blocs.as_mut()
            {
                lire(tampon, blocs);
            }
        }
    }

    unsafe impl SCStreamDelegate for Sortie {
        #[unsafe(method(stream:didStopWithError:))]
        fn arrete(&self, _flux: &SCStream, _erreur: &NSError) {
            self.ivars().vivant.store(false, Relaxed);
        }
    }
);

struct Ecoute {
    flux: Passe<Retained<SCStream>>,
    suivi: Arc<Suivi>,
    /// macOS ne garde pas le délégué.
    _sortie: Passe<Retained<Sortie>>,
}

impl Ecoute {
    /// `processus` : ce seul programme. Sinon tout le Mac, avec ou sans OndCord.
    fn ouvrir(processus: Option<u32>, sans_nous: bool, recepteur: RecepteurSon) -> Resultat<Self> {
        let contenu = contenu()?;
        let suivi = Arc::new(Suivi {
            blocs: Mutex::new(Some(Blocs { recepteur, bloc: [0.; BLOC], remplis: 0 })),
            vivant: AtomicBool::new(true),
        });
        // SAFETY: `init` de NSObject.
        let sortie: Retained<Sortie> =
            unsafe { msg_send![super(Sortie::alloc().set_ivars(suivi.clone())), init] };
        // SAFETY: objets vivants, file en série, délégué gardé autant que le flux.
        let flux = unsafe {
            let ecran = contenu.displays().firstObject().ok_or(ErreurMedia::Introuvable)?;
            let filtre = SCContentFilter::alloc();
            let filtre = match processus {
                None => SCContentFilter::initWithDisplay_excludingWindows(
                    filtre,
                    &ecran,
                    &NSArray::new(),
                ),
                Some(processus) => {
                    let programmes = contenu.applications();
                    let programme = programmes
                        .iter()
                        .find(|p| p.processID() as u32 == processus)
                        .ok_or(ErreurMedia::Introuvable)?;
                    SCContentFilter::initWithDisplay_includingApplications_exceptingWindows(
                        filtre,
                        &ecran,
                        &NSArray::from_retained_slice(&[programme]),
                        &NSArray::new(),
                    )
                }
            };
            let reglages = SCStreamConfiguration::new();
            reglages.setCapturesAudio(true);
            reglages.setSampleRate(48_000);
            reglages.setChannelCount(2);
            reglages.setExcludesCurrentProcessAudio(sans_nous);
            // Un flux a toujours une image : la plus petite, une fois par seconde, jamais lue.
            reglages.setWidth(2);
            reglages.setHeight(2);
            reglages.setMinimumFrameInterval(CMTime::new(1, 1));
            let flux = SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &filtre,
                &reglages,
                Some(ProtocolObject::from_ref(&*sortie)),
            );
            flux.addStreamOutput_type_sampleHandlerQueue_error(
                ProtocolObject::from_ref(&*sortie),
                SCStreamOutputType::Audio,
                Some(&DispatchQueue::new("ondcord-son", None)),
            )
            .map_err(|e| erreur(&e))?;
            flux
        };
        // SAFETY: flux vivant, le système retient le bloc.
        attendre(|suite| unsafe { flux.startCaptureWithCompletionHandler(Some(suite)) })?;
        Ok(Self { flux: Passe(flux), suivi, _sortie: Passe(sortie) })
    }
}

impl Drop for Ecoute {
    fn drop(&mut self) {
        // Attend le bloc en cours ; ensuite, plus rien n'arrive.
        *self.suivi.blocs.lock().unwrap_or_else(PoisonError::into_inner) = None;
        // SAFETY: flux vivant. Un flux déjà arrêté rend une erreur sans conséquence.
        let _ = attendre(|suite| unsafe {
            self.flux.0.stopCaptureWithCompletionHandler(Some(suite));
        });
    }
}

#[derive(Default)]
pub struct CaptureSon(Option<Ecoute>);

impl CaptureSonSysteme for CaptureSon {
    fn demarrer(&mut self, mode: ModeSon, recepteur: RecepteurSon) -> Resultat<()> {
        self.arreter();
        let processus = match mode {
            ModeSon::ToutSaufOndCord => None,
            ModeSon::Application { processus } => Some(processus),
        };
        self.0 = Some(Ecoute::ouvrir(processus, true, recepteur)?);
        Ok(())
    }

    fn arreter(&mut self) {
        self.0 = None;
    }
}

/// Tout ce que joue le Mac, OndCord compris : la référence de l'anti-écho.
pub struct Reference(Ecoute);

impl Reference {
    pub fn ouvrir(recepteur: RecepteurSon) -> Resultat<Self> {
        Ecoute::ouvrir(None, false, recepteur).map(Self)
    }

    pub fn vivante(&self) -> bool {
        self.0.suivi.vivant.load(Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocs_de_dix_millisecondes() {
        let recus = Arc::new(Mutex::new(Vec::new()));
        let vers = recus.clone();
        let recepteur = Box::new(move |b: &[f32]| vers.lock().unwrap().push(b.to_vec()));
        let mut blocs = Blocs { recepteur, bloc: [0.; BLOC], remplis: 0 };
        for depart in [0, 700] {
            blocs.ajouter((depart..depart + 700).map(|n| (n as f32, -(n as f32))));
        }
        let recus = recus.lock().unwrap();
        assert_eq!(recus.len(), 2);
        let attendu =
            |n: usize| if n.is_multiple_of(2) { n as f32 / 2. } else { -(n as f32 / 2.).floor() };
        assert!(recus.concat().iter().enumerate().all(|(n, &v)| v == attendu(n)));
    }
}
