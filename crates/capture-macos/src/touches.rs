//! Touches globales par une écoute passive du clavier : le jeu devant les reçoit aussi.

use crate::systeme::Passe;
use dispatch2::DispatchQueue;
use media_api::{
    ErreurMedia, EtatTouche, Raccourci, RaccourcisGlobaux, RecepteurTouches, Resultat,
};
use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, kCFRunLoopCommonModes};
use objc2_core_graphics::*;
use objc2_foundation::NSThread;
use std::{
    ffi::c_void,
    ptr::NonNull,
    sync::mpsc,
    thread::{self, JoinHandle},
};

/// Les modificateurs n'ont pas de code propre ici : gauche et droite comptent pareil.
const CTRL: u16 = 0x100;
const OPTION: u16 = 0x101;
const MAJ: u16 = 0x102;
const CMD: u16 = 0x103;

const MODIFICATEURS: [(u16, CGEventFlags); 4] = [
    (CTRL, CGEventFlags::MaskControl),
    (OPTION, CGEventFlags::MaskAlternate),
    (MAJ, CGEventFlags::MaskShift),
    (CMD, CGEventFlags::MaskCommand),
];

/// Rangée du haut puis pavé numérique, de 0 à 9. Sur un clavier français, « 1 » s'écrit avec Maj : la
/// touche reste celle du 1.
const CHIFFRES: [[u16; 2]; 10] = [
    [29, 82],
    [18, 83],
    [19, 84],
    [20, 85],
    [21, 86],
    [23, 87],
    [22, 88],
    [26, 89],
    [28, 91],
    [25, 92],
];

const FONCTIONS: [u16; 20] =
    [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90];

fn modificateur(nom: &str) -> Option<u16> {
    Some(match nom {
        "ctrl" | "control" => CTRL,
        "alt" => OPTION,
        "shift" => MAJ,
        "cmd" | "super" | "win" | "platform" | "secondary" => CMD,
        _ => return None,
    })
}

fn nommee(nom: &str) -> Option<u16> {
    if let Some(n) = nom.strip_prefix('f').and_then(|n| n.parse::<usize>().ok()) {
        return FONCTIONS.get(n.checked_sub(1)?).copied();
    }
    Some(match nom {
        "space" => 49,
        "backspace" => 51,
        "enter" => 36,
        "tab" => 48,
        "up" => 126,
        "down" => 125,
        "left" => 123,
        "right" => 124,
        "home" => 115,
        "end" => 119,
        "pageup" => 116,
        "pagedown" => 121,
        "escape" => 53,
        "insert" => 114,
        "delete" => 117,
        _ => return modificateur(nom),
    })
}

/// Ce que chaque touche écrit, seule puis avec Maj.
type Disposition = Vec<(u16, [String; 2])>;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut c_void;
    fn TISGetInputSourceProperty(source: *mut c_void, cle: *const c_void) -> *const c_void;
    fn LMGetKbdType() -> u8;
    fn CFDataGetBytePtr(donnees: *const c_void) -> *const u8;
    fn CFRelease(objet: *const c_void);
    fn UCKeyTranslate(
        disposition: *const c_void,
        code: u16,
        action: u16,
        modificateurs: u32,
        clavier: u32,
        options: u32,
        morte: *mut u32,
        place: usize,
        taille: *mut usize,
        texte: *mut u16,
    ) -> i32;
}

fn disposition() -> Disposition {
    let mut rendue = Vec::new();
    let mut lire = || {
        // SAFETY: appelé sur le fil principal, comme Carbon l'exige. La source est rendue à la fin et
        // garde ses données jusque-là ; chaque texte est borné par `place`.
        unsafe {
            let source = TISCopyCurrentKeyboardLayoutInputSource();
            if source.is_null() {
                return;
            }
            let donnees = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
            if !donnees.is_null() {
                let touches = CFDataGetBytePtr(donnees).cast();
                let texte = |code: u16, maj: u32| {
                    let (mut morte, mut taille, mut lettres) = (0, 0, [0u16; 4]);
                    // Option 1 : une touche morte donne son signe tout de suite.
                    UCKeyTranslate(
                        touches,
                        code,
                        0,
                        maj,
                        LMGetKbdType().into(),
                        1,
                        &mut morte,
                        4,
                        &mut taille,
                        lettres.as_mut_ptr(),
                    );
                    String::from_utf16_lossy(&lettres[..taille.min(4)]).to_lowercase()
                };
                // 2 : Maj, au format de `UCKeyTranslate`.
                rendue = (0..128).map(|code| (code, [texte(code, 0), texte(code, 2)])).collect();
            }
            CFRelease(source);
        }
    };
    if NSThread::isMainThread_class() {
        lire();
    } else {
        let lire = Passe(&mut lire);
        DispatchQueue::main().exec_sync(|| (lire.0)());
    }
    rendue
}

/// Modificateurs et touches possibles d'un raccourci écrit comme GPUI : `ctrl-alt-v`, `f8`, `alt-1`.
fn analyser(texte: &str, disposition: &Disposition) -> Option<(Vec<u16>, Vec<u16>)> {
    let (avant, touche) = match texte.strip_suffix('-') {
        Some(avant) => (avant.strip_suffix('-').unwrap_or(avant), "-"),
        None => texte.rsplit_once('-').unwrap_or(("", texte)),
    };
    let mut modificateurs = avant
        .split('-')
        .filter(|m| !m.is_empty())
        .map(|m| modificateur(&m.to_ascii_lowercase()))
        .collect::<Option<Vec<_>>>()?;
    let minuscule = touche.to_lowercase();
    if touche.chars().count() > 1 {
        return Some((modificateurs, vec![nommee(&minuscule)?]));
    }
    let portent = |rang: usize| -> Vec<u16> {
        disposition.iter().filter(|(_, t)| t[rang] == minuscule).map(|(code, _)| *code).collect()
    };
    let chiffre = minuscule.parse::<usize>().ok().map(|n| CHIFFRES[n].to_vec());
    let mut codes = chiffre.unwrap_or_else(|| portent(0));
    let mut maj = touche.chars().any(char::is_uppercase);
    if codes.is_empty() {
        // Caractère du haut d'une touche, comme « ? ».
        (codes, maj) = (portent(1), true);
    }
    if maj && !modificateurs.contains(&MAJ) {
        modificateurs.push(MAJ);
    }
    (!codes.is_empty()).then_some((modificateurs, codes))
}

struct Combinaison {
    id: String,
    /// Une seule suffit : le 1 de la rangée du haut ou celui du pavé numérique.
    touches: Vec<u16>,
    modificateurs: Vec<u16>,
    active: bool,
}

/// Les raccourcis demandés, et leurs touches tenues.
struct Clavier {
    combinaisons: Vec<Combinaison>,
    tenues: Vec<u16>,
}

impl Clavier {
    fn nouveau(raccourcis: &[Raccourci], disposition: &Disposition) -> Resultat<Self> {
        let combinaisons = raccourcis
            .iter()
            .map(|r| {
                let (modificateurs, touches) =
                    analyser(&r.touches, disposition).ok_or_else(|| {
                        ErreurMedia::NonPrisEnCharge(format!("raccourci « {} »", r.touches))
                    })?;
                Ok(Combinaison { id: r.id.clone(), touches, modificateurs, active: false })
            })
            .collect::<Resultat<_>>()?;
        Ok(Self { combinaisons, tenues: Vec::new() })
    }

    fn changer(&mut self, code: u16, appuyee: bool, recepteur: &mut RecepteurTouches) {
        // Seules les touches choisies sont suivies, et une touche tenue se répète.
        let suivie = |c: &Combinaison| c.touches.contains(&code) || c.modificateurs.contains(&code);
        if self.tenues.contains(&code) == appuyee || !self.combinaisons.iter().any(suivie) {
            return;
        }
        if appuyee {
            self.tenues.push(code);
        } else {
            self.tenues.retain(|t| *t != code);
        }
        let complete = |c: &Combinaison| {
            c.touches.iter().any(|t| self.tenues.contains(t))
                && c.modificateurs.iter().all(|m| self.tenues.contains(m))
        };
        // Un modificateur en trop ne gêne pas : dans un jeu, Maj est souvent tenue en parlant. Mais
        // Alt+1 passe devant 1 si les deux existent.
        let actives: Vec<bool> = self
            .combinaisons
            .iter()
            .map(|c| {
                complete(c)
                    && !self.combinaisons.iter().any(|autre| {
                        autre.touches == c.touches
                            && autre.modificateurs.len() > c.modificateurs.len()
                            && complete(autre)
                    })
            })
            .collect();
        for etat in [EtatTouche::Relachee, EtatTouche::Appuyee] {
            for (c, &active) in self.combinaisons.iter_mut().zip(&actives) {
                if c.active != active && active == (etat == EtatTouche::Appuyee) {
                    c.active = active;
                    recepteur(&c.id, etat);
                }
            }
        }
    }

    fn tout_relacher(&mut self, recepteur: &mut RecepteurTouches) {
        for code in self.tenues.clone() {
            self.changer(code, false, recepteur);
        }
    }
}

/// Ce que reçoit l'écoute, sur son propre fil.
struct Ecoute {
    clavier: Clavier,
    recepteur: RecepteurTouches,
    port: Option<CFRetained<CFMachPort>>,
}

unsafe extern "C-unwind" fn recevoir(
    _: CGEventTapProxy,
    genre: CGEventType,
    evenement: NonNull<CGEvent>,
    ecoute: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: `ecoute` vit sur la pile de `tourner` tant que sa boucle tourne, et seul ce fil y touche.
    let (ecoute, touche) = unsafe { (&mut *ecoute.cast::<Ecoute>(), evenement.as_ref()) };
    let Ecoute { clavier, recepteur, port } = ecoute;
    match genre {
        CGEventType::KeyDown | CGEventType::KeyUp => {
            let code =
                CGEvent::integer_value_field(Some(touche), CGEventField::KeyboardEventKeycode);
            clavier.changer(code as u16, genre == CGEventType::KeyDown, recepteur);
        }
        CGEventType::FlagsChanged => {
            let tenus = CGEvent::flags(Some(touche));
            for (code, masque) in MODIFICATEURS {
                clavier.changer(code, tenus.contains(masque), recepteur);
            }
        }
        // macOS coupe une écoute trop lente : un relâchement a pu se perdre.
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput => {
            clavier.tout_relacher(recepteur);
            if let Some(port) = port {
                CGEvent::tap_enable(port, true);
            }
        }
        _ => {}
    }
    evenement.as_ptr()
}

type Pret = mpsc::Sender<Resultat<Passe<CFRetained<CFRunLoop>>>>;

fn tourner(clavier: Clavier, recepteur: RecepteurTouches, pret: &Pret) {
    let mut ecoute = Ecoute { clavier, recepteur, port: None };
    let genres = [CGEventType::KeyDown, CGEventType::KeyUp, CGEventType::FlagsChanged];
    let masque = genres.iter().fold(0, |m, genre| m | 1u64 << genre.0);
    let adresse = &raw mut ecoute;
    // SAFETY: `ecoute` ne bouge plus et vit jusqu'à la fin de la boucle ; `recevoir` ne tourne que sur
    // ce fil.
    let port = unsafe {
        CGEvent::tap_create(
            CGEventTapLocation::SessionEventTap,
            CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::ListenOnly,
            masque,
            Some(recevoir),
            adresse.cast(),
        )
    };
    let boucle = port.as_ref().and_then(|port| {
        Some((CFMachPort::new_run_loop_source(None, Some(port), 0)?, CFRunLoop::current()?))
    });
    let Some((source, boucle)) = boucle else {
        let _ = pret.send(Err(ErreurMedia::NonPrisEnCharge(ACCORD.into())));
        return;
    };
    // SAFETY: avant la boucle, personne d'autre ne lit `ecoute` ; constante du système.
    unsafe {
        (*adresse).port = port.clone();
        boucle.add_source(Some(&source), kCFRunLoopCommonModes);
    }
    if pret.send(Ok(Passe(boucle))).is_ok() {
        CFRunLoop::run();
    }
    if let Some(port) = &port {
        CGEvent::tap_enable(port, false);
        port.invalidate();
    }
    ecoute.clavier.tout_relacher(&mut ecoute.recepteur);
}

const ACCORD: &str = "autorise OndCord dans Réglages Système, Confidentialité et sécurité, \
                      Surveillance de l'entrée, puis rouvre-le";

#[derive(Default)]
pub struct Raccourcis(Option<(Passe<CFRetained<CFRunLoop>>, JoinHandle<()>)>);

impl Raccourcis {
    fn arreter(&mut self) {
        if let Some((boucle, fil)) = self.0.take() {
            // Un arrêt demandé juste avant `run` serait perdu : on le redit jusqu'à la fin du fil.
            while !fil.is_finished() {
                boucle.0.stop();
                thread::sleep(std::time::Duration::from_millis(2));
            }
            let _ = fil.join();
        }
    }
}

impl RaccourcisGlobaux for Raccourcis {
    fn enregistrer(
        &mut self,
        raccourcis: Vec<Raccourci>,
        recepteur: RecepteurTouches,
    ) -> Resultat<()> {
        self.arreter();
        if raccourcis.is_empty() {
            return Ok(());
        }
        // La seconde affiche la question du système, une seule fois.
        if !CGPreflightListenEventAccess() && !CGRequestListenEventAccess() {
            return Err(ErreurMedia::NonPrisEnCharge(ACCORD.into()));
        }
        let clavier = Clavier::nouveau(&raccourcis, &disposition())?;
        let (pret, reponse) = mpsc::channel();
        let fil = thread::Builder::new()
            .name("ondcord-touches".into())
            .spawn(move || tourner(clavier, recepteur, &pret))
            .map_err(|e| ErreurMedia::Systeme(e.to_string()))?;
        let muet = || ErreurMedia::Systeme("l'écoute du clavier ne démarre pas".into());
        self.0 = Some((reponse.recv().map_err(|_| muet())??, fil));
        Ok(())
    }
}

impl Drop for Raccourcis {
    fn drop(&mut self) {
        self.arreter();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use EtatTouche::{Appuyee, Relachee};
    use std::sync::{Arc, Mutex};

    /// Quelques touches d'un clavier français.
    fn azerty() -> Disposition {
        [(46, ",", "?"), (41, "m", "m"), (18, "&", "1"), (19, "é", "2"), (24, "-", "_")]
            .map(|(code, bas, haut)| (code, [bas.into(), haut.into()]))
            .into()
    }

    #[test]
    fn raccourcis_lus_sur_un_clavier_francais() {
        let lu = |texte| analyser(texte, &azerty());
        assert_eq!(lu("ctrl-shift-m"), Some((vec![CTRL, MAJ], vec![41])));
        assert_eq!(lu("f8"), Some((vec![], vec![100])));
        assert_eq!(lu("alt-1"), Some((vec![OPTION], vec![18, 83])));
        assert_eq!(lu("alt-é"), Some((vec![OPTION], vec![19])));
        assert_eq!(lu("alt--"), Some((vec![OPTION], vec![24])));
        assert_eq!(lu("?"), Some((vec![MAJ], vec![46])));
        assert_eq!(lu("shift"), Some((vec![], vec![MAJ])));
        assert_eq!((lu("ø"), lu("f99"), lu("hyper-a")), (None, None, None));
    }

    #[test]
    fn appuis_et_relachements() {
        let voulus = [("parler", "f8"), ("un", "alt-1"), ("seul", "1")].map(|(id, touches)| {
            Raccourci { id: id.into(), description: String::new(), touches: touches.into() }
        });
        let mut clavier = Clavier::nouveau(&voulus, &azerty()).unwrap();
        let recus = Arc::new(Mutex::new(Vec::new()));
        let vers = recus.clone();
        let mut recepteur: RecepteurTouches =
            Box::new(move |id, etat| vers.lock().unwrap().push((id.to_owned(), etat)));
        let mut jouer = |touches: &[(u16, bool)]| {
            for &(code, appuyee) in touches {
                clavier.changer(code, appuyee, &mut recepteur);
            }
            std::mem::take(&mut *recus.lock().unwrap())
        };
        let dit = |id: &str, etat| (id.to_owned(), etat);
        // Maj tenue en plus, touche qui se répète, touche inconnue.
        let parler = jouer(&[(MAJ, true), (100, true), (100, true), (12, true), (100, false)]);
        assert_eq!(parler, [dit("parler", Appuyee), dit("parler", Relachee)]);
        let un = jouer(&[(OPTION, true), (18, true), (18, false), (OPTION, false)]);
        assert_eq!(un, [dit("un", Appuyee), dit("un", Relachee)]);
        assert_eq!(jouer(&[(83, true)]), [dit("seul", Appuyee)]);
    }
}
