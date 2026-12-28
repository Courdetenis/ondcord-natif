//! Capture et lecture natives : PipeWire sous Linux, WASAPI sous Windows, Core Audio sous macOS.

#[cfg(target_os = "macos")]
mod coreaudio;
#[cfg(target_os = "macos")]
pub use coreaudio::*;
#[cfg(target_os = "linux")]
mod pipewire;
#[cfg(target_os = "linux")]
pub use pipewire::*;
#[cfg(windows)]
mod wasapi;
#[cfg(windows)]
pub use wasapi::*;

/// Appelé dans le fil audio : ni verrou, ni allocation, ni journal.
/// Reçoit les échantillons et l'instant de `chaine::maintenant`.
pub type Recoit = Box<dyn FnMut(&[f32], i64) + Send>;
/// Appelé dans le fil audio : remplit des trames stéréo.
pub type Produit = Box<dyn FnMut(&mut [f32], i64) + Send>;

pub enum Role {
    /// Mono.
    Micro(Recoit),
    /// Tout ce que joue une sortie, stéréo : « monitor » PipeWire, loopback WASAPI ou
    /// ScreenCaptureKit.
    Reference(Recoit),
    Sortie(Produit),
}

impl Role {
    #[cfg(not(target_os = "macos"))]
    fn nom(&self) -> &'static str {
        match self {
            Role::Micro(_) => "micro",
            Role::Reference(_) => "reference",
            Role::Sortie(_) => "sortie",
        }
    }

    fn canaux(&self) -> u16 {
        if matches!(self, Role::Micro(_)) { 1 } else { 2 }
    }
}
