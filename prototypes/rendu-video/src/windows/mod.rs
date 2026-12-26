pub mod source;
pub mod texture;

use anyhow::{Result, ensure};
use windows::{Win32::Graphics::Dxgi::IDXGIKeyedMutex, core::Interface as _};

/// Prend la texture partagée. `IDXGIKeyedMutex::AcquireSync` de la crate `windows` rend `Ok` même
/// quand l'attente expire : le code de retour se lit donc ici.
fn prendre(verrou: &IDXGIKeyedMutex) -> Result<()> {
    // SAFETY: appel direct de la même méthode, sur un objet vivant.
    let code = unsafe { (verrou.vtable().AcquireSync)(verrou.as_raw(), 0, 8) };
    ensure!(code.0 == 0, "texture encore prise par l'autre côté : {code:?}");
    Ok(())
}
