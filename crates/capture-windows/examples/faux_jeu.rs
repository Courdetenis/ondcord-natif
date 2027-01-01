//! Joue le rôle d'un jeu, pour essayer la surcouche : une fenêtre, ou un plein écran sans bordure, qui
//! dessine sans limite d'images et note tout ce qu'elle reçoit.
//!
//! usage : faux_jeu [--plein] [--ecran 1] [--duree 20] [--charge 20] [--robot]
//!
//! `--robot` clique, tourne la molette et tape dans les six emplacements de la surcouche, puis compare
//! avec ce que la fenêtre a reçu. Il n'envoie rien si une autre fenêtre le recevrait.
#![allow(unsafe_code)]
// Un programme d'essai, jamais livré.
#![allow(clippy::undocumented_unsafe_blocks)]

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    jeu::lancer()
}

#[cfg(windows)]
mod jeu {
    use anyhow::{Context, Result};
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
        },
        thread::sleep,
        time::{Duration, Instant},
    };
    use windows::{
        Win32::{
            Foundation::{HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
            Graphics::{
                Direct3D::D3D_DRIVER_TYPE_HARDWARE,
                Direct3D11::*,
                Dxgi::{Common::*, *},
                Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO},
            },
            System::LibraryLoader::GetModuleHandleW,
            UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
        },
        core::{BOOL, Interface, w},
    };

    /// Ce que la fenêtre a reçu, dans l'ordre de [`NOMS`].
    static RECUS: [AtomicU32; 9] = [const { AtomicU32::new(0) }; 9];
    const NOMS: [&str; 9] = [
        "clics gauches",
        "clics droits",
        "molette",
        "touches",
        "mouvements",
        "focus pris",
        "focus perdus",
        "réductions",
        "relâchements",
    ];

    extern "system" fn recevoir(f: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        let rang = match message {
            WM_LBUTTONDOWN => Some(0),
            WM_RBUTTONDOWN => Some(1),
            WM_MOUSEWHEEL => Some(2),
            WM_KEYDOWN if w.0 == VK_ESCAPE.0 as usize => {
                unsafe { PostQuitMessage(0) };
                None
            }
            WM_KEYDOWN => Some(3),
            WM_MOUSEMOVE => Some(4),
            WM_SETFOCUS => Some(5),
            WM_KILLFOCUS => Some(6),
            WM_SIZE if w.0 == SIZE_MINIMIZED as usize => Some(7),
            WM_LBUTTONUP | WM_RBUTTONUP => Some(8),
            WM_CLOSE => {
                unsafe { PostQuitMessage(0) };
                return LRESULT(0);
            }
            _ => None,
        };
        if let Some(rang) = rang {
            RECUS[rang].fetch_add(1, SeqCst);
        }
        unsafe { DefWindowProcW(f, message, w, l) }
    }

    extern "system" fn noter_ecran(e: HMONITOR, _: HDC, _: *mut RECT, sortie: LPARAM) -> BOOL {
        unsafe { (*(sortie.0 as *mut Vec<HMONITOR>)).push(e) };
        true.into()
    }

    fn ecran(rang: usize) -> Result<RECT> {
        let mut ecrans: Vec<HMONITOR> = Vec::new();
        let mut infos =
            MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe {
            let sortie = LPARAM((&raw mut ecrans) as isize);
            EnumDisplayMonitors(None, None, Some(noter_ecran), sortie).ok()?;
            GetMonitorInfoW(*ecrans.get(rang).context("écran absent")?, &mut infos).ok()?;
        }
        Ok(infos.rcMonitor)
    }

    /// La même heure que `surcouche/banc.rs`, en millisecondes.
    fn heure() -> u128 {
        let depuis = std::time::UNIX_EPOCH.elapsed();
        depuis.map_or(0, |d| d.as_millis())
    }

    /// La sorte de fenêtre qui recevrait les clics à la place du jeu.
    fn sorte(f: HWND) -> String {
        let mut nom = [0u16; 64];
        let long = unsafe { GetClassNameW(f, &mut nom) } as usize;
        String::from_utf16_lossy(&nom[..long])
    }

    fn option(nom: &str) -> Option<f64> {
        let mut mots = std::env::args().skip_while(|m| m != nom).skip(1);
        mots.next()?.parse().ok()
    }

    pub fn lancer() -> Result<()> {
        let demande = |nom: &str| std::env::args().any(|m| m == nom);
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)? };
        let e = ecran(option("--ecran").unwrap_or(0.) as usize)?;
        let (large, haut) = (e.right - e.left, e.bottom - e.top);
        let (style, place) = if demande("--plein") {
            (WS_POPUP, [e.left, e.top, large, haut])
        } else {
            (WS_OVERLAPPEDWINDOW, [e.left + 200, e.top + 120, large / 2, haut / 2])
        };
        let fenetre = unsafe {
            let programme = GetModuleHandleW(None)?;
            let classe = WNDCLASSW {
                lpfnWndProc: Some(recevoir),
                hInstance: programme.into(),
                lpszClassName: w!("FauxJeu"),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            RegisterClassW(&classe);
            let [x, y, l, h] = place;
            let (rien, nom) = (WINDOW_EX_STYLE(0), w!("Faux jeu"));
            let programme = Some(programme.into());
            CreateWindowExW(
                rien,
                w!("FauxJeu"),
                nom,
                style,
                x,
                y,
                l,
                h,
                None,
                None,
                programme,
                None,
            )?
        };
        let mut rendu = Rendu::nouveau(fenetre, option("--charge").unwrap_or(20.) as u32)?;
        unsafe {
            _ = ShowWindow(fenetre, SW_SHOW);
            // Windows ne laisse passer devant que le programme qui vient de recevoir une touche.
            envoyer(&[touche(VK_MENU, false), touche(VK_MENU, true)]);
            _ = SetForegroundWindow(fenetre);
        }
        println!("{} devant", heure());
        let fini = Arc::new(AtomicBool::new(false));
        let robot = demande("--robot").then(|| {
            let (fini, poignee) = (fini.clone(), fenetre.0 as usize);
            std::thread::spawn(move || {
                sleep(Duration::from_secs(4));
                robot(HWND(poignee as *mut _));
                fini.store(true, SeqCst);
            })
        });
        let duree = option("--duree").map(Duration::from_secs_f64);
        // Les deux premières secondes servent à s'installer.
        let (debut, mut avant) = (Instant::now(), Instant::now());
        let mut images: Vec<f32> = Vec::new();
        let mut message = MSG::default();
        'jeu: loop {
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                if message.message == WM_QUIT {
                    break 'jeu;
                }
                unsafe { DispatchMessageW(&message) };
            }
            rendu.image(debut.elapsed().as_secs_f32())?;
            let maintenant = Instant::now();
            if debut.elapsed().as_secs() >= 2 {
                images.push((maintenant - avant).as_secs_f32());
            }
            avant = maintenant;
            if fini.load(SeqCst) || duree.is_some_and(|d| debut.elapsed() >= d) {
                break;
            }
        }
        println!("{} fermé", heure());
        for (nom, recus) in NOMS.iter().zip(&RECUS) {
            println!("{nom} : {}", recus.load(SeqCst));
        }
        if !images.is_empty() {
            let moyenne = images.len() as f32 / images.iter().sum::<f32>();
            images.sort_by(|a, b| b.total_cmp(a));
            let lentes = &images[..images.len().div_ceil(100)];
            let pire = lentes.len() as f32 / lentes.iter().sum::<f32>();
            println!("images par seconde : {moyenne:.1}, 1 % les plus lentes : {pire:.1}");
        }
        if let Some(robot) = robot {
            let _ = robot.join();
        }
        Ok(())
    }

    struct Rendu {
        contexte: ID3D11DeviceContext,
        chaine: IDXGISwapChain1,
        vue: ID3D11RenderTargetView,
        textures: [ID3D11Texture2D; 2],
        charge: u32,
    }

    impl Rendu {
        /// `charge` : copies d'une grande image par image dessinée, pour occuper la carte graphique.
        fn nouveau(fenetre: HWND, charge: u32) -> Result<Self> {
            unsafe {
                let (mut carte, mut contexte) = (None, None);
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_FLAG(0),
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut carte),
                    None,
                    Some(&mut contexte),
                )?;
                let carte = carte.context("carte graphique")?;
                let usine: IDXGIFactory2 = CreateDXGIFactory1()?;
                let forme = DXGI_SAMPLE_DESC { Count: 1, Quality: 0 };
                let chaine = usine.CreateSwapChainForHwnd(
                    &carte,
                    fenetre,
                    &DXGI_SWAP_CHAIN_DESC1 {
                        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        SampleDesc: forme,
                        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                        BufferCount: 3,
                        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                        Flags: DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0 as u32,
                        ..Default::default()
                    },
                    None,
                    None,
                )?;
                let (fond, mut vue): (ID3D11Texture2D, _) = (chaine.GetBuffer(0)?, None);
                carte.CreateRenderTargetView(&fond, None, Some(&mut vue))?;
                let description = D3D11_TEXTURE2D_DESC {
                    Width: 2560,
                    Height: 1440,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: forme,
                    BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                    ..Default::default()
                };
                let texture = || -> Result<_> {
                    let mut t = None;
                    carte.CreateTexture2D(&description, None, Some(&mut t))?;
                    t.context("texture")
                };
                Ok(Self {
                    contexte: contexte.context("carte graphique")?,
                    chaine,
                    vue: vue.context("vue")?,
                    textures: [texture()?, texture()?],
                    charge,
                })
            }
        }

        fn image(&mut self, t: f32) -> Result<()> {
            let [a, b] = &self.textures;
            unsafe {
                for _ in 0..self.charge {
                    self.contexte.CopyResource(&a.cast::<ID3D11Resource>()?, b);
                }
                let couleur = [0.10 + 0.05 * t.sin(), 0.32, 0.20 + 0.05 * t.cos(), 1.];
                self.contexte.ClearRenderTargetView(&self.vue, &couleur);
                self.chaine.Present(0, DXGI_PRESENT_ALLOW_TEARING).ok()?;
            }
            Ok(())
        }
    }

    fn touche(code: VIRTUAL_KEY, relachee: bool) -> INPUT {
        let drapeau = if relachee { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
        let ki = KEYBDINPUT { wVk: code, dwFlags: drapeau, ..Default::default() };
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
    }

    fn souris(quoi: MOUSE_EVENT_FLAGS, crans: u32) -> INPUT {
        let mi = MOUSEINPUT { dwFlags: quoi, mouseData: crans, ..Default::default() };
        INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }
    }

    fn envoyer(entrees: &[INPUT]) {
        unsafe { SendInput(entrees, size_of::<INPUT>() as i32) };
    }

    /// Une fenêtre d'OndCord est-elle posée au-dessus du jeu, à cet endroit ?
    fn sous_la_surcouche(jeu: HWND, p: POINT) -> bool {
        let mut suivante = unsafe { GetTopWindow(None) };
        while let Ok(f) = suivante {
            if f == jeu {
                return false;
            }
            let (mut r, mut titre) = (RECT::default(), [0u16; 64]);
            let long = unsafe {
                _ = GetWindowRect(f, &mut r);
                GetWindowTextW(f, &mut titre) as usize
            };
            let dedans = (r.left..r.right).contains(&p.x) && (r.top..r.bottom).contains(&p.y);
            let nom = String::from_utf16_lossy(&titre[..long]);
            if dedans && unsafe { IsWindowVisible(f) }.as_bool() && nom.contains("en jeu") {
                return true;
            }
            suivante = unsafe { GetWindow(f, GW_HWNDNEXT) };
        }
        false
    }

    fn robot(jeu: HWND) {
        let mut r = RECT::default();
        let mut depart = POINT::default();
        unsafe {
            _ = GetClientRect(jeu, &mut r);
            _ = GetCursorPos(&mut depart);
        }
        let (mut envoyes, mut couverts, mut refuses) = (0, 0, 0);
        let (l, h) = (r.right, r.bottom);
        let points = [30, 60, 100]
            .into_iter()
            .flat_map(|d| [40, h / 2, h - 40].into_iter().flat_map(move |y| [(d, y), (l - d, y)]));
        for (x, y) in points {
            let mut p = POINT { x, y };
            let libre = unsafe {
                _ = windows::Win32::Graphics::Gdi::ClientToScreen(jeu, &mut p);
                WindowFromPoint(p) == jeu && GetForegroundWindow() == jeu
            };
            couverts += u32::from(sous_la_surcouche(jeu, p));
            if !libre {
                let (dessous, devant) = unsafe { (WindowFromPoint(p), GetForegroundWindow()) };
                println!("gêné par {} ; devant : {}", sorte(dessous), sorte(devant));
                refuses += 1;
                continue;
            }
            unsafe { _ = SetCursorPos(p.x, p.y) };
            envoyer(&[
                souris(MOUSEEVENTF_LEFTDOWN, 0),
                souris(MOUSEEVENTF_LEFTUP, 0),
                souris(MOUSEEVENTF_RIGHTDOWN, 0),
                souris(MOUSEEVENTF_RIGHTUP, 0),
                souris(MOUSEEVENTF_WHEEL, 120),
                touche(VK_F13, false),
                touche(VK_F13, true),
            ]);
            envoyes += 1;
            sleep(Duration::from_millis(60));
        }
        unsafe { _ = SetCursorPos(depart.x, depart.y) };
        sleep(Duration::from_millis(300));
        println!("robot : {envoyes} points, dont {couverts} sous la surcouche, {refuses} refusés");
        for (rang, nom) in NOMS.iter().enumerate().take(4) {
            let recus = RECUS[rang].load(SeqCst);
            println!("  {nom} : {recus} reçus sur {envoyes} envoyés");
        }
    }
}
