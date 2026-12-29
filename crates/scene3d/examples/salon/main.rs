mod fenetre;
use std::sync::Arc;
use winit::window::Window;

struct Gpu {
    rendu: scene3d::Rendu,
    nuit: bool,
    campement: bool,
}

impl Gpu {
    #[allow(clippy::expect_used)]
    fn new(window: Option<Arc<Window>>) -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = window.map(|w| instance.create_surface(w).expect("Création de la surface"));
        Self {
            rendu: scene3d::Rendu::avec_surface(instance, surface)
                .expect("Initialisation du rendu"),
            nuit: !std::env::args().any(|a| a == "--jour"),
            campement: std::env::args().any(|a| a == "--campement"),
        }
    }
    fn resize(&mut self, w: u32, h: u32) {
        self.rendu.resize(w, h);
    }
    fn affiche(&mut self, t: f32, n: usize) {
        let cycle = t % 20.;
        let personnes: Vec<_> = (0..n)
            .map(|i| {
                let voix = if cycle > 4. && i == (cycle / 4.) as usize % n {
                    0.54 + 0.38 * (t * 16.).sin()
                } else {
                    0.
                };
                (i as i64, voix, [0xff70a6, 0x637bff, 0xff9036, 0xf5b23a, 0x4ad8ee][i % 5])
            })
            .collect();
        if let Err(e) = self.rendu.dessine(t, &personnes, self.nuit, self.campement) {
            eprintln!("{e}");
        }
    }
    fn capture(
        &self,
        sortie: &mut png::Writer<impl std::io::Write>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut pixels = self.rendu.pixels()?;
        for p in pixels.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
        sortie.write_image_data(&pixels)?;
        Ok(())
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let n = std::env::args().nth(1).and_then(|s| s.parse::<usize>().ok()).unwrap_or(5).clamp(1, 10);
    if std::env::args().any(|a| a == "--image") {
        let mut gpu = Gpu::new(None);
        let chemin = if gpu.campement { "campement.png" } else { "salon.png" };
        let mut png =
            png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(chemin)?), 1280, 600);
        png.set_color(png::ColorType::Rgba);
        let mut sortie = png.write_header()?;
        for i in 0..30 {
            gpu.affiche(3. + i as f32 / 30., n);
        }
        gpu.capture(&mut sortie)?;
        sortie.finish()?;
    } else if std::env::args().any(|a| a == "--mesures") {
        let mut gpu = Gpu::new(None);
        for n in [1, 5, 10] {
            gpu.affiche(0., n);
            gpu.rendu.attendre()?;
            let debut = std::time::Instant::now();
            for i in 1..=300 {
                gpu.affiche(i as f32 / 30., n);
            }
            gpu.rendu.attendre()?;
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
