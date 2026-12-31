//! Géométries et textures gardées sur le GPU, par identifiant et version.
use std::collections::HashMap;

use wgpu::*;

use crate::{
    geometrie::Geometrie,
    graphe::{Filtre, Texture as Image, numero},
};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Sommet {
    p: [f32; 3],
    n: [f32; 3],
    uv: [f32; 2],
    couleur: [f32; 3],
}
pub const SOMMET: VertexBufferLayout<'static> = VertexBufferLayout {
    array_stride: 44,
    step_mode: VertexStepMode::Vertex,
    attributes: &vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x3],
};

pub struct Maillage {
    version: u32,
    modele: u64,
    pub sommets: Buffer,
    pub indices: Option<Buffer>,
    pub nombre: u32,
    /// Sphère englobante de three.js : centre de la boîte, puis rayon.
    pub centre: glam::DVec3,
    pub rayon: f64,
}
struct Tex {
    version: u32,
    modele: u64,
    /// Change quand la texture du GPU est recréée.
    serie: u64,
    image: Texture,
    vue: TextureView,
    filtre: Sampler,
}
/// Séries des textures de couleur, relief et émission. Zéro : aucune.
pub type Cartes = [u64; 3];

pub struct Ressources {
    pub maillages: HashMap<u64, Maillage>,
    textures: HashMap<u64, Tex>,
    pub groupes: HashMap<Cartes, BindGroup>,
    disposition: BindGroupLayout,
    vide: (TextureView, Sampler),
    reduit: [util::TextureBlitter; 2],
    transit: Vec<u8>,
}

fn format(srgb: bool) -> TextureFormat {
    if srgb { TextureFormat::Rgba8UnormSrgb } else { TextureFormat::Rgba8Unorm }
}
fn taille(l: u32, h: u32) -> Extent3d {
    Extent3d { width: l, height: h, depth_or_array_layers: 1 }
}

/// Remplit `tampon`, recréé seulement s'il est trop petit. Rend vrai s'il a changé.
pub fn verse(d: &Device, q: &Queue, tampon: &mut Buffer, octets: &[u8]) -> bool {
    let change = tampon.size() < octets.len() as u64;
    if change {
        *tampon = d.create_buffer(&BufferDescriptor {
            label: None,
            size: (octets.len() as u64).next_power_of_two(),
            usage: tampon.usage(),
            mapped_at_creation: false,
        });
    }
    q.write_buffer(tampon, 0, octets);
    change
}

impl Ressources {
    pub fn new(d: &Device, q: &Queue, disposition: BindGroupLayout) -> Self {
        let blanc = d.create_texture(&TextureDescriptor {
            label: None,
            size: taille(1, 1),
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: format(false),
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        q.write_texture(blanc.as_image_copy(), &[255; 4], Default::default(), taille(1, 1));
        let vide = (
            blanc.create_view(&Default::default()),
            d.create_sampler(&SamplerDescriptor::default()),
        );
        let reduit = [false, true].map(|s| {
            util::TextureBlitterBuilder::new(d, format(s)).sample_type(FilterMode::Linear).build()
        });
        Self {
            maillages: HashMap::new(),
            textures: HashMap::new(),
            groupes: HashMap::new(),
            disposition,
            vide,
            reduit,
            transit: Vec::new(),
        }
    }

    pub fn oublie(&mut self, modele: u64) {
        self.maillages.retain(|_, m| m.modele != modele);
        let avant = self.textures.len();
        self.textures.retain(|_, t| t.modele != modele);
        if self.textures.len() != avant {
            self.menage();
        }
    }
    /// Retire les groupes dont une texture a disparu.
    fn menage(&mut self) {
        let textures = &self.textures;
        self.groupes
            .retain(|c, _| c.iter().all(|s| *s == 0 || textures.values().any(|t| t.serie == *s)));
    }

    pub fn maillage(
        &mut self,
        d: &Device,
        q: &Queue,
        modele: u64,
        g: &Geometrie,
    ) -> Result<&Maillage, String> {
        let ancien = self.maillages.remove(&g.id);
        let m = match ancien {
            Some(m) if m.version == g.version => Maillage { modele, ..m },
            ancien => {
                let n = g.positions.len();
                if g.indices.iter().flatten().any(|i| *i as usize >= n) {
                    return Err("Géométrie avec un indice hors limites".into());
                }
                self.transit.clear();
                for (i, p) in g.positions.iter().enumerate() {
                    self.transit.extend_from_slice(bytemuck::bytes_of(&Sommet {
                        p: *p,
                        n: g.normales.get(i).copied().unwrap_or_default(),
                        uv: g.uv.get(i).copied().unwrap_or_default(),
                        couleur: g.couleurs.get(i).copied().unwrap_or([1.; 3]),
                    }));
                }
                // À la taille juste : une géométrie bouge, mais ne grandit pas.
                let neuf = |usage, octets: usize| {
                    d.create_buffer(&BufferDescriptor {
                        label: None,
                        size: octets.max(4) as u64,
                        usage: usage | BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    })
                };
                let (mut sommets, indices) = match ancien {
                    Some(m) => (m.sommets, m.indices),
                    None => (neuf(BufferUsages::VERTEX, self.transit.len()), None),
                };
                verse(d, q, &mut sommets, &self.transit);
                let indices = g.indices.as_ref().map(|v| {
                    let mut b = indices.unwrap_or_else(|| neuf(BufferUsages::INDEX, 4 * v.len()));
                    verse(d, q, &mut b, bytemuck::cast_slice(v));
                    b
                });
                let points = || g.positions.iter().map(|p| glam::Vec3::from(*p).as_dvec3());
                let bas = points().reduce(|a, b| a.min(b)).unwrap_or_default();
                let haut = points().reduce(|a, b| a.max(b)).unwrap_or_default();
                let centre = (bas + haut) / 2.;
                Maillage {
                    version: g.version,
                    modele,
                    sommets,
                    nombre: g.indices.as_ref().map_or(n, Vec::len) as u32,
                    indices,
                    centre,
                    rayon: points().map(|p| p.distance_squared(centre)).fold(0., f64::max).sqrt(),
                }
            }
        };
        Ok(self.maillages.entry(g.id).insert_entry(m).into_mut())
    }

    /// Met la texture à jour si besoin et rend sa série.
    pub fn texture(
        &mut self,
        d: &Device,
        q: &Queue,
        enc: &mut CommandEncoder,
        modele: u64,
        t: &Image,
    ) -> Result<u64, String> {
        if let Some(v) = self.textures.get_mut(&t.id) {
            v.modele = modele;
            if v.version == t.version {
                return Ok(v.serie);
            }
        }
        let max = d.limits().max_texture_dimension_2d;
        if t.largeur == 0
            || t.hauteur == 0
            || t.largeur.max(t.hauteur) > max
            || t.pixels.len() as u64 != u64::from(t.largeur) * u64::from(t.hauteur) * 4
        {
            return Err(format!("Texture de {} × {} invalide", t.largeur, t.hauteur));
        }
        let etendue = taille(t.largeur, t.hauteur);
        let garde = self
            .textures
            .get(&t.id)
            .is_some_and(|v| v.image.size() == etendue && v.image.format() == format(t.srgb));
        if !garde {
            let niveaux =
                if t.filtre == Filtre::Proche { 1 } else { t.largeur.max(t.hauteur).ilog2() + 1 };
            let image = d.create_texture(&TextureDescriptor {
                label: None,
                size: etendue,
                mip_level_count: niveaux,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: format(t.srgb),
                usage: TextureUsages::TEXTURE_BINDING
                    | TextureUsages::COPY_DST
                    | TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let (grand, petit) = match t.filtre {
                Filtre::Lisse => (FilterMode::Linear, FilterMode::Linear),
                Filtre::ProcheAgrandi => (FilterMode::Nearest, FilterMode::Linear),
                Filtre::Proche => (FilterMode::Nearest, FilterMode::Nearest),
            };
            let bord = if t.repete { AddressMode::Repeat } else { AddressMode::ClampToEdge };
            let filtre = d.create_sampler(&SamplerDescriptor {
                address_mode_u: bord,
                address_mode_v: bord,
                mag_filter: grand,
                min_filter: petit,
                mipmap_filter: MipmapFilterMode::Linear,
                anisotropy_clamp: if t.filtre == Filtre::Lisse { 4 } else { 1 },
                ..Default::default()
            });
            let vue = image.create_view(&Default::default());
            let tex = Tex { version: 0, modele, serie: numero(), image, vue, filtre };
            if self.textures.insert(t.id, tex).is_some() {
                self.menage();
            }
        }
        let Some(v) = self.textures.get_mut(&t.id) else {
            return Err("Texture perdue".into());
        };
        v.version = t.version;
        q.write_texture(
            v.image.as_image_copy(),
            &t.pixels,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(t.largeur * 4),
                rows_per_image: None,
            },
            etendue,
        );
        let niveau = |i| {
            v.image.create_view(&TextureViewDescriptor {
                base_mip_level: i,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        for i in 1..v.image.mip_level_count() {
            self.reduit[usize::from(t.srgb)].copy(d, enc, &niveau(i - 1), &niveau(i));
        }
        Ok(v.serie)
    }

    /// Prépare le groupe des trois textures d'une matière. `ids` : identifiants, zéro si absente.
    pub fn groupe(&mut self, d: &Device, ids: [u64; 3]) -> Cartes {
        let cle = ids.map(|i| self.textures.get(&i).map_or(0, |t| t.serie));
        if !self.groupes.contains_key(&cle) {
            let v = ids.map(|i| {
                self.textures.get(&i).map_or((&self.vide.0, &self.vide.1), |t| (&t.vue, &t.filtre))
            });
            let entrees: [_; 6] = std::array::from_fn(|i| BindGroupEntry {
                binding: i as u32,
                resource: if i % 2 == 0 {
                    BindingResource::TextureView(v[i / 2].0)
                } else {
                    BindingResource::Sampler(v[i / 2].1)
                },
            });
            let g = d.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &self.disposition,
                entries: &entrees,
            });
            self.groupes.insert(cle, g);
        }
        cle
    }
}
