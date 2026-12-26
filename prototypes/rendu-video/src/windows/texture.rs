//! Piste 2 sous Windows : amène une image dans la carte graphique de GPUI et la montre par
//! `paint_image`, grâce au correctif `set_external_texture`.
//!
//! Chaque image passe par une cible BVRA : la texture partagée est rendue tout de suite à la
//! source, sans attendre la fin du dessin de GPUI.

use std::{
    os::windows::io::{AsRawHandle as _, OwnedHandle},
    sync::Arc,
};

use anyhow::{Context as _, Result, bail};
use gpui_kit::ImageId;
use gpui_renderer_d3d11::set_external_texture;
use media_api::{ContenuImage, ImageVideo, Nv12};
use windows::{
    Win32::{
        Foundation::HANDLE,
        Graphics::{
            Direct3D::{
                D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, D3D_SRV_DIMENSION_TEXTURE2D, Fxc::D3DCompile,
                ID3DBlob,
            },
            Direct3D11::{
                D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE,
                D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_SAMPLER_DESC, D3D11_SDK_VERSION,
                D3D11_SHADER_RESOURCE_VIEW_DESC, D3D11_SHADER_RESOURCE_VIEW_DESC_0,
                D3D11_TEX2D_SRV, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE2D_DESC,
                D3D11_USAGE_DEFAULT, D3D11_VIEWPORT, ID3D11Device, ID3D11Device1,
                ID3D11DeviceContext1, ID3D11PixelShader, ID3D11RenderTargetView,
                ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
                ID3DDeviceContextState,
            },
            Dxgi::{
                Common::{
                    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12,
                    DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM, DXGI_SAMPLE_DESC,
                },
                IDXGIKeyedMutex,
            },
        },
    },
    core::{Interface as _, PCSTR, s},
};

use super::prendre;

/// Au-delà, l'anneau de la source a changé : les plus anciens imports sont oubliés.
const IMPORTS_MAX: usize = 16;

struct Import {
    partage: Arc<OwnedHandle>,
    verrou: IDXGIKeyedMutex,
    vues: Vec<Option<ID3D11ShaderResourceView>>,
}

struct Cible {
    taille: (u32, u32),
    rendu: ID3D11RenderTargetView,
    lecture: ID3D11ShaderResourceView,
}

pub struct Textures {
    image: ImageId,
    carte: Option<Carte>,
}

struct Carte {
    appareil: ID3D11Device1,
    contexte: ID3D11DeviceContext1,
    /// Sépare notre dessin de l'état que GPUI garde entre deux images.
    etat: ID3DDeviceContextState,
    sommet: ID3D11VertexShader,
    nv12: ID3D11PixelShader,
    bgra: ID3D11PixelShader,
    filtre: Option<ID3D11SamplerState>,
    imports: Vec<Import>,
    cible: Option<Cible>,
    /// Plans Y et UV des images de la mémoire centrale.
    plans: Option<[(ID3D11Texture2D, Option<ID3D11ShaderResourceView>); 2]>,
}

impl Textures {
    pub fn new(image: ImageId) -> Self {
        Self { image, carte: None }
    }

    /// À appeler pendant le dessin, juste avant `paint_image`.
    pub fn presenter(&mut self, image: &ImageVideo) -> Result<()> {
        let (appareil, contexte) = gpui_renderer_d3d11::gpu().context("aucune fenêtre ouverte")?;
        let appareil: ID3D11Device1 = appareil.cast()?;
        // Après une perte du pilote, tout est à refaire sur la nouvelle carte.
        if self.carte.as_ref().is_none_or(|carte| carte.appareil != appareil) {
            self.carte = Some(Carte::new(appareil, contexte.cast()?)?);
        }
        let carte = self.carte.as_mut().context("carte absente")?;
        let taille = (image.largeur, image.hauteur);
        let vue = match &image.contenu {
            ContenuImage::D3d11(texture) => {
                let rang = carte.importer(&texture.partage, DXGI_FORMAT(texture.format as i32))?;
                let (verrou, vues) =
                    (carte.imports[rang].verrou.clone(), carte.imports[rang].vues.clone());
                prendre(&verrou)?;
                let vue = carte.convertir(&vues, taille);
                // SAFETY: la texture a été prise ci-dessus.
                unsafe { verrou.ReleaseSync(0)? };
                vue?
            }
            ContenuImage::Nv12(nv12) => {
                let vues = carte.envoyer(nv12, taille)?;
                carte.convertir(&vues, taille)?
            }
        };
        set_external_texture(self.image, Some(vue))
    }
}

impl Drop for Textures {
    fn drop(&mut self) {
        let _ = set_external_texture(self.image, None);
    }
}

fn compiler(entree: PCSTR, profil: PCSTR) -> Result<Vec<u8>> {
    let (mut code, mut erreurs): (Option<ID3DBlob>, Option<ID3DBlob>) = (None, None);
    let lire = |bloc: &ID3DBlob| {
        // SAFETY: le bloc donne lui-même son adresse et sa taille.
        unsafe {
            std::slice::from_raw_parts(bloc.GetBufferPointer().cast::<u8>(), bloc.GetBufferSize())
        }
        .to_vec()
    };
    // SAFETY: la source et les adresses de sortie sont valides pendant l'appel.
    let resultat = unsafe {
        D3DCompile(
            SHADER.as_ptr().cast(),
            SHADER.len(),
            None,
            None,
            None,
            entree,
            profil,
            0,
            0,
            &mut code,
            Some(&mut erreurs),
        )
    };
    if let Err(erreur) = resultat {
        let detail = erreurs.as_ref().map(lire).unwrap_or_default();
        bail!("shader refusé : {erreur} {}", String::from_utf8_lossy(&detail));
    }
    Ok(lire(&code.context("shader vide")?))
}

/// Une texture d'un seul niveau, sans accès du CPU.
fn texture(
    appareil: &ID3D11Device,
    format: DXGI_FORMAT,
    (largeur, hauteur): (u32, u32),
    usage: i32,
) -> Result<ID3D11Texture2D> {
    let description = D3D11_TEXTURE2D_DESC {
        Width: largeur,
        Height: hauteur,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: usage as u32,
        ..Default::default()
    };
    let mut texture = None;
    // SAFETY: la description et l'adresse de sortie sont valides pendant l'appel.
    unsafe { appareil.CreateTexture2D(&description, None, Some(&mut texture))? };
    texture.context("texture absente")
}

/// Vue de lecture d'un plan.
fn vue(
    appareil: &ID3D11Device,
    texture: &ID3D11Texture2D,
    format: DXGI_FORMAT,
) -> Result<Option<ID3D11ShaderResourceView>> {
    let description = D3D11_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ViewDimension: D3D_SRV_DIMENSION_TEXTURE2D,
        Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1 },
        },
    };
    let mut vue = None;
    // SAFETY: la description et l'adresse de sortie sont valides pendant l'appel.
    unsafe { appareil.CreateShaderResourceView(texture, Some(&description), Some(&mut vue))? };
    Ok(vue)
}

impl Carte {
    fn new(appareil: ID3D11Device1, contexte: ID3D11DeviceContext1) -> Result<Self> {
        let sommet_compile = compiler(s!("sommet"), s!("vs_4_0"))?;
        let nv12_compile = compiler(s!("pixel_nv12"), s!("ps_4_0"))?;
        let bgra_compile = compiler(s!("pixel_bgra"), s!("ps_4_0"))?;
        let (mut etat, mut sommet, mut nv12, mut bgra, mut filtre) = (None, None, None, None, None);
        // SAFETY: les shaders compilés, les descriptions et les adresses de sortie sont valides
        // pendant chaque appel.
        unsafe {
            appareil.CreateDeviceContextState(
                0,
                &[appareil.GetFeatureLevel()],
                D3D11_SDK_VERSION,
                &ID3D11Device1::IID,
                None,
                Some(&mut etat),
            )?;
            appareil.CreateVertexShader(&sommet_compile, None, Some(&mut sommet))?;
            appareil.CreatePixelShader(&nv12_compile, None, Some(&mut nv12))?;
            appareil.CreatePixelShader(&bgra_compile, None, Some(&mut bgra))?;
            appareil.CreateSamplerState(
                &D3D11_SAMPLER_DESC {
                    Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                    AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                    AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                    MaxLOD: f32::MAX,
                    ..Default::default()
                },
                Some(&mut filtre),
            )?;
        }
        Ok(Self {
            appareil,
            contexte,
            etat: etat.context("état D3D11 absent")?,
            sommet: sommet.context("shader absent")?,
            nv12: nv12.context("shader absent")?,
            bgra: bgra.context("shader absent")?,
            filtre,
            imports: Vec::new(),
            cible: None,
            plans: None,
        })
    }

    fn importer(&mut self, partage: &Arc<OwnedHandle>, format: DXGI_FORMAT) -> Result<usize> {
        if let Some(rang) = self.imports.iter().position(|i| Arc::ptr_eq(&i.partage, partage)) {
            return Ok(rang);
        }
        let plans: &[_] = match format {
            DXGI_FORMAT_NV12 => &[DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM],
            DXGI_FORMAT_B8G8R8A8_UNORM => &[DXGI_FORMAT_B8G8R8A8_UNORM],
            autre => bail!("format {autre:?} non pris en charge"),
        };
        // SAFETY: le descripteur est ouvert, la source le garde avec l'image.
        let texture: ID3D11Texture2D =
            unsafe { self.appareil.OpenSharedResource1(HANDLE(partage.as_raw_handle()))? };
        let vues = plans
            .iter()
            .map(|format| vue(&self.appareil, &texture, *format))
            .collect::<Result<_>>()?;
        if self.imports.len() == IMPORTS_MAX {
            self.imports.remove(0);
        }
        self.imports.push(Import { partage: partage.clone(), verrou: texture.cast()?, vues });
        Ok(self.imports.len() - 1)
    }

    fn envoyer(
        &mut self,
        nv12: &Nv12,
        (largeur, hauteur): (u32, u32),
    ) -> Result<Vec<Option<ID3D11ShaderResourceView>>> {
        if self.cible.as_ref().is_none_or(|cible| cible.taille != (largeur, hauteur)) {
            self.plans = None;
        }
        if self.plans.is_none() {
            let creer = |format, taille| {
                let texture =
                    texture(&self.appareil, format, taille, D3D11_BIND_SHADER_RESOURCE.0)?;
                let vue = vue(&self.appareil, &texture, format)?;
                Ok::<_, anyhow::Error>((texture, vue))
            };
            self.plans = Some([
                creer(DXGI_FORMAT_R8_UNORM, (largeur, hauteur))?,
                creer(DXGI_FORMAT_R8G8_UNORM, (largeur / 2, hauteur / 2))?,
            ]);
        }
        let plans = self.plans.as_ref().context("plans absents")?;
        let lignes = hauteur as usize;
        for ((texture, _), octets, pas, lignes) in [
            (&plans[0], &nv12.y, nv12.pas_y, lignes),
            (&plans[1], &nv12.uv, nv12.pas_uv, lignes / 2),
        ] {
            anyhow::ensure!(octets.len() >= pas as usize * lignes, "plan NV12 trop court");
            // SAFETY: `octets` contient toutes les lignes, vérifié ci-dessus.
            unsafe {
                self.contexte.UpdateSubresource(texture, 0, None, octets.as_ptr().cast(), pas, 0);
            }
        }
        Ok(plans.iter().map(|(_, vue)| vue.clone()).collect())
    }

    /// Une passe de dessin vers la cible. Un seul plan : simple copie.
    fn convertir(
        &mut self,
        vues: &[Option<ID3D11ShaderResourceView>],
        taille: (u32, u32),
    ) -> Result<ID3D11ShaderResourceView> {
        if self.cible.as_ref().is_none_or(|cible| cible.taille != taille) {
            let texture = texture(
                &self.appareil,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                taille,
                (D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE).0,
            )?;
            let mut rendu = None;
            // SAFETY: l'adresse de sortie est valide pendant l'appel.
            unsafe {
                self.appareil.CreateRenderTargetView(&texture, None, Some(&mut rendu))?;
            }
            self.cible = Some(Cible {
                taille,
                rendu: rendu.context("vue absente")?,
                lecture: vue(&self.appareil, &texture, DXGI_FORMAT_B8G8R8A8_UNORM)?
                    .context("vue absente")?,
            });
        }
        let cible = self.cible.as_ref().context("cible absente")?;
        let pixel = if vues.len() == 2 { &self.nv12 } else { &self.bgra };
        let contexte = &self.contexte;
        // SAFETY: tous les objets appartiennent à ce contexte, utilisé seulement par le fil de
        // l'interface. L'état de GPUI est remis à la fin.
        unsafe {
            let mut etat_gpui = None;
            contexte.SwapDeviceContextState(&self.etat, Some(&mut etat_gpui));
            contexte.OMSetRenderTargets(Some(&[Some(cible.rendu.clone())]), None);
            contexte.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: taille.0 as f32,
                Height: taille.1 as f32,
                MaxDepth: 1.,
                ..Default::default()
            }]));
            contexte.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            contexte.VSSetShader(&self.sommet, None);
            contexte.PSSetShader(pixel, None);
            contexte.PSSetSamplers(0, Some(std::slice::from_ref(&self.filtre)));
            contexte.PSSetShaderResources(0, Some(vues));
            contexte.Draw(3, 0);
            // Les textures liées bloqueraient l'écriture suivante.
            contexte.PSSetShaderResources(0, Some(&[None, None]));
            contexte.OMSetRenderTargets(None, None);
            contexte.SwapDeviceContextState(etat_gpui.as_ref(), None);
        }
        Ok(cible.lecture.clone())
    }
}

const SHADER: &str = "
Texture2D premier : register(t0);
Texture2D chroma : register(t1);
SamplerState lineaire : register(s0);

struct Sortie {
    float4 position : SV_Position;
    float2 uv : TEXCOORD0;
};

Sortie sommet(uint i : SV_VertexID) {
    Sortie s;
    s.uv = float2(i & 1, i >> 1) * 2.0;
    s.position = float4(s.uv.x * 2.0 - 1.0, 1.0 - s.uv.y * 2.0, 0.0, 1.0);
    return s;
}

// BT.709, plage limitée.
float4 pixel_nv12(Sortie s) : SV_Target {
    float y = (premier.Sample(lineaire, s.uv).r * 255.0 - 16.0) / 219.0;
    float2 c = (chroma.Sample(lineaire, s.uv).rg * 255.0 - 128.0) / 224.0;
    return float4(y + 1.5748 * c.g, y - 0.1873 * c.r - 0.4681 * c.g, y + 1.8556 * c.r, 1.0);
}

float4 pixel_bgra(Sortie s) : SV_Target {
    return float4(premier.Sample(lineaire, s.uv).rgb, 1.0);
}
";
