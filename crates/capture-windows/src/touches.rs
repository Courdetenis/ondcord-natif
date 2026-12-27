//! Raccourcis globaux par Raw Input : appui et relâchement, même derrière un jeu.
//!
//! Windows ne sait donner que tout le clavier. Une touche qui n'appartient à aucun raccourci est
//! oubliée dès sa lecture : ni gardée, ni comptée, ni journalisée.

use crate::systeme::erreur;
use anyhow::{Context, Result};
use media_api::{
    ErreurMedia, EtatTouche, Raccourci, RaccourcisGlobaux, RecepteurTouches, Resultat,
};
use std::{
    sync::mpsc,
    thread::{self, JoinHandle},
};
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WAIT_TIMEOUT, WPARAM},
        System::Threading::{GetCurrentThreadId, INFINITE},
        UI::{
            Input::{
                GetRawInputData, HRAWINPUT,
                KeyboardAndMouse::{
                    GetAsyncKeyState, MAPVK_VK_TO_CHAR, MapVirtualKeyW, VK_APPS, VK_BACK,
                    VK_BROWSER_BACK, VK_BROWSER_FORWARD, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END,
                    VK_ESCAPE, VK_F1, VK_HOME, VK_INSERT, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT,
                    VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
                    VkKeyScanW,
                },
                RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE,
                RIM_TYPEKEYBOARD, RegisterRawInputDevices,
            },
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, DispatchMessageW, HWND_MESSAGE, MSG,
                MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, PostThreadMessageW,
                QS_ALLINPUT, RI_KEY_BREAK, WINDOW_EX_STYLE, WINDOW_STYLE, WM_INPUT, WM_QUIT,
            },
        },
    },
    core::w,
};

#[derive(Default)]
pub struct Raccourcis(Option<Ecoute>);

struct Ecoute {
    numero: u32,
    fil: Option<JoinHandle<()>>,
}

impl Drop for Ecoute {
    fn drop(&mut self) {
        // SAFETY: le fil a déjà créé sa file de messages, et il est encore là : personne d'autre ne
        // l'arrête.
        let _ = unsafe { PostThreadMessageW(self.numero, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(fil) = self.fil.take() {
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
        let clavier = Clavier::nouveau(&raccourcis)?;
        // Un seul abonnement au clavier par programme : l'ancien part avant le nouveau.
        self.0 = None;
        if !raccourcis.is_empty() {
            self.0 = Some(ecouter(clavier, recepteur).map_err(erreur)?);
        }
        Ok(())
    }
}

fn ecouter(mut clavier: Clavier, mut recepteur: RecepteurTouches) -> Result<Ecoute> {
    let (pret, attente) = mpsc::channel();
    let fil = thread::Builder::new()
        .name("raccourcis".into())
        .spawn(move || match Abonnement::nouveau() {
            Ok(_abonnement) => {
                // SAFETY: sans argument.
                let _ = pret.send(Ok(unsafe { GetCurrentThreadId() }));
                tourner(&mut clavier, &mut recepteur);
                // Un micro ouvert par la touche ne doit pas le rester.
                clavier.tout_relacher(&mut recepteur);
            }
            Err(e) => {
                let _ = pret.send(Err(e));
            }
        })
        .context("fil des raccourcis")?;
    let numero = attente.recv().context("le fil des raccourcis s'est arrêté")??;
    Ok(Ecoute { numero, fil: Some(fil) })
}

fn tourner(clavier: &mut Clavier, recepteur: &mut RecepteurTouches) {
    loop {
        // Un relâchement se perd quand la session se verrouille ou qu'une fenêtre d'administrateur
        // passe devant : tant qu'une touche est tenue, son état réel est vérifié.
        let delai = if clavier.touche_tenue() { 100 } else { INFINITE };
        // SAFETY: attend un message de ce fil, sans descripteur.
        let reveil = unsafe { MsgWaitForMultipleObjects(None, false, delai, QS_ALLINPUT) };
        let mut message = MSG::default();
        // SAFETY: la sortie est locale.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            match message.message {
                WM_QUIT => return,
                WM_INPUT => {
                    if let Some((code, appuyee)) = lire(HRAWINPUT(message.lParam.0 as *mut _)) {
                        clavier.changer(code, appuyee, recepteur);
                    }
                }
                _ => {}
            }
            // SAFETY: message reçu de PeekMessageW. DefWindowProc libère la donnée brute.
            unsafe { DispatchMessageW(&message) };
        }
        // Seulement après un silence : juste après un appui, Windows ne le connaît pas encore.
        if reveil == WAIT_TIMEOUT {
            for code in clavier.tenues() {
                if !enfoncee(code) {
                    clavier.changer(code, false, recepteur);
                }
            }
        }
    }
}

/// État réel d'une touche. Faux aussi quand Windows refuse de le dire.
fn enfoncee(code: u16) -> bool {
    // SAFETY: sans précondition.
    let tenue = |code: u16| unsafe { GetAsyncKeyState(i32::from(code)) } < 0;
    tenue(code) || code == VK_LWIN.0 && tenue(VK_RWIN.0)
}

/// Page « bureau » et usage « clavier » de la norme HID.
const CLAVIER: RAWINPUTDEVICE = RAWINPUTDEVICE {
    usUsagePage: 1,
    usUsage: 6,
    dwFlags: RIDEV_REMOVE,
    hwndTarget: HWND(std::ptr::null_mut()),
};

/// Fenêtre invisible qui reçoit le clavier, sur le fil qui la crée.
struct Abonnement(HWND);

impl Abonnement {
    fn nouveau() -> Result<Self> {
        // SAFETY: « STATIC » est une classe de Windows ; HWND_MESSAGE en fait une fenêtre de
        // messages, jamais affichée.
        let fenetre = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                w!("raccourcis"),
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
        let abonnement = Self(fenetre);
        // INPUTSINK : reçoit aussi quand OndCord n'est pas devant.
        let clavier = RAWINPUTDEVICE { dwFlags: RIDEV_INPUTSINK, hwndTarget: fenetre, ..CLAVIER };
        // SAFETY: la description est complète et sa taille est passée.
        unsafe { RegisterRawInputDevices(&[clavier], size_of::<RAWINPUTDEVICE>() as u32) }
            .context("RegisterRawInputDevices")?;
        Ok(abonnement)
    }
}

impl Drop for Abonnement {
    fn drop(&mut self) {
        // SAFETY: le retrait veut une fenêtre nulle ; la fenêtre a été créée par ce fil.
        unsafe {
            let _ = RegisterRawInputDevices(&[CLAVIER], size_of::<RAWINPUTDEVICE>() as u32);
            let _ = DestroyWindow(self.0);
        }
    }
}

/// Code de touche virtuelle, et vrai pour un appui.
fn lire(entree: HRAWINPUT) -> Option<(u16, bool)> {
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
    let code = if clavier.VKey == VK_RWIN.0 { VK_LWIN.0 } else { clavier.VKey };
    Some((code, u32::from(clavier.Flags) & RI_KEY_BREAK == 0))
}

struct Combinaison {
    id: String,
    /// Une seule suffit : le 1 de la rangée du haut ou celui du pavé numérique.
    touches: Vec<u16>,
    modificateurs: Vec<u16>,
    active: bool,
}

/// Les raccourcis demandés, et l'état de leurs seules touches.
struct Clavier {
    combinaisons: Vec<Combinaison>,
    suivies: Vec<(u16, bool)>,
}

impl Clavier {
    fn nouveau(raccourcis: &[Raccourci]) -> Resultat<Self> {
        let combinaisons = raccourcis
            .iter()
            .map(|r| {
                let (modificateurs, touches) = analyser(&r.touches).ok_or_else(|| {
                    ErreurMedia::NonPrisEnCharge(format!("raccourci « {} »", r.touches))
                })?;
                Ok(Combinaison { id: r.id.clone(), touches, modificateurs, active: false })
            })
            .collect::<Resultat<Vec<_>>>()?;
        let mut suivies: Vec<_> = combinaisons
            .iter()
            .flat_map(|c| c.touches.iter().chain(&c.modificateurs).map(|&code| (code, false)))
            .collect();
        suivies.sort_unstable();
        suivies.dedup();
        Ok(Self { combinaisons, suivies })
    }

    fn tenues(&self) -> Vec<u16> {
        self.suivies.iter().filter(|(_, tenue)| *tenue).map(|(code, _)| *code).collect()
    }

    fn touche_tenue(&self) -> bool {
        self.suivies.iter().any(|(_, tenue)| *tenue)
    }

    fn changer(&mut self, code: u16, appuyee: bool, recepteur: &mut RecepteurTouches) {
        let Some((_, tenue)) = self.suivies.iter_mut().find(|(suivie, _)| *suivie == code) else {
            return;
        };
        // Une touche tenue se répète.
        if *tenue == appuyee {
            return;
        }
        *tenue = appuyee;

        let tenues = self.tenues();
        let complete = |c: &Combinaison| {
            c.touches.iter().any(|t| tenues.contains(t))
                && c.modificateurs.iter().all(|m| tenues.contains(m))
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
        for code in self.tenues() {
            self.changer(code, false, recepteur);
        }
    }
}

/// Modificateurs et touches possibles d'un raccourci écrit comme GPUI : `ctrl-alt-v`, `f8`, `alt-1`.
///
/// La disposition du clavier est celle du fil qui appelle.
fn analyser(texte: &str) -> Option<(Vec<u16>, Vec<u16>)> {
    let (avant, touche) = match texte.strip_suffix('-') {
        Some(avant) => (avant.strip_suffix('-').unwrap_or(avant), "-"),
        None => texte.rsplit_once('-').unwrap_or(("", texte)),
    };
    let mut modificateurs = avant
        .split('-')
        .filter(|m| !m.is_empty())
        .map(|m| modificateur(&m.to_ascii_lowercase()))
        .collect::<Option<Vec<_>>>()?;
    let (codes, majuscule) = codes(touche)?;
    if majuscule {
        modificateurs.push(VK_SHIFT.0);
    }
    modificateurs.sort_unstable();
    modificateurs.dedup();
    Some((modificateurs, codes))
}

fn modificateur(nom: &str) -> Option<u16> {
    Some(match nom {
        "ctrl" | "control" | "secondary" => VK_CONTROL.0,
        "alt" => VK_MENU.0,
        "shift" => VK_SHIFT.0,
        "win" | "super" | "cmd" | "platform" => VK_LWIN.0,
        _ => return None,
    })
}

/// Touches qui portent ce nom, et vrai s'il faut Maj en plus.
fn codes(touche: &str) -> Option<(Vec<u16>, bool)> {
    let mut lettres = touche.chars();
    let (Some(lettre), None) = (lettres.next(), lettres.next()) else {
        return Some((vec![nommee(&touche.to_ascii_lowercase())?], false));
    };
    let minuscule = lettre.to_ascii_lowercase();
    let codes: Vec<u16> = (1..255)
        .filter(|&code| {
            // SAFETY: sans précondition, un code sans caractère rend zéro.
            let porte = unsafe { MapVirtualKeyW(u32::from(code), MAPVK_VK_TO_CHAR) } & 0xffff;
            // Sur un clavier français, « 1 » s'écrit avec Maj : la touche reste celle du 1.
            minuscule.is_ascii_digit() && u32::from(code) == u32::from(minuscule)
                || char::from_u32(porte).is_some_and(|c| c.to_ascii_lowercase() == minuscule)
        })
        .collect();
    if !codes.is_empty() {
        return Some((codes, lettre.is_ascii_uppercase()));
    }
    // Caractère du haut d'une touche, comme « ? ».
    let lettre = u16::try_from(u32::from(lettre)).ok()?;
    // SAFETY: sans précondition.
    let [code, etat] = unsafe { VkKeyScanW(lettre) }.to_le_bytes();
    // Au-delà de Maj, il faudrait AltGr. 255 : ce clavier n'a pas ce caractère.
    (etat <= 1).then(|| (vec![u16::from(code)], etat == 1))
}

fn nommee(nom: &str) -> Option<u16> {
    if let Some(n) = nom.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        return (1..=24).contains(&n).then(|| VK_F1.0 + n - 1);
    }
    let code = match nom {
        "space" => VK_SPACE,
        "backspace" => VK_BACK,
        "enter" => VK_RETURN,
        "tab" => VK_TAB,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" => VK_PRIOR,
        "pagedown" => VK_NEXT,
        "back" => VK_BROWSER_BACK,
        "forward" => VK_BROWSER_FORWARD,
        "escape" => VK_ESCAPE,
        "insert" => VK_INSERT,
        "delete" => VK_DELETE,
        "menu" => VK_APPS,
        _ => return modificateur(nom),
    };
    Some(code.0)
}

/// Simule des touches, pour vérifier sans l'aide de personne.
#[cfg(test)]
fn simuler(touches: &[(u16, bool)]) -> Result<()> {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let entrees: Vec<INPUT> = touches
        .iter()
        .map(|&(code, appuyee)| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(code),
                    dwFlags: if appuyee { Default::default() } else { KEYEVENTF_KEYUP },
                    ..Default::default()
                },
            },
        })
        .collect();
    // SAFETY: les entrées sont complètes et leur taille est passée.
    if unsafe { SendInput(&entrees, size_of::<INPUT>() as i32) } as usize != entrees.len() {
        anyhow::bail!("SendInput : {}", windows::core::Error::from_thread());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::systeme::machine_jetable;
    use EtatTouche::{Appuyee, Relachee};
    use std::time::Duration;

    const MAJ: u16 = 0x10;
    const CTRL: u16 = 0x11;
    const ALT: u16 = 0x12;

    fn raccourcis(liste: &[(&str, &str)]) -> Vec<Raccourci> {
        liste
            .iter()
            .map(|(id, touches)| Raccourci {
                id: id.to_string(),
                description: String::new(),
                touches: touches.to_string(),
            })
            .collect()
    }

    fn jouer(liste: &[(&str, &str)], touches: &[(u16, bool)]) -> Vec<(String, EtatTouche)> {
        let mut clavier = Clavier::nouveau(&raccourcis(liste)).unwrap();
        let (envoi, recus) = mpsc::channel();
        let mut recepteur: RecepteurTouches =
            Box::new(move |id, etat| envoi.send((id.to_string(), etat)).unwrap());
        for &(code, appuyee) in touches {
            clavier.changer(code, appuyee, &mut recepteur);
        }
        clavier.tout_relacher(&mut recepteur);
        recus.try_iter().collect()
    }

    fn attendus(liste: &[(&str, EtatTouche)]) -> Vec<(String, EtatTouche)> {
        liste.iter().map(|(id, etat)| (id.to_string(), *etat)).collect()
    }

    #[test]
    fn ecriture_de_gpui() {
        assert_eq!(analyser("f8"), Some((vec![], vec![0x77])));
        assert_eq!(analyser("F24"), Some((vec![], vec![0x87])));
        assert_eq!(analyser("ctrl-alt-space"), Some((vec![CTRL, ALT], vec![0x20])));
        assert_eq!(analyser("shift"), Some((vec![], vec![MAJ])));
        assert_eq!(analyser("win-left"), Some((vec![0x5b], vec![0x25])));
        assert_eq!(analyser("alt-v").unwrap().0, [ALT]);
        assert!(analyser("alt-v").unwrap().1.contains(&0x56));
        assert_eq!(analyser("V").unwrap().0, [MAJ]);
        assert!(analyser("alt-1").unwrap().1.contains(&0x31));
        assert_eq!(analyser("ctrl--").unwrap().0, [CTRL]);
        assert_eq!(analyser("-").unwrap().0, []);
        for refuse in ["", "f0", "f25", "alt-truc", "truc-v", "fn-a", "漢"] {
            assert_eq!(analyser(refuse), None, "{refuse}");
        }
        let e = Clavier::nouveau(&raccourcis(&[("parler", "truc")])).err();
        assert_eq!(e, Some(ErreurMedia::NonPrisEnCharge("raccourci « truc »".into())));
    }

    #[test]
    fn appui_repetition_et_relachement() {
        let touches = [(0x77, true), (0x77, true), (0x77, true), (0x77, false), (0x77, false)];
        let recus = jouer(&[("parler", "f8")], &touches);
        assert_eq!(recus, attendus(&[("parler", Appuyee), ("parler", Relachee)]));
        // Un modificateur en trop ne coupe pas la parole.
        let touches = [(0x77, true), (MAJ, true), (MAJ, false), (0x77, false)];
        let recus = jouer(&[("parler", "f8")], &touches);
        assert_eq!(recus, attendus(&[("parler", Appuyee), ("parler", Relachee)]));
    }

    #[test]
    fn combinaison() {
        let liste = [("son", "alt-1"), ("un", "1"), ("parler", "alt")];
        let recus = jouer(&liste, &[(0x31, true), (0x31, false)]);
        assert_eq!(recus, attendus(&[("un", Appuyee), ("un", Relachee)]));
        // Lâcher Alt en premier relâche aussi le raccourci.
        let recus = jouer(&liste[..1], &[(ALT, true), (0x31, true), (ALT, false), (0x31, false)]);
        assert_eq!(recus, attendus(&[("son", Appuyee), ("son", Relachee)]));
        let recus = jouer(&liste[..2], &[(ALT, true), (0x31, true), (0x31, false)]);
        assert_eq!(recus, attendus(&[("son", Appuyee), ("son", Relachee)]));
    }

    #[test]
    fn rien_n_est_garde_des_autres_touches() {
        let mut clavier = Clavier::nouveau(&raccourcis(&[("parler", "ctrl-f8")])).unwrap();
        let mut recepteur: RecepteurTouches = Box::new(|_, _| panic!("aucun raccourci"));
        for code in (0..=255).filter(|c| ![CTRL, 0x77].contains(c)) {
            clavier.changer(code, true, &mut recepteur);
        }
        assert_eq!(clavier.suivies, [(CTRL, false), (0x77, false)]);
        assert!(!clavier.touche_tenue());
    }

    #[test]
    fn arret_touche_tenue() {
        let recus = jouer(&[("parler", "f8")], &[(0x77, true)]);
        assert_eq!(recus, attendus(&[("parler", Appuyee), ("parler", Relachee)]));
    }

    #[test]
    fn clavier_reel() {
        const F24: u16 = 0x87;
        if !machine_jetable("raccourcis globaux") {
            return;
        }
        let (envoi, recus) = mpsc::channel();
        let mut raccourcis_globaux = Raccourcis::default();
        let demande = raccourcis(&[("parler", "f24")]);
        let recepteur: RecepteurTouches =
            Box::new(move |id, etat| envoi.send((id.to_string(), etat)).unwrap());
        raccourcis_globaux.enregistrer(demande, recepteur).unwrap();
        // Une autre fenêtre devant, comme un jeu : Wine ne transmet rien sans fenêtre au premier plan.
        // SAFETY: « STATIC » est une classe de Windows ; la fenêtre disparaît avec ce fil.
        unsafe {
            use windows::Win32::UI::WindowsAndMessaging::{
                SetForegroundWindow, WS_POPUP, WS_VISIBLE,
            };
            let (style, nom) = (WS_POPUP | WS_VISIBLE, w!("STATIC"));
            let sans = WINDOW_EX_STYLE::default();
            if let Ok(f) =
                CreateWindowExW(sans, nom, nom, style, 0, 0, 9, 9, None, None, None, None)
            {
                let _ = SetForegroundWindow(f);
            }
        }
        // F23 n'est pas demandée : elle ne doit pas arriver.
        if let Err(e) = simuler(&[(0x86, true), (0x86, false), (F24, true)]) {
            return eprintln!("SAUTÉ, raccourcis globaux : {e:#}");
        }
        let recu = || recus.recv_timeout(Duration::from_secs(5)).ok();
        if !enfoncee(F24) {
            return eprintln!("SAUTÉ, raccourcis globaux : cette session n'a pas de clavier");
        }
        assert_eq!(recu(), Some(("parler".into(), Appuyee)));
        // Tenue plus longtemps que la vérification.
        thread::sleep(Duration::from_millis(300));
        assert!(recus.try_recv().is_err());
        simuler(&[(F24, false)]).unwrap();
        assert_eq!(recu(), Some(("parler".into(), Relachee)));

        // Remplacé pendant l'appui : l'ancien raccourci est relâché.
        simuler(&[(F24, true)]).unwrap();
        assert_eq!(recu(), Some(("parler".into(), Appuyee)));
        raccourcis_globaux.enregistrer(vec![], Box::new(|_, _| ())).unwrap();
        assert_eq!(recu(), Some(("parler".into(), Relachee)));
        simuler(&[(F24, false)]).unwrap();
    }
}
