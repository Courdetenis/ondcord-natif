//! Tient lieu de décodeur matériel : un second périphérique D3D11 dessine chaque image dans un
//! anneau de textures partagées.

use std::{
    os::windows::io::{FromRawHandle as _, OwnedHandle},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
};

use anyhow::{Context as _, Result};
use media_api::{ContenuImage, ImageVideo, TextureD3d11};
use windows::{
    Win32::{
        Foundation::{HMODULE, RECT},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
            Direct3D11::{
                D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_RENDER_TARGET_VIEW_DESC,
                D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX, D3D11_RESOURCE_MISC_SHARED_NTHANDLE,
                D3D11_RTV_DIMENSION_TEXTURE2D, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
                D3D11_USAGE_DEFAULT, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext1,
                ID3D11RenderTargetView, ID3D11Texture2D,
            },
            Dxgi::{
                Common::{
                    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12,
                    DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM, DXGI_SAMPLE_DESC,
                },
                DXGI_SHARED_RESOURCE_READ, DXGI_SHARED_RESOURCE_WRITE, IDXGIDevice,
                IDXGIKeyedMutex, IDXGIResource1,
            },
        },
    },
    core::Interface as _,
};

use super::prendre;
use crate::{
    mesures::maintenant_us,
    mire::{self, HAUTEUR, LARGEUR},
};

const PLACES: usize = 4;

struct Place {
    /// Une vue par plan, avec la division de sa taille.
    plans: Vec<(ID3D11RenderTargetView, u32)>,
    verrou: IDXGIKeyedMutex,
    texture: TextureD3d11,
}

/// Rend sa place à l'anneau quand la dernière copie de l'image disparaît.
struct Garde {
    place: usize,
    retour: Sender<usize>,
}

impl Drop for Garde {
    fn drop(&mut self) {
        let _ = self.retour.send(self.place);
    }
}

pub struct SourceD3d11 {
    contexte: ID3D11DeviceContext1,
    places: Vec<Place>,
    libres: Receiver<usize>,
    retour: Sender<usize>,
    nv12: bool,
}

impl SourceD3d11 {
    pub fn new(nv12: bool) -> Result<Self> {
        // Un PC portable a souvent deux cartes, et une texture partagée ne passe pas de l'une à
        // l'autre : prendre celle de GPUI.
        let (gpui, _) = gpui_renderer_d3d11::gpu().context("aucune fenêtre ouverte")?;
        let (mut appareil, mut contexte) = (None, None);
        // SAFETY: les adresses de sortie sont valides pendant l'appel.
        unsafe {
            let carte = gpui.cast::<IDXGIDevice>()?.GetAdapter()?;
            D3D11CreateDevice(
                &carte,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut appareil),
                None,
                Some(&mut contexte),
            )?;
        }
        let appareil = appareil.context("pas de périphérique D3D11")?;
        let contexte = contexte.context("pas de contexte D3D11")?.cast()?;
        let (retour, libres) = channel();
        let mut places = Vec::new();
        for indice in 0..PLACES {
            places.push(place(&appareil, nv12)?);
            retour.send(indice)?;
        }
        Ok(Self { contexte, places, libres, retour, nv12 })
    }

    /// `None` si l'afficheur garde encore toutes les places.
    pub fn produire(&mut self, numero: u64) -> Result<Option<ImageVideo>> {
        let Ok(indice) = self.libres.try_recv() else {
            return Ok(None);
        };
        let place = &self.places[indice];
        prendre(&place.verrou)?;
        for (rang, (vue, division)) in place.plans.iter().enumerate() {
            for r in mire::rects(numero) {
                let [rouge, vert, bleu] = r.rvb;
                let [y, cb, cr] = mire::yuv(r.rvb);
                let couleur = match (self.nv12, rang) {
                    (false, _) => [rouge, vert, bleu, 255],
                    (true, 0) => [y, 0, 0, 255],
                    (true, _) => [cb, cr, 0, 255],
                };
                let rect = RECT {
                    left: (r.x / division) as i32,
                    top: (r.y / division) as i32,
                    right: ((r.x + r.l) / division) as i32,
                    bottom: ((r.y + r.h) / division) as i32,
                };
                // SAFETY: la vue appartient à ce contexte et la texture est prise.
                unsafe {
                    self.contexte.ClearView(
                        vue,
                        &couleur.map(|c| f32::from(c) / 255.),
                        Some(&[rect]),
                    );
                }
            }
        }
        // SAFETY: la texture a été prise ci-dessus. `Flush` envoie le dessin au GPU, et le verrou
        // fait attendre l'autre périphérique.
        unsafe {
            place.verrou.ReleaseSync(0)?;
            self.contexte.Flush();
        }
        Ok(Some(ImageVideo {
            largeur: LARGEUR,
            hauteur: HAUTEUR,
            horodatage_us: maintenant_us(),
            contenu: ContenuImage::D3d11(place.texture.clone()),
            garde: Some(Arc::new(Garde { place: indice, retour: self.retour.clone() })),
        }))
    }
}

fn place(appareil: &ID3D11Device, nv12: bool) -> Result<Place> {
    let (format, plans): (_, &[(DXGI_FORMAT, u32)]) = if nv12 {
        (DXGI_FORMAT_NV12, &[(DXGI_FORMAT_R8_UNORM, 1), (DXGI_FORMAT_R8G8_UNORM, 2)])
    } else {
        (DXGI_FORMAT_B8G8R8A8_UNORM, &[(DXGI_FORMAT_B8G8R8A8_UNORM, 1)])
    };
    let description = D3D11_TEXTURE2D_DESC {
        Width: LARGEUR,
        Height: HAUTEUR,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: (D3D11_RESOURCE_MISC_SHARED_NTHANDLE | D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX).0
            as u32,
    };
    let mut texture: Option<ID3D11Texture2D> = None;
    // SAFETY: les descriptions et les adresses de sortie sont valides pendant chaque appel. Le
    // descripteur créé n'appartient qu'à `OwnedHandle`.
    unsafe {
        appareil.CreateTexture2D(&description, None, Some(&mut texture))?;
        let texture = texture.context("texture absente")?;
        let plans = plans
            .iter()
            .map(|(format, division)| {
                let description = D3D11_RENDER_TARGET_VIEW_DESC {
                    Format: *format,
                    ViewDimension: D3D11_RTV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                };
                let mut vue = None;
                appareil.CreateRenderTargetView(&texture, Some(&description), Some(&mut vue))?;
                Ok((vue.context("vue absente")?, *division))
            })
            .collect::<Result<_>>()?;
        let partage = texture.cast::<IDXGIResource1>()?.CreateSharedHandle(
            None,
            DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0,
            None,
        )?;
        Ok(Place {
            plans,
            verrou: texture.cast()?,
            texture: TextureD3d11 {
                partage: Arc::new(OwnedHandle::from_raw_handle(partage.0)),
                format: format.0 as u32,
            },
        })
    }
}
