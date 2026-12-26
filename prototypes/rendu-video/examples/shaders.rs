//! Compile les shaders Direct3D de GPUI sans `fxc.exe`, pour essayer la version Windows depuis
//! Linux avec Wine. Voir LISEZ-MOI.md.
//! usage : shaders.exe <shaders.hlsl> <dossier de sortie>
#![allow(unsafe_code)]

/// Comme `SHADER_MODULES` du build.rs de gpui_renderer_d3d11.
#[cfg(windows)]
const MODULES: [&str; 8] = [
    "quad",
    "opaque_quad",
    "shadow",
    "path_tile",
    "underline",
    "monochrome_sprite",
    "subpixel_sprite",
    "polychrome_sprite",
];

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    use anyhow::Context as _;
    use windows::{Win32::Graphics::Direct3D::Fxc::D3DCompile, core::PCSTR};

    let mut mots = std::env::args_os().skip(1);
    let source = std::fs::read(mots.next().context("shaders.hlsl manquant")?)?;
    let sortie = std::path::PathBuf::from(mots.next().context("dossier manquant")?);
    for module in MODULES {
        for (entree, profil) in [("vertex", "vs"), ("fragment", "ps")] {
            let (entree, cible) = (format!("{module}_{entree}\0"), format!("{profil}_4_1\0"));
            let (mut code, mut erreurs) = (None, None);
            let lire = |bloc: Option<&windows::Win32::Graphics::Direct3D::ID3DBlob>| {
                // SAFETY: le bloc donne lui-même son adresse et sa taille.
                bloc.map_or(Vec::new(), |bloc| unsafe {
                    std::slice::from_raw_parts(
                        bloc.GetBufferPointer().cast::<u8>(),
                        bloc.GetBufferSize(),
                    )
                    .to_vec()
                })
            };
            // SAFETY: la source, les noms terminés par zéro et les sorties vivent pendant l'appel.
            let resultat = unsafe {
                D3DCompile(
                    source.as_ptr().cast(),
                    source.len(),
                    None,
                    None,
                    None,
                    PCSTR(entree.as_ptr()),
                    PCSTR(cible.as_ptr()),
                    0,
                    0,
                    &mut code,
                    Some(&mut erreurs),
                )
            };
            resultat.with_context(|| {
                format!("{entree} : {}", String::from_utf8_lossy(&lire(erreurs.as_ref())))
            })?;
            std::fs::write(sortie.join(format!("{module}_{profil}.cso")), lire(code.as_ref()))?;
        }
    }
    Ok(())
}
