//! Piste 2 sous Linux : amène une image dans la carte graphique de GPUI et la montre par
//! `paint_image`, grâce au correctif `set_external_texture`.

use std::{any::Any, os::fd::OwnedFd, sync::Arc};

use anyhow::{Context as _, Result, bail, ensure};
use ash::vk;
use gpui_kit::ImageId;
use gpui_renderer_wgpu::{
    set_external_texture,
    wgpu::{self, hal},
};
use media_api::{ContenuImage, DmaBuf, ImageVideo, Nv12};

use super::source::{BGRA, COULEUR, NV12};

/// Au-delà, l'anneau de la source a changé : les plus anciens imports sont oubliés.
const IMPORTS_MAX: usize = 16;

struct Import {
    fd: Arc<OwnedFd>,
    textures: Vec<wgpu::Texture>,
}

pub struct Textures {
    image: ImageId,
    carte: Option<Carte>,
    /// Image lue sans copie par GPUI, à rendre à la source quand la suivante la remplace.
    garde: Option<Arc<dyn Any + Send + Sync>>,
}

struct Carte {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    imports: Vec<Import>,
    conversion: Conversion,
    /// Plans Y et UV des images de la mémoire centrale.
    plans: Option<[wgpu::Texture; 2]>,
}

impl Textures {
    pub fn new(image: ImageId) -> Self {
        Self { image, carte: None, garde: None }
    }

    /// À appeler pendant le dessin, juste avant `paint_image`.
    pub fn presenter(&mut self, image: &ImageVideo) -> Result<()> {
        let (device, queue) = gpui_renderer_wgpu::gpu().context("aucune fenêtre ouverte")?;
        // Après une perte du pilote, tout est à refaire sur la nouvelle carte.
        if self.carte.as_ref().is_none_or(|carte| !Arc::ptr_eq(&carte.device, &device)) {
            self.carte = Some(Carte {
                conversion: Conversion::new(&device),
                device,
                queue,
                imports: Vec::new(),
                plans: None,
            });
        }
        let carte = self.carte.as_mut().context("carte absente")?;
        let mut encodeur = carte.device.create_command_encoder(&Default::default());
        let mut acquisition = None;
        let mut a_rendre = self.garde.take();
        let vue = match &image.contenu {
            ContenuImage::DmaBuf(dmabuf) => {
                let textures = carte.importer(dmabuf, image.largeur, image.hauteur)?;
                acquisition = Some(carte.acquerir(&textures)?);
                match textures.as_slice() {
                    [bgra] => {
                        self.garde = image.garde.clone();
                        bgra.create_view(&Default::default())
                    }
                    [y, uv] => {
                        a_rendre = image.garde.clone();
                        carte.conversion.convertir(&carte.device, &mut encodeur, y, uv)
                    }
                    _ => bail!("format à {} plans", textures.len()),
                }
            }
            ContenuImage::Nv12(nv12) => {
                let [y, uv] = carte.envoyer(nv12, image.largeur, image.hauteur)?;
                carte.conversion.convertir(&carte.device, &mut encodeur, &y, &uv)
            }
        };
        carte.queue.submit(acquisition.into_iter().chain([encodeur.finish()]));
        // Le GPU a fini de lire l'image à rendre quand tout ce qui est déjà envoyé est terminé.
        if a_rendre.is_some() {
            carte.queue.on_submitted_work_done(move || drop(a_rendre));
        }
        set_external_texture(self.image, Some(vue));
        Ok(())
    }
}

impl Drop for Textures {
    fn drop(&mut self) {
        set_external_texture(self.image, None);
    }
}

impl Carte {
    fn importer(
        &mut self,
        dmabuf: &DmaBuf,
        largeur: u32,
        hauteur: u32,
    ) -> Result<Vec<wgpu::Texture>> {
        use wgpu::TextureFormat::{Bgra8Unorm, R8Unorm, Rg8Unorm};
        let formats: &[_] = match dmabuf.fourcc {
            BGRA => &[(Bgra8Unorm, 1)],
            NV12 => &[(R8Unorm, 1), (Rg8Unorm, 2)],
            autre => bail!("format DRM {autre:#x} non pris en charge"),
        };
        ensure!(dmabuf.plans.len() == formats.len(), "{} plans", dmabuf.plans.len());
        let fd = &dmabuf.plans[0].fd;
        if let Some(import) = self.imports.iter().find(|import| Arc::ptr_eq(&import.fd, fd)) {
            return Ok(import.textures.clone());
        }
        let textures = dmabuf
            .plans
            .iter()
            .zip(formats)
            .map(|(plan, (format, division))| {
                let taille = wgpu::Extent3d {
                    width: largeur / division,
                    height: hauteur / division,
                    depth_or_array_layers: 1,
                };
                // SAFETY: le descripteur vient de la source avec sa disposition. Vulkan reçoit sa
                // propre copie. Le contenu est prêt et l'état `RESOURCE` est rendu vrai par
                // `acquerir` avant toute lecture.
                unsafe {
                    let hal = self
                        .device
                        .as_hal::<hal::api::Vulkan>()
                        .context("GPUI n'utilise pas Vulkan")?;
                    let texture = hal.texture_from_dmabuf_fd(
                        plan.fd.try_clone()?,
                        &hal::TextureDescriptor {
                            label: Some("dmabuf"),
                            size: taille,
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format: *format,
                            usage: wgpu::TextureUses::RESOURCE,
                            memory_flags: hal::MemoryFlags::empty(),
                            texture_binding_view_dimension: None,
                            view_formats: vec![],
                        },
                        dmabuf.modificateur,
                        plan.pas.into(),
                        plan.decalage.into(),
                    )?;
                    drop(hal);
                    Ok(self.device.create_texture_from_hal::<hal::api::Vulkan>(
                        texture,
                        &descripteur(taille, *format, wgpu::TextureUsages::TEXTURE_BINDING),
                        wgpu::TextureUses::RESOURCE,
                        true,
                    ))
                }
            })
            .collect::<Result<Vec<_>>>()?;
        if self.imports.len() == IMPORTS_MAX {
            self.imports.remove(0);
        }
        self.imports.push(Import { fd: fd.clone(), textures: textures.clone() });
        Ok(textures)
    }

    /// Reprend les images à la source : sans cette barrière, un pilote peut lire un cache périmé.
    /// wgpu interdit de mêler ses commandes et celles de Vulkan dans un même encodeur.
    fn acquerir(&self, textures: &[wgpu::Texture]) -> Result<wgpu::CommandBuffer> {
        let mut encodeur = self.device.create_command_encoder(&Default::default());
        // SAFETY: l'encodeur ne reçoit que cette barrière. Elle laisse les images dans l'état
        // `RESOURCE` déclaré à wgpu.
        unsafe {
            let hal =
                self.device.as_hal::<hal::api::Vulkan>().context("GPUI n'utilise pas Vulkan")?;
            let barrieres = textures
                .iter()
                .map(|texture| {
                    let image = texture.as_hal::<hal::api::Vulkan>().context("texture perdue")?;
                    Ok(vk::ImageMemoryBarrier::default()
                        .image(image.raw_handle())
                        .subresource_range(COULEUR)
                        .old_layout(vk::ImageLayout::GENERAL)
                        .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                        .dst_access_mask(vk::AccessFlags::SHADER_READ)
                        .src_queue_family_index(vk::QUEUE_FAMILY_EXTERNAL)
                        .dst_queue_family_index(hal.queue_family_index()))
                })
                .collect::<Result<Vec<_>>>()?;
            encodeur.as_hal_mut::<hal::api::Vulkan, _, _>(|commandes| {
                let commandes = commandes.context("encodeur perdu")?;
                hal.raw_device().cmd_pipeline_barrier(
                    commandes.raw_handle(),
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    vk::PipelineStageFlags::FRAGMENT_SHADER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &barrieres,
                );
                anyhow::Ok(())
            })?;
        }
        Ok(encodeur.finish())
    }

    fn envoyer(&mut self, nv12: &Nv12, largeur: u32, hauteur: u32) -> Result<[wgpu::Texture; 2]> {
        use wgpu::{TextureFormat, TextureUsages};
        let taille = |division: u32| wgpu::Extent3d {
            width: largeur / division,
            height: hauteur / division,
            depth_or_array_layers: 1,
        };
        if self.plans.as_ref().is_none_or(|[y, _]| y.size() != taille(1)) {
            let creer = |format, division| {
                self.device.create_texture(&descripteur(
                    taille(division),
                    format,
                    TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
                ))
            };
            self.plans =
                Some([creer(TextureFormat::R8Unorm, 1), creer(TextureFormat::Rg8Unorm, 2)]);
        }
        let plans = self.plans.clone().context("plans absents")?;
        for (texture, octets, pas) in
            [(&plans[0], &nv12.y, nv12.pas_y), (&plans[1], &nv12.uv, nv12.pas_uv)]
        {
            self.queue.write_texture(
                texture.as_image_copy(),
                octets,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(pas),
                    rows_per_image: None,
                },
                texture.size(),
            );
        }
        Ok(plans)
    }
}

fn descripteur(
    taille: wgpu::Extent3d,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("video"),
        size: taille,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    }
}

const SHADER: &str = "
@group(0) @binding(0) var luma: texture_2d<f32>;
@group(0) @binding(1) var chroma: texture_2d<f32>;
@group(0) @binding(2) var lineaire: sampler;

struct Sortie {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn sommet(@builtin(vertex_index) i: u32) -> Sortie {
    let uv = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0;
    return Sortie(vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), uv);
}

// BT.709, plage limitée.
@fragment
fn pixel(entree: Sortie) -> @location(0) vec4<f32> {
    let y = (textureSample(luma, lineaire, entree.uv).r * 255.0 - 16.0) / 219.0;
    let c = (textureSample(chroma, lineaire, entree.uv).rg * 255.0 - 128.0) / 224.0;
    return vec4<f32>(
        y + 1.5748 * c.g,
        y - 0.1873 * c.r - 0.4681 * c.g,
        y + 1.8556 * c.r,
        1.0,
    );
}
";

/// Une passe de dessin NV12 vers RVBA. Une seule cible suffit : la file du GPU garde l'ordre.
struct Conversion {
    pipeline: wgpu::RenderPipeline,
    filtre: wgpu::Sampler,
    cible: Option<wgpu::Texture>,
}

impl Conversion {
    const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

    fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("nv12"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("nv12"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("sommet"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("pixel"),
                compilation_options: Default::default(),
                targets: &[Some(Self::FORMAT.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let filtre = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self { pipeline, filtre, cible: None }
    }

    fn convertir(
        &mut self,
        device: &wgpu::Device,
        encodeur: &mut wgpu::CommandEncoder,
        y: &wgpu::Texture,
        uv: &wgpu::Texture,
    ) -> wgpu::TextureView {
        let cible = match self.cible.take() {
            Some(cible) if cible.size() == y.size() => cible,
            _ => device.create_texture(&descripteur(
                y.size(),
                Self::FORMAT,
                wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            )),
        };
        let vue = cible.create_view(&Default::default());
        let [y, uv] = [y, uv].map(|texture| texture.create_view(&Default::default()));
        let groupe = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("nv12"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&y),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&uv),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.filtre),
                },
            ],
        });
        let mut passe = encodeur.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("nv12"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &vue,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        passe.set_pipeline(&self.pipeline);
        passe.set_bind_group(0, &groupe, &[]);
        passe.draw(0..3, 0..1);
        drop(passe);
        self.cible = Some(cible);
        vue
    }
}
