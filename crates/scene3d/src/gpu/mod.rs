//! Rendu d'une `graphe::Vue`, aux mêmes calculs que three.js r160.
mod environnement;
mod ressources;
mod retour;
#[cfg(test)]
mod tests;
mod tuyaux;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use glam::{DMat3, DMat4, DVec3, Vec3};
use wgpu::*;

use crate::graphe::{Cote, Genre, Lumiere, Materiau, Modele, Objet, Vue};
use ressources::{Cartes, Ressources, verse};
use retour::{BORNES, Bornes, FORMAT, Retour};
use tuyaux::{Cle, Forme, LISSAGE, Melange, PROFONDEUR, Tuyaux};

const RENDU: &str = concat!(include_str!("cube.wgsl"), include_str!("rendu.wgsl"));
/// Place d'un objet ou d'une matière : l'alignement le plus exigeant des cartes graphiques.
const PAS: usize = 256;
const MAX_DIRS: usize = 4;
const MAX_PONCT: usize = 16;
const MAX_HEMIS: usize = 4;
/// `renderOrder` du nuage de particules.
const ORDRE_POINTS: i32 = 20;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Qualite {
    /// Taille maximale de la carte d'ombre, zéro pour aucune ombre.
    pub ombres: u32,
    /// Part des couches de fourrure, de 0 à 1.
    pub fourrure: f32,
    /// Résolution interne, de 0,25 à 1.
    pub echelle: f32,
}
impl Default for Qualite {
    fn default() -> Self {
        Self { ombres: 2048, fourrure: 1., echelle: 1. }
    }
}

/// Millisecondes de la carte graphique pour chaque partie de l'image.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Durees {
    pub ombres: f32,
    pub matieres: f32,
    pub fourrure: f32,
    /// Transparents, particules et réunion des échantillons du lissage.
    pub fin: f32,
    /// Vers la mémoire du processeur.
    pub copie: f32,
}
impl Durees {
    pub fn total(&self) -> f32 {
        self.ombres + self.matieres + self.fourrure + self.fin + self.copie
    }
}

type V4 = [f32; 4];
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Image {
    vue: [V4; 4],
    proj: [V4; 4],
    ombre: [V4; 4],
    camera: V4,
    ambiante: V4,
    brume: V4,
    reglages: V4,
    nombres: [u32; 4],
    hemis: [[V4; 3]; MAX_HEMIS],
    dirs: [[V4; 2]; MAX_DIRS],
    ponct: [[V4; 2]; MAX_PONCT],
}
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ObjetGpu {
    monde: [V4; 4],
    mv: [V4; 4],
    normales: [V4; 3],
}
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct MateriauGpu {
    couleur: V4,
    emission: V4,
    lustre: V4,
    surface: V4,
    irisation: V4,
    lueur: V4,
    rep: V4,
    divers: V4,
    visage: V4,
    drapeaux: [u32; 4],
}

/// Un appel de dessin.
struct Trace {
    ordre: i32,
    /// Modèle puis matière, l'ordre de création de three.js.
    rang: [u32; 2],
    z: f64,
    noeud: u32,
    objet: u32,
    mat: u32,
    cle: Cle,
    cartes: Cartes,
    geo: u64,
    instances: u32,
}

struct Cible {
    taille: [u32; 2],
    /// Numéro de la dernière image dessinée ici.
    vue_le: u64,
    lisse: TextureView,
    profondeur: TextureView,
    image: Texture,
    vue: TextureView,
}

pub struct Rendu {
    pub qualite: Qualite,
    d: Device,
    q: Queue,
    carte: String,
    logiciel: bool,
    erreur: Arc<Mutex<Option<String>>>,
    env: TextureView,
    env_filtre: Sampler,
    ombre_filtre: Sampler,
    disposition_image: BindGroupLayout,
    disposition_objet: BindGroupLayout,
    tampon_image: Buffer,
    tampon_objets: Buffer,
    tampon_mats: Buffer,
    tampon_points: Buffer,
    groupe_ombre: BindGroup,
    groupe_objet: BindGroup,
    /// Carte d'ombre et groupe de l'image, par taille.
    ombres: HashMap<u32, (TextureView, BindGroup)>,
    tuyaux: Tuyaux,
    ressources: Ressources,
    cibles: Vec<Cible>,
    agrandit: util::TextureBlitter,
    /// Le premier sert à `image`, les autres tournent.
    retours: [Retour; 4],
    numero: u64,
    /// Requêtes, tampon et nanosecondes par unité.
    temps: Option<(QuerySet, Buffer, f32)>,
    durees: Option<Durees>,
    // Listes gardées d'une image à l'autre pour ne rien allouer.
    objets: Vec<u8>,
    mats: Vec<u8>,
    opaques: Vec<Trace>,
    transparents: Vec<Trace>,
    portent: Vec<Trace>,
}

fn srgb(c: [f32; 3]) -> [f32; 3] {
    c.map(|v| if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(0.41666) - 0.055 })
}
fn v4(c: [f32; 3], w: f32) -> V4 {
    [c[0], c[1], c[2], w]
}
fn fois(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|v| v * k)
}

/// Ajoute une place alignée et rend son décalage.
fn range<T: bytemuck::Pod>(liste: &mut Vec<u8>, v: &T) -> u32 {
    let debut = liste.len();
    liste.extend_from_slice(bytemuck::bytes_of(v));
    liste.resize(debut + PAS, 0);
    debut as u32
}

/// Plans du champ, profondeur dans [0, 1].
struct Champ([glam::DVec4; 6]);
impl Champ {
    fn new(m: DMat4) -> Self {
        let l = [0, 1, 2, 3].map(|i| m.row(i));
        Self([l[3] + l[0], l[3] - l[0], l[3] + l[1], l[3] - l[1], l[2], l[3] - l[2]])
    }
    fn touche(&self, c: DVec3, r: f64) -> bool {
        self.0.iter().all(|p| p.dot(c.extend(1.)) >= -r * p.truncate().length())
    }
}

/// Nombre de dessins de la maille : les couches de fourrure gardées, au moins deux.
fn couches(m: &Materiau, qualite: &Qualite) -> u32 {
    match m.genre {
        Genre::Fourrure { couches, .. } => {
            ((couches as f32 * qualite.fourrure.clamp(0., 1.)).round() as u32).max(2)
        }
        _ => 1,
    }
}

fn materiau(m: &Materiau, qualite: &Qualite) -> MateriauGpu {
    let rep = |c: Option<crate::graphe::Carte>| c.map_or([1.; 2], |c| c.rep);
    let (longueur, densite, visage) = match m.genre {
        Genre::Fourrure { longueur, densite, visage, .. } => (longueur, densite, visage),
        Genre::Coque { epaisseur } => (epaisseur, 0., [0.; 4]),
        _ => (0., 0., [0.; 4]),
    };
    // `ShaderMaterial` : ni brume ni alpha.
    let brut = matches!(m.genre, Genre::Coque { .. } | Genre::Fourrure { .. });
    let opaque = !m.transparent && !m.additif;
    let drapeaux = [
        m.carte.is_some(),
        m.relief.is_some(),
        m.carte_emission.is_some(),
        m.facettes,
        m.couleurs_sommets,
        m.brume && !brut,
        opaque,
        m.lueur.is_some(),
    ];
    let drapeaux = drapeaux.iter().enumerate().fold(0, |v, (i, b)| v | u32::from(*b) << i);
    let ([a, b], [c, d]) = (rep(m.carte), rep(m.relief));
    let [e, f] = rep(m.carte_emission);
    MateriauGpu {
        couleur: v4(m.couleur, m.opacite),
        emission: v4(fois(m.emission, m.force_emission), m.env),
        lustre: v4(fois(m.couleur_lustre, m.lustre), m.rugosite_lustre),
        surface: [m.rugosite, m.metal, m.vernis, m.rugosite_vernis],
        irisation: [m.irisation, m.ior_irisation, m.epaisseur_irisation[1], m.force_relief],
        lueur: v4(m.lueur.unwrap_or_default(), m.alpha_test),
        rep: [a, b, c, d],
        divers: [e, f, longueur, densite],
        visage,
        drapeaux: [drapeaux, couches(m, qualite), 0, 0],
    }
}

fn entree(binding: u32, visibility: ShaderStages, ty: BindingType) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry { binding, visibility, ty, count: None }
}
fn uniforme(decale: bool, taille: usize) -> BindingType {
    BindingType::Buffer {
        ty: BufferBindingType::Uniform,
        has_dynamic_offset: decale,
        min_binding_size: BufferSize::new(taille as u64),
    }
}
fn image_2d(sample_type: TextureSampleType) -> BindingType {
    BindingType::Texture {
        sample_type,
        view_dimension: TextureViewDimension::D2,
        multisampled: false,
    }
}

impl Rendu {
    /// Ouvre la carte graphique et prépare l'environnement. À faire une seule fois.
    pub fn new() -> Result<Self, String> {
        // Chaque interface graphique ouverte garde son pilote en mémoire, 40 Mo sous Windows pour
        // DirectX et OpenGL : les autres ne se chargent que si la première ne trouve rien.
        let cherche = |interfaces| {
            let mut d = InstanceDescriptor::new_without_display_handle();
            d.backends = interfaces;
            let instance = Instance::new(d);
            pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
                power_preference: PowerPreference::HighPerformance,
                ..Default::default()
            }))
        };
        // `WGPU_BACKEND` impose une interface, pour les essais.
        let adapter = match Backends::from_env() {
            Some(b) => cherche(b),
            None => match cherche(Backends::VULKAN | Backends::METAL) {
                Ok(a) if a.get_info().device_type != DeviceType::Cpu => Ok(a),
                _ => cherche(Backends::all()),
            },
        }
        .map_err(|e| e.to_string())?;
        // Les horodatages au milieu d'une passe manquent à certaines cartes : tout ou rien.
        let chrono = Features::TIMESTAMP_QUERY
            | Features::TIMESTAMP_QUERY_INSIDE_ENCODERS
            | Features::TIMESTAMP_QUERY_INSIDE_PASSES;
        let chrono = if adapter.features().contains(chrono) { chrono } else { Features::empty() };
        let (d, q) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            label: Some("scene3d"),
            required_features: chrono,
            // Petits blocs : la réserve par défaut double à chaque fois, jusqu'à dépasser de 70 Mo
            // les besoins de la scène, et ne se rend qu'une fois un bloc entièrement vide.
            memory_hints: MemoryHints::Manual {
                suballocated_device_memory_block_size: 4 << 20..8 << 20,
            },
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        // Sans cela, une erreur de validation arrêterait toute l'application.
        let erreur = Arc::new(Mutex::new(None));
        let note = erreur.clone();
        d.on_uncaptured_error(Arc::new(move |e: Error| {
            if let Ok(mut n) = note.lock() {
                n.get_or_insert_with(|| e.to_string());
            }
        }));
        let info = adapter.get_info();

        let disposition = |entries: &[_]| {
            d.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries })
        };
        let (vf, f) = (ShaderStages::VERTEX_FRAGMENT, ShaderStages::FRAGMENT);
        let filtrable = image_2d(TextureSampleType::Float { filterable: true });
        let lineaire = BindingType::Sampler(SamplerBindingType::Filtering);
        let disposition_image = disposition(&[
            entree(0, vf, uniforme(false, size_of::<Image>())),
            entree(1, f, filtrable),
            entree(2, f, lineaire),
            entree(3, f, image_2d(TextureSampleType::Depth)),
            entree(4, f, BindingType::Sampler(SamplerBindingType::Comparison)),
        ]);
        let disposition_ombre = disposition(&[entree(0, vf, uniforme(false, size_of::<Image>()))]);
        let disposition_objet = disposition(&[
            entree(0, vf, uniforme(true, size_of::<ObjetGpu>())),
            entree(1, vf, uniforme(true, size_of::<MateriauGpu>())),
        ]);
        let disposition_cartes = disposition(
            &[0, 1, 2, 3, 4, 5]
                .map(|i| entree(i, f, if i % 2 == 0 { filtrable } else { lineaire })),
        );
        let tampon = |size: usize, usage| {
            d.create_buffer(&BufferDescriptor {
                label: None,
                size: size as u64,
                usage: usage | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let tampon_image = tampon(size_of::<Image>(), BufferUsages::UNIFORM);
        let tampon_objets = tampon(256 * PAS, BufferUsages::UNIFORM);
        let tampon_mats = tampon(256 * PAS, BufferUsages::UNIFORM);
        let groupe_ombre = d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &disposition_ombre,
            entries: &[BindGroupEntry { binding: 0, resource: tampon_image.as_entire_binding() }],
        });
        let lineaire = SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        };
        let temps = (!chrono.is_empty()).then(|| {
            let requetes = d.create_query_set(&QuerySetDescriptor {
                label: None,
                ty: QueryType::Timestamp,
                count: BORNES as u32,
            });
            let b =
                tampon(size_of::<Bornes>(), BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC);
            (requetes, b, q.get_timestamp_period())
        });
        Ok(Self {
            qualite: Qualite::default(),
            carte: format!("{} ({})", info.name, info.backend),
            logiciel: info.device_type == DeviceType::Cpu,
            erreur,
            env: environnement::cree(&d, &q),
            env_filtre: d.create_sampler(&lineaire),
            ombre_filtre: d.create_sampler(&SamplerDescriptor {
                compare: Some(CompareFunction::LessEqual),
                ..lineaire
            }),
            groupe_objet: Self::lie_objets(&d, &disposition_objet, &tampon_objets, &tampon_mats),
            tuyaux: Tuyaux::new(
                &d,
                &disposition_image,
                &disposition_ombre,
                &disposition_objet,
                &disposition_cartes,
            ),
            ressources: Ressources::new(&d, &q, disposition_cartes),
            disposition_image,
            disposition_objet,
            tampon_image,
            tampon_objets,
            tampon_mats,
            tampon_points: tampon(4096, BufferUsages::VERTEX),
            groupe_ombre,
            ombres: HashMap::new(),
            cibles: Vec::new(),
            agrandit: util::TextureBlitterBuilder::new(&d, FORMAT)
                .sample_type(FilterMode::Linear)
                .build(),
            retours: std::array::from_fn(|_| Retour::new()),
            numero: 0,
            temps,
            durees: None,
            objets: Vec::new(),
            mats: Vec::new(),
            opaques: Vec::new(),
            transparents: Vec::new(),
            portent: Vec::new(),
            d,
            q,
        })
    }
    fn lie_objets(d: &Device, l: &BindGroupLayout, objets: &Buffer, mats: &Buffer) -> BindGroup {
        let place = |binding, buffer, taille: usize| BindGroupEntry {
            binding,
            resource: BindingResource::Buffer(BufferBinding {
                buffer,
                offset: 0,
                size: BufferSize::new(taille as u64),
            }),
        };
        d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: l,
            entries: &[
                place(0, objets, size_of::<ObjetGpu>()),
                place(1, mats, size_of::<MateriauGpu>()),
            ],
        })
    }

    /// Nom de la carte graphique et interface utilisée.
    pub fn carte(&self) -> &str {
        &self.carte
    }
    /// Vrai si le processeur fait tout le travail, faute de carte graphique.
    pub fn logiciel(&self) -> bool {
        self.logiciel
    }
    /// Temps de calcul de la dernière image lue, si la carte sait les mesurer.
    pub fn durees(&self) -> Option<Durees> {
        self.durees
    }
    /// Millisecondes de calcul de la dernière image lue.
    pub fn duree_gpu(&self) -> Option<f32> {
        self.durees.map(|d| d.total())
    }
    /// Libère les géométries et les textures d'un modèle disparu.
    pub fn oublie(&mut self, id_modele: u64) {
        self.ressources.oublie(id_modele);
    }

    /// Dessine et attend les pixels : BVRA sRGB, de haut en bas, alpha non prémultiplié.
    pub fn image(&mut self, vue: &Vue, taille: [u32; 2]) -> Result<Vec<u8>, String> {
        self.retours[0].jette();
        self.dessine(vue, taille, 0)?;
        self.d.poll(PollType::wait_indefinitely()).map_err(|e| e.to_string())?;
        let (pixels, temps) = self.retours[0].lit()?;
        self.note_durees(temps);
        self.echec().map_or(Ok(pixels), Err)
    }
    /// Lance une image sans attendre. Si trois images sont déjà en route, celle-ci est sautée.
    pub fn envoie(&mut self, vue: &Vue, taille: [u32; 2]) -> Result<(), String> {
        let _ = self.d.poll(PollType::Poll);
        match (1..self.retours.len()).find(|i| self.retours[*i].libre()) {
            Some(i) => self.dessine(vue, taille, i),
            None => Ok(()),
        }
    }
    /// Dernière image prête : largeur, hauteur, pixels. Les plus anciennes sont abandonnées.
    pub fn recupere(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        let _ = self.d.poll(PollType::Poll);
        let i = (1..self.retours.len())
            .filter(|i| self.retours[*i].fini())
            .max_by_key(|i| self.retours[*i].numero)?;
        let numero = self.retours[i].numero;
        for r in &mut self.retours[1..] {
            if r.fini() && r.numero < numero {
                r.jette();
            }
        }
        let [l, h] = self.retours[i].taille();
        let (pixels, temps) = self.retours[i].lit().ok()?;
        self.note_durees(temps);
        Some((l, h, pixels))
    }
    fn note_durees(&mut self, bornes: Bornes) {
        self.durees = self.temps.as_ref().map(|t| {
            let ms = |i: usize| {
                let unites = bornes[i + 1].saturating_sub(bornes[i]);
                (unites as f64 * f64::from(t.2) / 1e6) as f32
            };
            let (ombres, matieres, fourrure, fin, copie) = (ms(0), ms(1), ms(2), ms(3), ms(4));
            Durees { ombres, matieres, fourrure, fin, copie }
        });
    }
    fn echec(&self) -> Option<String> {
        self.erreur.lock().ok()?.take()
    }

    fn cible(&mut self, taille: [u32; 2]) -> usize {
        // Une cible de la taille d'une fenêtre pèse 50 Mo : après un redimensionnement, les
        // anciennes partent en quelques secondes.
        let numero = self.numero;
        self.cibles.retain(|c| c.taille == taille || numero - c.vue_le < 240);
        if let Some(i) = self.cibles.iter().position(|c| c.taille == taille) {
            self.cibles[i].vue_le = numero;
            // La plus récente reste à la fin.
            self.cibles[i..].rotate_left(1);
            return self.cibles.len() - 1;
        }
        let cree = |format, sample_count, usage| {
            self.d.create_texture(&TextureDescriptor {
                label: Some("cible"),
                size: Extent3d { width: taille[0], height: taille[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count,
                dimension: TextureDimension::D2,
                format,
                usage: usage | TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let vue = |t: Texture| t.create_view(&Default::default());
        let image = cree(FORMAT, 1, TextureUsages::COPY_SRC | TextureUsages::TEXTURE_BINDING);
        let c = Cible {
            taille,
            vue_le: numero,
            lisse: vue(cree(FORMAT, LISSAGE, TextureUsages::empty())),
            profondeur: vue(cree(PROFONDEUR, LISSAGE, TextureUsages::empty())),
            vue: image.create_view(&Default::default()),
            image,
        };
        if self.cibles.len() == 4 {
            self.cibles.remove(0);
        }
        self.cibles.push(c);
        self.cibles.len() - 1
    }

    fn prepare_ombre(&mut self, taille: u32) {
        if self.ombres.contains_key(&taille) {
            return;
        }
        let vue = self
            .d
            .create_texture(&TextureDescriptor {
                label: Some("ombre"),
                size: Extent3d { width: taille, height: taille, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: PROFONDEUR,
                usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default());
        let groupe = self.d.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &self.disposition_image,
            entries: &[
                BindGroupEntry { binding: 0, resource: self.tampon_image.as_entire_binding() },
                BindGroupEntry { binding: 1, resource: BindingResource::TextureView(&self.env) },
                BindGroupEntry { binding: 2, resource: BindingResource::Sampler(&self.env_filtre) },
                BindGroupEntry { binding: 3, resource: BindingResource::TextureView(&vue) },
                BindGroupEntry {
                    binding: 4,
                    resource: BindingResource::Sampler(&self.ombre_filtre),
                },
            ],
        });
        self.ombres.insert(taille, (vue, groupe));
    }

    /// Caméra, brume et lumières (`WebGLLights`). Rend aussi la matrice et la taille de l'ombre.
    fn eclairage(&self, vue: &Vue, l: u32, h: u32) -> (Image, Option<(DMat4, u32)>) {
        let camera = vue.camera.vue();
        let mut im: Image = bytemuck::Zeroable::zeroed();
        im.vue = camera.as_mat4().to_cols_array_2d();
        im.proj = vue.camera.projection().as_mat4().to_cols_array_2d();
        im.camera = vue.camera.position.as_vec3().extend(h as f32 / l as f32).into();
        if let Some(b) = vue.brume {
            im.brume = v4(srgb(b.couleur), 1.);
            im.reglages[..2].copy_from_slice(&[b.pres, b.loin]);
        }
        let mut ombre = None;
        let vers = |v: DVec3| camera.transform_vector3(v).normalize().as_vec3();
        let lampes = vue.modeles.iter().flat_map(|m| &m.noeuds).filter(|n| n.affiche);
        for n in lampes {
            let Objet::Lumiere(lampe) = &n.objet else { continue };
            let pos = n.monde.w_axis.truncate();
            match *lampe {
                Lumiere::Ambiante { couleur, force } => {
                    for (a, c) in im.ambiante.iter_mut().zip(couleur) {
                        *a += c * force;
                    }
                }
                Lumiere::Hemisphere { ciel, sol, force } => {
                    let i = im.nombres[2] as usize;
                    if i < MAX_HEMIS {
                        // three.js place cette lumière en (0, 1, 0) par défaut.
                        let axe = if pos == DVec3::ZERO { DVec3::Y } else { pos };
                        im.hemis[i] = [
                            vers(axe).extend(0.).into(),
                            v4(fois(ciel, force), 0.),
                            v4(fois(sol, force), 0.),
                        ];
                        im.nombres[2] += 1;
                    }
                }
                Lumiere::Directionnelle { couleur, force, cible, ombre: o } => {
                    let i = im.nombres[0] as usize;
                    if i == MAX_DIRS {
                        continue;
                    }
                    let cible = Vec3::from(cible).as_dvec3();
                    im.dirs[i] =
                        [vers(pos - cible).extend(0.).into(), v4(fois(couleur, force), 0.)];
                    im.nombres[0] += 1;
                    let taille = o.map_or(0, |o| o.taille.min(self.qualite.ombres));
                    // shortcut: une seule ombre par image, comme la référence ; un tableau de
                    // cartes serait nécessaire pour deux lumières à ombre.
                    if let Some(o) = o
                        && taille > 0
                        && ombre.is_none()
                    {
                        let [g, d, haut, bas, pres, loin] = o.cadre.map(f64::from);
                        let m = glam::dcamera::rh::proj::directx::orthographic(
                            g, d, bas, haut, pres, loin,
                        ) * glam::dcamera::rh::view::look_at_mat4(pos, cible, DVec3::Y);
                        im.ombre = m.as_mat4().to_cols_array_2d();
                        im.reglages[2..].copy_from_slice(&[o.biais, o.biais_normale]);
                        im.nombres[3] = 1;
                        im.dirs.swap(0, i);
                        ombre = Some((m, taille));
                    }
                }
                Lumiere::Ponctuelle { couleur, force, distance, decroissance } => {
                    let i = im.nombres[1] as usize;
                    if i < MAX_PONCT {
                        im.ponct[i] = [
                            camera.transform_point3(pos).as_vec3().extend(distance).into(),
                            v4(fois(couleur, force), decroissance),
                        ];
                        im.nombres[1] += 1;
                    }
                }
            }
        }
        (im, ombre)
    }

    /// Range un modèle dans les listes de dessin (`projectObject`).
    fn trie(
        &mut self,
        enc: &mut CommandEncoder,
        rang: u32,
        m: &Modele,
        camera: DMat4,
        projection: DMat4,
        ombre: Option<DMat4>,
    ) -> Result<(), String> {
        for t in &m.textures {
            self.ressources.texture(&self.d, &self.q, enc, m.id, t)?;
        }
        let debut = self.mats.len();
        for x in &m.mats {
            range(&mut self.mats, &materiau(x, &self.qualite));
        }
        let vp = projection * camera;
        let (champ, champ_ombre) = (Champ::new(vp), ombre.map(Champ::new));
        for (i, n) in m.noeuds.iter().enumerate().filter(|(_, n)| n.affiche) {
            let (geo, mat, forme) = match n.objet {
                Objet::Maille { geo, mat } => (Some(geo), mat, None),
                Objet::Lignes { geo, mat } => (Some(geo), mat, Some(Forme::Lignes)),
                Objet::Sprite { mat } => (None, mat, Some(Forme::Sprite)),
                Objet::Groupe | Objet::Lumiere(_) => continue,
            };
            let Some(x) = m.mats.get(mat) else { return Err("Matière inconnue".into()) };
            let (id, centre, rayon, vide) = match geo {
                Some(g) => {
                    let g = m.geos.get(g).ok_or("Géométrie inconnue")?;
                    let v = self.ressources.maillage(&self.d, &self.q, m.id, g)?;
                    (g.id, v.centre, v.rayon, v.nombre == 0)
                }
                None => (0, DVec3::ZERO, 0.7072, false),
            };
            if vide {
                continue;
            }
            let forme = forme.unwrap_or(match x.genre {
                Genre::Physique => Forme::Physique,
                Genre::Basique => Forme::Basique,
                Genre::Dessin => Forme::Dessin,
                Genre::Coque { .. } => Forme::Coque,
                Genre::Fourrure { .. } => Forme::Fourrure,
            });
            let deborde = match x.genre {
                Genre::Fourrure { longueur: e, .. } | Genre::Coque { epaisseur: e } => 1.5 * e,
                _ => 0.,
            };
            let axes = DMat3::from_mat4(n.monde);
            let taille = axes.x_axis.length().max(axes.y_axis.length()).max(axes.z_axis.length());
            let centre = n.monde.transform_point3(centre);
            let rayon = (rayon + f64::from(deborde)) * taille;
            let vu = champ.touche(centre, rayon);
            let porte = n.porte_ombre
                && forme != Forme::Sprite
                && forme != Forme::Lignes
                && champ_ombre.as_ref().is_some_and(|c| c.touche(centre, rayon));
            if !vu && !porte {
                continue;
            }

            let mv = camera * n.monde;
            let base = DMat3::from_mat4(mv);
            let normales =
                if base.determinant() == 0. { DMat3::ZERO } else { base.inverse().transpose() };
            let normales = normales.to_cols_array_2d().map(|c| c.map(|v| v as f32));
            let monde = n.monde.as_mat4().to_cols_array_2d();
            let mv = mv.as_mat4().to_cols_array_2d();
            let mut pose = |signe: f32, double: f32| {
                let [a, b, c] = normales;
                let recoit = f32::from(u8::from(n.recoit_ombre));
                range(
                    &mut self.objets,
                    &ObjetGpu { monde, mv, normales: [v4(a, recoit), v4(b, signe), v4(c, double)] },
                )
            };
            let cote = match x.genre {
                Genre::Coque { .. } => Cote::Arriere,
                Genre::Fourrure { .. } => Cote::Double,
                _ => x.cote,
            };
            let transparent = x.transparent || x.additif;
            // three.js dessine un transparent double face en deux fois : l'arrière puis l'avant.
            let passes: &[Cote] = match cote {
                Cote::Double if transparent => &[Cote::Arriere, Cote::Avant],
                Cote::Double => &[Cote::Double],
                Cote::Arriere => &[Cote::Arriere],
                Cote::Avant => &[Cote::Avant],
            };
            let ids = [x.carte, x.relief, x.carte_emission]
                .map(|c| c.and_then(|c| m.textures.get(c.tex)).map_or(0, |t| t.id));
            let cartes = self.ressources.groupe(&self.d, ids);
            let miroir = axes.determinant() < 0.;
            let mat_place = (debut + mat * PAS) as u32;
            let clip = vp * centre.extend(1.);
            let mut trace = |cle: Cle, objet, instances| {
                self.tuyaux.prepare(&self.d, cle);
                Trace {
                    ordre: n.ordre,
                    rang: [rang, mat as u32],
                    z: clip.z / clip.w,
                    noeud: i as u32,
                    objet,
                    mat: mat_place,
                    cle,
                    cartes,
                    geo: id,
                    instances,
                }
            };
            let mut place = None;
            if vu {
                let instances = couches(x, &self.qualite);
                for p in passes {
                    let o = pose(
                        if *p == Cote::Arriere { -1. } else { 1. },
                        f32::from(u8::from(*p == Cote::Double)),
                    );
                    place = Some(o);
                    let melange = match (x.additif, transparent) {
                        (true, _) => Melange::Additif,
                        (_, true) => Melange::Normal,
                        _ => Melange::Aucun,
                    };
                    let cle = Cle {
                        forme,
                        horaire: (*p == Cote::Arriere) != miroir,
                        coupe: *p != Cote::Double && geo.is_some() && forme != Forme::Lignes,
                        melange,
                        profondeur: x.ecrit_profondeur,
                    };
                    let t = trace(cle, o, instances);
                    if transparent { &mut self.transparents } else { &mut self.opaques }.push(t);
                }
            }
            if porte {
                // `shadowSide` : la face avant porte son ombre par l'arrière, et inversement.
                let cle = Cle {
                    forme: if x.alpha_test > 0. && x.carte.is_some() {
                        Forme::OmbreTrouee
                    } else {
                        Forme::Ombre
                    },
                    horaire: (cote == Cote::Avant) != miroir,
                    coupe: cote != Cote::Double,
                    melange: Melange::Aucun,
                    profondeur: true,
                };
                let o = place.unwrap_or_else(|| pose(1., 0.));
                self.portent.push(trace(cle, o, 1));
            }
        }
        Ok(())
    }

    fn dessine(&mut self, vue: &Vue, taille: [u32; 2], retour: usize) -> Result<(), String> {
        if let Some(e) = self.echec() {
            return Err(e);
        }
        let max = self.d.limits().max_texture_dimension_2d;
        if taille.iter().any(|t| *t == 0 || *t > max) {
            return Err(format!("Taille d'image invalide : {} × {}", taille[0], taille[1]));
        }
        let echelle = self.qualite.echelle.clamp(0.25, 1.);
        let interne = taille.map(|t| ((t as f32 * echelle).round() as u32).max(1));
        let (im, ombre) = self.eclairage(vue, interne[0], interne[1]);
        let taille_ombre = ombre.map_or(1, |o| o.1.min(max));
        self.prepare_ombre(taille_ombre);

        self.objets.clear();
        self.mats.clear();
        self.opaques.clear();
        self.transparents.clear();
        self.portent.clear();
        let mut enc = self.d.create_command_encoder(&Default::default());
        let (camera, projection) = (vue.camera.vue(), vue.camera.projection());
        let mut bilan = Ok(());
        for (i, m) in vue.modeles.iter().enumerate() {
            bilan = bilan.and_then(|()| {
                self.trie(&mut enc, i as u32, m, camera, projection, ombre.map(|o| o.0))
            });
        }
        if bilan.is_ok() && !vue.points.is_empty() {
            bilan = self.range_points(&mut enc, vue);
        }
        if let Err(e) = bilan {
            // Les niveaux des textures déjà envoyées sont dans l'encodeur.
            self.q.submit([enc.finish()]);
            return Err(e);
        }

        // `painterSortStable` et `reversePainterSortStable`
        self.opaques.sort_by(|a, b| {
            let cle = |t: &Trace| (t.cle.forme == Forme::Fourrure, t.ordre, t.rang);
            cle(a).cmp(&cle(b)).then(a.z.total_cmp(&b.z)).then(a.noeud.cmp(&b.noeud))
        });
        self.transparents.sort_by(|a, b| {
            a.ordre
                .cmp(&b.ordre)
                .then(b.z.total_cmp(&a.z))
                .then((a.rang[0], a.noeud).cmp(&(b.rang[0], b.noeud)))
        });

        self.q.write_buffer(&self.tampon_image, 0, bytemuck::bytes_of(&im));
        let a = verse(&self.d, &self.q, &mut self.tampon_objets, &self.objets);
        let b = verse(&self.d, &self.q, &mut self.tampon_mats, &self.mats);
        if a || b {
            self.groupe_objet = Self::lie_objets(
                &self.d,
                &self.disposition_objet,
                &self.tampon_objets,
                &self.tampon_mats,
            );
        }

        let cible = self.cible(interne);
        let agrandie = (interne != taille).then(|| self.cible(taille));
        // `cible` a pu glisser d'une place.
        let cible = if agrandie.is_some() {
            self.cibles.iter().position(|c| c.taille == interne).ok_or("Cible perdue")?
        } else {
            cible
        };
        let Some((vue_ombre, groupe_image)) = self.ombres.get(&taille_ombre) else {
            return Err("Carte d'ombre perdue".into());
        };
        let borne = |enc: &mut CommandEncoder, i| {
            if let Some((requetes, ..)) = &self.temps {
                enc.write_timestamp(requetes, i);
            }
        };
        borne(&mut enc, 0);
        if ombre.is_some() {
            let mut p = enc.begin_render_pass(&RenderPassDescriptor {
                label: Some("ombre"),
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: vue_ombre,
                    depth_ops: Some(Operations { load: LoadOp::Clear(1.), store: StoreOp::Store }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            p.set_bind_group(0, &self.groupe_ombre, &[]);
            self.trace(&mut p, &self.portent);
        }
        borne(&mut enc, 1);
        {
            let c = &self.cibles[cible];
            let fond = vue.fond.map_or(Color::TRANSPARENT, |f| {
                let [r, g, b] = srgb(f).map(f64::from);
                Color { r, g, b, a: 1. }
            });
            let mut p = enc.begin_render_pass(&RenderPassDescriptor {
                label: Some("scene"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &c.lisse,
                    depth_slice: None,
                    resolve_target: Some(&c.vue),
                    ops: Operations { load: LoadOp::Clear(fond), store: StoreOp::Discard },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &c.profondeur,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.),
                        store: StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            p.set_bind_group(0, groupe_image, &[]);
            // La fourrure passe après les autres opaques : ce qu'ils cachent n'est pas calculé.
            let poils = self.opaques.partition_point(|t| t.cle.forme != Forme::Fourrure);
            let borne = |p: &mut RenderPass, i| {
                if let Some((requetes, ..)) = &self.temps {
                    p.write_timestamp(requetes, i);
                }
            };
            self.trace(&mut p, &self.opaques[..poils]);
            borne(&mut p, 2);
            self.trace(&mut p, &self.opaques[poils..]);
            borne(&mut p, 3);
            self.trace(&mut p, &self.transparents);
        }
        borne(&mut enc, 4);
        let source = match agrandie {
            Some(i) => {
                self.agrandit.copy(&self.d, &mut enc, &self.cibles[cible].vue, &self.cibles[i].vue);
                &self.cibles[i].image
            }
            None => &self.cibles[cible].image,
        };
        self.numero += 1;
        let r = &mut self.retours[retour];
        r.numero = self.numero;
        r.copie(&self.d, &mut enc, source, self.temps.as_ref(), vue.fond.is_some());
        self.q.submit([enc.finish()]);
        r.demande();
        Ok(())
    }

    fn range_points(&mut self, enc: &mut CommandEncoder, vue: &Vue) -> Result<(), String> {
        let id = match vue.atlas {
            Some(t) => {
                self.ressources.texture(&self.d, &self.q, enc, 0, t)?;
                t.id
            }
            None => 0,
        };
        verse(&self.d, &self.q, &mut self.tampon_points, bytemuck::cast_slice(vue.points));
        let cle = Cle {
            forme: Forme::Points,
            horaire: false,
            coupe: false,
            melange: Melange::Normal,
            profondeur: false,
        };
        self.tuyaux.prepare(&self.d, cle);
        // Les places 0 existent toujours : le nuage ne lit ni l'objet ni la matière.
        self.transparents.push(Trace {
            ordre: ORDRE_POINTS,
            rang: [u32::MAX, 0],
            z: 0.,
            noeud: 0,
            objet: 0,
            mat: 0,
            cle,
            cartes: self.ressources.groupe(&self.d, [id, 0, 0]),
            geo: 0,
            instances: vue.points.len() as u32,
        });
        Ok(())
    }

    fn trace(&self, p: &mut RenderPass, liste: &[Trace]) {
        let (mut cle, mut cartes, mut geo) = (None, None, 0);
        for t in liste {
            if cle != Some(t.cle) {
                cle = Some(t.cle);
                if let Some(x) = self.tuyaux.crees.get(&t.cle) {
                    p.set_pipeline(x);
                }
            }
            if cartes != Some(t.cartes) {
                cartes = Some(t.cartes);
                if let Some(g) = self.ressources.groupes.get(&t.cartes) {
                    p.set_bind_group(2, g, &[]);
                }
            }
            p.set_bind_group(1, &self.groupe_objet, &[t.objet, t.mat]);
            if t.cle.forme == Forme::Points {
                p.set_vertex_buffer(0, self.tampon_points.slice(..));
                p.draw(0..6, 0..t.instances);
                geo = 0;
                continue;
            }
            let Some(m) = self.ressources.maillages.get(&t.geo) else {
                p.draw(0..6, 0..1);
                continue;
            };
            if geo != t.geo {
                geo = t.geo;
                p.set_vertex_buffer(0, m.sommets.slice(..));
                if let Some(i) = &m.indices {
                    p.set_index_buffer(i.slice(..), IndexFormat::Uint32);
                }
            }
            match m.indices {
                Some(_) => p.draw_indexed(0..m.nombre, 0, 0..t.instances),
                None => p.draw(0..m.nombre, 0..t.instances),
            }
        }
    }
}
