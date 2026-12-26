//! Appui et relâchement d'une touche, même quand une autre fenêtre est active (Raw Input).

use crate::calcul::changement;
use anyhow::{Context, Result, bail};
use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::HWND,
        UI::{
            Input::{
                GetRawInputData, HRAWINPUT, KeyboardAndMouse::*, RAWINPUT, RAWINPUTDEVICE,
                RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE, RIM_TYPEKEYBOARD,
                RegisterRawInputDevices,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, DispatchMessageW, HWND_MESSAGE, MSG,
                MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT, WINDOW_EX_STYLE,
                WINDOW_STYLE, WM_INPUT,
            },
        },
    },
    core::w,
};

/// Page « bureau » et usage « clavier » de la norme HID.
const CLAVIER: (u16, u16) = (1, 6);

/// Fenêtre invisible qui reçoit les touches du clavier.
pub struct Ecoute(HWND);

impl Ecoute {
    /// Les messages arrivent sur le fil qui appelle cette fonction.
    pub fn nouvelle() -> Result<Self> {
        // SAFETY: « STATIC » est une classe de Windows ; HWND_MESSAGE en fait une fenêtre de
        // messages, jamais affichée.
        let fenetre = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("raccourci"),
                WINDOW_STYLE::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .context("CreateWindowExW")?;
        let ecoute = Self(fenetre);
        // INPUTSINK : reçoit aussi quand la fenêtre n'est pas active.
        let clavier = RAWINPUTDEVICE {
            usUsagePage: CLAVIER.0,
            usUsage: CLAVIER.1,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: fenetre,
        };
        // SAFETY: la description est complète et sa taille est passée.
        unsafe { RegisterRawInputDevices(&[clavier], size_of::<RAWINPUTDEVICE>() as u32) }
            .context("RegisterRawInputDevices")?;
        Ok(ecoute)
    }

    /// Appelle `reception` avec `true` à l'appui et `false` au relâchement de `touche`.
    pub fn ecouter(&self, touche: u16, duree: Duration, mut reception: impl FnMut(bool)) {
        let fin = Instant::now() + duree;
        let mut appuyee = false;
        while let Some(reste) = fin.checked_duration_since(Instant::now()) {
            // SAFETY: attend un message de ce fil, sans descripteur.
            unsafe {
                MsgWaitForMultipleObjects(None, false, reste.as_millis() as u32 + 1, QS_ALLINPUT)
            };
            let mut message = MSG::default();
            // SAFETY: la sortie est locale.
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                if message.message == WM_INPUT
                    && let Some((code, drapeaux)) = lire(HRAWINPUT(message.lParam.0 as *mut _))
                    && code == touche
                    && let Some(etat) = changement(drapeaux, appuyee)
                {
                    appuyee = etat;
                    reception(etat);
                }
                // SAFETY: message reçu de PeekMessageW. DefWindowProc libère la donnée brute.
                unsafe { DispatchMessageW(&message) };
            }
        }
    }
}

impl Drop for Ecoute {
    fn drop(&mut self) {
        let retrait = RAWINPUTDEVICE {
            usUsagePage: CLAVIER.0,
            usUsage: CLAVIER.1,
            dwFlags: RIDEV_REMOVE,
            hwndTarget: HWND::default(),
        };
        // SAFETY: le retrait veut une fenêtre nulle ; la fenêtre a été créée par ce fil.
        unsafe {
            let _ = RegisterRawInputDevices(&[retrait], size_of::<RAWINPUTDEVICE>() as u32);
            let _ = DestroyWindow(self.0);
        }
    }
}

/// Code de touche virtuelle et drapeaux.
fn lire(entree: HRAWINPUT) -> Option<(u16, u16)> {
    let mut brute = RAWINPUT::default();
    let mut taille = size_of::<RAWINPUT>() as u32;
    // SAFETY: `brute` a la bonne taille et le bon alignement. Seul le clavier est inscrit, et une
    // donnée de clavier tient dans RAWINPUT.
    let lus = unsafe {
        GetRawInputData(
            entree,
            RID_INPUT,
            Some((&raw mut brute).cast()),
            &mut taille,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if lus == 0 || lus == u32::MAX || brute.header.dwType != RIM_TYPEKEYBOARD.0 {
        return None;
    }
    // SAFETY: le type annoncé est « clavier ».
    let clavier = unsafe { brute.data.keyboard };
    Some((clavier.VKey, clavier.Flags))
}

/// Simule un appui puis un relâchement, pour vérifier sans l'aide de personne.
pub fn simuler(touche: u16) -> Result<()> {
    let entree = |drapeaux| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VIRTUAL_KEY(touche), dwFlags: drapeaux, ..Default::default() },
        },
    };
    let entrees = [entree(KEYBD_EVENT_FLAGS(0)), entree(KEYEVENTF_KEYUP)];
    // SAFETY: les entrées sont complètes et leur taille est passée.
    let envoyees = unsafe { SendInput(&entrees, size_of::<INPUT>() as i32) };
    if envoyees != entrees.len() as u32 {
        bail!("SendInput : {}", windows::core::Error::from_thread());
    }
    Ok(())
}
