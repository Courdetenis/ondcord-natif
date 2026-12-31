//! La station.
use std::f64::consts::PI;

use super::*;
use crate::{
    atelier::en,
    couleur::Rng,
    geometrie::{caps, extr, rbox, tore},
    vie::{Forme, JET, Jet},
};

pub const PLACES: [Place; 10] = [
    [-1.15, 0.8, -1.1, 0.06],
    [1.15, 0.8, -1.1, -0.06],
    [-3.6, 0.8, -0.5, 0.36],
    [3.6, 0.8, -0.5, -0.36],
    [-5.7, 0.7, 1.7, 0.72],
    [5.7, 0.7, 1.7, -0.72],
    [-3.9, 0.35, 4.2, 0.7],
    [3.9, 0.35, 4.2, -0.7],
    [-1.5, 0.2, 5.1, 0.35],
    [1.5, 0.2, 5.1, -0.35],
];
const TOUCHES: [u32; 5] = [0xff5a8f, 0xf0c83f, 0x38d8ff, 0x7ef0b0, 0xff8f2e];

fn espace(g: &mut Toile, n: bool) {
    let (w, h) = (1600., 900.);
    g.fond(if n { 0x0d0b33 } else { 0x3a2f9c });
    g.remplit_rect(0., 0., w, h);
    for (x, y, r, c, a) in [
        (0.3, 0.35, 0.5, 0xb43cc8, 0.5),
        (0.7, 0.5, 0.55, 0x3278ff, 0.45),
        (0.52, 0.2, 0.35, 0xff6e8c, 0.4),
    ] {
        g.fond(Encre::Ronde(
            [w * x, h * y, 0., w * x, h * y, w * r * 0.6],
            vec![(0., Teinte(C(c), a)), (1., Teinte(C(0), 0.))],
        ));
        g.remplit_rect(0., 0., w, h);
    }
    let mut r = Rng::new(5);
    for i in 0..420 {
        g.alpha(0.4 + r.tire() * 0.6);
        let (x, y) = (r.tire() * w, r.tire() * h);
        let q = 0.6 + r.tire() * r.tire() * 3.;
        rond(g, x, y, q, [0xffffff, 0xffe27a, 0x9fe8ff, 0xffb8f0][i % 4]);
    }
    g.alpha(1.);
}

/// L'écran d'une console : une onde à gauche, des barres à droite.
fn ecran(s: f64, t: f64) -> Vec<u8> {
    let mut g = Toile::new(120, 70);
    g.fond(0x1c1650);
    g.remplit_rect(0., 0., 120., 70.);
    if s < 0. {
        g.encre(0x38e8ff);
        g.epais(3.);
        g.commence();
        for x in (0..=120).step_by(2) {
            let x = f64::from(x);
            let a = 16. * (x / 120. * PI).sin() * (0.6 + 0.4 * (t * 2.3).sin());
            g.ligne(x, 35. + (x * 0.13 + t * 6.).sin() * a);
        }
        g.trace();
    } else {
        for i in 0..12 {
            g.fond(TOUCHES[i % 5]);
            let i = i as f64;
            let b = 8. + ((t * 3. + i * 1.3).sin() * 46.).abs();
            g.remplit_rect(4. + i * 9.5, 66. - b, 6.5, b);
        }
    }
    g.pixels()
}

fn oeuf(u: &mut Outils, [x, y, z]: P3, ry: f64, c: u32, k: f64) {
    let g = u.grp(RACINE, x, y - 0.62, z);
    u.m.n(g).angles()[1] = ry;
    u.m.n(g).ech = DVec3::splat(k);
    let m = Materiau { vernis: 1., rugosite: 0.2, ..mat(0xffffff) }.double();
    let coque = geo::sphere(1.4, 44, 30, PI * 0.93, PI * 1.14, 0.55, 1.75);
    u.put(g, coque, m, en(0., 1.25, 0.1).s(1., 1.05, 0.95));
    u.put(g, ball(1.), c, en(0., 0.42, 0.1).s(1.12, 0.34, 1.0));
    u.put(g, cyl(0.16, 0.2, 0.5), 0x8b84d8, [0., 0.05, 0.]);
    u.put(g, disque(0.6, 0.1), 0x8b84d8, [0., -0.14, 0.]);
    u.put(g, tore(0.62, 0.04, 8, 40), lum(c), en(0., -0.1, 0.).r(PI / 2., 0., 0.));
}

pub fn batit(u: &mut Outils, n: bool) -> Ambiance {
    let g = RACINE;
    let choix = |a: u32, b: u32| if n { a } else { b };
    let force = move |a: f32, b: f32| if n { a } else { b };
    let (co, co2) = (choix(0x5a52b8, 0xe9e4ff), choix(0x7168d6, 0xffffff));
    u.fond([1600, 900], |t| espace(t, n), [0., 6., -26.], [64., 36.]);
    // Planètes.
    let pa = u.grp(g, -5.2, 8.0, -17.);
    let bande = u.toile(256, 128, |g| {
        let c = [0xff8f5a, 0xffb87a, 0xff6f7f, 0xffd29a, 0xff8f5a, 0xe8567f, 0xffc28a, 0xff7a6a];
        for (i, c) in c.into_iter().enumerate() {
            g.fond(c);
            g.remplit_rect(0., i as f64 * 16., 256., 17.);
        }
        rond(g, 90., 78., 12., 0xffe0b0);
    });
    let m = Materiau {
        carte: Some(bande),
        rugosite: 0.8,
        emission: [1.; 3],
        carte_emission: Some(bande),
        force_emission: 0.35,
        ..Materiau::default()
    };
    let p1 = u.put(pa, ball(2.7), m, en(0., 0., 0.).r(0., 0., 0.3));
    for (r, e, c) in [(3.7, 0.24, 0xffe0a8), (4.25, 0.15, 0xff9ecb), (4.65, 0.1, 0xffe0a8)] {
        let m = Materiau { couleur: C(c).fois(0.95), ..lum(c) };
        u.put(pa, tore(r, e, 3, 90), m, en(0., 0., 0.).r(1.25, 0.28, 0.).s(1., 1., 0.25));
    }
    let p2 = u.grp(g, 7.2, 9.0, -18.);
    let q2 = u.put(p2, ball(1.5), luit(mat(0x38c9d8), 0x1a7a9a, 0.6), [0.; 3]);
    for (a, b, k) in [(0.4f64, 0.4f64, 0.6), (2.2, -0.3, 0.75), (4., 0.5, 0.5), (5.2, -0.6, 0.55)] {
        let ((sa, ca), (sb, cb)) = (a.sin_cos(), b.sin_cos());
        let pose = en(ca * cb * 1.08, sb * 1.08, sa * cb * 1.08).s(1., 0.8, 1.);
        u.put(q2, geo::ball(k, 18, 14), 0x5cf0a0, pose);
    }
    let lu = u.grp(p2, 0., 0., 0.);
    u.put(lu, ball(0.34), 0xffe9b8, [2.5, 0.2, 0.]);
    u.anime(move |m, q| {
        for (n, k) in [(p1, 0.06), (q2, 0.12), (lu, 0.4)] {
            m.n(n).angles()[1] = q.t * k;
        }
    });
    u.halo(g, 0xff8f7a, [-5.2, 8., -19.], 13., 0.35);
    u.halo(g, 0x38d8ff, [7.2, 9., -20.], 8., 0.35);
    // Grande baie vitrée.
    let baie = extr(
        |s| {
            s.va(-17., -4.);
            s.ligne(17., -4.);
            s.ligne(17., 14.);
            s.ligne(-17., 14.);
            s.ferme();
            let (a, b, y0, e) = (9.4, 3.75, 6.3, 2.2);
            s.trou(|h| {
                h.va(-a + e, y0 - b);
                h.ligne(a - e, y0 - b);
                h.quad(a, y0 - b, a, y0 - b + e);
                h.ligne(a, y0 + b - e);
                h.quad(a, y0 + b, a - e, y0 + b);
                h.ligne(-a + e, y0 + b);
                h.quad(-a, y0 + b, -a, y0 + b - e);
                h.ligne(-a, y0 - b + e);
                h.quad(-a, y0 - b, -a + e, y0 - b);
            });
        },
        0.5,
        0.16,
    );
    u.put(g, baie, Materiau { rugosite: 0.4, ..mat(co) }, [0., 0., -4.4]);
    for x in [-3.15, 3.15] {
        u.put(g, rbox(0.32, 7.8, 0.4, 0.14, 3), co2, [x, 6.3, -4.35]);
    }
    let cadre: Vec<P3> = (0..=80)
        .map(|i| {
            let (s, c) = (f64::from(i) / 80. * 2. * PI).sin_cos();
            let k = (c.abs().powi(5) + s.abs().powi(5)).powf(-1. / 5.);
            [c * k * 9.35, 6.3 + s * k * 3.7, -3.95]
        })
        .collect();
    u.put(g, geo::tube(&cadre, 0.13, 260, true), lum(choix(0xff9ecb, 0xff82bd)), [0.; 3]);
    // Sol.
    let m = Materiau { rugosite: 0.7, vernis: 0.1, ..mat(choix(0x3a3390, 0xc9c0f5)) };
    u.put(g, geo::cyl(12.5, 12.8, 0.5, 48), m, en(0., -0.25, 0.4).s(1., 1., 0.72));
    let m = mate(co2, 0.8);
    u.put(g, geo::cyl(5.6, 5.6, 0.06, 48), m, en(0., 0.02, 2.3).s(1.05, 1., 0.72));
    let anneaux = [5.7, 3.1].map(|r| {
        let pose = en(0., 0.06, 2.3).r(PI / 2., 0., 0.).s(1.05, 0.72, 1.);
        let a = u.put(g, tore(r, 0.06, 8, 90), lum(0x38d8ff), pose);
        u.propre(a)
    });
    u.anime(move |m, q| {
        for (i, a) in anneaux.iter().enumerate() {
            let c = C(if i > 0 { 0xff9ecb } else { 0x38d8ff });
            m.mats[*a].couleur = c.fois(0.75 + 0.25 * (q.t * 2.2 - i as f64 * 1.4).sin());
        }
    });
    for i in 0..16 {
        let a = f64::from(i) / 16. * 2. * PI;
        let c = lum(if i % 2 == 1 { 0xf0c83f } else { 0xff6f9f });
        let pose = en(a.cos() * 9.4, 0.02, 0.4 + a.sin() * 6.6).r(0., -a, 0.);
        u.put(g, rbox(0.7, 0.05, 0.2, 0.02, 1), c, pose);
    }
    // Sièges.
    for (x, y, z, ry, c, k) in [
        (-1.15, 0.8, -1.2, 0.06, 0xff6f9f, 1.),
        (1.15, 0.8, -1.2, -0.06, 0xff8f2e, 1.),
        (-3.65, 0.8, -0.6, 0.36, 0xf0c83f, 1.),
        (3.65, 0.8, -0.6, -0.36, 0x25c4c1, 1.),
        (-5.8, 0.7, 1.6, 0.72, 0x55b4ff, 0.95),
        (5.8, 0.7, 1.6, -0.72, 0xa57bff, 0.95),
    ] {
        oeuf(u, [x, y, z], ry, c, k);
    }
    for (s, c) in [(-1., 0xff5a4f), (1., 0x7ef0b0)] {
        u.put(g, ball(1.), c, en(s * 3.9, 0.22, 4.2).s(0.95, 0.24, 0.9));
    }
    // Table holographique.
    u.put(g, cyl(0.75, 1.1, 0.75), co2, [0., 0.38, 2.1]);
    u.put(g, cyl(1.15, 0.85, 0.2), 0xff9ecb, [0., 0.82, 2.1]);
    u.put(g, disque(0.95, 0.04), lum(0x38d8ff), [0., 0.93, 2.1]);
    let ho = u.grp(g, 0., 1.75, 2.1);
    let m = Materiau { transparent: true, opacite: 0.75, ..lum(0x7ae8ff) };
    let fil = u.put(ho, geo::fil(&geo::icosaedre(0.52, 1)), m, [0.; 3]);
    let fil = u.m.n(fil);
    if let Objet::Maille { geo, mat } = fil.objet {
        fil.objet = Objet::Lignes { geo, mat };
    }
    let h2 = u.put(ho, tore(0.82, 0.02, 6, 50), lum(0xff9ecb), en(0., 0., 0.).r(1.2, 0., 0.));
    u.put(h2, ball(0.09), lum(0xffe27a), [0.82, 0., 0.]);
    u.halo(g, 0x38d8ff, [0., 1.6, 2.1], 4.2, 0.5);
    u.lueur(g, 0x38d8ff, [0., 2., 2.6], force(24., 6.), 9.);
    u.anime(move |m, q| {
        let n = m.n(ho);
        n.angles()[1] = q.t * 0.6;
        n.pos.y = 1.75 + (q.t * 1.6).sin() * 0.08;
        m.n(h2).angles()[2] = q.t * 1.4;
    });
    // Consoles.
    for s in [-1., 1.] {
        let k = u.grp(g, s * 9.0, 0., -1.4);
        u.m.n(k).angles()[1] = -s * 0.75;
        u.put(k, rbox(3.2, 1.6, 1.3, 0.22, 3), co2, [0., 0.8, 0.]);
        u.put(k, rbox(3.0, 0.2, 1.0, 0.08, 2), 0x2b2466, en(0., 1.62, 0.1).r(0.35, 0., 0.));
        let touches: Vec<Mat> = (0..21)
            .map(|i| {
                let l = f64::from(i / 7);
                let pose = en(f64::from(i % 7 - 3) * 0.38, 1.84 - l * 0.1, -0.18 + l * 0.3)
                    .r(0.35, 0., 0.);
                let t = u.put(k, rbox(0.24, 0.1, 0.18, 0.04, 1), lum(0xffffff), pose);
                u.propre(t)
            })
            .collect();
        let mut vu = f64::NAN;
        u.anime(move |m, q| {
            let f = (q.t * 3.2 + s).floor();
            if f == vu {
                return;
            }
            vu = f;
            let f = f.max(0.) as usize;
            for (i, t) in touches.iter().enumerate() {
                let c = if (i * 7 + f * 3) % 5 < 3 { TOUCHES[(i + f) % 5] } else { 0x4a4298 };
                m.mats[*t].couleur = C(c).lineaire();
            }
        });
        u.put(k, rbox(2.4, 1.5, 0.14, 0.1, 2), 0x2b2466, [0., 2.9, -0.4]);
        let carte = u.toile(120, 70, |_| ());
        u.m.textures[carte.tex].pixels = ecran(s, 0.).into();
        u.put(k, geo::plan(2.15, 1.27, 1, 1), Outils::image(carte), [0., 2.9, -0.32]);
        let mut vu = f64::NAN;
        u.anime(move |m, q| {
            let f = (q.t * 14.).floor();
            if f != vu {
                vu = f;
                let t = &mut m.textures[carte.tex];
                t.pixels = ecran(s, q.t).into();
                t.version += 1;
            }
        });
    }
    // Objets en apesanteur.
    let mut h = Hasard::new(17);
    let ob = [(-7.4, 5.4, 0.4), (7.2, 5.7, 0.8), (9.0, 4.0, 3.2), (-9.2, 3.6, 3.4)]
        .map(|(x, y, z)| (u.grp(g, x, y, z), x, y, z, h.al(0., 7.)));
    let [beignet, cube, tasse, pizza] = ob.map(|o| o.0);
    u.put(beignet, tore(0.42, 0.2, 18, 40), 0xffb87a, [0.; 3]);
    u.put(beignet, tore(0.42, 0.21, 18, 40), 0xff6f9f, en(0., 0., 0.05).s(1., 1., 0.85));
    for i in 0..12 {
        let k = f64::from(i);
        let (s, c) = (k * 0.53).sin_cos();
        let teinte = h.couleur(&[0xffffff, 0xffe27a, 0x55d8ff]);
        u.put(beignet, caps(0.02, 0.06), teinte, en(c * 0.42, s * 0.42, 0.24).r(0., 0., k));
    }
    let cs = [0xff5a4f, 0xffcb2e, 0x35bf74, 0x3f63f0, 0xffffff, 0xff8f2e];
    for i in 0..27usize {
        let p = [i % 3, i / 3 % 3, i / 9].map(|v| (v as f64 - 1.) * 0.29);
        u.put(cube, rbox(0.27, 0.27, 0.27, 0.04, 1), cs[(i * 5 + i / 3) % 6], p);
    }
    u.put(tasse, cyl(0.3, 0.24, 0.5), 0xf0c83f, [0.; 3]);
    u.put(tasse, tore(0.17, 0.05, 10, 24), 0xf0c83f, [0.32, 0., 0.]);
    u.put(tasse, disque(0.27, 0.03), 0x5a2f24, [0., 0.24, 0.]);
    let part = extr(
        |s| {
            s.va(-0.5, 0.4);
            s.ligne(0.5, 0.4);
            s.ligne(0., -0.6);
        },
        0.1,
        0.04,
    );
    u.put(pizza, part, 0xffd86b, [0.; 3]);
    u.put(pizza, rbox(1.15, 0.2, 0.22, 0.09, 2), 0xe0944a, [0., 0.46, 0.]);
    for (x, y) in [(-0.18, 0.2), (0.18, 0.16), (0., -0.12)] {
        u.put(pizza, disque(0.11, 0.05), 0xff5a4f, en(x, y, 0.09).r(PI / 2., 0., 0.));
    }
    u.anime(move |m, q| {
        let t = q.t;
        for (g, x, y, z, p) in &ob {
            let n = m.n(*g);
            n.pos = DVec3::new(
                x + (t * 0.4 + p).sin() * 0.35,
                y + (t * 0.55 + p * 2.).sin() * 0.45,
                *z,
            );
            *n.angles() = [t * 0.3 + p, t * 0.42 + p, (t * 0.3).sin() * 0.6];
        }
    });
    // Petit robot.
    let ro = u.grp(g, 0., 7., 0.);
    u.put(ro, ball(0.5), 0xffffff, en(0., 0., 0.).s(1., 0.9, 1.));
    u.put(ro, ball(1.), 0x2b2466, en(0., 0.02, 0.3).s(0.36, 0.26, 0.25));
    let yeux = [-1., 1.]
        .map(|s| u.put(ro, ball(0.07), lum(0x7ef0ff), en(s * 0.14, 0.04, 0.53).s(1., 1.5, 0.5)));
    u.put(ro, cyl(0.02, 0.02, 0.3), 0x8b84d8, [0., 0.55, 0.]);
    let ant = u.put(ro, ball(0.08), lum(0xff5a8f), [0., 0.72, 0.]);
    let ant = u.propre(ant);
    for s in [-1., 1.] {
        u.put(ro, ball(1.), 0xff9ecb, en(s * 0.55, -0.05, 0.).s(0.1, 0.24, 0.18));
    }
    u.anime(move |m, q| {
        let t = q.t;
        let (s, c) = (t * 0.28).sin_cos();
        let n = m.n(ro);
        n.pos = DVec3::new(c * 7.4, 6.2 + (t * 1.7).sin() * 0.3, s * 2.2 + 0.6);
        n.angles()[1] = (-s * 7.4).atan2(c * 2.2) * 0.4;
        let vif = (t * 6.).sin() > 0.;
        m.mats[ant].couleur = C(if vif { 0xff5a8f } else { 0x5a2f5a }).lineaire();
        for o in yeux {
            m.n(o).ech.y = if t % 3.7 < 0.12 { 0.2 } else { 1.5 };
        }
    });
    if n {
        u.lueur(g, 0xff6fae, [-8., 4., 2.], 20., 10.);
        u.lueur(g, 0x7a7aff, [8., 4., 2.], 20., 10.);
    }
    u.anime(move |_, q| {
        if q.sort(9.) {
            let h = &mut *q.h;
            let p = DVec3::new(h.al(-13., -6.), h.al(3., 13.), -21.);
            let j = Jet {
                forme: Forme::Point,
                couleur: h.couleur(&[0xffffff, 0x9fe8ff, 0xffe27a]),
                taille: h.al(0.1, 0.3),
                vie: 4.,
                v: [h.al(3., 7.), 0., 0.],
                ..JET
            };
            q.p.emet(p, j);
        }
        if q.sort(4.) {
            let h = &mut *q.h;
            let p = DVec3::new(h.al(-0.6, 0.6), 1.1, 2.1 + h.al(-0.5, 0.5));
            let j = Jet {
                forme: Forme::Point,
                couleur: C(0x7ae8ff),
                taille: h.al(0.05, 0.12),
                vie: 1.6,
                v: [0., h.al(0.4, 1.), 0.],
                ..JET
            };
            q.p.emet(p, j);
        }
        if q.sort(2.) {
            let h = &mut *q.h;
            let p = DVec3::new(h.al(-9., 9.), h.al(1., 7.), h.al(-2., 4.));
            let j = Jet {
                forme: Forme::Etoile,
                taille: h.al(0.05, 0.13),
                vie: 3.,
                v: [h.al(-0.1, 0.1), h.al(-0.1, 0.1), 0.],
                tourne: 0.6,
                alpha: 0.8,
                ..JET
            };
            q.p.emet(p, j);
        }
    });
    Ambiance {
        brume: None,
        cle: if n { (C(0xe2dcff), 1.8) } else { (C(0xffffff), 2.3) },
        ciel: if n { (C(0xa9a4ff), C(0x6a3f9a), 1.05) } else { (C(0xffffff), C(0xb8a8f0), 1.5) },
        bord: (C(0xff9ecb), force(2.2, 1.2)),
    }
}
