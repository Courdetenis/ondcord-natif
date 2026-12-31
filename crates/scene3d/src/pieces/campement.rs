//! Le campement.
use std::f64::consts::PI;

use super::*;
use crate::{
    atelier::en,
    couleur::{Rng, dark, light},
    geometrie::{caps, cone, extr, lathe, rbox, tore},
    vie::{Forme, JET, Jet},
};

pub const PLACES: [Place; 10] = [
    [-1.55, 0.62, -1.3, 0.1],
    [1.55, 0.62, -1.3, -0.1],
    [-3.9, 0.62, -0.3, 0.48],
    [3.9, 0.62, -0.3, -0.48],
    [-5.6, 0.5, 2.1, 0.8],
    [5.6, 0.5, 2.1, -0.8],
    [-4.1, 0.05, 4.4, 0.75],
    [4.1, 0.05, 4.4, -0.75],
    [-1.6, 0.05, 5.2, 0.35],
    [1.6, 0.05, 5.2, -0.35],
];

fn paysage(g: &mut Toile, n: bool) {
    let (w, h) = (1600., 900.);
    let ciel = if n {
        [0x150f45, 0x3a2388, 0xa43fa0, 0xff8a7a]
    } else {
        [0x4fb8ff, 0x8ad6ff, 0xc9efff, 0xfff0c9]
    };
    let arrets = [0., 0.35, 0.68, 0.9].into_iter().zip(ciel.map(|c| C(c).into())).collect();
    g.fond(Encre::Droite([0., 0., 0., h], arrets));
    g.remplit_rect(0., 0., w, h);
    let mut r = Rng::new(5);
    let mut teinte = Hasard::new(5);
    if n {
        for _ in 0..190 {
            g.alpha(0.4 + r.tire() * 0.6);
            let (x, y) = (r.tire() * w, r.tire() * h * 0.6);
            let q = 0.8 + r.tire() * r.tire() * 3.4;
            rond(g, x, y, q, teinte.couleur(&[0xffffff, 0xffe27a, 0xffc2dd]));
        }
        g.alpha(1.);
    }
    let (x, y) = (w * 0.73, h * 0.44);
    rond(g, x, y, 104., if n { (0x5a3fae, 1.) } else { (0xffe27a, 0.4) });
    rond(g, x, y, 78., if n { 0xfff1c4 } else { 0xffd84a });
    if n {
        for [dx, dy, q] in [[-24., -14., 15.], [20., 20., 21.], [26., -28., 9.]] {
            rond(g, x + dx, y + dy, q, 0xf0d79a);
        }
    } else {
        for [x, y, k] in [[0.18, 0.2, 1.2], [0.47, 0.13, 0.8], [0.9, 0.4, 1.]] {
            for [dx, dy, q] in [[-56., 0., 36.], [0., -20., 50.], [58., 2., 38.], [0., 14., 44.]] {
                rond(g, w * x + dx * k, h * y + dy * k, q * k, BLANC);
            }
        }
    }
    let monts = if n { [0x6a3aa8, 0x4a2a8c, 0x2c2472] } else { [0xa8c8ff, 0x8fd6c4, 0x63c98f] };
    for (c, [y, am, f]) in monts.into_iter().zip([[0.62, 90., 3.1], [0.7, 60., 4.7], [0.78, 40., 7.]])
    {
        g.fond(c);
        g.commence();
        g.va(0., h);
        for i in 0..=14 {
            let a = if i % 2 == 1 { am } else { am * 0.1 };
            let i = f64::from(i);
            g.ligne(i / 14. * w, h * y - a * (0.6 + 0.5 * (i * f).sin()));
        }
        g.ligne(w, h);
        g.remplit();
    }
}

pub fn batit(u: &mut Outils, n: bool) -> Ambiance {
    let g = RACINE;
    let choix = |a: u32, b: u32| if n { a } else { b };
    let force = move |a: f32, b: f32| if n { a } else { b };
    let h1 = C(choix(0x1f8a68, 0x6fdc7e));
    u.fond([1600, 900], |t| paysage(t, n), [0., 7.2, -15.], [46., 25.9]);
    u.put(g, disque(17., 0.4), mate(h1, 1.), en(0., -0.2, -1.).s(1., 1., 0.8));
    let terre = mate(choix(0xb8774e, 0xf0c08a), 1.);
    u.put(g, disque(6.4, 0.06), terre, en(0., 0.02, 1.9).s(1.08, 1., 0.74));
    u.put(g, disque(17.5, 0.1), mate(choix(0x176a5c, 0x4fc46a), 1.), [0., -0.3, -8.]);
    // Sapins.
    let verts = if n {
        [0x12786a, 0x1f9a78, 0x0f5f66, 0x178a82]
    } else {
        [0x35bf74, 0x4fd188, 0x25a56a, 0x2fc9a0]
    };
    let arbres: Vec<Noeud> = [
        [-10.4, -3.2, 1.75],
        [-8.0, -5.2, 1.4],
        [-12., 0.4, 1.5],
        [10.6, -3.4, 1.8],
        [8.2, -5.4, 1.35],
        [12.2, 0.4, 1.45],
        [-5.6, -6.8, 1.1],
        [5.0, -7., 1.15],
        [1.6, -8., 0.9],
    ]
    .into_iter()
    .enumerate()
    .map(|(j, [x, z, k])| {
        let a = u.grp(g, x, 0., z);
        u.m.n(a).ech = DVec3::splat(k);
        u.put(a, cyl(0.22, 0.3, 1.), 0x7a4634, [0., 0.5, 0.]);
        let c = C(verts[j % 4]);
        for i in 0..3 {
            let q = f64::from(i) * 0.32;
            let profil =
                [[0., -0.7], [1.35 - q, -0.62], [1.3 - q, -0.45], [0.35, 0.55], [0., 0.8]];
            let c = if i % 2 == 1 { light(c, 0.1) } else { c };
            let m = Materiau { env: 0.15, ..mate(c, 1.) };
            u.put(a, lathe(&profil, 26), m, [0., 1.6 + f64::from(i) * 0.95, 0.]);
        }
        a
    })
    .collect();
    u.anime(move |m, q| {
        for (i, a) in arbres.iter().enumerate() {
            m.n(*a).angles()[2] = (q.t * 0.8 + i as f64 * 1.3).sin() * 0.018;
        }
    });
    // Tentes.
    for (x, z, ry, c) in [(-6.6, -3.1, 0.55, 0xff6f9f), (6.5, -3.2, -0.55, 0xf0a92e)] {
        let c2 = 0xfff0d8;
        let t = u.grp(g, x, 0., z);
        u.m.n(t).angles()[1] = ry;
        let toit = extr(
            |s| {
                s.va(-1.9, 0.);
                s.quad(-0.85, 1.5, 0., 3.1);
                s.quad(0.85, 1.5, 1.9, 0.);
                s.ligne(0.62, 0.);
                s.quad(0.3, 1.1, 0., 1.9);
                s.quad(-0.3, 1.1, -0.62, 0.);
            },
            2.8,
            0.08,
        );
        u.put(t, toit, c, [0.; 3]);
        let bord = extr(
            |s| {
                s.va(-1.95, 0.);
                s.quad(-0.88, 1.55, 0., 3.2);
                s.quad(0.88, 1.55, 1.95, 0.);
                s.ligne(1.6, 0.);
                s.quad(0.7, 1.4, 0., 2.7);
                s.quad(-0.7, 1.4, -1.6, 0.);
            },
            0.16,
            0.05,
        );
        u.put(t, bord, c2, [0., 0., 1.5]);
        u.put(t, geo::plan(1.6, 2., 1, 1), lum(choix(0xffb24a, 0x8a4a3a)), [0., 0.9, -0.2]);
        u.put(t, cyl(0.04, 0.04, 0.9), c2, [0., 3.4, 1.4]);
        let drapeau = extr(
            |s| {
                s.va(0., 0.);
                s.ligne(0.7, -0.18);
                s.ligne(0., -0.4);
            },
            0.03,
            0.02,
        );
        let dr = u.put(t, drapeau, 0x25c4c1, [0., 3.85, 1.4]);
        u.anime(move |m, q| m.n(dr).angles()[1] = (q.t * 3. + x).sin() * 0.35);
        if n {
            u.halo(t, 0xffa53a, [0., 1., 1.7], 3.6, 0.45);
            u.lueur(g, 0xffa53a, [x * 0.92, 1.2, z + 1.4], 9., 5.);
        }
    }
    // Rondins et souches.
    let bois = Materiau { rugosite: 0.8, ..mat(0xa35f3c) };
    for (x, z, ry, l) in
        [(0., -1.35, 0., 5.2), (-3.95, -0.35, 0.48, 2.5), (3.95, -0.35, -0.48, 2.5)]
    {
        let r = u.grp(g, x, 0.36, z);
        u.m.n(r).angles()[1] = ry;
        u.put(r, geo::cyl(0.4, 0.4, l, 28), bois.clone(), en(0., 0., 0.).r(0., 0., PI / 2.));
        for s in [-1., 1.] {
            let pose = en(s * l / 2., 0., 0.).r(0., 0., PI / 2.);
            u.put(r, geo::cyl(0.4, 0.4, 0.03, 28), 0xffd9a0, pose);
            let pose = en(s * (l / 2. + 0.02), 0., 0.).r(0., PI / 2., 0.);
            u.put(r, tore(0.2, 0.025, 8, 24), 0xd99a5c, pose);
        }
        for i in 0..4 {
            let k = f64::from(i % 2);
            let pose =
                en((f64::from(i) - 1.5) * 0.5, 0.36 - k * 0.08, 0.1 + k * 0.12).r(0., 0., PI / 2.);
            u.put(r, caps(0.02, l * 0.4), 0x7f452c, pose);
        }
    }
    for s in [-1., 1.] {
        u.put(g, geo::cyl(0.85, 0.95, 0.5, 30), bois.clone(), [s * 5.6, 0.25, 2.1]);
        u.put(g, geo::cyl(0.8, 0.8, 0.04, 30), 0xffd9a0, [s * 5.6, 0.5, 2.1]);
    }
    // Feu.
    let fx = u.grp(g, 0., 0.05, 1.9);
    for i in 0..10 {
        let k = f64::from(i);
        let (s, c) = (k / 10. * 2. * PI).sin_cos();
        let q = if i % 2 == 1 { 0x8b7bb0 } else { 0xa897c8 };
        let pose = en(c * 1.15, 0.1, s).r(k, k, 0.).s(1., 0.75, 0.9);
        u.put(fx, geo::ball(0.3, 16, 12), q, pose);
    }
    for i in 0..5 {
        let b = u.put(fx, geo::cyl(0.14, 0.14, 1.6, 14), 0x8a4a34, [0., 0.28, 0.]);
        u.m.n(b).rot = Rotation::Yxz([PI / 2. - 0.32, f64::from(i) * PI / 2.5, 0.]);
    }
    let flammes = [
        (0., 0., 0.72, 2.3, 0xff4a2a, 0.),
        (-0.46, 0.1, 0.4, 1.35, 0xff5f2a, 1.4),
        (0.48, 0.08, 0.4, 1.5, 0xff5f2a, 2.6),
        (0., 0.4, 0.48, 1.55, 0xff9a2e, 3.5),
        (0.02, 0.62, 0.32, 1.0, 0xffd24a, 4.4),
        (0., 0.8, 0.17, 0.55, 0xfff6c0, 5.1),
    ]
    .map(|(x, z, a, b, c, p)| {
        let profil =
            [[0., 0.], [a * 0.85, 0.08 * b], [a, 0.3 * b], [a * 0.5, 0.68 * b], [0., b]];
        let n = u.put(fx, lathe(&profil, 26), lum(c), [x, 0.3, z]);
        (u.souple(n), b, p)
    });
    u.anime(move |m, q| {
        let t = q.t;
        for (s, b, p) in &flammes {
            s.deforme(m, |o| {
                let k = (o.y / b).max(0.);
                DVec3::new(
                    o.x * (1. + (t * 9. + p + k * 4.).sin() * 0.08)
                        + (t * 6.5 + p - k * 3.4).sin() * 0.3 * k * k,
                    o.y * (1. + (t * 8. + p).sin() * 0.09),
                    o.z,
                )
            });
        }
    });
    let lf = u.lueur(g, 0xff8a3a, [0., 1.7, 2.2], force(70., 14.), 14.);
    let (hf, hf_mat) = u.halo(fx, 0xff8a3a, [0., 1.2, 0.8], 8., force(0.6, 0.2));
    // Guimauves, guitare et glacière.
    for s in [-1., 1.] {
        let pose = en(s * 1.35, 1.0, 2.6).r(0.35, 0., s);
        u.put(g, cyl(0.03, 0.03, 2.1), 0x7a4634, pose);
        u.put(g, caps(0.12, 0.1), 0xfffaf0, en(s * 0.55, 1.55, 2.95).r(0., 0., 1.));
    }
    let gu = u.grp(g, -7.6, 0.1, 0.6);
    *u.m.n(gu).angles() = [-0.2, 0.5, 0.22];
    u.put(gu, ball(1.), 0xff8f2e, en(0., 0.7, 0.).s(0.62, 0.66, 0.16));
    u.put(gu, ball(1.), 0xff8f2e, en(0., 1.45, 0.).s(0.46, 0.5, 0.15));
    u.put(gu, disque(0.2, 0.02), 0x4a2230, en(0., 1.05, 0.15).r(PI / 2., 0., 0.));
    u.put(gu, rbox(0.16, 1.9, 0.1, 0.04, 2), 0x7a4634, [0., 2.5, 0.04]);
    u.put(gu, rbox(0.3, 0.42, 0.1, 0.05, 2), 0x4a2230, [0., 3.55, 0.02]);
    let gl = u.grp(g, 7.7, 0.45, 1.2);
    u.m.n(gl).angles()[1] = -0.5;
    u.put(gl, rbox(1.35, 0.8, 0.85, 0.14, 3), 0x25a9d8, [0.; 3]);
    u.put(gl, rbox(1.42, 0.24, 0.92, 0.1, 3), 0xffffff, [0., 0.48, 0.]);
    // Champignons.
    for (i, (c, x, z, k)) in [
        (0xff5a8f, -9.2, 3.4, 1.2),
        (0x55d8ff, -8.4, 4.2, 0.75),
        (0xa57bff, 9.1, 3.8, 1.25),
        (0xffcb2e, 8.3, 4.6, 0.7),
        (0x7ef0b0, 9.9, 2.6, 0.8),
        (0xff9ecb, -10.1, 2.4, 0.8),
    ]
    .into_iter()
    .enumerate()
    {
        let ch = u.grp(g, x, 0., z);
        u.m.n(ch).ech = DVec3::splat(k);
        u.put(ch, cyl(0.13, 0.19, 0.8), 0xfff3e2, [0., 0.4, 0.]);
        let chapeau = [[0., -0.12], [0.5, -0.12], [0.62, 0.], [0.5, 0.3], [0.2, 0.47], [0., 0.5]];
        let m = if n { luit(mat(c), c, 0.55) } else { mat(c) };
        u.put(ch, lathe(&chapeau, 48), m, [0., 0.8, 0.]);
        for (a, b) in [(0.3f64, 0.22), (2.2, 0.28), (4.1, 0.2), (5.3, 0.34)] {
            let p = [a.cos() * 0.4, 0.8 + b, a.sin() * 0.4];
            u.put(ch, geo::ball(0.075, 12, 8), 0xfffaf0, p);
        }
        if n {
            let (_, h) = u.halo(ch, c, [0., 0.9, 0.3], 2.6, 0.5);
            u.anime(move |m, q| {
                m.mats[h].opacite = (0.4 + 0.18 * (q.t * 1.5 + i as f64).sin()) as f32;
            });
        }
    }
    // Herbe et fleurs.
    let mut rd = Rng::new(9);
    let mut teinte = Hasard::new(9);
    for i in 0..46 {
        let a = rd.tire() * 2. * PI;
        let q = 7.4 + rd.tire() * 6.;
        let (x, z) = (a.cos() * q * 1.05, a.sin() * q * 0.62 + 1.4);
        let c = if i % 2 == 1 { dark(h1, 0.15) } else { light(h1, 0.12) };
        let rx = (rd.tire() - 0.5) * 0.5;
        let pose = en(x, 0.15, z).r(rx, 0., (rd.tire() - 0.5) * 0.6);
        u.put(g, cone(0.05, 0.34, 5), c, pose);
        if i % 4 == 0 {
            let c = teinte.couleur(&[0xffcb2e, 0xff82bd, 0xffffff]);
            u.put(g, geo::ball(0.09, 10, 8), c, [x + 0.2, 0.22, z]);
        }
    }
    if n {
        let cols = &[0xffcb2e, 0xff9ecb, 0xffe9b0];
        u.guirlande([-8.0, 6.2, -5.2], [8.2, 6.0, -5.4], 17, 1.4, cols, 1.);
    }
    let mut etoile = 3.;
    u.anime(move |m, q| {
        let t = q.t;
        let k = 0.85 + 0.1 * (t * 11.).sin() + 0.07 * (t * 23.7).sin();
        regle_lueur(m, lf, force(70., 14.) * k as f32);
        m.mats[hf_mat].opacite = force(0.6, 0.2) * k as f32;
        m.n(hf).ech = DVec3::splat(7.4 + k);
        if q.sort(15.) {
            let h = &mut *q.h;
            let p = DVec3::new(h.al(-0.4, 0.4), h.al(1.2, 2.0), 1.9);
            let j = Jet {
                forme: Forme::Point,
                couleur: h.couleur(&[0xffcb2e, 0xff8f2e, 0xff6a3a]),
                taille: h.al(0.07, 0.17),
                vie: h.al(1.4, 3.),
                v: [h.al(-0.3, 0.3), h.al(1.2, 2.4), 0.],
                flotte: 0.7,
                grossit: -0.6,
                ..JET
            };
            q.p.emet(p, j);
        }
        if q.sort(1.6) {
            let j = Jet {
                forme: Forme::Fumee,
                couleur: C(choix(0x8a6ab8, 0xffffff)),
                taille: 0.5,
                vie: 3.4,
                v: [0.1, 0.9, -0.1],
                flotte: 0.25,
                grossit: 1.6,
                alpha: 0.22,
                ..JET
            };
            q.p.emet(DVec3::new(q.h.al(-0.2, 0.2), 2.5, 1.6), j);
        }
        if n && q.sort(5.) {
            let h = &mut *q.h;
            let p = DVec3::new(h.al(-11., 11.), h.al(0.5, 4.), h.al(-4., 5.));
            let j = Jet {
                forme: Forme::Point,
                couleur: C(0xe8ff7a),
                taille: h.al(0.12, 0.22),
                vie: h.al(2., 4.),
                v: [h.al(-0.3, 0.3), h.al(-0.1, 0.25), 0.],
                flotte: 0.6,
                ..JET
            };
            q.p.emet(p, j);
        }
        etoile -= q.dt;
        if n && etoile < 0. {
            etoile = q.h.al(4., 9.);
            let (x, y) = (q.h.al(-9., 4.), q.h.al(10., 12.5));
            for i in 0..12 {
                let k = f64::from(i);
                let j = Jet {
                    forme: if i == 11 { Forme::Etoile } else { Forme::Point },
                    taille: 0.1 + k * 0.035,
                    vie: 0.9,
                    v: [8., -3.4, 0.],
                    alpha: 0.2 + k * 0.065,
                    ..JET
                };
                q.p.emet(DVec3::new(x + k * 0.16, y - k * 0.07, -12.), j);
            }
        }
    });
    Ambiance {
        fond: C(choix(0x2a1a6a, 0x9adcff)),
        brume: None,
        cle: if n { (C(0xb9b4ff), 1.35) } else { (C(0xfff3da), 2.5) },
        ciel: if n { (C(0x9d8dff), C(0x7a3a4a), 0.95) } else { (C(0xf4fbff), C(0x9ad08a), 1.6) },
        bord: (C(0xff9a5a), force(1.8, 0.8)),
    }
}
