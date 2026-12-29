use crate::scene;
use std::collections::HashMap;
use wgpu::*;
const SIZE: Extent3d = Extent3d { width: 1280, height: 600, depth_or_array_layers: 1 };
pub struct Rendu {
    acteurs: HashMap<i64, scene::Acteur>,
    lecture: Buffer,
    dernier: f32,
    d: Device,
    q: Queue,
    p: RenderPipeline,
    buf: Buffer,
    tex: Texture,
    sortie: Option<(Surface<'static>, SurfaceConfiguration, util::TextureBlitter)>,
}
impl Rendu {
    /// Crée la cible hors écran et son tampon de lecture une seule fois.
    pub fn new() -> Result<Self, String> {
        Self::avec_surface(Instance::new(InstanceDescriptor::new_without_display_handle()), None)
    }
    /// Pour la fenêtre autonome du prototype.
    pub fn avec_surface(
        instance: Instance,
        surface: Option<Surface<'static>>,
    ) -> Result<Self, String> {
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            compatible_surface: surface.as_ref(),
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let (d, q) = pollster::block_on(adapter.request_device(&Default::default()))
            .map_err(|e| e.to_string())?;
        let sortie = if let Some(s) = surface {
            let cfg = s.get_default_config(&adapter, 1280, 600).ok_or("Surface incompatible")?;
            s.configure(&d, &cfg);
            let blit = util::TextureBlitter::new(&d, cfg.format);
            Some((s, cfg, blit))
        } else {
            None
        };
        let shader = d.create_shader_module(include_wgsl!("salon.wgsl"));
        let format = TextureFormat::Bgra8UnormSrgb;
        let tex = d.create_texture(&TextureDescriptor {
            label: None,
            size: SIZE,
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::COPY_SRC
                | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let p = d.create_render_pipeline(&RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(VertexBufferLayout {
                    array_stride: 32,
                    step_mode: VertexStepMode::Instance,
                    attributes: &vertex_attr_array![0=>Float32x4,1=>Float32x4],
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let buf = d.create_buffer(&BufferDescriptor {
            label: None,
            size: 131072,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let lecture = d.create_buffer(&BufferDescriptor {
            label: Some("Lecture BGRA"),
            size: 1280 * 600 * 4,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Ok(Self { acteurs: Default::default(), dernier: 0., lecture, d, q, p, buf, tex, sortie })
    }
    pub fn attendre(&self) -> Result<(), String> {
        self.d.poll(PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        Ok(())
    }
    /// Renvoie des pixels opaques BGRA 1280 × 600, rangés de haut en bas.
    /// Les triplets portent l'identifiant stable, la voix (0 à 1) et la couleur 0xRRGGBB.
    pub fn image(
        &mut self,
        t: f32,
        personnes: &[(i64, f32, u32)],
        nuit: bool,
        campement: bool,
    ) -> Result<Vec<u8>, String> {
        self.dessine(t, personnes, nuit, campement)?;
        self.pixels()
    }
    pub fn resize(&mut self, w: u32, h: u32) {
        if let Some((s, c, _)) = &mut self.sortie {
            c.width = w.max(1);
            c.height = h.max(1);
            s.configure(&self.d, c);
        }
    }
    pub fn dessine(
        &mut self,
        t: f32,
        personnes: &[(i64, f32, u32)],
        nuit: bool,
        campement: bool,
    ) -> Result<(), String> {
        if personnes.len() > 10 || !t.is_finite() {
            return Err("Effectif ou temps de scène invalide".into());
        }
        let formes = scene::image(
            t,
            &mut self.acteurs,
            (t - self.dernier).clamp(0., 0.1),
            personnes,
            nuit,
            campement,
        );
        if std::mem::size_of_val(formes.as_slice()) as u64 > self.buf.size() {
            return Err("Capacité de la scène dépassée".into());
        }
        self.dernier = t;
        self.q.write_buffer(&self.buf, 0, bytemuck::cast_slice(&formes));
        let mut enc = self.d.create_command_encoder(&Default::default());
        let view = self.tex.create_view(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.p);
            pass.set_vertex_buffer(0, self.buf.slice(..));
            pass.draw(0..6, 0..formes.len() as u32);
        }
        if let Some((s, c, blit)) = &self.sortie {
            match s.get_current_texture() {
                CurrentSurfaceTexture::Success(frame)
                | CurrentSurfaceTexture::Suboptimal(frame) => {
                    blit.copy(
                        &self.d,
                        &mut enc,
                        &view,
                        &frame.texture.create_view(&Default::default()),
                    );
                    self.q.submit([enc.finish()]);
                    self.q.present(frame);
                }
                CurrentSurfaceTexture::Lost | CurrentSurfaceTexture::Outdated => {
                    s.configure(&self.d, c)
                }
                _ => (),
            }
        } else {
            self.q.submit([enc.finish()]);
        }
        Ok(())
    }
    pub fn pixels(&self) -> Result<Vec<u8>, String> {
        let buf = &self.lecture;
        let mut enc = self.d.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            self.tex.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: buf,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(5120),
                    rows_per_image: None,
                },
            },
            SIZE,
        );
        self.q.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        buf.slice(..).map_async(MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.attendre()?;
        rx.recv().map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
        let pixels =
            buf.slice(..).get_mapped_range().map(|vue| vue.to_vec()).map_err(|e| e.to_string());
        buf.unmap();
        pixels
    }
}
