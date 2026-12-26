//! Correctif OndCord : `Window::paint_image` peut montrer une texture fournie par l'application,
//! sans copie. Le reste de GPUI (coins arrondis, découpe, opacité, superposition) ne change pas.

use std::collections::BTreeMap;

use anyhow::Result;
use gpui::{
    AtlasKey, AtlasTextureId, AtlasTextureKind, AtlasTile, Bounds, DevicePixels, ImageId, Point,
    Size, TileId,
};
use parking_lot::Mutex;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_TEXTURE2D_DESC, ID3D11Device, ID3D11DeviceContext, ID3D11ShaderResourceView,
    ID3D11Texture2D,
};
use windows::core::Interface as _;

/// Distingue ces textures de celles de l'atlas, numérotées à partir de zéro.
const EXTERNAL_BIT: u32 = 1 << 31;

type Gpu = (ID3D11Device, ID3D11DeviceContext);

static GPU: Mutex<Option<Gpu>> = Mutex::new(None);
static TEXTURES: Mutex<BTreeMap<u32, (ID3D11ShaderResourceView, Size<DevicePixels>)>> =
    Mutex::new(BTreeMap::new());

fn index(image: ImageId) -> u32 {
    EXTERNAL_BIT | image.0 as u32
}

pub(crate) fn set_gpu(device: &ID3D11Device, context: &ID3D11DeviceContext) {
    let previous = GPU.lock().replace((device.clone(), context.clone()));
    if previous.is_some_and(|(previous, _)| previous != *device) {
        // Ces textures appartiennent à la carte perdue.
        TEXTURES.lock().clear();
    }
}

/// Carte graphique des fenêtres. Après une perte du pilote, elle change et les textures sont oubliées.
/// Le contexte ne s'utilise que depuis le fil de l'interface.
pub fn gpu() -> Option<Gpu> {
    GPU.lock().clone()
}

/// `paint_image` montrera `view` à la place des pixels de `image`, jusqu'au prochain appel.
/// `None` rend à l'image ses propres pixels.
pub fn set_external_texture(image: ImageId, view: Option<ID3D11ShaderResourceView>) -> Result<()> {
    let Some(view) = view else {
        TEXTURES.lock().remove(&index(image));
        return Ok(());
    };
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { view.GetResource()?.cast::<ID3D11Texture2D>()?.GetDesc(&mut desc) };
    let size =
        Size { width: DevicePixels(desc.Width as i32), height: DevicePixels(desc.Height as i32) };
    TEXTURES.lock().insert(index(image), (view, size));
    Ok(())
}

pub(crate) fn tile(key: &AtlasKey) -> Option<AtlasTile> {
    let AtlasKey::Image(params) = key else {
        return None;
    };
    let index = index(params.image_id);
    let size = TEXTURES.lock().get(&index)?.1;
    Some(AtlasTile {
        texture_id: AtlasTextureId { index, kind: AtlasTextureKind::Polychrome },
        tile_id: TileId(0),
        padding: 0,
        bounds: Bounds { origin: Point::default(), size },
    })
}

pub(crate) fn texture_view(id: AtlasTextureId) -> Option<[Option<ID3D11ShaderResourceView>; 1]> {
    TEXTURES.lock().get(&id.index).map(|(view, _)| [Some(view.clone())])
}

pub(crate) fn is_external(id: AtlasTextureId) -> bool {
    id.index & EXTERNAL_BIT != 0
}
