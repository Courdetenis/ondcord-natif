//! Le salon.
use std::f64::consts::PI;

use super::*;
use crate::{
    atelier::en,
    couleur::{Rng, mix},
    geometrie::{Cylindre, caps, lathe, rbox},
    vie::{Forme, JET, Jet},
};

pub const PLACES: [Place; 10] = [
    [-1.02, 0.82, -0.75, 0.06],
    [1.02, 0.82, -0.75, -0.06],
    [-3.05, 0.82, -0.7, 0.22],
    [3.05, 0.82, -0.7, -0.22],
    [-5.5, 0.5, 1.5, 0.62],
    [5.5, 0.5, 1.5, -0.62],
    [-3.5, 0.36, 3.9, 0.7],
    [3.5, 0.36, 3.9, -0.7],
    [-1.35, 0.06, 5.0, 0.4],
    [1.35, 0.06, 5.0, -0.4],
];
const AMPOULES: &[u32] = &[0xffcb2e, 0xff6f9f, 0x55d8ff, 0x7ef0b0];

/// La ville derrière la fenêtre.
fn ville(g: &mut Toile, n: bool) {
    let (w, h) = (700., 520.);
    let ciel = if n { [0x1a1457, 0x5a2f9c, 0xff7fa8] } else { [0x6ec8ff, 0xb9e8ff, 0xfff3d6] };
    let arrets = (0..3).map(|i| (f64::from(i) / 2., C(ciel[i as usize]).into())).collect();
    g.fond(Encre::Droite([0., 0., 0., h], arrets));
    g.remplit_rect(0., 0., w, h);
    rond(g, w * 0.74, h * 0.26, 52., if n { 0xfff3cf } else { 0xffd84a });
    let mut r = Rng::new(8);
    if n {
        rond(g, w * 0.74 - 22., h * 0.26 - 14., 46., 0x33206f);
        for _ in 0..60 {
            let (x, y) = (r.tire() * w, r.tire() * h * 0.55);
            rond(g, x, y, r.tire() * 2.4 + 0.6, BLANC);
        }
    }
    let rangs =
        if n { [(0x43307f, 0.5), (0x2a1a5e, 0.64)] } else { [(0x9fc4ef, 0.5), (0x7ba6e0, 0.64)] };
    for (q, y) in rangs {
        let mut x = -10.;
        while x < w {
            let l = 44. + r.tire() * 66.;
            let haut = h * (y + r.tire() * 0.2);
            g.fond(q);
            g.remplit_rect(x, haut, l, h);
            g.fond(if n { 0xffd86b } else { 0xdff0ff });
            let mut j = haut + 14.;
            while j < h {
                let mut i = x + 9.;
                while i < x + l - 10. {
                    if r.tire() > 0.45 {
                        g.remplit_rect(i, j, 8., 11.);
                    }
                    i += 18.;
                }
                j += 24.;
            }
            x += l + 5.;
        }
    }
}

/// L'écran de la borne d'arcade, 48 × 40 points.
fn borne(f: f64) -> Vec<u8> {
    let mut p = [0x16, 0x0a, 0x2c, 255].repeat(48 * 40);
    let mut rect = |x: f64, y: f64, l: i32, h: i32, c: u32| {
        let [r, v, b] = C(c).canaux();
        for j in y as i32..y as i32 + h {
            for i in x as i32..x as i32 + l {
                if (0..48).contains(&i) && (0..40).contains(&j) {
                    let k = (j * 48 + i) as usize * 4;
                    p[k..k + 3].copy_from_slice(&[r, v, b]);
                }
            }
        }
    };
    for i in 0..12 {
        let i = f64::from(i);
        rect((i * 17. + 48. - f % 48.) % 48., i * 7. % 30., 1, 1, 0x6a4ad8);
    }
    let arrondi = |v: f64| (v + 0.5).floor();
    for (i, c) in [0xff5a8f, 0xffcb2e, 0x25e4c1, 0x8fa8ff].into_iter().enumerate() {
        let x = 6. + i as f64 * 10. + arrondi((f * 0.3).sin() * 3.);
        rect(x, 7., 5, 3, c);
        rect(x + if f % 2. > 0. { 0. } else { 3. }, 10., 2, 2, c);
    }
    let sx = 22. + arrondi((f * 0.17).sin() * 14.);
    rect(sx, 34., 5, 2, 0xffffff);
    rect(sx + 2., 32., 1, 2, 0xffffff);
    rect(sx + 2., 30. - (f * 3.) % 26., 1, 3, 0xffe94a);
    p
}

pub fn batit(u: &mut Outils, n: bool) -> Ambiance {
    let g = RACINE;
    let choix = |a: u32, b: u32| if n { a } else { b };
    let force = move |a: f32, b: f32| if n { a } else { b };
    let (mur, mur2) = (choix(0x4a2456, 0xffb7d2), choix(0x5c2e69, 0xffc9de));
    let sol = mate(choix(0x7a4038, 0xf0b483), 0.85);
    u.put(g, rbox(24., 0.3, 16., 0.05, 1), sol, [0., -0.15, 0.5]);
    for i in -7..=7 {
        let c = lum(choix(0x4d2430, 0xd99767));
        u.put(g, bloc(0.03, 0.01, 16.), c, [f64::from(i) * 1.5, 0.006, 0.5]);
    }
    u.put(g, bloc(24., 11., 0.3), mate(mur, 0.95), [0., 5.3, -4.4]);
    for i in (-8..=8).step_by(2) {
        u.put(g, bloc(1.35, 11., 0.02), mate(mur2, 0.95), [f64::from(i) * 1.35, 5.3, -4.24]);
    }
    u.put(g, rbox(24., 0.55, 0.24, 0.08, 2), choix(0xff9ecb, 0xffffff), [0., 0.28, -4.15]);
    for (r, c, y) in [
        (5.4, 0xf0c83f, 0.02),
        (4.75, 0xff6f9f, 0.04),
        (4.0, 0x25a9b8, 0.06),
        (3.2, 0xfff0d8, 0.08),
        (2.4, 0xff8f2e, 0.1),
    ] {
        let c = if n { mix(C(c), C(0x2a0f3a), 0.12) } else { C(c) };
        u.put(g, disque(r, 0.04), mate(c, 1.), en(0., y, 2.4).s(1.12, 1., 0.74));
    }
    // Canapé.
    let (c, c2) = (0x8d5cf0, 0xa57bff);
    u.put(g, rbox(8.9, 0.7, 2.3, 0.3, 4), c, [0., 0.42, -1.2]);
    u.put(g, rbox(8.9, 1.9, 0.8, 0.36, 5), c, [0., 1.35, -2.3]);
    for s in [-1., 1.] {
        u.put(g, rbox(0.95, 1.45, 2.5, 0.42, 5), c, [s * 4.75, 0.75, -1.15]);
    }
    for i in [-1., 0., 1.] {
        u.put(g, rbox(2.72, 0.42, 1.9, 0.2, 4), c2, [i * 2.78, 0.74, -0.95]);
        let pose = en(i * 2.78, 1.65, -1.95).r(-0.12, 0., 0.);
        u.put(g, rbox(2.6, 1.15, 0.5, 0.24, 4), c2, pose);
    }
    for s in [-1., 1.] {
        u.put(g, ball(0.14), 0xf0c83f, [s * 4.2, 0.1, -0.2]);
    }
    let pose = en(-4.05, 1.5, -1.5).r(-0.2, 0.3, 0.25);
    u.put(g, rbox(1., 1., 0.38, 0.18, 4), 0xf0c83f, pose);
    let pose = en(4.0, 1.5, -1.5).r(-0.2, -0.3, -0.2);
    u.put(g, rbox(0.95, 0.95, 0.38, 0.18, 4), 0xff6f9f, pose);
    // Poufs.
    for (x, z, k, y, q) in [
        (-5.5, 1.5, 1.05, 0.28, 0xff6f9f),
        (5.5, 1.5, 1.05, 0.28, 0x25c4c1),
        (-3.5, 3.9, 0.95, 0.2, 0xf0c83f),
        (3.5, 3.9, 0.95, 0.2, 0xff8f2e),
    ] {
        let h = y * 1.35;
        let profil = [
            [0., -h],
            [k * 0.8, -h],
            [k * 1.08, -h * 0.2],
            [k * 0.95, h * 0.75],
            [k * 0.5, h],
            [0., h * 0.93],
        ];
        u.put(g, lathe(&profil, 40), q, [x, y, z]);
        u.put(g, ball(0.09), 0xfff0d8, en(x, y * 2.2, z).s(1., 0.4, 1.));
    }
    // Table basse, pop-corn, manette et tasses.
    let m = Materiau { rugosite: 0.3, vernis: 1., ..mat(0xffd9a0) };
    u.put(g, disque(1.55, 0.18), m, [0., 0.86, 2.1]);
    u.put(g, cyl(0.3, 0.5, 0.72), 0xff8f2e, [0., 0.45, 2.1]);
    let bol = u.grp(g, -0.55, 0.95, 2.0);
    let profil = [[0., 0.], [0.3, 0.], [0.5, 0.3], [0.46, 0.3], [0.26, 0.06], [0., 0.06]];
    u.put(bol, lathe(&profil, 48), 0xff5a4f, [0.; 3]);
    let mut rd = Rng::new(4);
    for i in 0..26 {
        let c = if i % 4 > 0 { 0xfff6df } else { 0xffe08a };
        let x = (rd.tire() - 0.5) * 0.7;
        let y = 0.28 + rd.tire() * 0.16;
        u.put(bol, geo::ball(0.095, 10, 8), c, [x, y, (rd.tire() - 0.5) * 0.7]);
    }
    let pad = u.grp(g, 0.5, 1.0, 2.35);
    u.m.n(pad).angles()[1] = 0.5;
    u.put(pad, rbox(0.62, 0.12, 0.34, 0.06, 2), 0x2b1838, [0.; 3]);
    for s in [-1., 1.] {
        u.put(pad, caps(0.1, 0.16), 0x2b1838, en(s * 0.3, -0.01, 0.12).r(PI / 2.2, 0., 0.));
        u.put(pad, ball(0.05), 0xff9ecb, [s * 0.12, 0.08, 0.06]);
    }
    for (x, q) in [(0.95, 0x25c4c1), (-0.05, 0xf0c83f)] {
        u.put(g, cyl(0.13, 0.11, 0.26), q, [x, 1.08, 1.6]);
        u.put(g, geo::tore(0.08, 0.025, 8, 20), q, [x + 0.15, 1.08, 1.6]);
    }
    // Fenêtre et rideaux.
    let vue = u.toile(700, 520, |t| ville(t, n));
    let fe = u.grp(g, -6.7, 5.7, -4.15);
    u.put(fe, geo::plan(4.6, 3.5, 1, 1), Outils::image(vue), [0., 0., 0.04]);
    for y in [-1.8, 1.8] {
        u.put(fe, rbox(5.0, 0.26, 0.26, 0.08, 2), 0xfff6ec, [0., y, 0.1]);
    }
    for x in [-2.4, 0., 2.4] {
        let l = if x == 0. { 0.14 } else { 0.26 };
        u.put(fe, rbox(l, 3.8, 0.26, 0.06, 2), 0xfff6ec, [x, 0., 0.1]);
    }
    for s in [-1., 1.] {
        for i in 0..4 {
            let pose = en(s * (2.75 + f64::from(i) * 0.27), -0.1, 0.25).s(1., 1., 0.8);
            u.put(fe, caps(0.19, 3.7), 0xff6f9f, pose);
        }
    }
    u.put(fe, cyl(0.08, 0.08, 7.), 0xf0c83f, en(0., 2.25, 0.3).r(0., 0., PI / 2.));
    // Néon en forme d'onde.
    let pts: Vec<P3> = (0..=60)
        .map(|i| {
            let t = f64::from(i) / 60.;
            let e = (-(t - 0.5).powi(2) * 13.).exp();
            [(t - 0.5) * 4.6, (t * PI * 11.).sin() * e, 0.]
        })
        .collect();
    let ne = u.grp(g, 0.2, 6.6, -4.0);
    let neon = u.put(ne, geo::tube(&pts, 0.085, 240, false), lum(0xffe07a), [0.; 3]);
    let neon = u.propre(neon);
    let (_, halo_neon) = u.halo(ne, 0xffb84a, [0., 0., -0.05], 6.4, force(0.5, 0.15));
    u.lueur(g, 0xffc65a, [0.2, 6.4, -2.6], force(22., 4.), 12.);
    // Étagères, livres, bocal, coupe et plante.
    for y in [4.9, 6.9] {
        u.put(g, rbox(4.6, 0.2, 0.8, 0.08, 2), 0xffd9a0, [6.7, y, -3.8]);
    }
    for (i, c) in
        [0xff5a4f, 0x25c4c1, 0xf0c83f, 0x8d5cf0, 0xff82bd, 0x55b4ff].into_iter().enumerate()
    {
        let (k, x) = ((i % 3) as f64, 5.0 + i as f64 * 0.27);
        let pose = en(x, 5.5 + k * 0.08, -3.8).r(0., 0., if i == 5 { -0.16 } else { 0. });
        u.put(g, rbox(0.24, 0.95 + k * 0.16, 0.5, 0.04, 1), c, pose);
    }
    let bocal = u.grp(g, 7.75, 5.55, -3.7);
    let m = Materiau {
        couleur: C(choix(0x58b8ff, 0xbfeaff)).lineaire(),
        transparent: true,
        opacite: 0.38,
        rugosite: 0.05,
        vernis: 1.,
        ecrit_profondeur: false,
        ..Materiau::default()
    };
    u.put(bocal, ball(0.62), m, en(0., 0., 0.).s(1., 0.9, 1.));
    let po = u.grp(bocal, 0., 0., 0.);
    u.put(po, ball(0.15), 0xff8f2e, en(0.3, 0., 0.).s(0.7, 0.8, 1.3));
    let pose = en(0.3, 0., -0.28).r(PI / 2., 0., 0.).s(0.4, 1., 1.);
    u.put(po, geo::cone(0.13, 0.22, 10), 0xffb04a, pose);
    u.anime(move |m, q| {
        m.n(po).angles()[1] = -q.t * 0.9;
        m.n(po).pos.y = (q.t * 1.3).sin() * 0.1;
    });
    let tr = u.grp(g, 5.6, 7.0, -3.8);
    u.put(tr, cyl(0.28, 0.34, 0.2), 0x2b1838, [0., 0.1, 0.]);
    let coupe = [
        [0., 0.2],
        [0.08, 0.2],
        [0.07, 0.45],
        [0.32, 0.7],
        [0.38, 1.15],
        [0.33, 1.15],
        [0.05, 0.7],
        [0., 0.7],
    ];
    let m = Materiau { metal: 0.7, rugosite: 0.25, env: 1.4, ..mat(0xffc93c) };
    u.put(tr, lathe(&coupe, 48), m, [0.; 3]);
    let pl = u.grp(g, 7.6, 7.0, -3.8);
    u.put(pl, cyl(0.32, 0.24, 0.45), 0xff6f9f, [0., 0.22, 0.]);
    for i in 0..9 {
        let (s, c) = (f64::from(i) * 2.4).sin_cos();
        let q = if i % 2 == 1 { 0x35bf74 } else { 0x5cd68a };
        let pose = en(c * 0.25, 0.75 + f64::from(i % 3) * 0.16, s * 0.2)
            .r(0., 0., -c * 0.7)
            .s(0.12, 0.4, 0.06);
        u.put(pl, geo::ball(1., 14, 10), q, pose);
    }
    // Lampadaire.
    let la = u.grp(g, -8.6, 0., -2.6);
    u.put(la, disque(0.6, 0.14), 0x2b1838, [0., 0.07, 0.]);
    u.put(la, cyl(0.06, 0.06, 4.4), 0xf0c83f, [0., 2.2, 0.]);
    let m = Materiau {
        couleur: C(0xffd9a0).lineaire(),
        emission: C(0xff9a4a).lineaire(),
        force_emission: force(0.95, 0.25),
        ..Materiau::default()
    };
    let abat = Cylindre { ouvert: true, ..Cylindre::new(0.62, 1.05, 1.15, 36) }.geo();
    u.put(la, abat, m.double(), [0., 4.6, 0.]);
    u.halo(la, 0xff9a4a, [0., 4.5, 0.4], 5.5, force(0.5, 0.1));
    u.lueur(g, 0xff9a4a, [-8.2, 4.2, -1.4], force(26., 5.), 13.);
    // Borne d'arcade.
    let bo = u.grp(g, 8.5, 0., -1.6);
    u.m.n(bo).angles()[1] = -0.5;
    u.put(bo, rbox(1.9, 3.9, 1.5, 0.16, 3), 0xff5a4f, [0., 1.95, 0.]);
    u.put(bo, rbox(1.9, 0.75, 1.7, 0.14, 3), 0xf0c83f, [0., 3.75, 0.06]);
    u.put(bo, rbox(1.75, 0.3, 0.95, 0.1, 2), 0x2b1838, en(0., 1.55, 0.85).r(0.3, 0., 0.));
    for (x, q) in [(0.1, 0x25c4c1), (0.38, 0xffcb2e), (0.62, 0xff82bd)] {
        u.put(bo, cyl(0.1, 0.1, 0.12), lum(q), en(x, 1.76, 0.92).r(0.3, 0., 0.));
    }
    u.put(bo, cyl(0.035, 0.035, 0.34), 0xdddddd, en(-0.45, 1.85, 0.9).r(0.2, 0., 0.));
    u.put(bo, ball(0.11), 0xff5a4f, [-0.45, 2.05, 0.93]);
    let tex = u.m.texture(Texture {
        id: numero(),
        version: 0,
        largeur: 48,
        hauteur: 40,
        pixels: borne(0.).into(),
        srgb: true,
        repete: false,
        filtre: Filtre::Proche,
    });
    let m = Outils::image(Carte { tex, rep: [1.; 2] });
    u.put(bo, geo::plan(1.5, 1.25, 1, 1), m, en(0., 2.65, 0.77).r(-0.1, 0., 0.));
    let mut vue = 0.;
    u.anime(move |m, q| {
        let f = (q.t * 9.).floor();
        if f != vue {
            vue = f;
            m.textures[tex].pixels = borne(f).into();
            m.textures[tex].version += 1;
        }
    });
    if n {
        u.lueur(g, 0xa78bff, [7.6, 2.8, 0.4], 8., 6.);
    }
    // Grande plante.
    let pt = u.grp(g, 9.6, 0., 3.0);
    u.put(pt, cyl(0.62, 0.46, 1.0), 0x25c4c1, [0., 0.5, 0.]);
    let feuilles: Vec<Noeud> = (0..11)
        .map(|i| {
            let f = u.grp(pt, 0., 1., 0.);
            u.m.n(f).angles()[1] = f64::from(i) * 2.4;
            let c = if i % 2 == 1 { 0x2fae6a } else { 0x4fd188 };
            let pose =
                en(0., 0.95 + f64::from(i % 4) * 0.22, 0.45).r(0.55, 0., 0.).s(0.34, 0.95, 0.07);
            u.put(f, geo::ball(1., 16, 12), c, pose);
            f
        })
        .collect();
    u.anime(move |m, q| {
        for (i, f) in feuilles.iter().enumerate() {
            m.n(*f).angles()[2] = (q.t * 1.1 + i as f64).sin() * 0.05;
        }
    });
    // Lampe à lave.
    let lv = u.grp(g, -9.3, 0., 2.2);
    u.put(lv, cyl(0.62, 0.7, 1.3), 0xff8f2e, [0., 0.65, 0.]);
    u.put(lv, cyl(0.2, 0.3, 0.35), 0xffc93c, [0., 1.47, 0.]);
    let m = Materiau {
        couleur: C(0xff5aa8).lineaire(),
        emission: C(0xc01f86).lineaire(),
        force_emission: 0.8,
        transparent: true,
        opacite: 0.6,
        ecrit_profondeur: false,
        ..Materiau::default()
    };
    u.put(lv, cyl(0.17, 0.34, 1.35), m, [0., 2.3, 0.]);
    let bulles = [0; 4].map(|_| u.put(lv, ball(0.13), lum(0xffd24a), [0., 2., 0.]));
    u.anime(move |m, q| {
        for (i, b) in bulles.iter().enumerate() {
            let i = i as f64;
            let a = q.t * 0.5 + i * 1.7;
            let v = (a.sin() + 1.) / 2.;
            let x = m.n(*b);
            x.pos = DVec3::new((q.t + i * 2.).sin() * 0.06, 1.75 + v * 1.05, 0.);
            x.ech = DVec3::new(1.1 - v * 0.4, 0.8 + 0.5 * a.cos().abs(), 1.1 - v * 0.4);
        }
    });
    if n {
        u.halo(lv, 0xff5aa8, [0., 2.3, 0.3], 3.4, 0.5);
        u.lueur(g, 0xff5aa8, [-8.6, 2.4, 2.8], 10., 7.);
    }
    u.guirlande([-11.5, 9.3, -3.7], [-0.5, 9.4, -3.7], 11, 1.0, AMPOULES, 1.);
    u.guirlande([0.2, 9.4, -3.7], [11.5, 9.3, -3.7], 11, 1.0, AMPOULES, 1.);
    u.anime(move |m, q| {
        let fort = if (q.t * 0.7).sin() > 0.9 { 3. } else { 0.4 };
        let k = 0.93 + 0.07 * (q.t * 13.).sin() * fort;
        m.mats[neon].couleur = C(0xffdf6a).fois(k);
        m.mats[halo_neon].opacite = force(0.5, 0.15) * k as f32;
        if q.sort(4.) {
            let h = &mut *q.h;
            let p = DVec3::new(h.al(-9., 9.), h.al(1., 8.), h.al(-2., 5.));
            let j = Jet {
                forme: Forme::Point,
                couleur: C(0xffe8c0),
                taille: h.al(0.04, 0.09),
                vie: 5.,
                v: [h.al(-0.08, 0.08), h.al(-0.04, 0.08), 0.],
                flotte: 0.1,
                alpha: if n { 0.5 } else { 0.3 },
                ..JET
            };
            q.p.emet(p, j);
        }
    });
    Ambiance {
        fond: C(mur),
        brume: None,
        cle: if n { (C(0xffe0c8), 1.75) } else { (C(0xfff3e2), 2.3) },
        ciel: if n { (C(0xcfa8ff), C(0x7a3f6a), 1.0) } else { (C(0xfff4ff), C(0xd99a8a), 1.5) },
        bord: (C(0xff9ecb), force(1.7, 1.)),
    }
}
