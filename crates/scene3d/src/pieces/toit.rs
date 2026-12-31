//! Le toit.
use std::f64::consts::PI;

use super::*;
use crate::{
    atelier::en,
    couleur::{Rng, dark, light},
    geometrie::{cone, lathe, rbox, tore},
    vie::{Forme, JET, Jet},
};

pub const PLACES: [Place; 10] = [
    [-1.1, 0.72, -1.0, 0.06],
    [1.1, 0.72, -1.0, -0.06],
    [-3.35, 0.72, -0.7, 0.3],
    [3.35, 0.72, -0.7, -0.3],
    [-5.7, 0.55, 1.5, 0.7],
    [5.7, 0.55, 1.5, -0.7],
    [-3.9, 0.3, 4.2, 0.7],
    [3.9, 0.3, 4.2, -0.7],
    [-1.5, 0.06, 5.2, 0.35],
    [1.5, 0.06, 5.2, -0.35],
];

fn couchant(g: &mut Toile, n: bool) {
    let (w, h) = (1600., 900.);
    let ciel = if n {
        [0x0f1046, 0x3b1f86, 0xb0358f, 0xff7f6e]
    } else {
        [0xff9ec4, 0xffc0a8, 0xffe0a8, 0xfff3d0]
    };
    let arrets = (0..4).map(|i| (f64::from(i) / 3., C(ciel[i as usize]).into())).collect();
    g.fond(Encre::Droite([0., 0., 0., h * 0.85], arrets));
    g.remplit_rect(0., 0., w, h);
    if n {
        let mut r = Rng::new(3);
        for _ in 0..110 {
            let (x, y) = (r.tire() * w, r.tire() * h * 0.4);
            rond(g, x, y, 0.8 + r.tire() * 1.8, (0xffffff, 0.8));
        }
    }
    // Le soleil, coupé de bandes.
    g.garde();
    g.commence();
    let (x, y) = (w * 0.5, h * 0.56);
    g.arc(x, y, 150., 0., 7.);
    g.ferme();
    for i in 0..6 {
        let i = f64::from(i);
        g.rect(x - 170., y + 14. + i * 24., 340., 5. + i * 2.6);
    }
    g.decoupe_pair();
    rond(g, x, y, 150., if n { 0xffb0d0 } else { 0xfff6d8 });
    g.rend();
}
fn facade(g: &mut Toile, c: C, graine: i32, n: bool) {
    let mut r = Rng::new(graine);
    g.fond(c);
    g.remplit_rect(0., 0., 128., 256.);
    for y in (10..250).step_by(20) {
        for x in (10..120).step_by(19) {
            let q = if r.tire() <= 0.45 {
                dark(c, 0.22)
            } else if n {
                C([0xffd86b, 0xff9ecb, 0x8fe6ff, 0xfff0c9][(r.tire() * 4.) as usize])
            } else {
                C(0xfff6e0)
            };
            g.fond(q);
            g.remplit_rect(x.into(), y.into(), 10., 11.);
        }
    }
}

fn tasse(g: &mut Toile, w: f64, h: f64) {
    g.commence();
    g.va(w * 0.28, h * 0.4);
    g.ligne(w * 0.72, h * 0.4);
    g.ligne(w * 0.64, h * 0.84);
    g.ligne(w * 0.36, h * 0.84);
    g.ferme();
    g.trace();
    g.commence();
    g.va(w * 0.3, h * 0.56);
    g.ligne(w * 0.7, h * 0.56);
    g.trace();
    for x in [0.38, 0.5, 0.62] {
        g.commence();
        g.va(w * x, h * 0.3);
        g.quad(w * (x - 0.07), h * 0.23, w * x, h * 0.17);
        g.quad(w * (x + 0.06), h * 0.11, w * x, h * 0.07);
        g.trace();
    }
}
fn onde(g: &mut Toile, w: f64, h: f64) {
    g.commence();
    for i in 0..=80 {
        let t = f64::from(i) / 80.;
        let e = (-(t - 0.5).powi(2) * 14.).exp();
        g.ligne(w * (0.1 + t * 0.8), h * (0.5 + (t * PI * 9.).sin() * e * 0.33));
    }
    g.trace();
}

struct Enseigne {
    p: P3,
    ry: f64,
    taille: [f64; 2],
    c: u32,
    dessin: fn(&mut Toile, f64, f64),
}
fn enseigne(u: &mut Outils, n: bool, e: Enseigne) {
    let ([x, y, z], [w, h]) = (e.p, e.taille);
    let g = u.grp(RACINE, x, y, z);
    u.m.n(g).angles()[1] = e.ry;
    u.put(g, rbox(w, h, 0.3, 0.12, 2), if n { 0x241250 } else { 0xffffff }, [0.; 3]);
    let [l, t] = [w, h].map(|v| (v * 110.).round());
    let carte = u.toile(l as u32, t as u32, |q| {
        q.rond();
        q.ombre(Some((C(e.c), 22.)));
        let c = if n { light(C(e.c), 0.35) } else { C(e.c) };
        q.encre(c);
        q.epais(11.);
        (e.dessin)(q, l, t);
        (e.dessin)(q, l, t);
    });
    let m = Materiau { transparent: true, ..Outils::image(carte) };
    let p = u.put(g, geo::plan(w * 0.92, h * 0.9, 1, 1), m, [0., 0., 0.17]);
    let p = u.propre(p);
    if n {
        u.halo(g, e.c, [0., 0., 0.5], w.max(h) * 1.9, 0.42);
    }
    u.anime(move |m, q| {
        // Tiré du temps : objets arrêtés, l'enseigne ne clignote plus.
        let k = if (q.t * 1.3 + x).sin() > 0.94 {
            0.45 + 0.5 * Hasard::new(q.t.to_bits()).tire()
        } else {
            1.
        };
        m.mats[p].couleur = [k as f32; 3];
    });
}

pub fn batit(u: &mut Outils, n: bool) -> Ambiance {
    let g = RACINE;
    let choix = move |a: u32, b: u32| if n { a } else { b };
    let force = move |a: f32, b: f32| if n { a } else { b };
    u.fond([1600, 900], |t| couchant(t, n), [0., 8.4, -22.], [60., 33.8]);
    // Ville.
    let mut rd = Rng::new(12);
    let cl = if n {
        [0x3a2a8c, 0x54309a, 0x2a2478, 0x6a2f92]
    } else {
        [0xff9fb0, 0xffb48a, 0xe88fc0, 0xf7a8d0]
    };
    let murs = [0, 1, 2, 3]
        .map(|i| Outils::image(u.toile(128, 256, |t| facade(t, C(cl[i]), i as i32 + 3, n))));
    for i in 0..26 {
        let x = -18. + f64::from(i) * 1.45 + rd.tire() * 0.6;
        let l = 1.5 + rd.tire() * 1.5;
        let h = 3. + rd.tire() * 6.5 + if x.abs() > 7. { 2.4 } else { 0. };
        let z = -9. - rd.tire() * 7.;
        let j = i as usize % 4;
        u.put(g, bloc(l, h, l), murs[j].clone(), [x, h / 2. - 3.2, z]);
        if i % 3 == 0 {
            u.put(g, cyl(0.05, 0.05, 1.4), lum(cl[j]), [x, h - 2.6, z]);
            let feu = u.put(g, geo::ball(0.12, 10, 8), lum(0xff5a5a), [x, h - 1.9, z]);
            let feu = u.propre(feu);
            u.anime(move |m, q| {
                let vif = (q.t * 2.4 + f64::from(i)).sin() > 0.2;
                m.mats[feu].couleur = C(if vif { 0xff5a5a } else { 0x5a1f3a }).lineaire();
            });
        }
    }
    // Sol et muret.
    u.put(g, rbox(26., 0.4, 14., 0.08, 1), mate(choix(0x5a3a78, 0xe8b8c8), 0.9), [0., -0.2, 0.6]);
    for i in -8..=8 {
        for j in -3..=4 {
            if (i + j) % 2 != 0 {
                let p = [f64::from(i) * 1.5, 0.01, f64::from(j) * 1.5 + 1.];
                u.put(g, bloc(1.46, 0.02, 1.46), mate(choix(0x684589, 0xf3c9d5), 0.9), p);
            }
        }
    }
    u.put(g, rbox(26., 1.25, 0.5, 0.14, 2), choix(0x7a4f9c, 0xffd0dc), [0., 0.6, -4.2]);
    u.put(g, rbox(26.2, 0.22, 0.74, 0.1, 2), 0xff9ecb, [0., 1.3, -4.2]);
    u.put(g, rbox(9.6, 0.06, 6.4, 0.03, 1), mate(choix(0x25a9b8, 0x5fdcd2), 1.), [0., 0.05, 2.4]);
    for x in [-3.6, -1.2, 1.2, 3.6] {
        u.put(g, rbox(0.9, 0.07, 6.4, 0.03, 1), mate(0xfff0d8, 1.), [x, 0.055, 2.4]);
    }
    // Banquettes en palettes.
    for i in 0..5 {
        let z = -1.75 + f64::from(i) * 0.4;
        u.put(g, rbox(9.4, 0.12, 0.32, 0.04, 1), 0xe0a266, [0., 0.5, z]);
    }
    for x in [-4.3, -1.5, 1.5, 4.3] {
        u.put(g, rbox(0.24, 0.46, 1.9, 0.06, 1), 0xc5824c, [x, 0.23, -0.95]);
    }
    for i in 0..4 {
        let (a, b) = if i % 2 == 1 { (0xff6f9f, 0xff8fb8) } else { (0xff8fb8, 0xff6f9f) };
        let x = -3.42 + f64::from(i) * 2.28;
        u.put(g, rbox(2.24, 0.34, 1.85, 0.16, 4), a, [x, 0.72, -0.95]);
        u.put(g, rbox(2.2, 1.15, 0.46, 0.22, 4), b, en(x, 1.45, -1.9).r(-0.16, 0., 0.));
    }
    for s in [-1., 1.] {
        let pose = en(s * 5.7, 0.3, 1.5).r(0., s * -0.7, 0.);
        u.put(g, rbox(1.7, 0.5, 1.6, 0.2, 4), 0xf0c83f, pose);
        let galette = [[0., -0.16], [0.75, -0.16], [0.95, 0.], [0.75, 0.16], [0., 0.14]];
        u.put(g, lathe(&galette, 48), 0x25c4c1, [s * 3.9, 0.2, 4.2]);
    }
    // Table lumineuse et verres.
    u.put(g, geo::cyl(1.15, 1.25, 0.5, 8), 0x2b1f58, [0., 0.3, 2.0]);
    u.put(g, geo::cyl(1.25, 1.25, 0.1, 8), 0xff9ecb, [0., 0.6, 2.0]);
    u.put(g, geo::cyl(0.75, 0.75, 0.05, 30), lum(0xffd86b), [0., 0.66, 2.0]);
    for (x, z, c) in [(-0.85, 2.3, 0x55d8ff), (0.8, 1.6, 0xff8f2e), (0.5, 2.75, 0x7ef0b0)] {
        let verre = Materiau {
            couleur: C(c).lineaire(),
            transparent: true,
            opacite: 0.75,
            rugosite: 0.1,
            vernis: 1.,
            ..Materiau::default()
        };
        u.put(g, cyl(0.13, 0.09, 0.32), verre, [x, 0.82, z]);
        u.put(g, cyl(0.012, 0.012, 0.3), 0xffffff, en(x + 0.05, 1.0, z).r(0., 0., -0.25));
    }
    u.halo(g, 0xffc65a, [0., 1., 2.], 4., force(0.5, 0.12));
    u.lueur(g, 0xffc65a, [0., 1.6, 2.4], force(26., 5.), 10.);
    // Enseignes.
    let p = [-8.6, 4.3, -3.4];
    enseigne(u, n, Enseigne { p, ry: 0.35, taille: [2.4, 3.6], c: 0xff5aa8, dessin: tasse });
    let p = [8.4, 4.6, -3.4];
    enseigne(u, n, Enseigne { p, ry: -0.35, taille: [3.4, 2.3], c: 0x38d8ff, dessin: onde });
    for s in [-1., 1.] {
        for d in [-0.7, 0.7] {
            u.put(g, cyl(0.07, 0.07, 3.), 0x2b1f58, [s * 8.5 + d, 1.4, -3.7]);
        }
    }
    // Château d'eau.
    let ce = u.grp(g, 11., 0., -5.6);
    u.put(ce, geo::cyl(1.5, 1.5, 2.5, 28), 0xff8f2e, [0., 5.4, 0.]);
    for y in [4.6, 5.4, 6.2] {
        u.put(ce, tore(1.51, 0.06, 8, 40), 0xfff0d8, en(0., y, 0.).r(PI / 2., 0., 0.));
    }
    u.put(ce, cone(1.75, 1.3, 28), 0xff5a4f, [0., 7.3, 0.]);
    for (x, z) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
        u.put(ce, cyl(0.1, 0.1, 4.4), 0x7a4f9c, [x, 2.1, z]);
    }
    // Ventilateur.
    let ve = u.grp(g, -11., 1., -1.6);
    u.m.n(ve).angles()[1] = 0.6;
    u.put(ve, rbox(2.2, 1.9, 1.6, 0.16, 3), 0xe6dcf5, [0.; 3]);
    u.put(ve, disque(0.75, 0.06), 0x3b2a68, en(0., 0., 0.82).r(PI / 2., 0., 0.));
    let he = u.grp(ve, 0., 0., 0.9);
    for i in 0..4 {
        let a = f64::from(i) * PI / 2.;
        let pose = en(a.cos() * 0.34, a.sin() * 0.34, 0.).r(0.5, 0., a).s(0.34, 0.15, 0.04);
        u.put(he, geo::ball(1., 12, 8), 0xff9ecb, pose);
    }
    u.anime(move |m, q| m.n(he).angles()[2] = q.t * 5.);
    // Télescope.
    let te = u.grp(g, 8.4, 0., 1.9);
    u.m.n(te).angles()[1] = 2.4;
    for i in 0..3 {
        let (s, c) = (f64::from(i) * 2.1).sin_cos();
        let pose = en(c * 0.35, 0.85, s * 0.35).r(s * 0.4, 0., -c * -0.4);
        u.put(te, cyl(0.05, 0.05, 1.8), 0xfff0d8, pose);
    }
    let tl = u.grp(te, 0., 1.8, 0.);
    u.m.n(tl).angles()[0] = -0.6;
    u.put(tl, cyl(0.24, 0.3, 1.7), 0x8d5cf0, en(0., 0., 0.).r(PI / 2., 0., 0.));
    u.put(tl, cyl(0.34, 0.34, 0.3), 0xffc93c, en(0., 0., 0.85).r(PI / 2., 0., 0.));
    u.anime(move |m, q| m.n(tl).angles()[1] = (q.t * 0.3).sin() * 0.3);
    // Plantes.
    for (x, z, k) in [(-8.7, 1.9, 1.1), (-9.7, 3.6, 0.8), (10., 3.7, 1.)] {
        let p = u.grp(g, x, 0., z);
        u.m.n(p).ech = DVec3::splat(k);
        u.put(p, rbox(1.2, 0.9, 1.2, 0.16, 3), 0xff9ecb, [0., 0.45, 0.]);
        let feuilles = [0, 1, 2, 3, 4, 5, 6, 7, 8].map(|i| {
            let f = u.grp(p, 0., 0.8, 0.);
            u.m.n(f).angles()[1] = f64::from(i) * 2.4;
            let c = if i % 2 == 1 { 0x2fae6a } else { 0x4fd188 };
            let pose =
                en(0., 0.7 + f64::from(i % 3) * 0.24, 0.35).r(0.5, 0., 0.).s(0.24, 0.75, 0.07);
            u.put(f, geo::ball(1., 14, 10), c, pose);
            f
        });
        u.anime(move |m, q| {
            for (i, f) in feuilles.iter().enumerate() {
                m.n(*f).angles()[2] = (q.t * 1.7 + i as f64 + x).sin() * 0.08;
            }
        });
    }
    for s in [-1., 1.] {
        u.put(g, cyl(0.07, 0.07, 7.), 0x2b1f58, [s * 7., 3.5, -3.9]);
    }
    u.guirlande([-7., 6.9, -3.9], [7., 6.9, -3.9], 15, 1.2, &[0xffe9b0, 0xffcb2e], 1.);
    // Train aérien.
    let tr = u.grp(g, 0., 3.1, -7.6);
    u.put(g, bloc(44., 0.18, 0.3), choix(0x4a3390, 0xf7b0c8), [0., 2.65, -7.6]);
    for i in 0..3 {
        let x = f64::from(i) * 3.2;
        let c = if i > 0 { 0xff5a4f } else { 0xff7a5a };
        u.put(tr, rbox(3., 1.05, 0.9, 0.3, 3), c, [x, 0.25, 0.]);
        for j in [-1., 0., 1.] {
            let vitre = lum(choix(0xffe27a, 0xdff4ff));
            u.put(tr, rbox(0.62, 0.46, 0.04, 0.1, 1), vitre, [x + j * 0.85, 0.35, 0.47]);
        }
    }
    u.anime(move |m, q| m.n(tr).pos.x = 26. - (q.t * 5.2) % 74.);
    let mut avion = 1.;
    u.anime(move |_, q| {
        let t = q.t;
        if q.sort(2.4) {
            let j = Jet {
                forme: Forme::Fumee,
                couleur: C(choix(0xc9a0ff, 0xffffff)),
                taille: 0.5,
                vie: 3.,
                v: [0.2, 0.8, 0.],
                flotte: 0.3,
                grossit: 1.6,
                alpha: 0.2,
                ..JET
            };
            q.p.emet(DVec3::new(-11. + q.h.al(-0.4, 0.4), 2.1, -1.6), j);
        }
        if q.sort(3.) {
            let h = &mut *q.h;
            let p = DVec3::new(h.al(-11., 11.), h.al(5., 9.), h.al(-3., 5.));
            let j = Jet {
                forme: Forme::Petale,
                couleur: h.couleur(&[0xff9ecb, 0xffc2dd]),
                taille: h.al(0.12, 0.2),
                vie: 6.,
                v: [h.al(0.3, 0.9), -h.al(0.5, 0.9), 0.],
                flotte: 0.7,
                tourne: 1.6,
                ..JET
            };
            q.p.emet(p, j);
        }
        avion -= q.dt;
        if avion < 0. {
            avion = 0.55;
            let rouge = (t * 2.).floor() % 2. != 0.;
            let j = Jet {
                forme: Forme::Point,
                couleur: C(if rouge { 0xff5a5a } else { 0xffffff }),
                taille: 0.36,
                vie: 0.5,
                v: [1.1, 0., 0.],
                ..JET
            };
            q.p.emet(DVec3::new((t * 1.1) % 34. - 17., 11.4, -18.), j);
        }
    });
    Ambiance {
        brume: None,
        cle: if n { (C(0xffc2dd), 1.7) } else { (C(0xfff0d8), 2.4) },
        ciel: if n { (C(0xa88dff), C(0x6a2f6a), 1.0) } else { (C(0xfff2ea), C(0xe8a0b8), 1.6) },
        bord: (C(0x38d8ff), force(2.2, 0.8)),
    }
}
