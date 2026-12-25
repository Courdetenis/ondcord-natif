//! L'APM de WebRTC, soit celui du SDK, soit le même avec d'autres réglages d'anti-écho.

use crate::chaine::{BLOC, CADENCE, vers_i16};
use livekit::webrtc::native::apm::AudioProcessingModule;
use std::ptr::NonNull;

#[derive(Debug, Clone, Copy)]
pub struct ReglagesApm {
    pub echo: bool,
    pub bruit: bool,
    pub gain: bool,
    /// `None` : l'APM du SDK, qui n'expose que les trois réglages ci-dessus.
    pub aec: Option<ReglageAec>,
}

/// Même ordre et mêmes types que `OndcordReglageAec` dans apm_regle.cpp.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct ReglageAec {
    pub cadence_interne: i32,
    pub niveau_bruit: i32,
    pub gain_automatique: i32,
    pub anti_echo: i32,
    pub filtre_blocs: i32,
    pub erle_max_grave: f32,
    pub erle_max_aigu: f32,
    pub voix_transparent_grave: f32,
    pub voix_supprime_grave: f32,
    pub voix_transparent_aigu: f32,
    pub voix_supprime_aigu: f32,
    pub detection_echo: f32,
    pub detection_sortie: f32,
    pub detection_bruit: f32,
    pub detection_blocs: i32,
    pub maintien_blocs: i32,
    pub reverberation: f32,
}

/// Les valeurs de WebRTC, pour partir du comportement du SDK.
pub const AEC_WEBRTC: ReglageAec = ReglageAec {
    cadence_interne: 32_000,
    niveau_bruit: 1,
    gain_automatique: 0,
    anti_echo: 1,
    filtre_blocs: 13,
    erle_max_grave: 4.0,
    erle_max_aigu: 1.5,
    voix_transparent_grave: 1.09,
    voix_supprime_grave: 1.1,
    voix_transparent_aigu: 0.1,
    voix_supprime_aigu: 0.3,
    detection_echo: 0.25,
    detection_sortie: 10.0,
    detection_bruit: 30.0,
    detection_blocs: 12,
    maintien_blocs: 50,
    reverberation: 0.83,
};

/// Pour des enceintes et un micro studio : la voix locale passe bien mieux quand les deux
/// personnes parlent, contre un écho résiduel un peu plus haut. `banc --reglages` compare chaque
/// valeur.
pub const AEC_ENCEINTES: ReglageAec = ReglageAec {
    // 120 ms de pièce au lieu de 52.
    filtre_blocs: 30,
    // Le filtre a le droit d'être bon : 9 dB au lieu de 6. À 16, la voix gagne encore un peu,
    // mais 2 à 6 dB d'écho en plus reviennent.
    erle_max_grave: 8.0,
    erle_max_aigu: 4.0,
    // Laisse passer la voix locale trois fois plus près de l'écho.
    voix_transparent_grave: 3.27,
    voix_supprime_grave: 3.3,
    voix_transparent_aigu: 0.3,
    voix_supprime_aigu: 0.9,
    // Une chambre meublée, pas un hall.
    reverberation: 0.3,
    ..AEC_WEBRTC
};

#[repr(C)]
struct Brut {
    _prive: [u8; 0],
}

unsafe extern "C" {
    fn ondcord_apm_creer(reglage: *const ReglageAec) -> *mut Brut;
    fn ondcord_apm_detruire(apm: *mut Brut);
    fn ondcord_apm_micro(apm: *mut Brut, bloc: *mut i16, cadence: i32) -> i32;
    fn ondcord_apm_reference(apm: *mut Brut, bloc: *mut i16, cadence: i32, canaux: i32) -> i32;
    fn ondcord_apm_retard(apm: *mut Brut) -> i32;
}

enum Module {
    Sdk(AudioProcessingModule),
    Regle(NonNull<Brut>),
}

pub struct Apm {
    module: Module,
    tampon: Vec<i16>,
}

// SAFETY: un seul fil s'en sert à la fois (`&mut self`), et WebRTC protège l'APM par ses verrous.
unsafe impl Send for Apm {}

impl Drop for Apm {
    fn drop(&mut self) {
        if let Module::Regle(brut) = self.module {
            // SAFETY: rendu par `ondcord_apm_creer`, détruit une seule fois ici.
            unsafe { ondcord_apm_detruire(brut.as_ptr()) }
        }
    }
}

impl Apm {
    pub fn new(reglages: ReglagesApm) -> Self {
        let ReglagesApm { echo, bruit, gain, aec } = reglages;
        let module = match aec {
            None => Module::Sdk(AudioProcessingModule::new(echo, gain, true, bruit)),
            Some(aec) => {
                let aec = ReglageAec {
                    anti_echo: echo.into(),
                    gain_automatique: gain.into(),
                    niveau_bruit: if bruit { aec.niveau_bruit } else { -1 },
                    ..aec
                };
                // SAFETY: `aec` a la même disposition que la structure C et vit pendant l'appel.
                let brut = unsafe { ondcord_apm_creer(&aec) };
                let Some(brut) = NonNull::new(brut) else {
                    panic!("échec de l’initialisation d’AEC3");
                };
                Module::Regle(brut)
            }
        };
        Self { module, tampon: vec![0; 2 * BLOC] }
    }

    /// Retard mesuré par AEC3, si l'APM le dit.
    pub fn retard(&self) -> Option<i32> {
        match self.module {
            Module::Sdk(_) => None,
            Module::Regle(brut) => {
                // SAFETY: pointeur valide tant que self vit.
                Some(unsafe { ondcord_apm_retard(brut.as_ptr()) }).filter(|ms| *ms >= 0)
            }
        }
    }

    /// Un bloc de 10 ms, mono ou stéréo entrelacé.
    pub fn reference(&mut self, bloc: &[f32]) {
        for (y, x) in self.tampon.iter_mut().zip(bloc) {
            *y = vers_i16(*x);
        }
        let canaux = (bloc.len() / BLOC) as i32;
        let tampon = &mut self.tampon[..BLOC * canaux as usize];
        match &mut self.module {
            Module::Sdk(module) => {
                let _ = module.process_reverse_stream(tampon, CADENCE as i32, canaux);
            }
            // SAFETY: `tampon` contient 10 ms à 48 kHz pour `canaux` canaux.
            Module::Regle(brut) => unsafe {
                ondcord_apm_reference(brut.as_ptr(), tampon.as_mut_ptr(), CADENCE as i32, canaux);
            },
        }
    }

    pub fn micro(&mut self, bloc: &[f32], traite: &mut [i16]) {
        assert_eq!(traite.len(), BLOC);
        for (y, x) in traite.iter_mut().zip(bloc) {
            *y = vers_i16(*x);
        }
        match &mut self.module {
            Module::Sdk(module) => {
                let _ = module.process_stream(traite, CADENCE as i32, 1);
            }
            // SAFETY: `traite` contient 10 ms de mono à 48 kHz, vérifié plus haut.
            Module::Regle(brut) => unsafe {
                ondcord_apm_micro(brut.as_ptr(), traite.as_mut_ptr(), CADENCE as i32);
            },
        }
    }
}
