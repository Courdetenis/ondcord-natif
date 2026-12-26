//! Tient lieu de décodeur matériel : un second périphérique Vulkan dessine chaque image dans un
//! anneau de DMA-BUF, comme le feraient PipeWire ou un décodeur vidéo.

use std::{
    os::fd::{FromRawFd as _, OwnedFd},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
};

use anyhow::{Context as _, Result, anyhow, ensure};
use ash::{ext, khr, vk};
use media_api::{ContenuImage, DmaBuf, ImageVideo, PlanDmaBuf};

use crate::{
    mesures::maintenant_us,
    mire::{self, HAUTEUR, LARGEUR},
};

pub const BGRA: u32 = u32::from_le_bytes(*b"XR24");
pub const NV12: u32 = u32::from_le_bytes(*b"NV12");

const PLACES: usize = 4;

struct Plan {
    image: vk::Image,
    vue: vk::ImageView,
    taille: vk::Extent2D,
}

struct Place {
    plans: Vec<Plan>,
    commandes: vk::CommandBuffer,
    dmabuf: DmaBuf,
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

pub struct SourceDmaBuf {
    _entree: ash::Entry,
    appareil: ash::Device,
    file: vk::Queue,
    famille: u32,
    barriere: vk::Fence,
    places: Vec<Place>,
    libres: Receiver<usize>,
    retour: Sender<usize>,
    nv12: bool,
}

impl SourceDmaBuf {
    /// `acceptes` : modificateurs que l'afficheur sait lire. Vide s'il les accepte tous.
    pub fn new(nv12: bool, acceptes: &[u64]) -> Result<Self> {
        // SAFETY: les objets Vulkan sont créés, utilisés et gardés dans cette structure, qui vit
        // jusqu'à la fin du programme. Les pointeurs des `push_next` vivent le temps de l'appel.
        unsafe {
            let entree = ash::Entry::load()?;
            let application = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_3);
            let instance = entree.create_instance(
                &vk::InstanceCreateInfo::default().application_info(&application),
                None,
            )?;
            let carte = instance
                .enumerate_physical_devices()?
                .into_iter()
                .min_by_key(|carte| {
                    match instance.get_physical_device_properties(*carte).device_type {
                        vk::PhysicalDeviceType::DISCRETE_GPU => 0,
                        vk::PhysicalDeviceType::INTEGRATED_GPU => 1,
                        _ => 2,
                    }
                })
                .context("aucune carte Vulkan")?;
            let famille = instance
                .get_physical_device_queue_family_properties(carte)
                .iter()
                .position(|f| f.queue_flags.contains(vk::QueueFlags::GRAPHICS))
                .context("aucune file graphique")? as u32;
            let extensions = [
                khr::external_memory_fd::NAME.as_ptr(),
                ext::external_memory_dma_buf::NAME.as_ptr(),
                ext::image_drm_format_modifier::NAME.as_ptr(),
            ];
            let files = [vk::DeviceQueueCreateInfo::default()
                .queue_family_index(famille)
                .queue_priorities(&[1.0])];
            let mut vulkan_1_3 =
                vk::PhysicalDeviceVulkan13Features::default().dynamic_rendering(true);
            let appareil = instance.create_device(
                carte,
                &vk::DeviceCreateInfo::default()
                    .queue_create_infos(&files)
                    .enabled_extension_names(&extensions)
                    .push_next(&mut vulkan_1_3),
                None,
            )?;
            let file = appareil.get_device_queue(famille, 0);
            let reserve = appareil.create_command_pool(
                &vk::CommandPoolCreateInfo::default()
                    .queue_family_index(famille)
                    .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                None,
            )?;
            let commandes = appareil.allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(reserve)
                    .command_buffer_count(PLACES as u32),
            )?;
            let barriere = appareil.create_fence(&vk::FenceCreateInfo::default(), None)?;

            let fabrique = Fabrique { instance: &instance, carte, appareil: &appareil };
            let (retour, libres) = channel();
            let mut places = Vec::new();
            for (indice, commandes) in commandes.into_iter().enumerate() {
                places.push(fabrique.place(nv12, acceptes, commandes)?);
                retour.send(indice)?;
            }
            Ok(Self {
                _entree: entree,
                appareil,
                file,
                famille,
                barriere,
                places,
                libres,
                retour,
                nv12,
            })
        }
    }

    /// `None` si l'afficheur garde encore toutes les places.
    pub fn produire(&mut self, numero: u64) -> Result<Option<ImageVideo>> {
        let Ok(indice) = self.libres.try_recv() else {
            return Ok(None);
        };
        let place = &self.places[indice];
        self.dessiner(place, numero)?;
        Ok(Some(ImageVideo {
            largeur: LARGEUR,
            hauteur: HAUTEUR,
            horodatage_us: maintenant_us(),
            contenu: ContenuImage::DmaBuf(place.dmabuf.clone()),
            garde: Some(Arc::new(Garde { place: indice, retour: self.retour.clone() })),
        }))
    }

    fn dessiner(&self, place: &Place, numero: u64) -> Result<()> {
        let (appareil, commandes) = (&self.appareil, place.commandes);
        // SAFETY: la place est libre : ni ce périphérique ni l'afficheur ne lisent ces images. La
        // barrière garantit que le dessin est fini avant de donner l'image.
        unsafe {
            appareil.begin_command_buffer(
                commandes,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )?;
            for (rang, plan) in place.plans.iter().enumerate() {
                let barriere = vk::ImageMemoryBarrier::default()
                    .image(plan.image)
                    .subresource_range(COULEUR)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED);
                appareil.cmd_pipeline_barrier(
                    commandes,
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[barriere
                        .old_layout(vk::ImageLayout::UNDEFINED)
                        .new_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                        .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)],
                );
                let zone = vk::Rect2D { offset: vk::Offset2D::default(), extent: plan.taille };
                let cible = [vk::RenderingAttachmentInfo::default()
                    .image_view(plan.vue)
                    .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                    .load_op(vk::AttachmentLoadOp::DONT_CARE)
                    .store_op(vk::AttachmentStoreOp::STORE)];
                appareil.cmd_begin_rendering(
                    commandes,
                    &vk::RenderingInfo::default()
                        .render_area(zone)
                        .layer_count(1)
                        .color_attachments(&cible),
                );
                let echelle = LARGEUR / plan.taille.width;
                for r in mire::rects(numero) {
                    let [rouge, vert, bleu] = r.rvb;
                    let [y, cb, cr] = mire::yuv(r.rvb);
                    let couleur = match (self.nv12, rang) {
                        (false, _) => [rouge, vert, bleu, 255],
                        (true, 0) => [y, 0, 0, 255],
                        (true, _) => [cb, cr, 0, 255],
                    };
                    let rect = vk::Rect2D {
                        offset: vk::Offset2D {
                            x: (r.x / echelle) as i32,
                            y: (r.y / echelle) as i32,
                        },
                        extent: vk::Extent2D { width: r.l / echelle, height: r.h / echelle },
                    };
                    appareil.cmd_clear_attachments(
                        commandes,
                        &[vk::ClearAttachment {
                            aspect_mask: vk::ImageAspectFlags::COLOR,
                            color_attachment: 0,
                            clear_value: vk::ClearValue {
                                color: vk::ClearColorValue {
                                    float32: couleur.map(|c| f32::from(c) / 255.),
                                },
                            },
                        }],
                        &[vk::ClearRect { rect, base_array_layer: 0, layer_count: 1 }],
                    );
                }
                appareil.cmd_end_rendering(commandes);
                // Rend l'image à l'extérieur : l'afficheur la reprend en `GENERAL`.
                appareil.cmd_pipeline_barrier(
                    commandes,
                    vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                    vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[barriere
                        .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                        .new_layout(vk::ImageLayout::GENERAL)
                        .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                        .src_queue_family_index(self.famille)
                        .dst_queue_family_index(vk::QUEUE_FAMILY_EXTERNAL)],
                );
            }
            appareil.end_command_buffer(commandes)?;
            appareil.queue_submit(
                self.file,
                &[vk::SubmitInfo::default().command_buffers(&[commandes])],
                self.barriere,
            )?;
            appareil.wait_for_fences(&[self.barriere], true, 1_000_000_000)?;
            appareil.reset_fences(&[self.barriere])?;
        }
        Ok(())
    }
}

pub const COULEUR: vk::ImageSubresourceRange = vk::ImageSubresourceRange {
    aspect_mask: vk::ImageAspectFlags::COLOR,
    base_mip_level: 0,
    level_count: 1,
    base_array_layer: 0,
    layer_count: 1,
};

struct Fabrique<'a> {
    instance: &'a ash::Instance,
    carte: vk::PhysicalDevice,
    appareil: &'a ash::Device,
}

impl Fabrique<'_> {
    fn place(&self, nv12: bool, acceptes: &[u64], commandes: vk::CommandBuffer) -> Result<Place> {
        let mut acceptes = acceptes.to_vec();
        let formats: &[(vk::Format, u32)] = if nv12 {
            &[(vk::Format::R8_UNORM, 1), (vk::Format::R8G8_UNORM, 2)]
        } else {
            &[(vk::Format::B8G8R8A8_UNORM, 1)]
        };
        let (mut plans, mut plans_dmabuf) = (Vec::new(), Vec::new());
        for (format, division) in formats {
            let taille = vk::Extent2D { width: LARGEUR / division, height: HAUTEUR / division };
            let (plan, dmabuf, modificateur) = self.plan(*format, taille, &acceptes)?;
            // Tous les plans d'une image partagent le même modificateur.
            acceptes = vec![modificateur];
            plans.push(plan);
            plans_dmabuf.push(dmabuf);
        }
        let dmabuf = DmaBuf {
            fourcc: if nv12 { NV12 } else { BGRA },
            modificateur: acceptes[0],
            plans: plans_dmabuf,
        };
        Ok(Place { plans, commandes, dmabuf })
    }

    fn modificateurs(&self, format: vk::Format, acceptes: &[u64]) -> Vec<u64> {
        let lire = |liste: &mut vk::DrmFormatModifierPropertiesListEXT<'_>| {
            let mut proprietes = vk::FormatProperties2::default().push_next(liste);
            // SAFETY: `carte` vient de cette instance.
            unsafe {
                self.instance.get_physical_device_format_properties2(
                    self.carte,
                    format,
                    &mut proprietes,
                )
            };
        };
        let mut liste = vk::DrmFormatModifierPropertiesListEXT::default();
        lire(&mut liste);
        let mut proprietes = vec![
            vk::DrmFormatModifierPropertiesEXT::default();
            liste.drm_format_modifier_count as usize
        ];
        let mut liste = vk::DrmFormatModifierPropertiesListEXT::default()
            .drm_format_modifier_properties(&mut proprietes);
        lire(&mut liste);
        let voulu = vk::FormatFeatureFlags::COLOR_ATTACHMENT
            | vk::FormatFeatureFlags::SAMPLED_IMAGE
            | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR;
        proprietes
            .iter()
            .filter(|p| {
                p.drm_format_modifier_plane_count == 1
                    && p.drm_format_modifier_tiling_features.contains(voulu)
                    && (acceptes.is_empty() || acceptes.contains(&p.drm_format_modifier))
            })
            .map(|p| p.drm_format_modifier)
            .collect()
    }

    fn plan(
        &self,
        format: vk::Format,
        taille: vk::Extent2D,
        acceptes: &[u64],
    ) -> Result<(Plan, PlanDmaBuf, u64)> {
        let appareil = self.appareil;
        // SAFETY: tous les objets viennent de cet appareil et vivent autant que lui. Les structures
        // des `push_next` vivent le temps de chaque appel. Le descripteur exporté n'appartient
        // qu'à `OwnedFd`.
        unsafe {
            let modificateurs = self.modificateurs(format, acceptes);
            ensure!(!modificateurs.is_empty(), "aucun modificateur commun pour {format:?}");
            let mut liste = vk::ImageDrmFormatModifierListCreateInfoEXT::default()
                .drm_format_modifiers(&modificateurs);
            let mut externe = vk::ExternalMemoryImageCreateInfo::default()
                .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
            let image = appareil.create_image(
                &vk::ImageCreateInfo::default()
                    .image_type(vk::ImageType::TYPE_2D)
                    .format(format)
                    .extent(taille.into())
                    .mip_levels(1)
                    .array_layers(1)
                    .samples(vk::SampleCountFlags::TYPE_1)
                    .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
                    .usage(vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED)
                    .push_next(&mut externe)
                    .push_next(&mut liste),
                None,
            )?;
            let besoins = appareil.get_image_memory_requirements(image);
            let memoires = self.instance.get_physical_device_memory_properties(self.carte);
            let genre = (0..memoires.memory_type_count)
                .find(|i| {
                    besoins.memory_type_bits >> i & 1 == 1
                        && memoires.memory_types[*i as usize]
                            .property_flags
                            .contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
                })
                .ok_or_else(|| anyhow!("aucune mémoire vidéo pour {format:?}"))?;
            let mut dediee = vk::MemoryDedicatedAllocateInfo::default().image(image);
            let mut export = vk::ExportMemoryAllocateInfo::default()
                .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
            let memoire = appareil.allocate_memory(
                &vk::MemoryAllocateInfo::default()
                    .allocation_size(besoins.size)
                    .memory_type_index(genre)
                    .push_next(&mut dediee)
                    .push_next(&mut export),
                None,
            )?;
            appareil.bind_image_memory(image, memoire, 0)?;
            let vue = appareil.create_image_view(
                &vk::ImageViewCreateInfo::default()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(format)
                    .subresource_range(COULEUR),
                None,
            )?;
            let descripteur = khr::external_memory_fd::Device::new(self.instance, appareil)
                .get_memory_fd(
                    &vk::MemoryGetFdInfoKHR::default()
                        .memory(memoire)
                        .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT),
                )?;
            let descripteur = OwnedFd::from_raw_fd(descripteur);
            let mut choisi = vk::ImageDrmFormatModifierPropertiesEXT::default();
            ext::image_drm_format_modifier::Device::new(self.instance, appareil)
                .get_image_drm_format_modifier_properties(image, &mut choisi)?;
            let disposition = appareil.get_image_subresource_layout(
                image,
                vk::ImageSubresource {
                    aspect_mask: vk::ImageAspectFlags::MEMORY_PLANE_0_EXT,
                    ..Default::default()
                },
            );
            let dmabuf = PlanDmaBuf {
                fd: Arc::new(descripteur),
                decalage: disposition.offset as u32,
                pas: disposition.row_pitch as u32,
            };
            Ok((Plan { image, vue, taille }, dmabuf, choisi.drm_format_modifier))
        }
    }
}
