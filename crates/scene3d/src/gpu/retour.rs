//! Retour des pixels vers le processeur, sans attente.
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

use wgpu::*;

pub const FORMAT: TextureFormat = TextureFormat::Bgra8Unorm;

/// Horodatages du GPU : début, puis fin des ombres, matières, fourrure, transparents et copie.
pub const BORNES: usize = 6;
pub type Bornes = [u64; BORNES];
const PIED: u64 = size_of::<Bornes>() as u64;

const LIBRE: u8 = 0;
const EN_VOL: u8 = 1;
const PRET: u8 = 2;
const RATE: u8 = 3;

/// Un tampon de lecture. Les derniers octets portent les horodatages du GPU.
pub struct Retour {
    tampon: Option<Buffer>,
    etat: Arc<AtomicU8>,
    pub numero: u64,
    taille: [u32; 2],
    opaque: bool,
}
impl Retour {
    pub fn new() -> Self {
        Self {
            tampon: None,
            etat: Arc::new(AtomicU8::new(LIBRE)),
            numero: 0,
            taille: [0; 2],
            opaque: true,
        }
    }
    pub fn taille(&self) -> [u32; 2] {
        self.taille
    }
    pub fn libre(&self) -> bool {
        self.etat.load(Ordering::Acquire) == LIBRE
    }
    pub fn fini(&self) -> bool {
        self.etat.load(Ordering::Acquire) >= PRET
    }
    fn ligne(l: u32) -> u32 {
        (l * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT)
    }
    /// Ajoute la copie de `source` (et des horodatages) à l'encodeur.
    pub fn copie(
        &mut self,
        d: &Device,
        enc: &mut CommandEncoder,
        source: &Texture,
        temps: Option<&(QuerySet, Buffer, f32)>,
        opaque: bool,
    ) {
        self.taille = [source.width(), source.height()];
        self.opaque = opaque;
        let ligne = Self::ligne(self.taille[0]);
        let pixels = u64::from(ligne) * u64::from(self.taille[1]);
        // Un tampon bien trop grand est rendu : une fenêtre agrandie puis réduite ne garde rien.
        let tampon = self
            .tampon
            .take()
            .filter(|t| (pixels + PIED..=4 * pixels + 65536).contains(&t.size()))
            .unwrap_or_else(|| {
                d.create_buffer(&BufferDescriptor {
                    label: Some("retour"),
                    size: pixels + PIED,
                    usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                })
            });
        enc.copy_texture_to_buffer(
            source.as_image_copy(),
            TexelCopyBufferInfo {
                buffer: &tampon,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(ligne),
                    rows_per_image: None,
                },
            },
            source.size(),
        );
        if let Some((requetes, t, _)) = temps {
            enc.write_timestamp(requetes, BORNES as u32 - 1);
            enc.resolve_query_set(requetes, 0..BORNES as u32, t, 0);
            enc.copy_buffer_to_buffer(t, 0, &tampon, pixels, PIED);
        }
        self.tampon = Some(tampon);
    }
    /// À appeler après l'envoi des commandes.
    pub fn demande(&mut self) {
        let Some(t) = &self.tampon else { return };
        self.etat.store(EN_VOL, Ordering::Release);
        let etat = self.etat.clone();
        t.map_async(MapMode::Read, .., move |r| {
            etat.store(if r.is_ok() { PRET } else { RATE }, Ordering::Release);
        });
    }
    /// Rend le tampon sans le lire.
    pub fn jette(&mut self) {
        match self.etat.swap(LIBRE, Ordering::AcqRel) {
            LIBRE => {}
            PRET => {
                if let Some(t) = &self.tampon {
                    t.unmap();
                }
            }
            // Lecture ratée ou jamais finie : ce tampon ne resservira pas.
            _ => {
                self.tampon = None;
                self.etat = Arc::new(AtomicU8::new(LIBRE));
            }
        }
    }
    /// Pixels BVRA de haut en bas et horodatages bruts, puis libère le tampon.
    pub fn lit(&mut self) -> Result<(Vec<u8>, Bornes), String> {
        if self.etat.load(Ordering::Acquire) != PRET {
            self.jette();
            return Err("Lecture de l'image impossible".into());
        }
        let r = self.pixels();
        self.jette();
        r
    }
    fn pixels(&self) -> Result<(Vec<u8>, Bornes), String> {
        let t = self.tampon.as_ref().ok_or("Aucune image")?;
        let vue = t.get_mapped_range(..).map_err(|e| e.to_string())?;
        let [l, h] = self.taille.map(|v| v as usize);
        let ligne = Self::ligne(self.taille[0]) as usize;
        let mut sortie = Vec::with_capacity(l * h * 4);
        for y in 0..h {
            sortie.extend_from_slice(&vue[y * ligne..y * ligne + l * 4]);
        }
        if !self.opaque {
            for p in sortie.as_chunks_mut::<4>().0 {
                let a = u32::from(p[3]);
                if a > 0 && a < 255 {
                    for c in &mut p[..3] {
                        *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
                    }
                }
            }
        }
        let pied = h * ligne;
        Ok((sortie, bytemuck::pod_read_unaligned(&vue[pied..pied + PIED as usize])))
    }
}
