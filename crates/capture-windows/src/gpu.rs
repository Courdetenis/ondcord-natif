//! Appareil Direct3D 11 et textures.

use crate::encodeur::lister;
use anyhow::{Context, Result, bail};
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    sync::Arc,
};
use windows::{
    Win32::{
        Foundation::{HANDLE, HMODULE, LUID, WAIT_ABANDONED, WAIT_OBJECT_0},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1},
            Direct3D11::{
                D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX, D3D11_RESOURCE_MISC_SHARED_NTHANDLE,
                D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
                D3D11CreateDevice, ID3D11Device1, ID3D11DeviceContext, ID3D11Multithread,
                ID3D11Texture2D,
            },
            Dxgi::{
                Common::{DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
                CreateDXGIFactory1, DXGI_ERROR_NOT_FOUND, DXGI_SHARED_RESOURCE_READ,
                DXGI_SHARED_RESOURCE_WRITE, IDXGIAdapter1, IDXGIFactory1, IDXGIKeyedMutex,
                IDXGIResource1,
            },
        },
    },
    core::{Interface, PCWSTR},
};

/// Le contexte est protégé contre les accès simultanés.
#[derive(Clone)]
pub struct Gpu {
    pub appareil: ID3D11Device1,
    pub contexte: ID3D11DeviceContext,
    pub luid: LUID,
}

/// Cartes graphiques, celle de l'écran principal en premier.
fn cartes() -> Result<Vec<(IDXGIAdapter1, LUID)>> {
    // SAFETY: fonction sans précondition, l'interface rendue est comptée par `windows`.
    let fabrique: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.context("CreateDXGIFactory1")?;
    let mut cartes = vec![];
    loop {
        // SAFETY: un indice trop grand rend DXGI_ERROR_NOT_FOUND.
        let carte = match unsafe { fabrique.EnumAdapters1(cartes.len() as u32) } {
            Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => return Ok(cartes),
            autre => autre.context("EnumAdapters1")?,
        };
        // SAFETY: l'adaptateur est valide.
        let luid = unsafe { carte.GetDesc1() }.context("IDXGIAdapter1::GetDesc1")?.AdapterLuid;
        cartes.push((carte, luid));
    }
}

impl Gpu {
    /// La même carte pour la capture et l'encodeur : une texture ne se partage pas entre deux
    /// cartes. Windows y amène lui-même l'image d'un écran branché sur une autre.
    pub fn de_partage() -> Result<Self> {
        let cartes = cartes()?;
        let encode = |luid| lister(Some(luid)).is_ok_and(|encodeurs| !encodeurs.is_empty());
        let (carte, luid) = cartes
            .iter()
            .find(|(_, luid)| encode(*luid))
            .or(cartes.first())
            .context("aucune carte graphique")?;
        Self::nouveau(carte, *luid)
    }

    fn nouveau(carte: &IDXGIAdapter1, luid: LUID) -> Result<Self> {
        let essai = |options| {
            let (mut appareil, mut contexte) = (None, None);
            // SAFETY: D3D_DRIVER_TYPE_UNKNOWN est obligatoire avec un adaptateur ; les sorties sont
            // locales.
            unsafe {
                D3D11CreateDevice(
                    carte,
                    D3D_DRIVER_TYPE_UNKNOWN,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT | options,
                    Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]),
                    D3D11_SDK_VERSION,
                    Some(&mut appareil),
                    None,
                    Some(&mut contexte),
                )
            }
            .map(|()| (appareil, contexte))
        };
        // La carte simulée de Windows refuse l'option vidéo.
        let (Some(appareil), Some(contexte)) = essai(D3D11_CREATE_DEVICE_VIDEO_SUPPORT)
            .or_else(|_| essai(Default::default()))
            .context("D3D11CreateDevice")?
        else {
            bail!("D3D11CreateDevice n'a rien rendu");
        };
        let protection: ID3D11Multithread = contexte.cast().context("ID3D11Multithread")?;
        // SAFETY: l'interface est valide. Media Foundation et Windows Graphics Capture se servent
        // de l'appareil depuis leurs propres fils.
        let _ = unsafe { protection.SetMultithreadProtected(true) };
        Ok(Self { appareil: appareil.cast().context("ID3D11Device1")?, contexte, luid })
    }

    fn creer(&self, d: &D3D11_TEXTURE2D_DESC) -> Result<ID3D11Texture2D> {
        let mut texture = None;
        // SAFETY: la description est complète et la sortie locale.
        unsafe { self.appareil.CreateTexture2D(d, None, Some(&mut texture)) }
            .context("CreateTexture2D")?;
        texture.context("CreateTexture2D n'a rien rendu")
    }

    /// Texture où le processeur vidéo peut dessiner.
    pub fn texture(&self, taille: (u32, u32), format: DXGI_FORMAT) -> Result<ID3D11Texture2D> {
        self.creer(&description(taille, format))
    }

    /// Copie que le CPU peut lire.
    pub fn texture_lisible(
        &self,
        taille: (u32, u32),
        format: DXGI_FORMAT,
    ) -> Result<ID3D11Texture2D> {
        self.creer(&D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..description(taille, format)
        })
    }
}

fn description(taille: (u32, u32), format: DXGI_FORMAT) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: taille.0,
        Height: taille.1,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        ..Default::default()
    }
}

/// Texture partagée entre deux appareils Direct3D, un seul à la fois.
pub struct Partagee {
    pub texture: ID3D11Texture2D,
    verrou: IDXGIKeyedMutex,
    pub partage: Arc<OwnedHandle>,
}

impl Partagee {
    pub const FORMAT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;

    pub fn nouvelle(gpu: &Gpu, taille: (u32, u32)) -> Result<Self> {
        let texture = gpu.creer(&D3D11_TEXTURE2D_DESC {
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            MiscFlags: (D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0
                | D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX.0) as u32,
            ..description(taille, Self::FORMAT)
        })?;
        let ressource: IDXGIResource1 = texture.cast().context("IDXGIResource1")?;
        // SAFETY: la texture est partageable ; le descripteur neuf n'appartient qu'à `partage`.
        let partage = unsafe {
            let acces = DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0;
            let brut = ressource
                .CreateSharedHandle(None, acces, PCWSTR::null())
                .context("CreateSharedHandle")?;
            OwnedHandle::from_raw_handle(brut.0)
        };
        Self::depuis(texture, Arc::new(partage))
    }

    /// Ouvre sur `gpu` une texture créée par un autre appareil de la même carte.
    pub fn ouvrir(gpu: &Gpu, partage: Arc<OwnedHandle>) -> Result<Self> {
        // SAFETY: `partage` garde le descripteur ouvert.
        let texture = unsafe { gpu.appareil.OpenSharedResource1(HANDLE(partage.as_raw_handle())) }
            .context("OpenSharedResource1")?;
        Self::depuis(texture, partage)
    }

    fn depuis(texture: ID3D11Texture2D, partage: Arc<OwnedHandle>) -> Result<Self> {
        Ok(Self { verrou: texture.cast().context("IDXGIKeyedMutex")?, texture, partage })
    }

    /// Exécute `action` pendant que l'autre appareil attend. `None` : texture encore prise.
    pub fn verrouiller<T>(&self, action: impl FnOnce() -> T) -> Option<T> {
        /// Rend la texture même si `action` panique.
        struct Prise<'a>(&'a IDXGIKeyedMutex);
        impl Drop for Prise<'_> {
            fn drop(&mut self) {
                // SAFETY: le verrou est tenu. La carte graphique finit d'abord nos dessins.
                let _ = unsafe { self.0.ReleaseSync(0) };
            }
        }
        // `AcquireSync` de la crate confond l'attente trop longue avec un succès.
        // SAFETY: l'interface est valide.
        let etat =
            unsafe { (Interface::vtable(&self.verrou).AcquireSync)(self.verrou.as_raw(), 0, 100) };
        [WAIT_OBJECT_0.0, WAIT_ABANDONED.0].contains(&(etat.0 as u32)).then(|| {
            let _prise = Prise(&self.verrou);
            action()
        })
    }
}
