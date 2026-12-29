mod fenetre;
mod scene;
use std::sync::Arc;
use wgpu::*;
use winit::window::Window;
const SIZE: Extent3d = Extent3d { width: 1280, height: 600, depth_or_array_layers: 1 };
struct Gpu {
    acteurs: [scene3d::Mouvement; 10],
    dernier: f32,
    d: Device,
    q: Queue,
    p: RenderPipeline,
    buf: Buffer,
    tex: Texture,
    sortie: Option<(Surface<'static>, SurfaceConfiguration, util::TextureBlitter)>,
}
impl Gpu {
    #[allow(clippy::unwrap_used)]
    fn new(window: Option<Arc<Window>>) -> Self {
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
        let surface = window.map(|w| instance.create_surface(w).unwrap());
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            compatible_surface: surface.as_ref(),
            ..Default::default()
        }))
        .unwrap();
        println!("{:?}", adapter.get_info().name);
        let (d, q) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
        let sortie = surface.map(|s| {
            let cfg = s.get_default_config(&adapter, 1280, 600).unwrap();
            s.configure(&d, &cfg);
            let blit = util::TextureBlitter::new(&d, cfg.format);
            (s, cfg, blit)
        });
        let shader = d.create_shader_module(include_wgsl!("salon.wgsl"));
        let format = TextureFormat::Rgba8UnormSrgb;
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
            size: 65536,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self { acteurs: Default::default(), dernier: 0., d, q, p, buf, tex, sortie }
    }
    fn resize(&mut self, w: u32, h: u32) {
        if let Some((s, c, _)) = &mut self.sortie {
            c.width = w.max(1);
            c.height = h.max(1);
            s.configure(&self.d, c);
        }
    }
    fn affiche(&mut self, t: f32, n: usize) {
        let formes = scene::image(t, &mut self.acteurs[..n], (t - self.dernier).clamp(0., 0.1));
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
    }
    fn capture(
        &self,
        sortie: &mut png::Writer<impl std::io::Write>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let buf = self.d.create_buffer(&BufferDescriptor {
            label: None,
            size: 1280 * 600 * 4,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.d.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            self.tex.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &buf,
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
        self.d.poll(PollType::wait_indefinitely())?;
        rx.recv()??;
        sortie.write_image_data(&buf.slice(..).get_mapped_range()?)?;
        Ok(())
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let n = std::env::args().nth(1).and_then(|s| s.parse::<usize>().ok()).unwrap_or(5).clamp(1, 10);
    if std::env::args().any(|a| a == "--mesures") {
        let mut gpu = Gpu::new(None);
        for n in [1, 5, 10] {
            gpu.affiche(0., n);
            gpu.d.poll(PollType::wait_indefinitely())?;
            let debut = std::time::Instant::now();
            for i in 1..=300 {
                gpu.affiche(i as f32 / 30., n);
            }
            gpu.d.poll(PollType::wait_indefinitely())?;
            println!(
                "{n} personnes, {:.3} ms/image hors écran sur 300 images",
                debut.elapsed().as_secs_f64() * 1000. / 300.
            );
        }
    } else if std::env::args().any(|a| a == "--captures") {
        let mut gpu = Gpu::new(None);
        let mut png = png::Encoder::new(
            std::io::BufWriter::new(std::fs::File::create("salon-anime.png")?),
            1280,
            600,
        );
        png.set_color(png::ColorType::Rgba);
        png.set_animated(90, 0)?;
        png.set_frame_delay(1, 15)?;
        png.set_compression(png::Compression::Fast);
        let mut sortie = png.write_header()?;
        for i in 0..90 {
            gpu.affiche(3. + i as f32 / 15., n);
            gpu.capture(&mut sortie)?;
        }
        sortie.finish()?;
    } else {
        fenetre::lance(n);
    }
    Ok(())
}
