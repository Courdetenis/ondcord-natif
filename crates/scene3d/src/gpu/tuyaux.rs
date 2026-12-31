//! Un tuyau de rendu par nuanceur et par état fixe, créé à la première utilisation.
use std::collections::HashMap;

use wgpu::*;

use super::{ressources::SOMMET, retour::FORMAT};

pub const LISSAGE: u32 = 4;
pub const PROFONDEUR: TextureFormat = TextureFormat::Depth32Float;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Forme {
    Physique,
    Dessin,
    Basique,
    Coque,
    Fourrure,
    Lignes,
    Sprite,
    Points,
    Ombre,
    /// Ombre d'une matière à trous (`alpha_test`).
    OmbreTrouee,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Melange {
    Aucun,
    Normal,
    Additif,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Cle {
    pub forme: Forme,
    /// La face visible tourne dans le sens horaire.
    pub horaire: bool,
    pub coupe: bool,
    pub melange: Melange,
    pub profondeur: bool,
}

pub struct Tuyaux {
    module: ShaderModule,
    disposition: PipelineLayout,
    disposition_ombre: PipelineLayout,
    pub crees: HashMap<Cle, RenderPipeline>,
}
impl Tuyaux {
    pub fn new(
        d: &Device,
        image: &BindGroupLayout,
        ombre: &BindGroupLayout,
        objet: &BindGroupLayout,
        cartes: &BindGroupLayout,
    ) -> Self {
        let disposition = |premier| {
            d.create_pipeline_layout(&PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(premier), Some(objet), Some(cartes)],
                immediate_size: 0,
            })
        };
        Self {
            module: d.create_shader_module(ShaderModuleDescriptor {
                label: Some("rendu"),
                source: ShaderSource::Wgsl(super::RENDU.into()),
            }),
            disposition: disposition(image),
            disposition_ombre: disposition(ombre),
            crees: HashMap::new(),
        }
    }

    pub fn prepare(&mut self, d: &Device, c: Cle) {
        if self.crees.contains_key(&c) {
            return;
        }
        let ombre = matches!(c.forme, Forme::Ombre | Forme::OmbreTrouee);
        let (vs, fs) = match c.forme {
            Forme::Physique => ("vs", Some("fs_physique")),
            Forme::Dessin => ("vs", Some("fs_dessin")),
            Forme::Basique | Forme::Lignes => ("vs", Some("fs_basique")),
            Forme::Coque => ("vs_coque", Some("fs_coque")),
            Forme::Fourrure => ("vs_fourrure", Some("fs_fourrure")),
            Forme::Sprite => ("vs_sprite", Some("fs_basique")),
            Forme::Points => ("vs_points", Some("fs_points")),
            Forme::Ombre => ("vs_ombre", None),
            Forme::OmbreTrouee => ("vs_ombre", Some("fs_ombre")),
        };
        // `gl.blendFuncSeparate` et `gl.blendFunc` de WebGLState, sans alpha prémultiplié.
        let somme = |src_factor, dst_factor| BlendComponent {
            src_factor,
            dst_factor,
            operation: BlendOperation::Add,
        };
        let blend = match c.melange {
            Melange::Aucun => None,
            Melange::Normal => Some(BlendState {
                color: somme(BlendFactor::SrcAlpha, BlendFactor::OneMinusSrcAlpha),
                alpha: somme(BlendFactor::One, BlendFactor::OneMinusSrcAlpha),
            }),
            Melange::Additif => Some(BlendState {
                color: somme(BlendFactor::SrcAlpha, BlendFactor::One),
                alpha: somme(BlendFactor::SrcAlpha, BlendFactor::One),
            }),
        };
        let couleur =
            [Some(ColorTargetState { format: FORMAT, blend, write_mask: ColorWrites::ALL })];
        let grains = VertexBufferLayout {
            array_stride: 40,
            step_mode: VertexStepMode::Instance,
            attributes: &vertex_attr_array![
                0 => Float32x3, 1 => Float32, 2 => Float32x4, 3 => Float32, 4 => Float32
            ],
        };
        let entree = match c.forme {
            Forme::Sprite => None,
            Forme::Points => Some(grains),
            _ => Some(SOMMET),
        };
        let tampons = [entree];
        let tuyau = d.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some(vs),
            layout: Some(if ombre { &self.disposition_ombre } else { &self.disposition }),
            vertex: VertexState {
                module: &self.module,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers: if c.forme == Forme::Sprite { &[] } else { &tampons },
            },
            primitive: PrimitiveState {
                topology: if c.forme == Forme::Lignes {
                    PrimitiveTopology::LineList
                } else {
                    PrimitiveTopology::TriangleList
                },
                front_face: if c.horaire { FrontFace::Cw } else { FrontFace::Ccw },
                cull_mode: c.coupe.then_some(Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(DepthStencilState {
                format: PROFONDEUR,
                depth_write_enabled: Some(c.profondeur),
                depth_compare: Some(CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: MultisampleState {
                count: if ombre { 1 } else { LISSAGE },
                ..Default::default()
            },
            fragment: fs.map(|fs| FragmentState {
                module: &self.module,
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: if ombre { &[] } else { &couleur },
            }),
            multiview_mask: None,
            cache: None,
        });
        self.crees.insert(c, tuyau);
    }
}
