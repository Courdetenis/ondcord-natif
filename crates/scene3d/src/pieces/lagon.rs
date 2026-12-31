//! Le lagon, une cabane sous l'eau.
use std::f64::consts::PI;

use super::*;
use crate::{
    atelier::en,
    couleur::{Rng, dark, light},
    geometrie::{Cylindre, caps, extr, lathe, octaedre, rbox, tore, tube},
    vie::{Forme, JET, Jet, vers},
};

pub const PLACES: [Place; 10] = [
    [-1.15, 0.7, -1.2, 0.06],
    [1.15, 0.7, -1.2, -0.06],
    [-3.6, 0.7, -0.5, 0.36],
    [3.6, 0.7, -0.5, -0.36],
    [-5.8, 0.55, 1.8, 0.74],
    [5.8, 0.55, 1.8, -0.74],
    [-4.0, 0.3, 4.3, 0.72],
    [4.0, 0.3, 4.3, -0.72],
    [-1.5, 0.06, 5.2, 0.35],
    [1.5, 0.06, 5.2, -0.35],
];

fn ocean(g: &mut Toile, n: bool) {
    let (w, h) = (1600., 900.);
    let eau = if n {
        [0x2a7ac0, 0x1a4a9c, 0x241f6e, 0x1a1450]
    } else {
        [0xbff5ff, 0x6fdcf5, 0x38b8e8, 0x2a8fd0]
    };
    let arrets = (0..4).map(|i| (f64::from(i) / 3., C(eau[i as usize]).into())).collect();
    g.fond(Encre::Droite([0., 0., 0., h], arrets));
    g.remplit_rect(0., 0., w, h);
    g.fond(if n { (0x8cdcff, 0.13) } else { (0xffffff, 0.28) });
    for [x, l, d] in [
        [0.1, 0.05, 0.16],
        [0.27, 0.1, 0.2],
        [0.5, 0.06, 0.1],
        [0.64, 0.12, 0.02],
        [0.86, 0.06, -0.08],
    ] {
        g.commence();
        g.va(w * x, 0.);
        g.ligne(w * (x + l), 0.);
        g.ligne(w * (x + l * 1.9 + d), h);
        g.ligne(w * (x - l * 0.4 + d), h);
        g.remplit();
    }
    let dunes = if n { [0x2a2f8c, 0x231f70] } else { [0x5cc8ec, 0x3fa8dc] };
    for (c, [y, f]) in dunes.into_iter().zip([[0.64, 1.], [0.76, 2.2f64]]) {
        g.fond(c);
        g.commence();
        g.va(0., h);
        for x in (0..=1600).step_by(8) {
            let x = f64::from(x);
            let v = (x * 0.006 * f + f).sin() * 46. + (x * 0.017 + f * 3.).sin() * 20.;
            g.ligne(x, h * y + v);
        }
        g.ligne(w, h);
        g.remplit();
    }
}

/// Étoile à cinq branches.
fn etoile(grand: f64, petit: f64, d: f64, bev: f64) -> Geometrie {
    extr(
        |s| {
            s.va(grand, 0.);
            for i in 1..10 {
                let q = if i % 2 == 1 { petit } else { grand };
                let (y, x) = (f64::from(i) * PI / 5.).sin_cos();
                s.ligne(x * q, y * q);
            }
        },
        d,
        bev,
    )
}

fn coquillage(u: &mut Outils, [x, z, ry]: P3, c: u32, k: f64) {
    let g = u.grp(RACINE, x, 0.1, z);
    u.m.n(g).angles()[1] = ry;
    u.m.n(g).ech = DVec3::splat(k);
    let c = C(c);
    for i in 0..9 {
        let a = f64::from(i - 4) * 0.3;
        let pose = en(a.sin() * 0.95, 1.0 + a.cos() * 0.72, -0.72 + a.abs() * 0.18)
            .r(0.12, 0., -a)
            .s(0.27, 1.05, 0.2);
        u.put(g, geo::ball(1., 22, 16), if i % 2 == 1 { c } else { light(c, 0.22) }, pose);
    }
    u.put(g, ball(1.), light(c, 0.3), en(0., 0.3, 0.1).s(1.35, 0.36, 1.05));
    u.put(g, ball(1.), 0xfff6ec, en(0., 0.5, 0.15).s(1.1, 0.2, 0.85));
}

#[derive(Clone, Copy)]
enum Corail {
    Branches,
    Tubes,
    Boule,
    Anemone,
}
fn corail(u: &mut Outils, rd: &mut Rng, [x, z, k]: P3, c: u32, sorte: Corail) {
    let g = u.grp(RACINE, x, 0., z);
    u.m.n(g).ech = DVec3::splat(k);
    let c = C(c);
    match sorte {
        Corail::Branches => {
            for i in 0..6 {
                let a = f64::from(i) / 6. * 2. * PI;
                let h = f64::from(i % 3) * 0.3;
                let (s, co) = (a + 0.4).sin_cos();
                let (bx, bz) = (co * 0.75, s * 0.55);
                let pts = [[0.; 3], [a.cos() * 0.35, 0.8, a.sin() * 0.3], [bx, 1.6 + h, bz]];
                let q = if i % 2 == 1 { c } else { light(c, 0.15) };
                u.put(g, tube(&pts, 0.15, 24, false), q, [0.; 3]);
                u.put(g, ball(0.2), light(c, 0.3), [bx, 1.66 + h, bz]);
            }
        }
        Corail::Tubes => {
            for i in 0..5 {
                let profil = [
                    [0., 0.],
                    [0.16, 0.],
                    [0.24, 0.8],
                    [0.36, 1.],
                    [0.26, 1.02],
                    [0.14, 0.8],
                    [0., 0.7],
                ];
                let q = if i % 2 == 1 { c } else { light(c, 0.18) };
                let j = f64::from(i);
                let pose = en((j * 1.4).cos() * 0.42, 0., (j * 1.4).sin() * 0.32)
                    .r(j.sin() * 0.2, 0., j.cos() * 0.2)
                    .s(1., 0.8 + f64::from(i % 3) * 0.35, 1.);
                u.put(g, lathe(&profil, 22), q, pose);
            }
        }
        Corail::Boule => {
            u.put(g, ball(1.), c, en(0., 0.4, 0.).s(0.9, 0.7, 0.8));
            for _ in 0..26 {
                let y = rd.tire() * 0.9;
                let (s, co) = (rd.tire() * 7.).sin_cos();
                let q = (1. - y * y).sqrt();
                let p = [co * q * 0.9, 0.4 + y * 0.7, s * q * 0.8];
                u.put(g, geo::ball(0.09, 10, 8), light(c, 0.35), p);
            }
        }
        Corail::Anemone => {
            u.put(g, cyl(0.4, 0.55, 0.5), dark(c, 0.2), [0., 0.25, 0.]);
            let bras: Vec<(Noeud, f64)> = (0..16)
                .map(|i| {
                    let a = f64::from(i) * 2.4;
                    let q = 0.28 * (f64::from(i) / 16.).sqrt() * 1.3;
                    let m = u.grp(g, a.cos() * q, 0.48, a.sin() * q);
                    let t = if i % 2 == 1 { c } else { light(c, 0.25) };
                    u.put(m, caps(0.07, 0.55), t, [0., 0.3, 0.]);
                    u.put(m, ball(0.1), 0xfff0d8, [0., 0.64, 0.]);
                    (m, a)
                })
                .collect();
            u.anime(move |m, q| {
                for (i, (n, a)) in bras.iter().enumerate() {
                    let i = i as f64 * 0.5;
                    let r = m.n(*n).angles();
                    r[0] = (q.t * 1.8 + i).sin() * 0.3 + a.sin() * 0.35;
                    r[2] = (q.t * 1.5 + i).cos() * 0.3 - a.cos() * 0.35;
                }
            });
        }
    }
}

/// Un poisson et sa queue.
fn poisson(u: &mut Outils, c: u32, c2: u32, k: f64) -> (Noeud, Noeud) {
    let g = u.grp(RACINE, 0., 0., 0.);
    u.m.n(g).ech = DVec3::splat(k);
    u.put(g, ball(1.), c, en(0., 0., 0.).s(0.62, 0.48, 0.3));
    u.put(g, ball(1.), c2, en(0.1, 0., 0.).s(0.12, 0.46, 0.31));
    let q = u.grp(g, -0.55, 0., 0.);
    let queue = extr(
        |s| {
            s.va(0., 0.);
            s.quad(-0.2, 0.4, -0.5, 0.42);
            s.quad(-0.32, 0., -0.5, -0.42);
            s.quad(-0.2, -0.4, 0., 0.);
        },
        0.05,
        0.04,
    );
    u.put(q, queue, c2, [0.; 3]);
    let dos = extr(
        |s| {
            s.va(-0.25, 0.);
            s.quad(-0.1, 0.4, 0.25, 0.3);
            s.ligne(0.2, 0.);
        },
        0.04,
        0.03,
    );
    u.put(g, dos, c2, [0., 0.38, 0.]);
    for s in [-1., 1.] {
        u.put(g, ball(0.11), 0xffffff, [0.36, 0.1, s * 0.22]);
        u.put(g, ball(0.06), 0x1f0f26, [0.41, 0.1, s * 0.29]);
    }
    (g, q)
}

fn meduse(u: &mut Outils, n: bool, i: f64, [x, y, z]: P3, c: u32, k: f64) {
    let g = u.grp(RACINE, x, y, z);
    u.m.n(g).ech = DVec3::splat(k);
    let m = Materiau {
        couleur: C(c).lineaire(),
        transparent: true,
        opacite: 0.82,
        rugosite: 0.15,
        vernis: 1.,
        ..Materiau::default()
    };
    let m = luit(m.double(), c, if n { 0.55 } else { 0.2 });
    let cloche = u.put(g, geo::sphere(1., 30, 18, 0., 2. * PI, 0., PI * 0.56), m, [0.; 3]);
    for s in [-1., 1.] {
        u.put(g, ball(0.09), 0x2a1f5a, [s * 0.3, 0.18, 0.92]);
    }
    let fils = [0, 1, 2, 3, 4, 5].map(|j| {
        let (s, co) = (f64::from(j) / 6. * 2. * PI).sin_cos();
        let fil = Cylindre { etages: 12, ..Cylindre::new(0.06, 0.02, 1.9, 6) }.geo();
        let m = mat(light(C(c), 0.3));
        let m = if n { luit(m, c, 0.4) } else { m };
        let f = u.put(g, fil.translate([0., -0.95, 0.]), m, [co * 0.55, 0., s * 0.55]);
        (u.souple(f), f64::from(j))
    });
    let (_, h) = u.halo(g, c, [0.; 3], 4.4, if n { 0.5 } else { 0.15 });
    u.anime(move |m, q| {
        let t = q.t;
        let q = (t * 2.1 + i * 1.7).sin();
        let k = q * 0.1;
        m.n(cloche).ech = DVec3::new(1. - k, 1. + k * 1.3, 1. - k);
        m.n(g).pos.x = x + (t * 0.3 + i).sin() * 0.9;
        m.n(g).pos.y = y + (t * 2.1 + i * 1.7 - 1.).sin() * 0.22 + (t * 0.4 + i).sin() * 0.5;
        for (f, j) in &fils {
            f.deforme(m, |o| {
                let yy = -o.y;
                DVec3::new(o.x + (t * 2.4 - yy * 2.6 + j).sin() * 0.16 * yy, o.y, o.z)
            });
        }
        m.mats[h].opacite = (if n { 0.42 } else { 0.12 } + q * 0.06) as f32;
    });
}

pub fn batit(u: &mut Outils, n: bool) -> Ambiance {
    let g = RACINE;
    let choix = move |a: u32, b: u32| if n { a } else { b };
    let force = move |a: f32, b: f32| if n { a } else { b };
    u.fond([1600, 900], |t| ocean(t, n), [0., 7., -16.], [48., 27.]);
    // Sable.
    let sable = geo::plan(36., 17., 80, 40)
        .deforme(|p| {
            let (x, y) = (p.x, p.y);
            let d = (x / 6.4).hypot((y + 1.7) / 4.6);
            let bord = if d > 1. { ((d - 1.) * 0.8).min(1.) } else { 0. };
            let vagues = 0.35 + (x * 0.9).sin() * 0.16 + (y * 1.3 + x * 0.4).sin() * 0.16;
            DVec3::new(x, y, bord * vagues + (y * 7. + x.sin() * 1.4).sin() * 0.02)
        })
        .normales_lisses();
    let pose = en(0., -0.02, -0.2).r(-PI / 2., 0., 0.);
    u.put(g, sable, mate(choix(0xd8a488, 0xffe0a8), 1.), pose);
    u.put(g, disque(5.0, 0.06), mate(0xff8fb8, 1.), en(0., 0.04, 2.2).s(1.06, 1., 0.72));
    u.put(g, disque(4.2, 0.06), mate(0xfff0d8, 1.), en(0., 0.06, 2.2).s(1.06, 1., 0.72));
    let pose = en(0., 0.07, 2.2).r(-PI / 2., 0., 0.3).s(1., 0.74, 1.);
    u.put(g, etoile(3.3, 1.5, 0.04, 0.16), mate(0xffb04a, 1.), pose);
    // Sièges coquillages.
    for (p, c, k) in [
        ([-1.15, -1.25, 0.06], 0xff82bd, 0.98),
        ([1.15, -1.25, -0.06], 0xff9f4a, 0.98),
        ([-3.65, -0.6, 0.36], 0xa57bff, 1.),
        ([3.65, -0.6, -0.36], 0x38c9d8, 1.),
        ([-5.9, 1.7, 0.74], 0xffc93c, 0.92),
        ([5.9, 1.7, -0.74], 0xff6f7f, 0.92),
    ] {
        coquillage(u, p, c, k);
    }
    for (s, c) in [(-1., 0x7fd8b0), (1., 0x8fb8ff)] {
        u.put(g, ball(1.), c, en(s * 4.0, 0.1, 4.3).s(1.05, 0.3, 0.95));
        for i in 0..6 {
            let (si, co) = f64::from(i).sin_cos();
            u.put(g, ball(0.1), 0xffffff, [s * 4. + co * 0.7, 0.3, 4.3 + si * 0.6]);
        }
    }
    // Coffre au trésor.
    let co = u.grp(g, 0., 0.1, 2.0);
    let or = Materiau { metal: 0.6, rugosite: 0.3, ..mat(0xffc93c) };
    u.put(co, rbox(1.7, 0.75, 1.1, 0.1, 2), 0xb5633a, [0., 0.38, 0.]);
    for x in [-0.6, 0.6] {
        u.put(co, rbox(0.16, 0.8, 1.16, 0.05, 1), or.clone(), [x, 0.39, 0.]);
    }
    let cv = u.grp(co, 0., 0.74, -0.5);
    let pose = en(0., 0.05, 0.5).r(0., 0., PI / 2.).s(0.55, 1., 1.);
    u.put(cv, geo::cyl(0.55, 0.55, 1.68, 30), 0xc9774a, pose);
    for x in [-0.6, 0.6] {
        let pose = en(x, 0.05, 0.5).r(0., 0., PI / 2.).s(0.56, 1., 1.);
        u.put(cv, geo::cyl(0.57, 0.57, 0.16, 30), or.clone(), pose);
    }
    let mut rd = Rng::new(6);
    let piece = Materiau { metal: 0.6, rugosite: 0.25, ..luit(mat(0xffd24a), 0xc98a12, 0.4) };
    for _ in 0..22 {
        let mut r = || rd.tire();
        let p = [(r() - 0.5) * 1.3, 0.74 + r() * 0.1, (r() - 0.5) * 0.8];
        let pose = Pose::from(p).r(r() * 2., r(), r() * 2.);
        u.put(co, geo::cyl(0.12, 0.12, 0.04, 16), piece.clone(), pose);
    }
    for (x, c) in [(-0.3, 0xff5a8f), (0.35, 0x38e8d8)] {
        let m = Materiau { rugosite: 0.1, vernis: 1., ..luit(mat(c), c, 0.3) };
        u.put(co, octaedre(0.16), m, [x, 0.9, 0.15]);
    }
    let (_, hc) = u.halo(co, 0xffc65a, [0., 1.2, 0.2], 4., 0.3);
    let mut ouvre = 0.;
    u.anime(move |m, q| {
        ouvre = vers(ouvre, if q.t % 9. < 4.5 { 1. } else { 0. }, 2.4, q.dt);
        m.n(cv).angles()[0] = -ouvre * 1.05 - 0.12;
        m.mats[hc].opacite = (0.1 + ouvre * 0.4) as f32;
        if ouvre > 0.3 && q.sort(9. * ouvre) {
            let h = &mut *q.h;
            let p = DVec3::new(h.al(-0.6, 0.6), 1.1, 2.0);
            let j = Jet {
                forme: Forme::Bulle,
                couleur: C(0xdff8ff),
                taille: h.al(0.14, 0.4),
                vie: h.al(2.4, 4.),
                v: [0., h.al(1., 1.9), 0.],
                flotte: 0.5,
                ..JET
            };
            q.p.emet(p, j);
        }
    });
    // Coraux.
    use Corail as K;
    for (p, c, s) in [
        ([-9.6, -2.4, 1.7], 0xff6f7f, K::Branches),
        ([9.8, -2.6, 1.75], 0xff82bd, K::Branches),
        ([-7.6, -3.8, 1.3], 0xffb04a, K::Tubes),
        ([7.4, -4., 1.4], 0xa57bff, K::Tubes),
        ([-9.4, 3.0, 1.0], 0xa57bff, K::Boule),
        ([9.5, 3.2, 1.05], 0xff8f2e, K::Boule),
        ([-8.1, 0.9, 1.15], 0xff5a8f, K::Anemone),
        ([8.3, 0.7, 1.1], 0x38d8c8, K::Anemone),
        ([-11.4, 0.4, 1.5], 0xf0c83f, K::Tubes),
        ([11.6, 0.4, 1.5], 0xff5a4f, K::Tubes),
    ] {
        corail(u, &mut rd, p, c, s);
    }
    // Algues.
    let algues = [
        (-10.6, -3.6, 6.4, 0x25a56a),
        (-9.9, -4., 5., 0x35c98a),
        (-11.4, -3.2, 4.2, 0x1f8a78),
        (10.8, -3.8, 6.8, 0x25a56a),
        (11.6, -3.4, 5.2, 0x35c98a),
        (10.1, -4.2, 4.4, 0x1f8a78),
        (-5.6, -5., 3.6, 0x25a56a),
        (5.4, -5.2, 3.4, 0x35c98a),
    ]
    .map(|(x, z, h, c)| {
        let m = Materiau { rugosite: 0.6, ..mat(c) }.double();
        let a = geo::boite(0.42, h, 0.08, [2, 18, 1]).translate([0., h / 2., 0.]);
        let a = u.put(g, a, m, [x, 0., z]);
        (u.souple(a), h, x)
    });
    u.anime(move |m, q| {
        let t = q.t;
        for (a, h, x) in &algues {
            a.deforme(m, |o| {
                let k = o.y / h;
                DVec3::new(
                    o.x * (1. - k * 0.75) * (1. + (k * 26.).sin() * 0.22)
                        + (t * 1.1 + k * 4. + x).sin() * 0.7 * k,
                    o.y,
                    o.z + (t * 0.9 + k * 3. + x).cos() * 0.3 * k,
                )
            });
        }
    });
    // Vieille épave.
    let ep = u.grp(g, 0., 0., -6.2);
    for i in 0..7 {
        let k = f64::from(i);
        let c = if i % 2 == 1 { 0x8a5078 } else { 0x9a5c86 };
        let pose = en(0., 0.3 + k * 0.74, -0.2 - k * 0.04).r(0., 0., f64::from(i % 3 - 1) * 0.008);
        u.put(ep, rbox(9.5 - k * 0.35, 0.72, 0.5, 0.12, 2), c, pose);
    }
    let cadre = Materiau { metal: 0.5, rugosite: 0.3, ..mat(0xffc93c) };
    for x in [-2.6, 0., 2.6] {
        u.put(ep, tore(0.62, 0.16, 14, 36), cadre.clone(), [x, 3.4, 0.1]);
        let pose = en(x, 3.4, 0.05).r(PI / 2., 0., 0.);
        u.put(ep, disque(0.6, 0.06), lum(choix(0xffcf6a, 0xc9f4ff)), pose);
        if n {
            u.halo(ep, 0xffb84a, [x, 3.4, 0.5], 2.6, 0.5);
        }
    }
    u.put(ep, cyl(0.16, 0.2, 5.5), 0x7a4468, en(2.2, 7.4, -0.6).r(0., 0., -0.12));
    let pose = en(2.4, 8.2, -0.6).r(0., 0., PI / 2. - 0.1);
    u.put(ep, cyl(0.09, 0.09, 3.4), 0x7a4468, pose);
    let m = Materiau { rugosite: 1., ..mat(0xff9ecb) }.double();
    let voile = u.put(ep, geo::plan(3., 2.1, 14, 8), m, [2.35, 7.0, -0.5]);
    let voile = u.souple(voile);
    u.anime(move |m, q| {
        let t = q.t;
        voile.deforme(m, |o| DVec3::new(o.x, o.y, (o.x * 1.6 + t * 1.2).sin() * 0.16 * (1. - o.y)));
    });
    // Poissons.
    let banc = [
        (0xff8f2e, 0xfff6ec, 0.8),
        (0xff8f2e, 0xfff6ec, 0.6),
        (0xffcb2e, 0x3f63f0, 0.75),
        (0xff5a8f, 0xffcb2e, 0.7),
        (0x55b4ff, 0xffe27a, 0.85),
        (0xa57bff, 0x7ef0b0, 0.6),
        (0xffcb2e, 0x3f63f0, 0.55),
    ]
    .map(|(c, c2, k)| poisson(u, c, c2, k));
    u.anime(move |m, q| {
        let t = q.t;
        for (i, (g, queue)) in banc.iter().enumerate() {
            let (k3, k4) = ((i % 3) as f64, (i % 4) as f64);
            let d = if i % 2 == 1 { 1. } else { -1. };
            let i = i as f64;
            let (s, c) = (t * (0.26 + k3 * 0.05) + i * 2.1).sin_cos();
            let r = 7.6 + k3 * 1.4;
            let n = m.n(*g);
            n.pos =
                DVec3::new(c * r * d, 6.0 + k4 * 0.95 + (t * 0.9 + i).sin() * 0.4, -2.4 + s * 2.);
            n.angles()[1] = (-c * 2.0).atan2(-s * r * d);
            m.n(*queue).angles()[1] = (t * 9. + i).sin() * 0.55;
        }
    });
    // Méduses.
    for (i, (p, c, k)) in [
        ([-6.4, 7.2, -3.4], 0xff9ecb, 1.1),
        ([5.6, 8.0, -4.], 0xa9a4ff, 1.3),
        ([9.4, 5.6, -1.], 0x7ef0ff, 0.75),
        ([-10.2, 6., -1.4], 0xc9a0ff, 0.8),
    ]
    .into_iter()
    .enumerate()
    {
        meduse(u, n, i as f64, p, c, k);
    }
    // Sous-marin.
    let sm = u.grp(g, 0., 9.6, -9.);
    u.put(sm, caps(0.85, 1.7), 0xffcb2e, en(0., 0., 0.).r(0., 0., PI / 2.));
    u.put(sm, cyl(0.42, 0.5, 0.7), 0xffcb2e, [0., 0.95, 0.]);
    let periscope = [[0., 1.2, 0.], [0., 1.7, 0.], [0.3, 1.8, 0.]];
    u.put(sm, tube(&periscope, 0.07, 24, false), 0xff8f2e, [0.; 3]);
    for x in [-0.7, 0.1, 0.9] {
        u.put(sm, tore(0.27, 0.07, 10, 26), 0xff8f2e, [x, 0.05, 0.8]);
        u.put(sm, disque(0.25, 0.05), lum(0xdff8ff), en(x, 0.05, 0.8).r(PI / 2., 0., 0.));
    }
    let hs = u.grp(sm, -1.9, 0., 0.);
    for i in 0..3 {
        let a = f64::from(i) * 2.1;
        let pose = en(0., a.cos() * 0.36, a.sin() * 0.36).r(a, 0., 0.).s(0.06, 0.36, 0.16);
        u.put(hs, geo::ball(1., 12, 8), 0xff5a4f, pose);
    }
    u.anime(move |m, q| {
        let t = q.t;
        let x = (t * 1.3) % 44. - 22.;
        let n = m.n(sm);
        n.pos = DVec3::new(x, 9.4 + (t * 0.7).sin() * 0.3, -9.);
        n.angles()[2] = (t * 0.7 + 1.).sin() * 0.05;
        m.n(hs).angles()[0] = t * 10.;
        if q.sort(7.) {
            let h = &mut *q.h;
            let j = Jet {
                forme: Forme::Bulle,
                couleur: C(0xdff8ff),
                taille: h.al(0.15, 0.35),
                vie: 1.6,
                v: [-0.6, h.al(0.4, 1.), 0.],
                flotte: 0.4,
                ..JET
            };
            q.p.emet(DVec3::new(x - 2., 9.4, -9.), j);
        }
    });
    // Étoiles de mer.
    for (x, z, c) in [(-2.9, 5.9, 0xff6f7f), (6.9, 4.6, 0xffb04a), (-7.2, 5.1, 0xff9ecb)] {
        u.put(g, etoile(0.46, 0.2, 0.1, 0.08), c, en(x, 0.16, z).r(-PI / 2., 0., x));
    }
    if n {
        u.lueur(g, 0xff9ecb, [-8., 4.4, 2.], 18., 11.);
        u.lueur(g, 0x58e0ff, [8., 4.4, 2.], 18., 11.);
        u.lueur(g, 0xffc65a, [0., 2.4, 2.8], 13., 8.);
    }
    u.anime(move |_, q| {
        if q.sort(5.) {
            let h = &mut *q.h;
            let p = DVec3::new(h.al(-12., 12.), h.al(0., 2.), h.al(-5., 5.));
            let j = Jet {
                forme: Forme::Bulle,
                couleur: C(choix(0x9fe0ff, 0xffffff)),
                taille: h.al(0.08, 0.26),
                vie: h.al(3., 6.),
                v: [0., h.al(0.8, 1.5), 0.],
                flotte: 0.45,
                alpha: 0.8,
                ..JET
            };
            q.p.emet(p, j);
        }
        if q.sort(5.) {
            let h = &mut *q.h;
            let p = DVec3::new(h.al(-11., 11.), h.al(1., 9.), h.al(-3., 5.));
            let j = Jet {
                forme: Forme::Point,
                couleur: C(0xdff8ff),
                taille: h.al(0.03, 0.08),
                vie: 5.,
                v: [h.al(-0.15, 0.15), h.al(-0.1, 0.06), 0.],
                flotte: 0.2,
                alpha: 0.6,
                ..JET
            };
            q.p.emet(p, j);
        }
    });
    let brume = |c, pres, loin| Some(Brume { couleur: C(c).lineaire(), pres, loin });
    Ambiance {
        brume: if n { brume(0x1f3a94, 15., 46.) } else { brume(0x8fe4f8, 17., 60.) },
        cle: if n { (C(0xc9ecff), 1.6) } else { (C(0xfffbe8), 2.4) },
        ciel: if n { (C(0x8fd0ff), C(0x6a4f9a), 1.1) } else { (C(0xeaffff), C(0xf0d0a0), 1.6) },
        bord: (C(0x7ef0ff), force(2.2, 1.)),
    }
}
