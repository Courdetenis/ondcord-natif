//! Le fond peint de chaque famille (`S[style].back` de `reference/ondavatar.js`).
use std::f64::consts::{PI, TAU};

use protocole::Famille;

use crate::{
    couleur::{C, Rng},
    toile::{Encre, Teinte, Toile},
};

fn disque(g: &mut Toile, c: u32, x: f64, y: f64, r: f64) {
    g.fond(c);
    g.commence();
    g.arc(x, y, r, 0., 7.);
    g.remplit();
}
fn ovale(g: &mut Toile, c: u32, x: f64, y: f64, a: f64, b: f64) {
    g.fond(c);
    g.commence();
    g.ellipse(x, y, a, b, 0., 0., 7.);
    g.remplit();
}
fn plein(g: &mut Toile, c: u32, x: f64, y: f64, l: f64, h: f64) {
    g.fond(c);
    g.remplit_rect(x, y, l, h);
}
fn forme(g: &mut Toile, c: u32, points: &[[f64; 2]]) {
    g.fond(c);
    g.commence();
    for [x, y] in points {
        g.ligne(*x, *y);
    }
    g.remplit();
}

/// Le fond d'une famille, à la taille de l'image.
pub fn fond(famille: Famille, largeur: u32, hauteur: u32) -> Toile {
    let mut g = Toile::new(largeur, hauteur);
    let (w, h) = (f64::from(largeur), f64::from(hauteur));
    match famille {
        Famille::Laine => laine(&mut g, w, h),
        Famille::Circuit => circuit(&mut g, w, h),
        Famille::Poils => poils(&mut g, w, h),
        Famille::Doudou => doudou(&mut g, w, h),
        Famille::Mare => mare(&mut g, w, h),
        Famille::Bonbon => bonbon(&mut g, w, h),
        Famille::Farceur => farceur(&mut g, w, h),
        Famille::Mouton => mouton(&mut g, w, h),
        Famille::Esprit => esprit(&mut g, w, h),
        Famille::Papier => papier(&mut g, w, h),
        Famille::Pixel => pixel(&mut g, w, h),
    }
    g
}

fn laine(g: &mut Toile, w: f64, h: f64) {
    plein(g, 0xffd9a8, 0., 0., w, h);
    disque(g, 0xffe9c9, w / 2., h * 0.48, h * 0.43);
    g.encre(0xf0b878);
    g.epais(h * 0.01);
    g.tirets(Some([h * 0.035, h * 0.022]));
    g.commence();
    g.arc(w / 2., h * 0.48, h * 0.395, 0., 7.);
    g.trace();
    g.tirets(None);
}

fn circuit(g: &mut Toile, w: f64, h: f64) {
    plein(g, 0x5ec8f7, 0., 0., w, h);
    for [x, y, k] in [[-0.62, 0.2, 1.], [0.6, 0.14, 1.15], [0.95, 0.33, 0.8], [-0.98, 0.38, 0.8]] {
        let (x, y, s) = (w / 2. + x * h, h * y, h * 0.06 * k);
        g.fond(0xffffff);
        g.commence();
        g.arc(x - s * 1.2, y, s * 0.8, 0., 7.);
        g.arc(x, y - s * 0.5, s * 1.1, 0., 7.);
        g.arc(x + s * 1.3, y, s * 0.85, 0., 7.);
        g.remplit();
        g.remplit_rect(x - s * 1.9, y, s * 4., s * 0.82);
    }
    ovale(g, 0x5bcf6c, w * 0.5, h * 1.02, w * 0.85, h * 0.42);
    let (c, b) = (w / 2., h * 0.6);
    forme(
        g,
        0x6b6680,
        &[[c - h * 0.16, b], [c + h * 0.16, b], [c + h * 1.25, h], [c - h * 1.25, h]],
    );
    for i in 0..7 {
        let a = (f64::from(i) / 7.).powf(1.7);
        let b = (f64::from(i + 1) / 7.).powf(1.7);
        for s in [-1., 1.] {
            let x = |t: f64| c + s * h * (0.16 + t * 1.09);
            let y = |t: f64| h * (0.6 + 0.4 * t);
            let q = |t: f64| s * h * (0.02 + t * 0.13);
            let points = [[x(a), y(a)], [x(a) + q(a), y(a)], [x(b) + q(b), y(b)], [x(b), y(b)]];
            forme(g, if i % 2 == 1 { 0xffffff } else { 0xff4f58 }, &points);
        }
    }
}

fn poils(g: &mut Toile, w: f64, h: f64) {
    plein(g, 0xc9b8ff, 0., 0., w, h);
    disque(g, 0xdccfff, w / 2., h * 0.47, h * 0.42);
    let mut rd = Rng::new(9);
    for i in 0..(w / h * 18.).ceil() as usize {
        let x = rd.tire() * w;
        let y = rd.tire() * h * 0.9;
        let s = h * (0.012 + rd.tire() * 0.022);
        g.fond([0xffffff, 0xffe08a, 0xffc2dd][i % 3]);
        g.commence();
        for k in 0..8 {
            let a = f64::from(k) / 8. * TAU;
            let q = if k % 2 == 1 { s * 0.32 } else { s };
            g.ligne(x + a.cos() * q, y + a.sin() * q);
        }
        g.remplit();
    }
    ovale(g, 0xb39df5, w / 2., h * 1.06, w * 0.8, h * 0.22);
}

fn doudou(g: &mut Toile, w: f64, h: f64) {
    plein(g, 0xffc7d9, 0., 0., w, h);
    let u = h / 7.;
    let mut i = -1.;
    while i < w / u + 1. {
        plein(g, 0xffd8e5, i * u + (w / 2.) % u, 0., u, h);
        i += 2.;
    }
    plein(g, 0xe8a878, 0., h * 0.82, w, h * 0.18);
    plein(g, 0xf5bd8f, 0., h * 0.82, w, h * 0.025);
}

fn mare(g: &mut Toile, w: f64, h: f64) {
    let arrets = vec![(0., C(0x8fe3d0).into()), (0.62, C(0xd5f5c8).into())];
    g.fond(Encre::Droite([0., 0., 0., h], arrets));
    g.remplit_rect(0., 0., w, h);
    plein(g, 0x3fa9c9, 0., h * 0.72, w, h);
    for [x, y, k] in [
        [-0.8, 0.78, 0.3],
        [0.75, 0.83, 0.36],
        [-0.5, 0.93, 0.42],
        [0.4, 0.95, 0.3],
        [1.1, 0.76, 0.3],
    ] {
        ovale(g, 0x69c4da, w / 2. + x * h, y * h, k * h * 0.5, h * 0.009);
    }
    g.rond();
    for [x, t] in [
        [-0.78, 0.2],
        [-0.68, 0.34],
        [-0.9, 0.42],
        [0.76, 0.26],
        [0.88, 0.14],
        [0.68, 0.44],
        [1.15, 0.3],
        [-1.15, 0.28],
    ] {
        let x = w / 2. + x * h;
        g.encre(0x4fae5c);
        g.epais(h * 0.014);
        g.commence();
        g.va(x, h * 0.75);
        g.quad(x, h * 0.5, x + h * 0.02, t * h);
        g.trace();
        g.encre(0x8c5a3a);
        g.epais(h * 0.038);
        g.commence();
        g.va(x + h * 0.02, t * h);
        g.ligne(x + h * 0.017, (t + 0.1) * h);
        g.trace();
    }
}

fn bonbon(g: &mut Toile, w: f64, h: f64) {
    // `rays(g, w, h, a, b, 16, .5)`.
    plein(g, 0xa8ecd9, 0., 0., w, h);
    let (rayon, cy) = (w + h, h * 0.5);
    for i in 0..16 {
        let t = f64::from(i) / 16. * TAU;
        let u = t + PI / 16.;
        let points = [
            [w / 2., cy],
            [w / 2. + t.cos() * rayon, cy + t.sin() * rayon],
            [w / 2. + u.cos() * rayon, cy + u.sin() * rayon],
        ];
        forme(g, 0xc4f5e6, &points);
    }
    plein(g, 0xff9fc4, 0., h * 0.84, w, h * 0.16);
    let u = h * 0.16;
    let mut i = -1.;
    while i < w / u + 1. {
        g.fond(0xffffff);
        g.commence();
        g.arc((i + 0.5) * u + (w / 2.) % u, h * 0.84, u * 0.5, 0., PI);
        g.remplit();
        i += 1.;
    }
}

fn farceur(g: &mut Toile, w: f64, h: f64) {
    plein(g, 0x5b2fa8, 0., 0., w, h);
    disque(g, 0xffd24a, w / 2., h * 0.42, h * 0.36);
    disque(g, 0xffe38a, w / 2. - h * 0.03, h * 0.4, h * 0.31);
    // Les tours : place, haut du mur, hauteur, largeur.
    for [x, y, haut, l] in [
        [-0.62, 0.5, 0.6, 0.26],
        [-0.95, 0.38, 0.7, 0.22],
        [0.64, 0.44, 0.6, 0.24],
        [0.96, 0.54, 0.6, 0.3],
        [-1.3, 0.5, 0.6, 0.26],
        [1.35, 0.42, 0.6, 0.24],
    ] {
        let x = w / 2. + x * h;
        plein(g, 0x37197a, x - l * h / 2., y * h, l * h, haut * h);
        let toit = [
            [x - l * h * 0.66, y * h],
            [x + l * h * 0.08, (y - l * 0.8) * h],
            [x + l * h * 0.66, y * h],
        ];
        forme(g, 0x37197a, &toit);
    }
    g.fond(0xffd24a);
    for [x, y] in [[-0.62, 0.6], [-0.95, 0.5], [0.64, 0.56], [0.9, 0.66], [1.02, 0.66]] {
        g.commence();
        g.rect_rond(w / 2. + x * h - h * 0.025, y * h, h * 0.05, h * 0.07, h * 0.025);
        g.remplit();
    }
    ovale(g, 0x2a1160, w / 2., h * 1.08, w * 0.8, h * 0.24);
}

fn mouton(g: &mut Toile, w: f64, h: f64) {
    plein(g, 0x7cc7ff, 0., 0., w, h);
    disque(g, 0xa9dcff, w / 2., h * 0.46, h * 0.41);
    for [x, y, k] in [[-0.74, 0.7, 1.3], [0.72, 0.24, 1.], [0.86, 0.76, 1.4], [-0.66, 0.16, 0.8]] {
        let (x, y, s) = (w / 2. + x * h, y * h, h * 0.06 * k);
        for [a, b, c] in [[-1.2, 0., 0.8], [0., -0.5, 1.1], [1.2, 0., 0.85], [0., 0.1, 1.]] {
            disque(g, 0xffffff, x + a * s, y + b * s, c * s);
        }
    }
}

fn esprit(g: &mut Toile, w: f64, h: f64) {
    let arrets =
        vec![(0., C(0x5a4bd6).into()), (0.5, C(0x2d2380).into()), (1., C(0x150f45).into())];
    g.fond(Encre::Ronde([w / 2., h * 0.46, 0., w / 2., h * 0.46, h * 0.95], arrets));
    g.remplit_rect(0., 0., w, h);
    let mut rd = Rng::new(21);
    for i in 0..(w / h * 46.).ceil() as usize {
        g.alpha(0.3 + rd.tire() * 0.7);
        g.fond([0xffffff, 0x9fe8ff, 0xffb8f0][i % 3]);
        g.commence();
        let x = rd.tire() * w;
        let y = rd.tire() * h;
        let r = h * (0.0015 + rd.tire() * rd.tire() * 0.006);
        g.arc(x, y, r, 0., 7.);
        g.remplit();
    }
    g.alpha(1.);
    g.encre(Teinte(C(0xa0beff), 0.3));
    g.epais(h * 0.006);
    for k in [0.4, 0.33] {
        g.commence();
        g.arc(w / 2., h * 0.46, h * k, 0., 7.);
        g.trace();
    }
}

fn papier(g: &mut Toile, w: f64, h: f64) {
    plein(g, 0xffe9d6, 0., 0., w, h);
    disque(g, 0xffb48f, w * 0.5 + h * 0.4, h * 0.2, h * 0.1);
    for (c, y, a) in [(0xffd2b4, 0.52, 0.32), (0xf7b79c, 0.68, 0.25), (0xe8968a, 0.84, 0.18)] {
        let n = (w / h * 3.).ceil() as usize + 1;
        let cretes = (0..=n).map(|i| {
            let creux = if i % 2 == 1 { a } else { 0. };
            let ondule = 0.7 + 0.3 * (i as f64 * 2.3 + y * 9.).sin();
            [i as f64 / n as f64 * w, h * (y - creux * ondule)]
        });
        let points: Vec<[f64; 2]> = [[0., h]].into_iter().chain(cretes).chain([[w, h]]).collect();
        forme(g, c, &points);
    }
}

/// Ciel tramé, lune, collines et briques, sur 78 pixels de haut.
fn pixel(g: &mut Toile, w: f64, h: f64) {
    const H: i32 = 78;
    const CIEL: [u32; 6] = [0x241a52, 0x3a2470, 0x5e2f86, 0x93408c, 0xd4618a, 0xf79a86];
    const TRAME: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
    let l = (w / h * f64::from(H)).ceil() as i32;
    let mut image = vec![[0u8; 4]; (l * H) as usize];
    let mut pose = |x: i32, y: i32, c: u32| {
        if (0..l).contains(&x) && (0..H).contains(&y) {
            let [r, v, b] = C(c).canaux();
            image[(y * l + x) as usize] = [r, v, b, 255];
        }
    };
    for y in 0..H {
        for x in 0..l {
            let v = f64::from(y) / 58. * 5.;
            let seuil = (f64::from(TRAME[((y % 4) * 4 + x % 4) as usize]) + 0.5) / 16.;
            let i = v.floor() + f64::from(u8::from(v - v.floor() > seuil));
            pose(x, y, CIEL[(i as usize).min(5)]);
        }
    }
    let mut r = Rng::new(5);
    for _ in 0..(f64::from(l) / 3.).ceil() as usize {
        let c = if r.tire() > 0.5 { 0xffffff } else { 0xffc2d9 };
        let x = (r.tire() * f64::from(l)) as i32;
        let y = (r.tire() * 26.) as i32;
        pose(x, y, c);
    }
    let lune = (f64::from(l) * 0.8) as i32;
    for y in -7i32..=7 {
        for x in -7i32..=7 {
            if x * x + y * y < 52 {
                let clair = (x - 3).pow(2) + (y - 3).pow(2) < 36;
                pose(lune + x, 13 + y, if clair { 0xffe9b8 } else { 0xfff8e0 });
            }
        }
    }
    let arrondi = |v: f64| (v + 0.5).floor() as i32;
    for x in 0..l {
        let a = f64::from(x);
        for y in 46 + arrondi(5. * (a * 0.11).sin() + 3. * (a * 0.29).sin())..H {
            pose(x, y, 0x4a2470);
        }
        for y in 55 + arrondi(3. * (a * 0.17 + 2.).sin())..H {
            pose(x, y, 0x33195a);
        }
    }
    for x in 0..l {
        for y in 68..H {
            let joint = (x + (y / 4) * 4) % 8 == 0 || y % 4 == 1;
            let c = if y < 70 {
                if x % 5 == 2 && y == 68 { 0x8df0a0 } else { 0x46c46f }
            } else if joint {
                0x5a2a3e
            } else {
                0x8c4a4c
            };
            pose(x, y, c);
        }
    }
    let (lw, lh) = (f64::from(l), f64::from(H));
    g.image_proche(&image, l as usize, [0., 0., lw, lh], [0., 0., w, h]);
}

/// Pose une image BVRA, alpha non prémultiplié, sur un fond opaque en RVBA.
pub fn pose_dessus(fond: &[u8], bvra: &mut [u8]) {
    for (p, f) in bvra.as_chunks_mut::<4>().0.iter_mut().zip(fond.as_chunks::<4>().0) {
        let a = u32::from(p[3]);
        for (i, c) in [f[2], f[1], f[0]].into_iter().enumerate() {
            p[i] = ((u32::from(p[i]) * a + u32::from(c) * (255 - a) + 127) / 255) as u8;
        }
        p[3] = 255;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_fond_couvre_toute_l_image() {
        for famille in Famille::TOUS {
            let p = fond(*famille, 90, 80).pixels();
            assert!(p.as_chunks::<4>().0.iter().all(|p| p[3] == 255), "{famille:?}");
        }
    }

    #[test]
    fn le_perso_se_pose_sur_son_fond() {
        let fond = [10, 20, 30, 255, 10, 20, 30, 255, 10, 20, 30, 255];
        let mut bvra = [200, 100, 50, 255, 200, 100, 50, 0, 200, 100, 50, 128];
        pose_dessus(&fond, &mut bvra);
        assert_eq!(bvra, [200, 100, 50, 255, 30, 20, 10, 255, 115, 60, 30, 255]);
    }
}
