//! Ce que tous les modules demandent à Windows.

use media_api::ErreurMedia;
use std::sync::{Once, OnceLock};
use windows::{
    Wdk::System::SystemServices::RtlGetVersion,
    Win32::{
        Foundation::E_ACCESSDENIED,
        Media::MediaFoundation::{MF_VERSION, MFSTARTUP_FULL, MFStartup},
        System::{
            Com::CoIncrementMTAUsage,
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            SystemInformation::OSVERSIONINFOW,
        },
    },
};

/// Tout fil sans réglage COM rejoint le MTA, gardé ouvert jusqu'à la fin du programme.
pub fn preparer_com() {
    static UNE_FOIS: Once = Once::new();
    // SAFETY: sans précondition. Le jeton rendu n'est jamais donné à CoDecrementMTAUsage.
    UNE_FOIS.call_once(|| drop(unsafe { CoIncrementMTAUsage() }));
}

/// Media Foundation, ouvert une fois et gardé jusqu'à la fin du programme.
pub fn preparer_mf() -> windows::core::Result<()> {
    static ETAT: OnceLock<windows::core::Result<()>> = OnceLock::new();
    preparer_com();
    // SAFETY: version de la crate. MFShutdown n'est jamais appelé.
    ETAT.get_or_init(|| unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }).clone()
}

/// Windows 11 commence au build 22000.
pub fn build_windows() -> u32 {
    let mut v = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: la structure est locale et sa taille est remplie.
    let _ = unsafe { RtlGetVersion(&mut v) };
    v.dwBuildNumber
}

/// Temps de QueryPerformanceCounter en centaines de ns : l'horloge des images capturées.
pub fn horloge() -> i64 {
    static FREQUENCE: OnceLock<i64> = OnceLock::new();
    let frequence = *FREQUENCE.get_or_init(|| {
        let mut f = 0;
        // SAFETY: écrit un i64 local.
        let _ = unsafe { QueryPerformanceFrequency(&mut f) };
        f.max(1)
    });
    let mut t = 0;
    // SAFETY: écrit un i64 local.
    let _ = unsafe { QueryPerformanceCounter(&mut t) };
    (i128::from(t) * 10_000_000 / i128::from(frequence)) as i64
}

/// Texte UTF-16 jusqu'au premier zéro.
pub fn texte(utf16: &[u16]) -> String {
    let fin = utf16.iter().position(|&c| c == 0).unwrap_or(utf16.len());
    String::from_utf16_lossy(&utf16[..fin])
}

pub fn erreur(e: anyhow::Error) -> ErreurMedia {
    if let Some(e) = e.downcast_ref::<ErreurMedia>() {
        return e.clone();
    }
    match e.downcast_ref::<windows::core::Error>() {
        Some(w) if w.code() == E_ACCESSDENIED => ErreurMedia::Refuse,
        _ => ErreurMedia::Systeme(format!("{e:#}")),
    }
}

/// Les essais qui touchent à l'écran, au son, à la caméra ou au bureau ne tournent que sur la
/// machine jetable de l'intégration continue, jamais chez quelqu'un.
#[cfg(test)]
pub fn machine_jetable(essai: &str) -> bool {
    let jetable = std::env::var_os("CI").is_some();
    if !jetable {
        eprintln!("SAUTÉ, {essai} : seulement sur l'intégration continue");
    }
    jetable
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Context;

    #[test]
    fn erreurs() {
        let refus = Err::<(), _>(windows::core::Error::from(E_ACCESSDENIED)).context("caméra");
        assert_eq!(erreur(refus.unwrap_err()), ErreurMedia::Refuse);
        let voulue = anyhow::Error::from(ErreurMedia::Introuvable).context("source");
        assert_eq!(erreur(voulue), ErreurMedia::Introuvable);
        assert_eq!(erreur(anyhow::anyhow!("panne")), ErreurMedia::Systeme("panne".into()));
    }

    #[test]
    fn horloge_avance() {
        let debut = horloge();
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!((100_000..50_000_000).contains(&(horloge() - debut)));
    }
}
