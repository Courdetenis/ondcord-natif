//! La surcouche en jeu : suit l'application de devant, et pose la nôtre par-dessus.
//!
//! macOS dit quelle application passe devant. La place de ses fenêtres vient de la liste publique du
//! système, sans autorisation : ni leur nom ni leur image ne sont lus.

use std::{
    ptr::NonNull,
    sync::mpsc::{self, RecvTimeoutError, Sender},
    thread,
    time::Duration,
};

use block2::RcBlock;
use dispatch2::DispatchQueue;
use media_api::{Devant, ErreurMedia, Fenetre, RecepteurDevant, Resultat, Surcouche, Zone};
use objc2::{MainThreadMarker, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::{
    NSScreen, NSView, NSWindow, NSWorkspace, NSWorkspaceDidActivateApplicationNotification,
};
use objc2_core_foundation::{
    CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize,
};
use objc2_core_graphics::{
    CGDisplayBounds, CGGetDisplaysWithRect, CGRectMakeWithDictionaryRepresentation,
    CGWindowListCopyWindowInfo, CGWindowListOption, kCGWindowBounds, kCGWindowLayer,
    kCGWindowOwnerPID,
};
use objc2_foundation::{NSNotification, NSObjectProtocol};
use raw_window_handle::RawWindowHandle;

/// Rien ne signale un déplacement sans l'autorisation « Accessibilité » : la place du jeu est relue
/// à ce rythme, seulement pendant qu'il est devant.
const RELECTURE: Duration = Duration::from_millis(500);

enum Signal {
    /// L'application de devant a changé.
    Devant(i32),
    Surveiller(Option<u32>),
    Arret,
}

#[derive(Default)]
pub struct SurcoucheMac(Option<Suivi>);

struct Suivi {
    envoi: Sender<Signal>,
    temoin: Retained<ProtocolObject<dyn NSObjectProtocol>>,
}

// SAFETY: le témoin ne sert qu'à se désabonner, ce que `NSNotificationCenter` accepte de tout fil.
unsafe impl Send for Suivi {}

impl Drop for Suivi {
    fn drop(&mut self) {
        let _ = self.envoi.send(Signal::Arret);
        let centre = NSWorkspace::sharedWorkspace().notificationCenter();
        // SAFETY: le témoin vient de ce même centre.
        unsafe { centre.removeObserver(self.temoin.as_ref()) };
    }
}

fn pid_devant() -> i32 {
    let devant = NSWorkspace::sharedWorkspace().frontmostApplication();
    devant.map_or(0, |a| a.processIdentifier())
}

impl Surcouche for SurcoucheMac {
    fn suivre(&mut self, recepteur: RecepteurDevant) -> Resultat<()> {
        self.0 = None;
        let (envoi, signaux) = mpsc::channel();
        thread::Builder::new()
            .name("surcouche".into())
            .spawn(move || tourner(recepteur, &signaux))
            .map_err(|e| ErreurMedia::Systeme(e.to_string()))?;
        let signale = envoi.clone();
        let suite = RcBlock::new(move |_: NonNull<NSNotification>| {
            let _ = signale.send(Signal::Devant(pid_devant()));
        });
        let centre = NSWorkspace::sharedWorkspace().notificationCenter();
        // SAFETY: le nom est celui d'AppKit, et le bloc ne touche qu'à un canal.
        let temoin = unsafe {
            centre.addObserverForName_object_queue_usingBlock(
                Some(NSWorkspaceDidActivateApplicationNotification),
                None,
                None,
                &suite,
            )
        };
        let _ = envoi.send(Signal::Devant(pid_devant()));
        self.0 = Some(Suivi { envoi, temoin });
        Ok(())
    }

    fn surveiller(&mut self, pid: Option<u32>) {
        if let Some(suivi) = &self.0 {
            let _ = suivi.envoi.send(Signal::Surveiller(pid));
        }
    }

    fn poser(&self, fenetre: &dyn Fenetre, zone: Zone) -> Resultat<()> {
        let (fenetre, _) = fenetre_mac(fenetre)?;
        fenetre.setIgnoresMouseEvents(true);
        // Un panneau disparaît sinon dès que l'application n'est plus devant.
        fenetre.setHidesOnDeactivate(false);
        fenetre.setHasShadow(false);
        placer(fenetre, zone);
        Ok(())
    }

    fn placer(&self, fenetre: &dyn Fenetre, zone: Zone) -> Resultat<()> {
        placer(fenetre_mac(fenetre)?.0, zone);
        Ok(())
    }

    fn cacher(&self, _: &dyn Fenetre) -> Resultat<bool> {
        Ok(false)
    }
}

fn fenetre_mac(fenetre: &dyn Fenetre) -> Resultat<(Retained<NSWindow>, MainThreadMarker)> {
    let fil = MainThreadMarker::new().ok_or(ErreurMedia::Introuvable)?;
    let poignee = fenetre.window_handle().map_err(|e| ErreurMedia::Systeme(e.to_string()))?;
    let RawWindowHandle::AppKit(poignee) = poignee.as_raw() else {
        return Err(ErreurMedia::Introuvable);
    };
    // SAFETY: la vue est celle de la fenêtre prêtée, vivante pendant l'appel, sur le fil principal.
    let vue: &NSView = unsafe { poignee.ns_view.cast().as_ref() };
    Ok((vue.window().ok_or(ErreurMedia::Introuvable)?, fil))
}

/// Au tour suivant de la boucle : GPUI n'entend pas un changement de taille fait pendant qu'il
/// travaille.
fn placer(fenetre: Retained<NSWindow>, z: Zone) {
    struct SurLePrincipal(Retained<NSWindow>);
    // SAFETY: seulement transportée, puis lue et lâchée sur le fil principal.
    unsafe impl Send for SurLePrincipal {}
    let fenetre = SurLePrincipal(fenetre);
    DispatchQueue::main().exec_async(move || {
        let entiere = fenetre;
        let Some(fil) = MainThreadMarker::new() else { return };
        // AppKit compte depuis le bas du premier écran.
        let Some(premier) = NSScreen::screens(fil).firstObject() else { return };
        let bas = premier.frame().size.height - f64::from(z.y + z.hauteur);
        let cadre = CGRect::new(
            CGPoint::new(f64::from(z.x), bas),
            CGSize::new(f64::from(z.largeur), f64::from(z.hauteur)),
        );
        entiere.0.setFrame_display(cadre, true);
        // Montre sans activer.
        entiere.0.orderFrontRegardless();
    });
}

fn tourner(mut recepteur: RecepteurDevant, signaux: &mpsc::Receiver<Signal>) {
    let (mut pid, mut surveille) = (0, None);
    let mut dit: Option<Option<Devant>> = None;
    loop {
        // Une application passe devant avant d'avoir sa première fenêtre, et rien ne signale celle-ci.
        let attend = pid != 0 && (surveille == Some(pid as u32) || dit == Some(None));
        let signal = match attend {
            true => signaux.recv_timeout(RELECTURE),
            false => signaux.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match signal {
            Ok(Signal::Devant(nouveau)) => pid = nouveau,
            Ok(Signal::Surveiller(nouveau)) => surveille = nouveau,
            Err(RecvTimeoutError::Timeout) => {}
            Ok(Signal::Arret) | Err(RecvTimeoutError::Disconnected) => return,
        }
        let vu = lire(pid);
        if dit != Some(vu) {
            dit = Some(vu);
            recepteur(vu);
        }
    }
}

/// La plus haute fenêtre ordinaire de ce programme, limitée à son écran.
fn lire(pid: i32) -> Option<Devant> {
    let options =
        CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let liste = CGWindowListCopyWindowInfo(options, 0)?;
    // SAFETY: le système documente une liste de dictionnaires dont les clés sont des textes.
    let liste = unsafe {
        CFRetained::cast_unchecked::<objc2_core_foundation::CFArray<CFDictionary<CFString, CFType>>>(
            liste,
        )
    };
    let cadre = liste.iter().find_map(|f| {
        let nombre = |cle: &CFString| {
            f.get(cle).and_then(|v| v.downcast::<CFNumber>().ok()).and_then(|n| n.as_i32())
        };
        // SAFETY: des constantes du système.
        let (qui, couche, place) = unsafe { (kCGWindowOwnerPID, kCGWindowLayer, kCGWindowBounds) };
        if nombre(qui) != Some(pid) || nombre(couche) != Some(0) {
            return None;
        }
        let place = f.get(place)?.downcast::<CFDictionary>().ok()?;
        let mut cadre = CGRect::default();
        // SAFETY: la sortie est locale.
        unsafe { CGRectMakeWithDictionaryRepresentation(Some(&place), &mut cadre) }.then_some(cadre)
    })?;
    let (mut ecran, mut combien) = (0, 0);
    // SAFETY: une seule place, annoncée comme telle ; les sorties sont locales.
    unsafe { CGGetDisplaysWithRect(cadre, 1, &mut ecran, &mut combien) };
    if combien == 0 {
        return None;
    }
    let e = CGDisplayBounds(ecran);
    let (x, y) = (cadre.origin.x.max(e.origin.x), cadre.origin.y.max(e.origin.y));
    let droite = (cadre.origin.x + cadre.size.width).min(e.origin.x + e.size.width);
    let bas = (cadre.origin.y + cadre.size.height).min(e.origin.y + e.size.height);
    let zone =
        Zone { x: x as i32, y: y as i32, largeur: (droite - x) as i32, hauteur: (bas - y) as i32 };
    let visible = zone.largeur > 0 && zone.hauteur > 0;
    // Tout est en points : l'échelle de l'écran est déjà comptée.
    visible.then_some(Devant { pid: pid as u32, zone, echelle: 1. })
}
