//! `boot()` : la petite scène de panneaux, puis `PMREMGenerator.fromScene(s, .04)`, dans un atlas
//! CubeUV aux mêmes emplacements que three.js r160.
use std::f32::consts::PI;

use glam::Vec3;
use wgpu::{util::DeviceExt, *};

use crate::couleur::C;

const FORMAT: TextureFormat = TextureFormat::Rgba16Float;
const COTE: f32 = 256.;
const LOD_MAX: usize = 8;
/// Écarts-types des niveaux ajoutés après la taille 16.
const EXTRA: [f32; 6] = [0.125, 0.215, 0.35, 0.446, 0.526, 0.582];

fn panneau(c: C, i: f64, p: [f32; 3], taille: [f32; 2]) -> [[f32; 4]; 4] {
    let centre = Vec3::from(p);
    let mut z = -centre.normalize();
    // `Matrix4.lookAt` décale un axe parallèle à la verticale.
    if z.x == 0. && z.z == 0. {
        z.z = 1e-4;
        z = z.normalize();
    }
    let x = Vec3::Y.cross(z).normalize();
    let [r, v, b] = c.fois(i);
    [
        centre.extend(0.).into(),
        x.extend(taille[0] / 2.).into(),
        z.cross(x).extend(taille[1] / 2.).into(),
        [r, v, b, 1.],
    ]
}

/// Taille des faces et écart-type de chaque niveau (`_createPlanes`).
fn niveaux() -> Vec<(f32, f32)> {
    let mut v = Vec::new();
    for i in 0..LOD_MAX - 3 {
        let t = COTE / (1 << i) as f32;
        v.push((t, if i == 0 { 0. } else { 1. / t }));
    }
    v.extend(EXTRA.map(|s| (16., s)));
    v
}

/// Uniformes d'un demi-flou (`_halfBlur`).
fn flou(
    origine: [f32; 2],
    cote: f32,
    entree: f32,
    mip: f32,
    sigma: f32,
    pole: Vec3,
    lat: bool,
) -> [f32; 32] {
    let pas = PI / (2. * (entree - 1.));
    let pixels = sigma / pas;
    let n = ((1. + (3. * pixels).floor()) as usize).min(20);
    let mut poids: [f32; 20] = std::array::from_fn(|i| (-(i as f32 / pixels).powi(2) / 2.).exp());
    let somme = poids[0] + 2. * poids[1..n].iter().sum::<f32>();
    poids.iter_mut().for_each(|p| *p /= somme);
    let mut u = [0.; 32];
    u[..8].copy_from_slice(&[origine[0], origine[1], cote, mip, pole.x, pole.y, pole.z, pas]);
    u[8] = f32::from_bits(lat.into());
    u[9] = f32::from_bits(n as u32);
    u[12..].copy_from_slice(&poids);
    u
}

pub fn cree(d: &Device, q: &Queue) -> TextureView {
    let module = d.create_shader_module(ShaderModuleDescriptor {
        label: Some("environnement"),
        source: ShaderSource::Wgsl(
            concat!(include_str!("cube.wgsl"), include_str!("environnement.wgsl")).into(),
        ),
    });
    let tuyau = |fs: &str| {
        d.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some(fs),
            layout: None,
            vertex: VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module: &module,
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: &[Some(FORMAT.into())],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let atlas = || {
        d.create_texture(&TextureDescriptor {
            label: Some("environnement"),
            size: Extent3d { width: 768, height: 1024, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: FORMAT,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&Default::default())
    };
    let uniforme = |contenu: &[u8]| {
        d.create_buffer_init(&util::BufferInitDescriptor {
            label: None,
            contents: contenu,
            usage: BufferUsages::UNIFORM,
        })
    };
    let (cible, echange) = (atlas(), atlas());
    let filtre = d.create_sampler(&SamplerDescriptor {
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        ..Default::default()
    });
    let mut enc = d.create_command_encoder(&Default::default());
    let mut passe = |t: &RenderPipeline, vers: &TextureView, zone: [f32; 4], g: &BindGroup| {
        let mut p = enc.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment {
                view: vers,
                depth_slice: None,
                resolve_target: None,
                ops: Operations { load: LoadOp::Load, store: StoreOp::Store },
            })],
            ..Default::default()
        });
        p.set_viewport(zone[0], zone[1], zone[2], zone[3], 0., 1.);
        p.set_pipeline(t);
        p.set_bind_group(0, g, &[]);
        p.draw(0..3, 0..1);
    };

    let mut boite: Vec<[f32; 4]> = vec![{
        let [r, v, b] = C(0x7d7488).lineaire();
        [r, v, b, 1.]
    }];
    for (c, i, p, t) in [
        (0xffffff, 7., [-4., 5., 4.], [4., 3.]),
        (0xffe9d0, 3., [5., 2., 3.], [1.5, 5.]),
        (0xc9dcff, 3., [0., 3., -6.], [8., 2.]),
        (0xffffff, 5., [0., 7., 0.], [3., 3.]),
        (0x6a5070, 1., [0., -5., 0.], [12., 12.]),
    ] {
        boite.extend(panneau(C(c), i, p, t));
    }
    let scene = tuyau("fs_scene");
    let tampon = uniforme(bytemuck::cast_slice(&boite));
    let groupe = d.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: &scene.get_bind_group_layout(0),
        entries: &[BindGroupEntry { binding: 0, resource: tampon.as_entire_binding() }],
    });
    passe(&scene, &cible, [0., 0., 3. * COTE, 2. * COTE], &groupe);

    let tuyau_flou = tuyau("fs_flou");
    let phi = (1. + 5f32.sqrt()) / 2.;
    let poles = [
        Vec3::ONE,
        Vec3::new(-1., 1., 1.),
        Vec3::new(1., 1., -1.),
        Vec3::new(-1., 1., -1.),
        Vec3::new(0., phi, 1. / phi),
        Vec3::new(0., phi, -1. / phi),
        Vec3::new(1. / phi, 0., phi),
        Vec3::new(-1. / phi, 0., phi),
        Vec3::new(phi, 1. / phi, 0.),
        Vec3::new(-phi, 1. / phi, 0.),
    ];
    let n = niveaux();
    let etapes = std::iter::once((0, 0, 0.04, Vec3::Y)).chain((1..n.len()).map(|i| {
        let sigma = (n[i].1 * n[i].1 - n[i - 1].1 * n[i - 1].1).sqrt();
        (i - 1, i, sigma, poles[(i - 1) % poles.len()])
    }));
    for (de, vers, sigma, pole) in etapes {
        let cote = n[vers].0;
        let origine = [3. * cote * vers.saturating_sub(LOD_MAX - 4) as f32, 4. * (COTE - cote)];
        for (lat, source, sortie, entree) in
            [(true, &cible, &echange, n[de].0), (false, &echange, &cible, cote)]
        {
            // `mipInt` : au-delà de la taille 16, le niveau continue de descendre.
            let mip = LOD_MAX as f32 - if lat { de } else { vers } as f32;
            let u = flou(origine, cote, entree, mip, sigma, pole, lat);
            let tampon = uniforme(bytemuck::cast_slice(&u));
            let groupe = d.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &tuyau_flou.get_bind_group_layout(0),
                entries: &[
                    BindGroupEntry { binding: 0, resource: tampon.as_entire_binding() },
                    BindGroupEntry { binding: 1, resource: BindingResource::TextureView(source) },
                    BindGroupEntry { binding: 2, resource: BindingResource::Sampler(&filtre) },
                ],
            });
            passe(&tuyau_flou, sortie, [origine[0], origine[1], 3. * cote, 2. * cote], &groupe);
        }
    }
    q.submit([enc.finish()]);
    cible
}
