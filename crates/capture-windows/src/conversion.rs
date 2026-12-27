//! Réduction et changement de format par le processeur vidéo D3D11.

use crate::{calcul::zone, gpu::Gpu};
use anyhow::{Context, Result, bail};
use media_api::{ErreurMedia, Nv12};
use std::{
    mem::{ManuallyDrop, take},
    slice,
};
use windows::{
    Win32::{
        Foundation::RECT,
        Graphics::{
            Direct3D11::{
                D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_TEX2D_ARRAY_VPOV,
                D3D11_TEXTURE2D_DESC, D3D11_VIDEO_COLOR, D3D11_VIDEO_COLOR_0,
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
                DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709, DXGI_FORMAT,
                DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_NV12, DXGI_RATIONAL,
            },
        },
    },
    core::Interface,
};

/// Lit du BGRA, écrit du BGRA ou du NV12 (BT.709, plage réduite).
pub struct Convertisseur {
    gpu: Gpu,
    video: ID3D11VideoDevice,
    contexte: ID3D11VideoContext1,
    etage: Option<Etage>,
    /// Une vue par texture de sortie, créée à la première rencontre.
    vues: Vec<(ID3D11Texture2D, u32, ID3D11VideoProcessorOutputView)>,
    /// Copie intermédiaire, seulement si le processeur vidéo refuse la texture d'entrée.
    relais: Option<ID3D11Texture2D>,
}

struct Etage {
    entree: (u32, u32),
    sortie: (u32, u32),
    format: DXGI_FORMAT,
    enumerateur: ID3D11VideoProcessorEnumerator,
    processeur: ID3D11VideoProcessor,
}

impl Convertisseur {
    pub fn nouveau(gpu: &Gpu) -> Result<Self> {
        let sans_video =
            |_| ErreurMedia::NonPrisEnCharge("la carte graphique ne traite pas la vidéo".into());
        Ok(Self {
            video: gpu.appareil.cast().map_err(sans_video)?,
            contexte: gpu.contexte.cast().map_err(sans_video)?,
            gpu: gpu.clone(),
            etage: None,
            vues: vec![],
            relais: None,
        })
    }

    /// `contenu` : partie utile de `source`, en haut à gauche. `sortie` : partie de `cible` à
    /// remplir, avec des bandes noires si les proportions diffèrent.
    pub fn convertir(
        &mut self,
        source: &ID3D11Texture2D,
        contenu: (u32, u32),
        (cible, tranche): (&ID3D11Texture2D, u32),
        sortie: (u32, u32),
    ) -> Result<()> {
        let (d, dc) = (description(source), description(cible));
        self.preparer((d.Width, d.Height), sortie, dc.Format)?;
        let etage = self.etage.as_ref().context("processeur vidéo absent")?;

        let directe = match self.relais {
            None => Some(self.vue_entree(etage, source)),
            Some(_) => None,
        };
        let entree = match directe {
            Some(Ok(vue)) => vue,
            refus => {
                if let Some(Err(e)) = refus {
                    tracing::info!(
                        "texture refusée par le processeur vidéo, copie ajoutée : {e:#}"
                    );
                    self.relais = Some(self.gpu.texture((d.Width, d.Height), d.Format)?);
                }
                let relais = self.relais.as_ref().context("copie intermédiaire absente")?;
                // SAFETY: mêmes format et taille, `preparer` jette le relais quand la taille change.
                unsafe { self.gpu.contexte.CopyResource(relais, source) };
                self.vue_entree(etage, relais)?
            }
        };
        let vue_sortie = self.vue_sortie(cible, tranche, dc.ArraySize)?;
        let etage = self.etage.as_ref().context("processeur vidéo absent")?;

        let contenu = (contenu.0.clamp(1, d.Width), contenu.1.clamp(1, d.Height));
        let z = zone(contenu, sortie);
        let source = rectangle(0, 0, contenu.0, contenu.1);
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
            self.contexte.VideoProcessorBlt(p, &vue_sortie, 0, slice::from_ref(&flux))
        };
        // Sans cette ligne, chaque image laisserait fuir une vue et sa texture.
        drop(ManuallyDrop::into_inner(take(&mut flux.pInputSurface)));
        resultat.context("VideoProcessorBlt")
    }

    fn preparer(
        &mut self,
        entree: (u32, u32),
        sortie: (u32, u32),
        format: DXGI_FORMAT,
    ) -> Result<()> {
        let pret = |e: &Etage| (e.entree, e.sortie, e.format) == (entree, sortie, format);
        if self.etage.as_ref().is_some_and(pret) {
            return Ok(());
        }
        self.vues.clear();
        self.relais = None;
        // Sans effet ici : une image entre, une image sort.
        let cadence = DXGI_RATIONAL { Numerator: 60, Denominator: 1 };
        let contenu = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: cadence,
            InputWidth: entree.0,
            InputHeight: entree.1,
            OutputFrameRate: cadence,
            OutputWidth: sortie.0,
            OutputHeight: sortie.1,
            Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
        };
        // SAFETY: la description est complète et vit pendant l'appel.
        let enumerateur = unsafe { self.video.CreateVideoProcessorEnumerator(&contenu) }
            .context("CreateVideoProcessorEnumerator")?;
        for (format, sens) in [
            (DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_INPUT),
            (format, D3D11_VIDEO_PROCESSOR_FORMAT_SUPPORT_OUTPUT),
        ] {
            // SAFETY: l'énumérateur est valide.
            let permis = unsafe { enumerateur.CheckVideoProcessorFormat(format) }
                .context("CheckVideoProcessorFormat")?;
            if permis & sens.0 as u32 == 0 {
                bail!(ErreurMedia::NonPrisEnCharge(format!(
                    "le processeur vidéo de la carte refuse le format {}",
                    format.0
                )));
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
        let couleurs = if format == DXGI_FORMAT_NV12 {
            DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709
        } else {
            DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709
        };
        let tout = rectangle(0, 0, sortie.0, sortie.1);
        // SAFETY: le processeur est valide, les pointeurs visent des valeurs locales.
        unsafe {
            let (c, p) = (&self.contexte, &processeur);
            c.VideoProcessorSetOutputTargetRect(p, true, Some(&tout));
            c.VideoProcessorSetOutputBackgroundColor(p, false, &noir);
            c.VideoProcessorSetOutputColorSpace1(p, couleurs);
            c.VideoProcessorSetStreamColorSpace1(p, 0, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
            c.VideoProcessorSetStreamFrameFormat(p, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
            // Pas de retouche automatique du pilote.
            c.VideoProcessorSetStreamAutoProcessingMode(p, 0, false);
        }
        self.etage = Some(Etage { entree, sortie, format, enumerateur, processeur });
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
        tranches: u32,
    ) -> Result<ID3D11VideoProcessorOutputView> {
        if let Some((.., vue)) = self.vues.iter().find(|(t, n, _)| t == texture && *n == tranche) {
            return Ok(vue.clone());
        }
        let description = if tranches > 1 {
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

/// Images NV12 en mémoire centrale, pour l'encodage logiciel et les aperçus.
pub struct Memoire {
    gpu: Gpu,
    convertisseur: Convertisseur,
    /// Texture dessinée par la carte, puis sa copie lisible par le CPU.
    textures: Option<((u32, u32), ID3D11Texture2D, ID3D11Texture2D)>,
}

impl Memoire {
    pub fn nouvelle(gpu: &Gpu) -> Result<Self> {
        let convertisseur = Convertisseur::nouveau(gpu)?;
        Ok(Self { gpu: gpu.clone(), convertisseur, textures: None })
    }

    pub fn convertir(
        &mut self,
        source: &ID3D11Texture2D,
        contenu: (u32, u32),
        taille: (u32, u32),
    ) -> Result<Nv12> {
        let (_, dessin, copie) = match self.textures.take_if(|t| t.0 == taille) {
            Some(t) => self.textures.insert(t),
            None => self.textures.insert((
                taille,
                self.gpu.texture(taille, DXGI_FORMAT_NV12)?,
                self.gpu.texture_lisible(taille, DXGI_FORMAT_NV12)?,
            )),
        };
        self.convertisseur.convertir(source, contenu, (dessin, 0), taille)?;
        let mut acces = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: les deux textures ont les mêmes format et taille. La lecture reste ouverte
        // jusqu'à Unmap ; le plan UV suit le plan Y après `hauteur` lignes de `RowPitch` octets, et
        // les deux font une hauteur et demie de lignes.
        unsafe {
            self.gpu.contexte.CopyResource(&*copie, &*dessin);
            self.gpu
                .contexte
                .Map(&*copie, 0, D3D11_MAP_READ, 0, Some(&mut acces))
                .context("Map")?;
            let pas = acces.RowPitch as usize;
            let octets =
                slice::from_raw_parts(acces.pData.cast::<u8>(), pas * taille.1 as usize * 3 / 2);
            let nv12 = depuis_lignes(octets, pas, taille);
            self.gpu.contexte.Unmap(&*copie, 0);
            Ok(nv12)
        }
    }
}

/// `octets` : plan Y puis plan UV, en lignes de `pas` octets. Tailles paires.
pub fn depuis_lignes(octets: &[u8], pas: usize, (largeur, hauteur): (u32, u32)) -> Nv12 {
    let (y, uv) = octets.split_at(pas * hauteur as usize);
    let serrer = |plan: &[u8], lignes: u32| {
        let mut serre = Vec::with_capacity((largeur * lignes) as usize);
        for ligne in plan.chunks(pas).take(lignes as usize) {
            serre.extend_from_slice(&ligne[..largeur as usize]);
        }
        serre
    };
    Nv12 { y: serrer(y, hauteur), pas_y: largeur, uv: serrer(uv, hauteur / 2), pas_uv: largeur }
}

fn description(texture: &ID3D11Texture2D) -> D3D11_TEXTURE2D_DESC {
    let mut d = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: la texture est vivante, la sortie est locale.
    unsafe { texture.GetDesc(&mut d) };
    d
}

fn rectangle(x: u32, y: u32, largeur: u32, hauteur: u32) -> RECT {
    RECT {
        left: x as i32,
        top: y as i32,
        right: (x + largeur) as i32,
        bottom: (y + hauteur) as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lignes_serrees() {
        // 4 x 2 pixels, lignes de 6 octets dont 2 de bourrage (0).
        let octets = [1, 2, 3, 4, 0, 0, 5, 6, 7, 8, 0, 0, 9, 10, 11, 12, 0, 0];
        let nv12 = depuis_lignes(&octets, 6, (4, 2));
        assert_eq!((nv12.y, nv12.pas_y), (vec![1, 2, 3, 4, 5, 6, 7, 8], 4));
        assert_eq!((nv12.uv, nv12.pas_uv), (vec![9, 10, 11, 12], 4));
    }
}
