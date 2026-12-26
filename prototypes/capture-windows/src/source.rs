//! Sources d'images : Windows Graphics Capture et image synthétique. Tout reste en textures D3D11.

use crate::{
    calcul::Choix,
    gpu::{Ecran, Gpu, texte},
    journal::{Mesures, ajouter, horloge},
    note,
    partage::Message,
};
use anyhow::{Context, Result, bail};
use std::{
    ffi::c_void,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{self, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureAccess,
            GraphicsCaptureAccessKind, GraphicsCaptureItem, GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::{
            Direct3D11::{
                D3D11_BIND_RENDER_TARGET, D3D11_BOX, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
                ID3D11Device, ID3D11DeviceContext1, ID3D11RenderTargetView, ID3D11Texture2D,
            },
            Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
                IDXGIDevice,
            },
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GWL_EXSTYLE, GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId,
            IsWindowVisible, WS_EX_TOOLWINDOW,
        },
    },
    core::{BOOL, IInspectable, Interface, factory},
};

/// Une image dans la mémoire de la carte graphique.
pub struct Image {
    /// Déclarée avant `_garde` : la texture est lâchée avant que l'image soit rendue à Windows.
    pub texture: ID3D11Texture2D,
    /// Partie utile de la texture, en haut à gauche.
    pub largeur: u32,
    pub hauteur: u32,
    /// Moment de la capture, sur [`horloge`].
    pub instant: i64,
    _garde: Garde,
}

enum Garde {
    Capture(Direct3D11CaptureFrame),
    Synthese { _prise: Arc<()> },
}

impl Drop for Garde {
    fn drop(&mut self) {
        if let Self::Capture(image) = self {
            // Rend le tampon tout de suite, sans attendre la dernière référence COM.
            let _ = image.Close();
        }
    }
}

pub struct Fenetre {
    pub poignee: HWND,
    pub processus: u32,
    pub titre: String,
}

/// Fenêtres visibles qui ont un titre, sauf celles de ce programme.
pub fn fenetres() -> Result<Vec<Fenetre>> {
    unsafe extern "system" fn ajouter(poignee: HWND, liste: LPARAM) -> BOOL {
        // SAFETY: `liste` pointe le vecteur local de l'appelant, vivant pendant EnumWindows, qui
        // n'appelle cette fonction que sur le même fil.
        unsafe { (*(liste.0 as *mut Vec<HWND>)).push(poignee) };
        true.into()
    }
    let mut poignees: Vec<HWND> = vec![];
    // SAFETY: voir `ajouter`.
    unsafe { EnumWindows(Some(ajouter), LPARAM(&raw mut poignees as isize)) }
        .context("EnumWindows")?;
    Ok(poignees.into_iter().filter_map(decrire).collect())
}

fn decrire(poignee: HWND) -> Option<Fenetre> {
    let (mut processus, mut cachee, mut titre) = (0u32, 0u32, [0u16; 256]);
    // SAFETY: une fenêtre fermée entre-temps rend une erreur, jamais un accès invalide. Les sorties
    // sont locales et leur taille est passée.
    unsafe {
        if !IsWindowVisible(poignee).as_bool()
            || GetWindowLongW(poignee, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0
        {
            return None;
        }
        // Applications du Store en veille : visibles pour Windows, pas à l'écran.
        let _ = DwmGetWindowAttribute(
            poignee,
            DWMWA_CLOAKED,
            (&raw mut cachee).cast::<c_void>(),
            size_of::<u32>() as u32,
        );
        GetWindowThreadProcessId(poignee, Some(&mut processus));
        GetWindowTextW(poignee, &mut titre);
    }
    let titre = texte(&titre);
    (cachee == 0 && processus != std::process::id() && !titre.is_empty()).then_some(Fenetre {
        poignee,
        processus,
        titre,
    })
}

/// Élément à capturer, et processus de la fenêtre.
pub fn element(choix: Choix, ecrans: &[Ecran]) -> Result<(GraphicsCaptureItem, Option<u32>)> {
    if !GraphicsCaptureSession::IsSupported().context("GraphicsCaptureSession::IsSupported")? {
        bail!("Windows Graphics Capture n'est pas disponible sur ce PC");
    }
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
        .context("IGraphicsCaptureItemInterop")?;
    match choix {
        Choix::Ecran(n) => {
            let ecran = ecrans.get(n).with_context(|| format!("écran {n} introuvable"))?;
            // SAFETY: un écran débranché entre-temps rend une erreur.
            let element = unsafe { interop.CreateForMonitor(ecran.moniteur) };
            Ok((element.context("CreateForMonitor")?, None))
        }
        Choix::Fenetre(poignee) => {
            let poignee = HWND(poignee as *mut c_void);
            let mut processus = 0;
            // SAFETY: une poignée invalide rend une erreur.
            let element = unsafe {
                GetWindowThreadProcessId(poignee, Some(&mut processus));
                interop.CreateForWindow(poignee)
            };
            Ok((element.context("CreateForWindow")?, Some(processus)))
        }
        Choix::Synthese => bail!("la source synthétique ne se capture pas"),
    }
}

/// Avec moins de tampons, garder la dernière image bloquerait la capture.
const TAMPONS: i32 = 3;
const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

pub struct Capture {
    element: GraphicsCaptureItem,
    reserve: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    jeton_image: i64,
    jeton_fin: i64,
}

impl Capture {
    pub fn demarrer(
        gpu: &Gpu,
        element: GraphicsCaptureItem,
        images_par_seconde: u32,
        envoi: Sender<Message>,
        mesures: Arc<Mesures>,
    ) -> Result<Self> {
        let appareil =
            appareil_winrt(&gpu.appareil).context("CreateDirect3D11DeviceFromDXGIDevice")?;
        let taille = element.Size().context("GraphicsCaptureItem::Size")?;
        if taille.Width <= 0 || taille.Height <= 0 {
            bail!("la source n'a pas de taille : fenêtre réduite ?");
        }
        // Sans fil d'interface ici : les images arrivent sur un fil de Windows.
        let reserve =
            Direct3D11CaptureFramePool::CreateFreeThreaded(&appareil, FORMAT, TAMPONS, taille)
                .context("Direct3D11CaptureFramePool::CreateFreeThreaded")?;
        let session = reserve.CreateCaptureSession(&element).context("CreateCaptureSession")?;
        sans_bordure(&session);
        // Deux fois la cadence voulue : au-dessus, Windows copierait des images pour rien. Au-dessous,
        // un écran à 144 Hz donnerait 48 images par seconde.
        let intervalle = TimeSpan { Duration: 5_000_000 / i64::from(images_par_seconde.max(1)) };
        if let Err(e) = session.SetMinUpdateInterval(intervalle) {
            note!("Intervalle minimal non réglable (avant Windows 11 24H2) : {}", e.code());
        }

        let derniere_taille = Mutex::new(taille);
        let appareil = gpu.appareil.clone();
        let fin = envoi.clone();
        let jeton_image = reserve
            .FrameArrived(&TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(
                move |reserve, _| {
                    let Some(reserve) = reserve.as_ref() else { return Ok(()) };
                    let Ok(capture) = reserve.TryGetNextFrame() else { return Ok(()) };
                    let (image, taille) = match convertir(capture) {
                        Ok(i) => i,
                        Err(e) => {
                            note!("Image captée illisible : {e}");
                            return Ok(());
                        }
                    };
                    ajouter(&mesures.capturees, 1);
                    // Échoue seulement quand le partage s'arrête.
                    let _ = envoi.send(Message::Image(image));
                    let mut derniere =
                        derniere_taille.lock().unwrap_or_else(PoisonError::into_inner);
                    if taille != *derniere && taille.Width > 0 && taille.Height > 0 {
                        *derniere = taille;
                        reserve.Recreate(&appareil_winrt(&appareil)?, FORMAT, TAMPONS, taille)?;
                    }
                    Ok(())
                },
            ))
            .context("FrameArrived")?;
        let jeton_fin = element
            .Closed(&TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
                let _ = fin.send(Message::FinSource);
                Ok(())
            }))
            .context("GraphicsCaptureItem::Closed")?;
        let capture = Self { element, reserve, session, jeton_image, jeton_fin };
        capture.session.StartCapture().context("StartCapture")?;
        Ok(capture)
    }
}

fn appareil_winrt(appareil: &ID3D11Device) -> windows::core::Result<IDirect3DDevice> {
    let dxgi: IDXGIDevice = appareil.cast()?;
    // SAFETY: l'appareil DXGI est valide.
    unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }?.cast()
}

fn convertir(capture: Direct3D11CaptureFrame) -> windows::core::Result<(Image, SizeInt32)> {
    let garde = Garde::Capture(capture.clone());
    let taille = capture.ContentSize()?;
    let acces: IDirect3DDxgiInterfaceAccess = capture.Surface()?.cast()?;
    let mut d = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: la surface vient de l'image, tenue par `garde`.
    let texture: ID3D11Texture2D = unsafe {
        let texture: ID3D11Texture2D = acces.GetInterface()?;
        texture.GetDesc(&mut d);
        texture
    };
    let image = Image {
        texture,
        // Pendant un redimensionnement, le contenu peut dépasser la texture ou ne pas la remplir.
        largeur: (taille.Width.max(1) as u32).min(d.Width),
        hauteur: (taille.Height.max(1) as u32).min(d.Height),
        instant: capture.SystemRelativeTime()?.Duration,
        _garde: garde,
    };
    Ok((image, taille))
}

/// Demande l'absence de cadre jaune. Un refus n'empêche pas la capture.
fn sans_bordure(session: &GraphicsCaptureSession) {
    let (envoi, reponse) = mpsc::channel();
    // Sur un fil à part : Windows peut poser la question à l'écran.
    thread::spawn(move || {
        let acces =
            GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)
                .and_then(|demande| demande.join());
        let _ = envoi.send(acces.map(|a| a.0));
    });
    match reponse.recv_timeout(Duration::from_secs(3)) {
        Ok(Ok(etat)) => {
            note!("Capture sans cadre jaune, réponse de Windows : {etat} (1 = accordé)")
        }
        Ok(Err(e)) => note!("Capture sans cadre jaune : demande refusée, {e}"),
        Err(_) => note!("Capture sans cadre jaune : pas de réponse en 3 s"),
    }
    if let Err(e) = session.SetIsBorderRequired(false) {
        note!("Capture sans cadre jaune : non réglable, {e}");
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.reserve.RemoveFrameArrived(self.jeton_image);
        let _ = self.element.RemoveClosed(self.jeton_fin);
        let _ = self.session.Close();
        let _ = self.reserve.Close();
    }
}

pub const TAILLE_SYNTHESE: (u32, u32) = (2560, 1440);
const BRUIT: u32 = 1024;
const TUILE: u32 = 160;

/// Image fabriquée par la carte graphique : gris 128 en haut à gauche, carré rouge, barre blanche
/// qui défile et quart bruité, difficile à comprimer.
pub struct Synthese {
    arret: Arc<AtomicBool>,
    fil: Option<JoinHandle<()>>,
}

struct Toile {
    texture: ID3D11Texture2D,
    vue: ID3D11RenderTargetView,
    prise: Arc<()>,
}

impl Synthese {
    pub fn demarrer(
        gpu: &Gpu,
        images_par_seconde: u32,
        envoi: Sender<Message>,
        mesures: Arc<Mesures>,
    ) -> Result<Self> {
        let contexte: ID3D11DeviceContext1 = gpu.contexte.cast()?;
        let toiles = (0..4).map(|_| Toile::nouvelle(gpu)).collect::<Result<Vec<_>>>()?;
        let bruit = texture_bruit(gpu)?;
        let arret = Arc::new(AtomicBool::new(false));
        let stop = arret.clone();
        let fil = thread::spawn(move || {
            let debut = Instant::now();
            let periode = Duration::from_secs(1) / images_par_seconde.max(1);
            let mut hasard = 0x9e37_79b9u32;
            for n in 0u32.. {
                thread::sleep((debut + periode * n).saturating_duration_since(Instant::now()));
                if stop.load(Relaxed) {
                    break;
                }
                ajouter(&mesures.capturees, 1);
                let Some(toile) = toiles.iter().find(|t| Arc::strong_count(&t.prise) == 1) else {
                    ajouter(&mesures.perdues, 1);
                    continue;
                };
                toile.dessiner(&contexte, &bruit, n, &mut hasard);
                let image = Image {
                    texture: toile.texture.clone(),
                    largeur: TAILLE_SYNTHESE.0,
                    hauteur: TAILLE_SYNTHESE.1,
                    instant: horloge(),
                    _garde: Garde::Synthese { _prise: toile.prise.clone() },
                };
                if envoi.send(Message::Image(image)).is_err() {
                    break;
                }
            }
        });
        Ok(Self { arret, fil: Some(fil) })
    }
}

impl Drop for Synthese {
    fn drop(&mut self) {
        self.arret.store(true, Relaxed);
        if let Some(fil) = self.fil.take() {
            let _ = fil.join();
        }
    }
}

pub fn creer_texture(gpu: &Gpu, largeur: u32, hauteur: u32) -> Result<ID3D11Texture2D> {
    let description = D3D11_TEXTURE2D_DESC {
        Width: largeur,
        Height: hauteur,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        ..Default::default()
    };
    let mut texture = None;
    // SAFETY: la description est complète et la sortie locale.
    unsafe { gpu.appareil.CreateTexture2D(&description, None, Some(&mut texture)) }
        .context("CreateTexture2D")?;
    texture.context("CreateTexture2D n'a rien rendu")
}

/// Seul passage par le CPU, une fois au démarrage : le motif de bruit.
fn texture_bruit(gpu: &Gpu) -> Result<ID3D11Texture2D> {
    let mut graine = 0x1234_5678u32;
    let pixels: Vec<u32> = (0..BRUIT * BRUIT)
        .map(|_| {
            let gris = 96 + aleatoire(&mut graine) % 64;
            0xff00_0000 | gris << 16 | gris << 8 | gris
        })
        .collect();
    let texture = creer_texture(gpu, BRUIT, BRUIT)?;
    // SAFETY: `pixels` contient BRUIT lignes de BRUIT pixels de 4 octets, copiés pendant l'appel.
    unsafe {
        gpu.contexte.UpdateSubresource(&texture, 0, None, pixels.as_ptr().cast(), BRUIT * 4, 0);
    }
    Ok(texture)
}

fn aleatoire(graine: &mut u32) -> u32 {
    *graine ^= *graine << 13;
    *graine ^= *graine >> 17;
    *graine ^= *graine << 5;
    *graine >> 8
}

impl Toile {
    fn nouvelle(gpu: &Gpu) -> Result<Self> {
        let texture = creer_texture(gpu, TAILLE_SYNTHESE.0, TAILLE_SYNTHESE.1)?;
        let mut vue = None;
        // SAFETY: la texture accepte une vue de rendu, la sortie est locale.
        unsafe { gpu.appareil.CreateRenderTargetView(&texture, None, Some(&mut vue)) }
            .context("CreateRenderTargetView")?;
        let vue = vue.context("CreateRenderTargetView n'a rien rendu")?;
        Ok(Self { texture, vue, prise: Arc::new(()) })
    }

    fn dessiner(
        &self,
        contexte: &ID3D11DeviceContext1,
        bruit: &ID3D11Texture2D,
        n: u32,
        hasard: &mut u32,
    ) {
        let (l, h) = (TAILLE_SYNTHESE.0, TAILLE_SYNTHESE.1);
        let zone = |x: u32, y: u32, largeur: u32, hauteur: u32| RECT {
            left: x as i32,
            top: y as i32,
            right: (x + largeur) as i32,
            bottom: (y + hauteur) as i32,
        };
        let barre = zone(l / 2 + n * 12 % (l / 2 - 32), 0, 32, h / 2);
        let rouge = zone(l / 4, h / 4, l / 8, h / 8);
        let gris = [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 1.0];
        // SAFETY: la vue et les textures sont vivantes, les zones et les boîtes tiennent dans les
        // textures.
        unsafe {
            contexte.ClearRenderTargetView(&self.vue, &gris);
            contexte.ClearView(&self.vue, &[1.0; 4], Some(&[barre]));
            contexte.ClearView(&self.vue, &[1.0, 0.0, 0.0, 1.0], Some(&[rouge]));
            for y in (h / 2..h - TUILE + 1).step_by(TUILE as usize) {
                for x in (l / 2..l - TUILE + 1).step_by(TUILE as usize) {
                    let (left, top) =
                        (aleatoire(hasard) % (BRUIT - TUILE), aleatoire(hasard) % (BRUIT - TUILE));
                    let boite = D3D11_BOX {
                        left,
                        top,
                        front: 0,
                        right: left + TUILE,
                        bottom: top + TUILE,
                        back: 1,
                    };
                    contexte.CopySubresourceRegion(
                        &self.texture,
                        0,
                        x,
                        y,
                        0,
                        bruit,
                        0,
                        Some(&boite),
                    );
                }
            }
        }
    }
}
