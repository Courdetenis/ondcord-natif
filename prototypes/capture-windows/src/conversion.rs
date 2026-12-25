//! Passage en NV12 et réduction par le processeur vidéo D3D11, vers des textures prêtes à encoder.

use crate::{
    calcul::zone,
    gpu::Gpu,
    note,
    source::{Image, creer_texture},
};
use anyhow::{Context, Result, bail};
use std::mem::{ManuallyDrop, take};
use windows::{
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct3D11::{
                D3D11_BIND_RENDER_TARGET, D3D11_BIND_VIDEO_ENCODER, D3D11_BOX,
                D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
                D3D11_TEX2D_ARRAY_VPOV, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
                D3D11_USAGE_STAGING, D3D11_VIDEO_COLOR, D3D11_VIDEO_COLOR_0,
                D3D11_VIDEO_COLOR_RGBA, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                D3D11_VIDEO_PROCESSOR_CONTENT_DESC, D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_INPUT,
                D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_OUTPUT, D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC,
                D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC, D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0,
                D3D11_VIDEO_PROCESSOR_STREAM, D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
                D3D11_VPIV_DIMENSION_TEXTURE2D, D3D11_VPOV_DIMENSION_TEXTURE2D,
                D3D11_VPOV_DIMENSION_TEXTURE2DARRAY, ID3D11Texture2D, ID3D11VideoContext1,
                ID3D11VideoDevice, ID3D11VideoProcessor, ID3D11VideoProcessorEnumerator,
                ID3D11VideoProcessorInputView, ID3D11VideoProcessorOutputView,
            },
            Dxgi::Common::{
                DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709,
                DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709, DXGI_FORMAT_B8G8R8A8_UNORM,
                DXGI_FORMAT_NV12, DXGI_RATIONAL,
            },
        },
        Media::MediaFoundation::{
            IMFAttributes, IMFDXGIBuffer, IMFDXGIDeviceManager, IMFMediaType, IMFSample,
            IMFVideoSampleAllocatorEx, MF_E_SAMPLEALLOCATOR_EMPTY, MF_SA_D3D11_BINDFLAGS,
            MF_SA_D3D11_USAGE, MFCreateAttributes, MFCreateVideoSampleAllocatorEx,
        },
    },
    core::Interface,
};

/// Textures NV12 que l'encodeur peut tenir en même temps, environ 3 Mo chacune en 1080p.
const RESERVE: u32 = 16;

pub struct Convertisseur {
    gpu: Gpu,
    video: ID3D11VideoDevice,
    contexte: ID3D11VideoContext1,
    etage: Option<Etage>,
    /// L'allocateur réutilise ses textures : une vue par texture, créée à la première rencontre.
    vues: Vec<(ID3D11Texture2D, u32, ID3D11VideoProcessorOutputView)>,
    /// Copie intermédiaire, seulement si le processeur vidéo refuse la texture de la capture.
    relais: Option<ID3D11Texture2D>,
    reserve: IMFVideoSampleAllocatorEx,
    sortie: (u32, u32),
    images_par_seconde: u32,
}

struct Etage {
    entree: (u32, u32),
    enumerateur: ID3D11VideoProcessorEnumerator,
    processeur: ID3D11VideoProcessor,
}

impl Convertisseur {
    /// `format` est le type d'entrée accepté par l'encodeur.
    pub fn nouveau(
        gpu: &Gpu,
        gestionnaire: &IMFDXGIDeviceManager,
        format: &IMFMediaType,
        sortie: (u32, u32),
        images_par_seconde: u32,
    ) -> Result<Self> {
        Ok(Self {
            video: gpu.appareil.cast().context("ID3D11VideoDevice")?,
            contexte: gpu.contexte.cast().context("ID3D11VideoContext1")?,
            gpu: gpu.clone(),
            etage: None,
            vues: vec![],
            relais: None,
            reserve: creer_reserve(gestionnaire, format)?,
            sortie,
            images_par_seconde,
        })
    }

    /// `None` : l'encodeur tient encore toutes les textures.
    pub fn convertir(&mut self, image: &Image) -> Result<Option<IMFSample>> {
        // SAFETY: l'allocateur est initialisé.
        let echantillon = match unsafe { self.reserve.AllocateSample() } {
            Err(e) if e.code() == MF_E_SAMPLEALLOCATOR_EMPTY => return Ok(None),
            autre => autre.context("AllocateSample")?,
        };
        let (cible, tranche) = texture_de(&echantillon)?;

        let mut description = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: la texture est vivante, la sortie est locale.
        unsafe { image.texture.GetDesc(&mut description) };
        self.preparer((description.Width, description.Height))?;
        let etage = self.etage.as_ref().context("processeur vidéo absent")?;

        let entree = match (&self.relais, self.vue_entree(etage, &image.texture)) {
            (None, Ok(vue)) => vue,
            (relais, essai) => {
                let relais = match (relais, essai) {
                    (Some(relais), _) => relais.clone(),
                    (None, erreur) => {
                        note!(
                            "Le processeur vidéo refuse la texture de la capture, copie par la \
                             carte graphique ajoutée : {:#}",
                            erreur.err().context("sans erreur")?
                        );
                        creer_texture(&self.gpu, description.Width, description.Height)?
                    }
                };
                // SAFETY: mêmes format et taille, `preparer` jette le relais quand la taille change.
                unsafe { self.gpu.contexte.CopyResource(&relais, &image.texture) };
                let vue = self.vue_entree(etage, &relais)?;
                self.relais = Some(relais);
                vue
            }
        };
        let sortie = self.vue_sortie(&cible, tranche)?;
        let etage = self.etage.as_ref().context("processeur vidéo absent")?;

        let z = zone((image.largeur, image.hauteur), self.sortie);
        let source = rectangle(0, 0, image.largeur, image.hauteur);
        let destination = rectangle(z.x, z.y, z.largeur, z.hauteur);
        let mut flux = D3D11_VIDEO_PROCESSOR_STREAM {
            Enable: true.into(),
            pInputSurface: ManuallyDrop::new(Some(entree)),
            ..Default::default()
        };
        // SAFETY: les vues et le processeur viennent du même appareil et sont vivants. Les
        // rectangles tiennent dans les textures.
        let resultat = unsafe {
            let p = &etage.processeur;
            self.contexte.VideoProcessorSetStreamSourceRect(p, 0, true, Some(&source));
            self.contexte.VideoProcessorSetStreamDestRect(p, 0, true, Some(&destination));
            self.contexte.VideoProcessorBlt(p, &sortie, 0, std::slice::from_ref(&flux))
        };
        // Sans cette ligne, chaque image laisserait fuir une vue et sa texture.
        drop(ManuallyDrop::into_inner(take(&mut flux.pInputSurface)));
        resultat.context("VideoProcessorBlt")?;
        Ok(Some(echantillon))
    }

    fn preparer(&mut self, entree: (u32, u32)) -> Result<()> {
        if self.etage.as_ref().is_some_and(|e| e.entree == entree) {
            return Ok(());
        }
        self.vues.clear();
        self.relais = None;
        let cadence = DXGI_RATIONAL { Numerator: self.images_par_seconde, Denominator: 1 };
        let contenu = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: cadence,
            InputWidth: entree.0,
            InputHeight: entree.1,
            OutputFrameRate: cadence,
            OutputWidth: self.sortie.0,
            OutputHeight: self.sortie.1,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
        };
        // SAFETY: la description est complète et vit pendant l'appel.
        let enumerateur = unsafe { self.video.CreateVideoProcessorEnumerator(&contenu) }
            .context("CreateVideoProcessorEnumerator")?;
        for (format, sens, nom) in [
            (DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_INPUT, "BGRA lu"),
            (DXGI_FORMAT_NV12, D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_OUTPUT, "NV12 écrit"),
        ] {
            // SAFETY: l'énumérateur est valide.
            let permis = unsafe { enumerateur.CheckVideoProcessorFormat(format) }
                .context("CheckVideoProcessorFormat")?;
            if permis & sens.0 as u32 == 0 {
                bail!("le processeur vidéo ne prend pas en charge : {nom}");
            }
        }
        // SAFETY: l'énumérateur vient de cet appareil, la conversion 0 existe toujours.
        let processeur = unsafe { self.video.CreateVideoProcessor(&enumerateur, 0) }
            .context("CreateVideoProcessor")?;
        let noir = D3D11_VIDEO_COLOR {
            Anonymous: D3D11_VIDEO_COLOR_0 {
                RGBA: D3D11_VIDEO_COLOR_RGBA { R: 0.0, G: 0.0, B: 0.0, A: 1.0 },
            },
        };
        let tout = rectangle(0, 0, self.sortie.0, self.sortie.1);
        // SAFETY: le processeur est valide, les pointeurs visent des valeurs locales.
        unsafe {
            let (c, p) = (&self.contexte, &processeur);
            c.VideoProcessorSetOutputTargetRect(p, true, Some(&tout));
            c.VideoProcessorSetOutputBackgroundColor(p, false, &noir);
            c.VideoProcessorSetOutputColorSpace1(p, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);
            c.VideoProcessorSetStreamColorSpace1(p, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
            c.VideoProcessorSetStreamFrameFormat(p, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
            // Pas de retouche automatique du pilote.
            c.VideoProcessorSetStreamAutoProcessingMode(p, 0, false);
        }
        self.etage = Some(Etage { entree, enumerateur, processeur });
        Ok(())
    }

    fn vue_entree(
        &self,
        etage: &Etage,
        texture: &ID3D11Texture2D,
    ) -> Result<ID3D11VideoProcessorInputView> {
        let description = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
            FourCC: 0,
            ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
            ..Default::default()
        };
        let mut vue = None;
        // SAFETY: la texture et l'énumérateur sont vivants, la sortie est locale.
        unsafe {
            self.video.CreateVideoProcessorInputView(
                texture,
                &etage.enumerateur,
                &description,
                Some(&mut vue),
            )
        }
        .context("CreateVideoProcessorInputView")?;
        vue.context("CreateVideoProcessorInputView n'a rien rendu")
    }

    fn vue_sortie(
        &mut self,
        texture: &ID3D11Texture2D,
        tranche: u32,
    ) -> Result<ID3D11VideoProcessorOutputView> {
        if let Some((.., vue)) = self.vues.iter().find(|(t, n, _)| t == texture && *n == tranche) {
            return Ok(vue.clone());
        }
        let mut d = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: la texture est vivante, la sortie est locale.
        unsafe { texture.GetDesc(&mut d) };
        let description = if d.ArraySize > 1 {
            D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2DARRAY,
                Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                    Texture2DArray: D3D11_TEX2D_ARRAY_VPOV {
                        MipSlice: 0,
                        FirstArraySlice: tranche,
                        ArraySize: 1,
                    },
                },
            }
        } else {
            D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                ..Default::default()
            }
        };
        let etage = self.etage.as_ref().context("processeur vidéo absent")?;
        let mut vue = None;
        // SAFETY: la texture et l'énumérateur sont vivants, la sortie est locale.
        unsafe {
            self.video.CreateVideoProcessorOutputView(
                texture,
                &etage.enumerateur,
                &description,
                Some(&mut vue),
            )
        }
        .context("CreateVideoProcessorOutputView")?;
        let vue = vue.context("CreateVideoProcessorOutputView n'a rien rendu")?;
        self.vues.push((texture.clone(), tranche, vue.clone()));
        Ok(vue)
    }
}

impl Drop for Convertisseur {
    fn drop(&mut self) {
        // SAFETY: l'allocateur est valide et ne sert plus.
        let _ = unsafe { self.reserve.UninitializeSampleAllocator() };
    }
}

fn creer_reserve(
    gestionnaire: &IMFDXGIDeviceManager,
    format: &IMFMediaType,
) -> Result<IMFVideoSampleAllocatorEx> {
    let rendu = D3D11_BIND_RENDER_TARGET.0 as u32;
    let mut erreur = None;
    // Certains pilotes refusent la seconde liaison sur une texture où l'on dessine.
    for liaisons in [rendu | D3D11_BIND_VIDEO_ENCODER.0 as u32, rendu] {
        let mut brute = std::ptr::null_mut();
        // SAFETY: l'IID est celui du type lu juste après, `from_raw` prend la référence rendue.
        let reserve = unsafe {
            MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut brute)
                .context("MFCreateVideoSampleAllocatorEx")?;
            IMFVideoSampleAllocatorEx::from_raw(brute)
        };
        let mut attributs: Option<IMFAttributes> = None;
        // SAFETY: toutes les interfaces sont valides, la sortie est locale.
        let essai = unsafe {
            reserve.SetDirectXManager(gestionnaire).context("SetDirectXManager")?;
            MFCreateAttributes(&mut attributs, 2).context("MFCreateAttributes")?;
            let attributs = attributs.context("MFCreateAttributes n'a rien rendu")?;
            attributs.SetUINT32(&MF_SA_D3D11_USAGE, D3D11_USAGE_DEFAULT.0 as u32)?;
            attributs.SetUINT32(&MF_SA_D3D11_BINDFLAGS, liaisons)?;
            reserve.InitializeSampleAllocatorEx(4, RESERVE, &attributs, format)
        };
        match essai {
            Ok(()) => {
                note!("Textures NV12 : liaisons {liaisons:#x}");
                return Ok(reserve);
            }
            Err(e) => {
                note!("Textures NV12 refusées avec les liaisons {liaisons:#x} : {e}");
                erreur = Some(e);
            }
        }
    }
    Err(erreur.context("aucun essai")?).context("InitializeSampleAllocatorEx")
}

pub fn texture_de(echantillon: &IMFSample) -> Result<(ID3D11Texture2D, u32)> {
    // SAFETY: l'échantillon vient de l'allocateur : il a un tampon, qui contient une texture D3D11.
    unsafe {
        let tampon = echantillon.GetBufferByIndex(0).context("GetBufferByIndex")?;
        // Certains encodeurs lisent cette longueur, laissée à zéro par l'allocateur.
        if let Ok(longueur) = tampon.GetMaxLength() {
            let _ = tampon.SetCurrentLength(longueur);
        }
        let dxgi: IMFDXGIBuffer = tampon.cast().context("IMFDXGIBuffer")?;
        let mut brute = std::ptr::null_mut();
        dxgi.GetResource(&ID3D11Texture2D::IID, &mut brute).context("GetResource")?;
        let texture = ID3D11Texture2D::from_raw(brute);
        Ok((texture, dxgi.GetSubresourceIndex().context("GetSubresourceIndex")?))
    }
}

fn rectangle(x: u32, y: u32, largeur: u32, hauteur: u32) -> RECT {
    RECT {
        left: x as i32,
        top: y as i32,
        right: (x + largeur) as i32,
        bottom: (y + hauteur) as i32,
    }
}

/// Relit (Y, U, V) aux points donnés. Pour le diagnostic seulement : copie vers le CPU.
pub fn relire(gpu: &Gpu, echantillon: &IMFSample, points: &[(u32, u32)]) -> Result<Vec<[u8; 3]>> {
    let (texture, tranche) = texture_de(echantillon)?;
    let mut d = D3D11_TEXTURE2D_DESC::default();
    let mut copie = None;
    let mut acces = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: la copie a le format et la taille de la source. Chaque point est vérifié avant la
    // lecture ; le plan UV suit le plan Y après `Height` lignes de `RowPitch` octets.
    unsafe {
        texture.GetDesc(&mut d);
        d.ArraySize = 1;
        d.Usage = D3D11_USAGE_STAGING;
        d.BindFlags = 0;
        d.MiscFlags = 0;
        d.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        gpu.appareil.CreateTexture2D(&d, None, Some(&mut copie)).context("copie de lecture")?;
        let copie = copie.context("CreateTexture2D n'a rien rendu")?;
        let tout = D3D11_BOX { right: d.Width, bottom: d.Height, back: 1, ..Default::default() };
        gpu.contexte.CopySubresourceRegion(&copie, 0, 0, 0, 0, &texture, tranche, Some(&tout));
        gpu.contexte.Map(&copie, 0, D3D11_MAP_READ, 0, Some(&mut acces)).context("Map")?;
        let (base, pas) = (acces.pData.cast::<u8>(), acces.RowPitch as usize);
        let valeurs = points
            .iter()
            .filter(|(x, y)| *x < d.Width && *y < d.Height)
            .map(|&(x, y)| {
                let (x, y) = (x as usize, y as usize);
                let uv = base.add((d.Height as usize + y / 2) * pas + (x & !1));
                [*base.add(y * pas + x), *uv, *uv.add(1)]
            })
            .collect();
        gpu.contexte.Unmap(&copie, 0);
        Ok(valeurs)
    }
}
