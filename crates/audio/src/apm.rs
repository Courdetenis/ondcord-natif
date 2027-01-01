//! Le traitement de la voix de WebRTC : anti-écho, réduction de bruit, gain, détection de parole.

use crate::chaine::{BLOC, CADENCE, vers_i16};
use media_api::{ProfilEcoute, ReductionBruit, ReglagesAudio};
use nnnoiseless::DenoiseState;
use std::ptr::NonNull;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReglagesApm {
    profil: ProfilEcoute,
    bruit: ReductionBruit,
    gain: bool,
}

impl From<&ReglagesAudio> for ReglagesApm {
    fn from(r: &ReglagesAudio) -> Self {
        Self { profil: r.profil, bruit: r.bruit, gain: r.gain_automatique }
    }
}

impl ReglagesApm {
    /// Au casque, l'anti-écho n'écoute que ce qu'OndCord joue. Avec tout le son du système, AEC3
    /// suppose un écho pendant chaque musique ou jeu et hache la voix, même sans aucun écho.
    pub fn systeme_entier(&self) -> bool {
        self.profil == ProfilEcoute::Enceintes
    }

    pub fn gain(&self) -> bool {
        self.gain
    }

    /// Le filtre de WebRTC, avant le réseau de neurones : il enlève le souffle constant, et le
    /// réseau les bruits qui bougent. « Douce » est le niveau des mesures de la phase 1.
    fn niveau_bruit(&self) -> i32 {
        match self.bruit {
            ReductionBruit::Aucune => -1,
            ReductionBruit::Douce => 1,
            ReductionBruit::Forte => 3,
        }
    }
}

#[repr(C)]
struct Brut {
    _prive: [u8; 0],
}

unsafe extern "C" {
    fn ondcord_apm_creer(enceintes: bool, bruit: i32) -> *mut Brut;
    fn ondcord_gain_creer() -> *mut Brut;
    fn ondcord_apm_detruire(apm: *mut Brut);
    fn ondcord_apm_regler(apm: *mut Brut, bruit: i32);
    fn ondcord_apm_micro(apm: *mut Brut, bloc: *mut i16, cadence: i32) -> i32;
    fn ondcord_apm_reference(apm: *mut Brut, bloc: *mut i16, cadence: i32, canaux: i32) -> i32;
}

pub struct Apm {
    brut: NonNull<Brut>,
    reglages: ReglagesApm,
    tampon: Vec<i16>,
    /// RNNoise, sauf sans réduction de bruit. Rend la voix un bloc plus tard.
    reseau: Option<Box<DenoiseState<'static>>>,
    parole: Option<f32>,
}

// SAFETY: un seul fil s'en sert à la fois (`&mut self`), et WebRTC protège l'APM par ses verrous.
unsafe impl Send for Apm {}

impl Drop for Apm {
    fn drop(&mut self) {
        // SAFETY: rendu par `ondcord_apm_creer`, détruit une seule fois ici.
        unsafe { ondcord_apm_detruire(self.brut.as_ptr()) }
    }
}

impl Apm {
    /// « Casque » garde l'AEC3 tel que le SDK LiveKit le règle : un ami sur enceintes qui n'a rien
    /// choisi ne renvoie pas d'écho. `None` : réglage refusé par WebRTC, exclu par les tests.
    pub fn new(reglages: ReglagesApm) -> Option<Self> {
        let enceintes = reglages.profil == ProfilEcoute::Enceintes;
        // SAFETY: arguments simples ; rend un objet à nous, ou nul.
        let brut = unsafe { ondcord_apm_creer(enceintes, reglages.niveau_bruit()) };
        Some(Self {
            brut: NonNull::new(brut)?,
            reglages,
            tampon: vec![0; 2 * BLOC],
            reseau: Self::reseau(&reglages),
            parole: None,
        })
    }

    fn reseau(reglages: &ReglagesApm) -> Option<Box<DenoiseState<'static>>> {
        (reglages.bruit != ReductionBruit::Aucune).then(DenoiseState::new)
    }

    /// Le filtre de WebRTC seul. Les consonnes des voix de synthèse des essais sont du bruit pur, que
    /// le réseau enlève : `banc_bruit` le juge sur de vraies voix.
    #[cfg(test)]
    pub fn sans_reseau(mut self) -> Self {
        self.reseau = None;
        self
    }

    /// Chance que le dernier bloc soit de la parole, de 0 à 1. `None` sans réduction de bruit.
    pub fn parole(&self) -> Option<f32> {
        self.parole
    }

    pub fn reglages(&self) -> &ReglagesApm {
        &self.reglages
    }

    /// Changer de profil repart d'un anti-écho neuf ; le reste se règle sans rien oublier.
    pub fn regler(&mut self, reglages: ReglagesApm) {
        if reglages.profil != self.reglages.profil {
            if let Some(neuf) = Self::new(reglages) {
                *self = neuf;
            }
        } else if reglages != self.reglages {
            // SAFETY: pointeur valide tant que self vit.
            unsafe { ondcord_apm_regler(self.brut.as_ptr(), reglages.niveau_bruit()) }
            self.reglages = reglages;
            if self.reseau.is_some() != (reglages.bruit != ReductionBruit::Aucune) {
                self.reseau = Self::reseau(&reglages);
            }
        }
    }

    /// Un bloc de 10 ms, mono ou stéréo entrelacé.
    pub fn reference(&mut self, bloc: &[f32]) {
        for (y, x) in self.tampon.iter_mut().zip(bloc) {
            *y = vers_i16(*x);
        }
        let canaux = bloc.len() / BLOC;
        let tampon = &mut self.tampon[..BLOC * canaux];
        // SAFETY: `tampon` contient 10 ms à 48 kHz pour `canaux` canaux.
        unsafe {
            ondcord_apm_reference(
                self.brut.as_ptr(),
                tampon.as_mut_ptr(),
                CADENCE as i32,
                canaux as i32,
            );
        }
    }

    pub fn micro(&mut self, bloc: &[f32], traite: &mut [i16; BLOC]) {
        for (y, x) in traite.iter_mut().zip(bloc) {
            *y = vers_i16(*x);
        }
        // SAFETY: `traite` contient 10 ms de mono à 48 kHz.
        unsafe { ondcord_apm_micro(self.brut.as_ptr(), traite.as_mut_ptr(), CADENCE as i32) };
        self.parole = self.reseau.as_mut().map(|reseau| {
            let mut propre = [0.0; BLOC];
            let parole = reseau.process_frame(&mut propre, &traite.map(f32::from));
            *traite = propre.map(|x| vers_i16(x / 32768.0));
            parole
        });
    }
}

/// Le gain automatique. Après la [`Porte`](crate::traitement::Porte) : avant elle, il remonterait
/// l'écho restant et le souffle jusqu'à les faire passer pour de la voix.
pub struct Gain(NonNull<Brut>);

// SAFETY: comme `Apm`.
unsafe impl Send for Gain {}

impl Drop for Gain {
    fn drop(&mut self) {
        // SAFETY: rendu par `ondcord_gain_creer`, détruit une seule fois ici.
        unsafe { ondcord_apm_detruire(self.0.as_ptr()) }
    }
}

impl Gain {
    pub fn new() -> Option<Self> {
        // SAFETY: rend un objet à nous, ou nul.
        NonNull::new(unsafe { ondcord_gain_creer() }).map(Self)
    }

    pub fn passer(&mut self, bloc: &mut [i16; BLOC]) {
        // SAFETY: `bloc` contient 10 ms de mono à 48 kHz.
        unsafe { ondcord_apm_micro(self.0.as_ptr(), bloc.as_mut_ptr(), CADENCE as i32) };
    }
}

unsafe extern "C" {
    fn WebRtcVad_Create() -> *mut Brut;
    fn WebRtcVad_Free(vad: *mut Brut);
    fn WebRtcVad_Init(vad: *mut Brut) -> i32;
    fn WebRtcVad_set_mode(vad: *mut Brut, mode: i32) -> i32;
    fn WebRtcVad_Process(vad: *mut Brut, cadence: i32, bloc: *const i16, trames: usize) -> i32;
}

/// Détecteur de parole de WebRTC.
pub struct Vad(NonNull<Brut>);

// SAFETY: aucun état lié à un fil, et un seul fil s'en sert à la fois (`&mut self`).
unsafe impl Send for Vad {}

impl Drop for Vad {
    fn drop(&mut self) {
        // SAFETY: rendu par `WebRtcVad_Create`, libéré une seule fois ici.
        unsafe { WebRtcVad_Free(self.0.as_ptr()) }
    }
}

impl Vad {
    pub fn new() -> Option<Self> {
        // SAFETY: rend un objet à nous, ou nul.
        let vad = Self(NonNull::new(unsafe { WebRtcVad_Create() })?);
        // SAFETY: pointeur valide ; le mode 2 existe.
        unsafe {
            WebRtcVad_Init(vad.0.as_ptr());
            WebRtcVad_set_mode(vad.0.as_ptr(), 2);
        }
        Some(vad)
    }

    pub fn parole(&mut self, bloc: &[i16; BLOC]) -> bool {
        // SAFETY: 10 ms à 48 kHz, un des formats que WebRTC accepte.
        unsafe { WebRtcVad_Process(self.0.as_ptr(), CADENCE as i32, bloc.as_ptr(), BLOC) == 1 }
    }
}
