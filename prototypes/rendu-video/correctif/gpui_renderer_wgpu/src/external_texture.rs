//! Correctif OndCord : `Window::paint_image` peut montrer une texture fournie par l'application,
//! sans copie. Le reste de GPUI (coins arrondis, découpe, opacité, superposition) ne change pas.

use std::collections::BTreeMap;
use std::sync::Arc;

use gpui::{
    AtlasKey, AtlasTextureId, AtlasTextureKind, AtlasTile, Bounds, DevicePixels, ImageId, Point,
    Size, TileId,
};
use parking_lot::Mutex;

use crate::WgpuTextureInfo;

/// Distingue ces textures de celles de l'atlas, numérotées à partir de zéro.
const EXTERNAL_BIT: u32 = 1 << 31;

type Gpu = (Arc<wgpu::Device>, Arc<wgpu::Queue>);

static GPU: Mutex<Option<Gpu>> = Mutex::new(None);
/// Le premier champ numérote chaque remplacement, pour que le moteur recrée son `BindGroup`.
static TEXTURES: Mutex<(u64, BTreeMap<u32, WgpuTextureInfo>)> = Mutex::new((0, BTreeMap::new()));

fn index(image: ImageId) -> u32 {
    EXTERNAL_BIT | image.0 as u32
}

pub(crate) fn set_gpu(device: &Arc<wgpu::Device>, queue: &Arc<wgpu::Queue>) {
    let previous = GPU.lock().replace((device.clone(), queue.clone()));
    if previous.is_some_and(|(previous, _)| !Arc::ptr_eq(&previous, device)) {
        // Ces textures appartiennent à la carte perdue.
        TEXTURES.lock().1.clear();
    }
}

/// Carte graphique des fenêtres. Après une perte du pilote, elle change et les textures sont oubliées :
/// comparer avec `Arc::ptr_eq`.
pub fn gpu() -> Option<Gpu> {
    GPU.lock().clone()
}

/// `paint_image` montrera `view` à la place des pixels de `image`, jusqu'au prochain appel.
/// `None` rend à l'image ses propres pixels.
pub fn set_external_texture(image: ImageId, view: Option<wgpu::TextureView>) {
    let (generation, textures) = &mut *TEXTURES.lock();
    *generation += 1;
    match view {
        Some(view) => {
            textures.insert(index(image), WgpuTextureInfo { view, generation: *generation })
        }
        None => textures.remove(&index(image)),
    };
}

pub(crate) fn tile(key: &AtlasKey) -> Option<AtlasTile> {
    let AtlasKey::Image(params) = key else {
        return None;
    };
    let index = index(params.image_id);
    let size = TEXTURES.lock().1.get(&index)?.view.texture().size();
    Some(AtlasTile {
        texture_id: AtlasTextureId { index, kind: AtlasTextureKind::Polychrome },
        tile_id: TileId(0),
        padding: 0,
        bounds: Bounds {
            origin: Point::default(),
            size: Size {
                width: DevicePixels(size.width as i32),
                height: DevicePixels(size.height as i32),
            },
        },
    })
}

pub(crate) fn texture_info(id: AtlasTextureId) -> Option<WgpuTextureInfo> {
    let textures = TEXTURES.lock();
    let info = textures.1.get(&id.index)?;
    Some(WgpuTextureInfo { view: info.view.clone(), generation: info.generation })
}

pub(crate) fn is_external(id: AtlasTextureId) -> bool {
    id.index & EXTERNAL_BIT != 0
}
