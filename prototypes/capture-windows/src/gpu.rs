//! Cartes graphiques, écrans et appareil Direct3D 11.

use anyhow::{Context, Result, bail};
use windows::{
    Win32::{
        Foundation::{HMODULE, LUID},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1},
            Direct3D11::{
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
                ID3D11Multithread,
            },
            Dxgi::{
                Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020, CreateDXGIFactory1,
                DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_ERROR_NOT_FOUND, IDXGIAdapter1, IDXGIDevice,
                IDXGIFactory1, IDXGIOutput6,
            },
            Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, HMONITOR},
        },
        Media::MediaFoundation::{IMFDXGIDeviceManager, MFCreateDXGIDeviceManager},
    },
    core::{Interface, PCWSTR},
};

pub struct Carte {
    pub adaptateur: IDXGIAdapter1,
    pub nom: String,
    pub luid: LUID,
    pub pilote: String,
    pub memoire_mo: usize,
    pub logicielle: bool,
}

pub struct Ecran {
    pub moniteur: HMONITOR,
    pub largeur: u32,
    pub hauteur: u32,
    pub hertz: u32,
    pub hdr: bool,
    pub principal: bool,
    /// Indice dans [`cartes`].
    pub carte: usize,
}

pub fn texte(utf16: &[u16]) -> String {
    let fin = utf16.iter().position(|&c| c == 0).unwrap_or(utf16.len());
    String::from_utf16_lossy(&utf16[..fin])
}

pub fn cartes() -> Result<Vec<Carte>> {
    // SAFETY: fonction sans précondition, l'interface rendue est comptée par `windows`.
    let fabrique: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.context("CreateDXGIFactory1")?;
    let mut cartes = vec![];
    loop {
        // SAFETY: un indice trop grand rend DXGI_ERROR_NOT_FOUND.
        let adaptateur = match unsafe { fabrique.EnumAdapters1(cartes.len() as u32) } {
            Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => return Ok(cartes),
            autre => autre.context("EnumAdapters1")?,
        };
        // SAFETY: l'adaptateur est valide.
        let description = unsafe { adaptateur.GetDesc1() }.context("IDXGIAdapter1::GetDesc1")?;
        // SAFETY: l'adaptateur est valide et l'IID vient de la crate.
        let pilote = unsafe { adaptateur.CheckInterfaceSupport(&IDXGIDevice::IID) }.map_or_else(
            |e| format!("inconnu ({e})"),
            |v| format!("{}.{}.{}.{}", v >> 48, v >> 32 & 0xffff, v >> 16 & 0xffff, v & 0xffff),
        );
        cartes.push(Carte {
            nom: texte(&description.Description),
            luid: description.AdapterLuid,
            pilote,
            memoire_mo: description.DedicatedVideoMemory / 1_048_576,
            logicielle: description.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0,
            adaptateur,
        });
    }
}

/// Écrans actifs, le principal en premier.
pub fn ecrans(cartes: &[Carte]) -> Result<Vec<Ecran>> {
    let mut ecrans = vec![];
    for (carte, c) in cartes.iter().enumerate() {
        // SAFETY: un indice trop grand rend une erreur, qui termine la boucle.
        for sortie in (0..).map_while(|i| unsafe { c.adaptateur.EnumOutputs(i) }.ok()) {
            let sortie: IDXGIOutput6 = sortie.cast().context("IDXGIOutput6")?;
            // SAFETY: la sortie est valide.
            let d = unsafe { sortie.GetDesc1() }.context("IDXGIOutput6::GetDesc1")?;
            if !d.AttachedToDesktop.as_bool() {
                continue;
            }
            let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
            // SAFETY: le nom est un tableau local terminé par zéro, la taille de `mode` est remplie.
            let _ = unsafe {
                EnumDisplaySettingsW(
                    PCWSTR(d.DeviceName.as_ptr()),
                    ENUM_CURRENT_SETTINGS,
                    &mut mode,
                )
            };
            let r = d.DesktopCoordinates;
            ecrans.push(Ecran {
                moniteur: d.Monitor,
                largeur: (r.right - r.left) as u32,
                hauteur: (r.bottom - r.top) as u32,
                hertz: mode.dmDisplayFrequency,
                hdr: d.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020,
                principal: (r.left, r.top) == (0, 0),
                carte,
            });
        }
    }
    ecrans.sort_by_key(|e| !e.principal);
    Ok(ecrans)
}

/// Appareil partagé entre la capture, la conversion et l'encodeur. Le contexte est protégé contre
/// les accès simultanés.
#[derive(Clone)]
pub struct Gpu {
    pub appareil: ID3D11Device,
    pub contexte: ID3D11DeviceContext,
    pub luid: LUID,
    pub nom: String,
}

impl Gpu {
    pub fn nouveau(carte: &Carte) -> Result<Self> {
        let (mut appareil, mut contexte) = (None, None);
        // SAFETY: D3D_DRIVER_TYPE_UNKNOWN est obligatoire avec un adaptateur ; les sorties sont
        // locales.
        unsafe {
            D3D11CreateDevice(
                &carte.adaptateur,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut appareil),
                None,
                Some(&mut contexte),
            )
        }
        .context("D3D11CreateDevice")?;
        let (Some(appareil), Some(contexte)) = (appareil, contexte) else {
            bail!("D3D11CreateDevice n'a rien rendu");
        };
        let protection: ID3D11Multithread = contexte.cast().context("ID3D11Multithread")?;
        // SAFETY: l'interface est valide. Media Foundation et Windows Graphics Capture se servent
        // de l'appareil depuis leurs propres fils.
        let _ = unsafe { protection.SetMultithreadProtected(true) };
        Ok(Self { appareil, contexte, luid: carte.luid, nom: carte.nom.clone() })
    }

    /// Passe avant les autres programmes dans la file de la carte graphique, de -7 à 7.
    pub fn priorite(&self, niveau: i32) -> Result<()> {
        let dxgi: IDXGIDevice = self.appareil.cast()?;
        // SAFETY: l'interface est valide, une valeur hors limites rend une erreur.
        unsafe { dxgi.SetGPUThreadPriority(niveau) }.context("SetGPUThreadPriority")
    }

    pub fn gestionnaire(&self) -> Result<IMFDXGIDeviceManager> {
        let (mut jeton, mut gestionnaire) = (0, None);
        // SAFETY: les sorties sont locales.
        unsafe { MFCreateDXGIDeviceManager(&mut jeton, &mut gestionnaire) }
            .context("MFCreateDXGIDeviceManager")?;
        let gestionnaire = gestionnaire.context("MFCreateDXGIDeviceManager n'a rien rendu")?;
        // SAFETY: le jeton vient de la création de ce gestionnaire.
        unsafe { gestionnaire.ResetDevice(&self.appareil, jeton) }.context("ResetDevice")?;
        Ok(gestionnaire)
    }

    /// Raison de la perte de la carte graphique, à noter après une erreur.
    pub fn etat(&self) -> String {
        // SAFETY: l'appareil est valide.
        match unsafe { self.appareil.GetDeviceRemovedReason() } {
            Ok(()) => "présente".into(),
            Err(e) => format!("perdue : {e}"),
        }
    }
}
