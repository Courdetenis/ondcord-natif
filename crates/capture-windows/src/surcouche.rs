//! La surcouche en jeu : suit la fenêtre de devant, et pose la nôtre par-dessus.
//!
//! Windows prévient par messages (`WINEVENT_OUTOFCONTEXT`) : rien n'est chargé dans le jeu, et aucun
//! droit sur son processus n'est demandé.

use crate::systeme::erreur;
use anyhow::{Context, Result, bail};
use media_api::{Devant, ErreurMedia, Fenetre, RecepteurDevant, Resultat, Surcouche, Zone};
use raw_window_handle::RawWindowHandle;
use std::{
    cell::Cell,
    sync::{Arc, Mutex, PoisonError, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    },
    System::Threading::{GetCurrentThreadId, INFINITE},
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::{
            DispatchMessageW, EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_MINIMIZEEND, GWL_EXSTYLE, GWL_STYLE, GetClientRect, GetForegroundWindow,
            GetWindowLongPtrW, GetWindowThreadProcessId, HWND_TOPMOST, IsIconic, LWA_ALPHA, MSG,
            MsgWaitForMultipleObjects, OBJID_WINDOW, PM_NOREMOVE, PM_REMOVE, PeekMessageW,
            PostThreadMessageW, QS_ALLINPUT, SW_HIDE, SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED,
            SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_SHOWWINDOW, SetLayeredWindowAttributes,
            SetWindowLongPtrW, SetWindowPos, ShowWindowAsync, WINEVENT_OUTOFCONTEXT, WM_APP,
            WM_QUIT, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT, WS_POPUP,
        },
    },
};

/// Une fenêtre qui passe devant prend parfois sa vraie taille juste après : elle est relue à ce
/// rythme pendant un moment, plus long si elle n'a encore aucune taille.
const RELECTURE: Duration = Duration::from_millis(150);
const ENCORE: Duration = Duration::from_millis(400);
const VIDE: Duration = Duration::from_secs(3);

/// Change le programme surveillé ; son numéro est dans `wParam`, 0 pour aucun.
const SURVEILLER: u32 = WM_APP + 1;
/// Une place attend dans [`Place`].
const PLACER: u32 = WM_APP + 2;

/// La fenêtre et sa prochaine place, ou rien pour la cacher : seule la dernière demande compte.
type Place = Arc<Mutex<Option<(isize, Option<Zone>)>>>;

#[derive(Default)]
pub struct SurcoucheWindows(Option<Suivi>);

struct Suivi {
    numero: u32,
    place: Place,
    fil: Option<JoinHandle<()>>,
}

impl Suivi {
    fn envoyer(&self, message: u32, valeur: usize) {
        // SAFETY: le fil a déjà créé sa file de messages ; arrêté, l'envoi échoue sans conséquence.
        let _ = unsafe { PostThreadMessageW(self.numero, message, WPARAM(valeur), LPARAM(0)) };
    }
}

impl Drop for Suivi {
    fn drop(&mut self) {
        self.envoyer(WM_QUIT, 0);
        if let Some(fil) = self.fil.take() {
            let _ = fil.join();
        }
    }
}

impl Surcouche for SurcoucheWindows {
    fn suivre(&mut self, recepteur: RecepteurDevant) -> Resultat<()> {
        self.0 = None;
        self.0 = Some(suivre(recepteur).map_err(erreur)?);
        Ok(())
    }

    fn surveiller(&mut self, pid: Option<u32>) {
        if let Some(suivi) = &self.0 {
            suivi.envoyer(SURVEILLER, pid.unwrap_or(0) as usize);
        }
    }

    fn poser(&self, fenetre: &dyn Fenetre, zone: Zone) -> Resultat<()> {
        poignee(fenetre).and_then(traverser).map_err(erreur)?;
        self.placer(fenetre, zone)
    }

    fn placer(&self, fenetre: &dyn Fenetre, zone: Zone) -> Resultat<()> {
        self.demander(fenetre, Some(zone))
    }

    fn cacher(&self, fenetre: &dyn Fenetre) -> Resultat<bool> {
        self.demander(fenetre, None).map(|()| true)
    }
}

impl SurcoucheWindows {
    fn demander(&self, fenetre: &dyn Fenetre, zone: Option<Zone>) -> Resultat<()> {
        let poignee = poignee(fenetre).map_err(erreur)?;
        let suivi = self.0.as_ref().ok_or(ErreurMedia::Introuvable)?;
        let mut place = suivi.place.lock().unwrap_or_else(PoisonError::into_inner);
        *place = Some((poignee.0 as isize, zone));
        drop(place);
        suivi.envoyer(PLACER, 0);
        Ok(())
    }
}

fn poignee(fenetre: &dyn Fenetre) -> Result<HWND> {
    match fenetre.window_handle().map(|f| f.as_raw()) {
        Ok(RawWindowHandle::Win32(f)) => Ok(HWND(f.hwnd.get() as *mut _)),
        _ => bail!("pas une fenêtre de Windows"),
    }
}

/// Les clics et les touches vont à la fenêtre du dessous.
fn traverser(fenetre: HWND) -> Result<()> {
    let ajoutes = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
    // SAFETY: la fenêtre est à nous, vivante et sur ce fil.
    unsafe {
        // GPUI garde le cadre des fenêtres ordinaires, même sans barre de titre.
        SetWindowLongPtrW(fenetre, GWL_STYLE, WS_POPUP.0 as isize);
        let style = GetWindowLongPtrW(fenetre, GWL_EXSTYLE);
        SetWindowLongPtrW(fenetre, GWL_EXSTYLE, style | ajoutes.0 as isize);
        // Sans quoi Windows ne montre rien d'une fenêtre « layered ».
        SetLayeredWindowAttributes(fenetre, Default::default(), 255, LWA_ALPHA)
            .context("SetLayeredWindowAttributes")
    }
}

/// Depuis un autre fil que celui de la fenêtre, et sans l'attendre : GPUI n'entend pas un changement de
/// taille fait pendant qu'il travaille.
fn placer(fenetre: HWND, zone: Option<Zone>) {
    let Some(z) = zone else {
        // SAFETY: une fenêtre fermée entre-temps rend faux, sans conséquence.
        let _ = unsafe { ShowWindowAsync(fenetre, SW_HIDE) };
        return;
    };
    let options =
        SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW | SWP_FRAMECHANGED | SWP_ASYNCWINDOWPOS;
    // Passer sur un écran d'une autre échelle change la taille en chemin : la seconde demande la
    // remet, et ne fait rien sinon.
    for _ in 0..2 {
        let devant = Some(HWND_TOPMOST);
        // SAFETY: une fenêtre fermée entre-temps rend une erreur, sans conséquence.
        let _ = unsafe { SetWindowPos(fenetre, devant, z.x, z.y, z.largeur, z.hauteur, options) };
    }
}

thread_local! {
    /// Un signal est arrivé sur ce fil : relire la fenêtre de devant.
    static A_RELIRE: Cell<bool> = const { Cell::new(false) };
}

/// Appelé par la file de messages de ce fil, jamais dans un autre programme.
unsafe extern "system" fn signale(
    _: HWINEVENTHOOK,
    _evenement: u32,
    _fenetre: HWND,
    objet: i32,
    _enfant: i32,
    _fil: u32,
    _temps: u32,
) {
    // Le pointeur de la souris bouge aussi, sans rien changer.
    if objet == OBJID_WINDOW.0 {
        A_RELIRE.set(true);
    }
}

struct Ecoute(HWINEVENTHOOK);

impl Ecoute {
    fn nouvelle(de: u32, a: u32, pid: u32) -> Result<Self> {
        // SAFETY: `signale` vit autant que le programme ; `OUTOFCONTEXT` ne charge rien ailleurs.
        let ecoute =
            unsafe { SetWinEventHook(de, a, None, Some(signale), pid, 0, WINEVENT_OUTOFCONTEXT) };
        if ecoute.is_invalid() {
            bail!("SetWinEventHook a refusé");
        }
        Ok(Self(ecoute))
    }
}

impl Drop for Ecoute {
    fn drop(&mut self) {
        // SAFETY: posée par ce fil, retirée une fois.
        let _ = unsafe { UnhookWinEvent(self.0) };
    }
}

fn suivre(recepteur: RecepteurDevant) -> Result<Suivi> {
    let (pret, attente) = mpsc::channel();
    let place = Place::default();
    let a_placer = place.clone();
    let fil = thread::Builder::new()
        .name("surcouche".into())
        .spawn(move || {
            // SAFETY: la sortie est locale. Crée la file de messages avant de donner le numéro.
            let _ = unsafe { PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE) };
            match Ecoute::nouvelle(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0).and_then(
                |devant| {
                    let reduites =
                        Ecoute::nouvelle(EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZEEND, 0)?;
                    Ok([devant, reduites])
                },
            ) {
                Ok(_ecoutes) => {
                    // SAFETY: sans argument.
                    let _ = pret.send(Ok(unsafe { GetCurrentThreadId() }));
                    tourner(recepteur, &a_placer);
                }
                Err(e) => _ = pret.send(Err(e)),
            }
        })
        .context("fil de la surcouche")?;
    let numero = attente.recv().context("le fil de la surcouche s'est arrêté")??;
    Ok(Suivi { numero, place, fil: Some(fil) })
}

fn tourner(mut recepteur: RecepteurDevant, place: &Place) {
    let mut dit = lire();
    recepteur(dit);
    let mut _bouge: Option<Ecoute> = None;
    let mut fin = Instant::now() + ENCORE;
    loop {
        let delai = if Instant::now() < fin { RELECTURE.as_millis() as u32 } else { INFINITE };
        // SAFETY: attend un message de ce fil, sans descripteur.
        unsafe { MsgWaitForMultipleObjects(None, false, delai, QS_ALLINPUT) };
        let mut message = MSG::default();
        // SAFETY: la sortie est locale.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            match message.message {
                WM_QUIT => return,
                SURVEILLER => {
                    _bouge = None;
                    if message.wParam.0 != 0 {
                        let quoi = EVENT_OBJECT_LOCATIONCHANGE;
                        // Sans elle, la surcouche garde la place du dernier passage devant.
                        _bouge = Ecoute::nouvelle(quoi, quoi, message.wParam.0 as u32).ok();
                    }
                    A_RELIRE.set(true);
                }
                PLACER => {
                    let place = place.lock().unwrap_or_else(PoisonError::into_inner).take();
                    if let Some((fenetre, zone)) = place {
                        placer(HWND(fenetre as *mut _), zone);
                    }
                }
                _ => {}
            }
            // SAFETY: message reçu de PeekMessageW.
            unsafe { DispatchMessageW(&message) };
        }
        let signal = A_RELIRE.take();
        let vu = lire();
        if signal && (vu.is_none() || vu != dit) {
            fin = Instant::now() + if vu.is_none() { VIDE } else { ENCORE };
        }
        if vu != dit {
            dit = vu;
            recepteur(vu);
        }
    }
}

/// La fenêtre de devant. `None` s'il n'y en a pas, ou si elle est réduite.
fn lire() -> Option<Devant> {
    // SAFETY: une fenêtre fermée entre-temps rend une erreur, jamais un accès invalide. Les sorties
    // sont locales et leur taille est remplie.
    unsafe {
        let fenetre = GetForegroundWindow();
        if fenetre.is_invalid() || IsIconic(fenetre).as_bool() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(fenetre, Some(&mut pid));
        let (mut interieur, mut coin) = (RECT::default(), POINT::default());
        GetClientRect(fenetre, &mut interieur).ok()?;
        ClientToScreen(fenetre, &mut coin).as_bool().then_some(())?;
        let ecran = MonitorFromWindow(fenetre, MONITOR_DEFAULTTONEAREST);
        let mut infos =
            MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(ecran, &mut infos).as_bool().then_some(())?;
        let (mut points, mut pareil) = (96, 96);
        GetDpiForMonitor(ecran, MDT_EFFECTIVE_DPI, &mut points, &mut pareil).ok()?;
        let e = infos.rcMonitor;
        let (x, y) = (coin.x.max(e.left), coin.y.max(e.top));
        let droite = (coin.x + interieur.right).min(e.right);
        let bas = (coin.y + interieur.bottom).min(e.bottom);
        let zone = Zone { x, y, largeur: droite - x, hauteur: bas - y };
        let visible = zone.largeur > 0 && zone.hauteur > 0;
        visible.then_some(Devant { pid, zone, echelle: points as f32 / 96. })
    }
}
