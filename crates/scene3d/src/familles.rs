//! Les familles en volume de `reference/ondavatar.js`. La famille Pixel est dans `pixel`.
use std::{
    collections::BTreeMap,
    f64::consts::{PI, TAU},
};

use glam::{DQuat, DVec3};
use protocole::{Chapeau, Famille, FormeTete, Motif, Nez, Signature, Sourcils, Tenue, Yeux};

use crate::{
    atelier::{
        Corps, Cou, Kit, Partie, Poil, Q, R, Reglages, Tete, corps, effile, en, salue, tenue,
        traits,
    },
    couleur::{BLANC, C, Rng, dark, light, mix},
    geometrie::{self as geo, Geometrie},
    graphe::*,
    toile::Toile,
};

/// Éclairage du portrait, propre à chaque famille (`lights`).
#[derive(Clone, Copy)]
pub struct Eclairage {
    pub ambiante: f32,
    pub ciel: C,
    pub sol: C,
    pub hemi: f32,
    pub cle_c: C,
    pub cle: f32,
    pub contour_c: C,
    pub contour: f32,
}
impl Default for Eclairage {
    fn default() -> Self {
        Self {
            ambiante: 0.,
            ciel: C(0xfff4ff),
            sol: C(0x8a5a8f),
            hemi: 1.5,
            cle_c: C(0xfff3e2),
            cle: 2.5,
            contour_c: C(0xff9ecb),
            contour: 1.6,
        }
    }
}
impl Eclairage {
    fn blanc(hemi: f32, cle: f32, sol: u32, contour: f32) -> Self {
        Self { hemi, cle, sol: C(sol), contour_c: BLANC, contour, ..Self::default() }
    }
}

/// Un perso construit : ses pièces sont dans le kit.
pub struct Bati {
    pub kit: Kit,
    /// Hauteur de la tête (`api.head`).
    pub haut: f64,
    pub lum: Eclairage,
}
/// Hauteur et distance de la caméra du portrait.
pub fn cadre(f: Famille) -> (f64, f64) {
    match f {
        Famille::Laine => (1.16, 7.1),
        Famille::Circuit => (1.1, 6.9),
        Famille::Poils => (1.1, 6.9),
        Famille::Doudou => (1.12, 7.0),
        Famille::Mare => (0.98, 6.7),
        Famille::Bonbon => (1.06, 7.0),
        Famille::Farceur => (1.2, 7.3),
        Famille::Mouton => (1.16, 6.7),
        Famille::Esprit => (1.16, 6.9),
        Famille::Papier => (1.12, 7.0),
        // Une image plate, sans caméra dans la référence ; valeurs de `vie` : 2,46 × 2,4 en y = 1.
        Famille::Pixel => (1.0, 7.0),
    }
}

/// Bâtit le perso avec son socle, dans l'ordre exact de la référence (`vie` s'en sert).
pub fn batit(r: R) -> Bati {
    let k = Kit::new(r);
    match r.style {
        Famille::Laine => laine(k),
        Famille::Circuit => circuit(k),
        Famille::Poils => poils(k),
        Famille::Doudou => doudou(k),
        Famille::Mare => mare(k),
        Famille::Bonbon => bonbon(k),
        Famille::Farceur => farceur(k),
        Famille::Mouton => mouton(k),
        Famille::Esprit => esprit(k),
        Famille::Papier => papier(k),
        Famille::Pixel => crate::pixel::batit(k),
    }
}

fn socle(k: &mut Kit, m: Materiau, a: f64, b: f64, h: f64, n: usize) -> Noeud {
    let s = k.put(RACINE, geo::cyl(a, b, h, n), m, [0., -h / 2., 0.]);
    k.m.n(s).porte_ombre = false;
    s
}
fn reglages(k: f64) -> Reglages {
    Reglages { k, ..Reglages::default() }
}
fn deux(k: &Kit) -> [Noeud; 2] {
    [k.bras[0], k.bras[1]]
}
fn oscille(m: &mut Modele, n: Noeud, axe: usize, v: f64) {
    m.n(n).angles()[axe] = v;
}

fn laine(mut k: Kit) -> Bati {
    let r = k.r;
    k.dome = 0.06;
    let p = k.groupe(RACINE, 0., 0., 0.);
    let mut s0 = Tete::new(r.tete, 1.04);
    let c = if r.sig == Signature::Pouf { r.c3 } else { C(0xfff0d8) };
    let m = k.mr(c, [54., 11.]).double();
    let pouf = [[0., 0.], [0.7, 0.], [0.98, -0.05], [1.06, -0.16], [0.98, -0.28], [0.6, -0.31]];
    k.put(RACINE, geo::lathe(&pouf, 48), m, [0.; 3]);
    let o = Corps {
        y: 0.47,
        rx: 0.4,
        ry: 0.42,
        rz: 0.33,
        jambe: 0.15,
        jambe_l: 0.08,
        bras: 0.115,
        bras_l: 0.3,
        gant: None,
        chaussure: None,
    };
    corps(&mut k, p, &r, o);
    let haut = 0.74 + s0.ry * 0.9;
    let h = k.groupe(p, 0., haut, 0.03);
    let m = k.peau(&r, Partie::Tete);
    k.put(h, s0.geo(), m, en(0., 0., 0.).brins(700));
    traits(&mut k, h, &mut s0, &reglages(1.04));
    tenue(&mut k, p, 0.72, 0.3, Cou { f: 0.06, ..Cou::default() });
    if r.sig == Signature::Poche && r.tenue != Tenue::Combi {
        let g = geo::extr(
            |s| {
                s.va(0., -0.12);
                s.cubique([-0.24, 0.02], [-0.13, 0.17], [0., 0.07]);
                s.cubique([0.13, 0.17], [0.24, 0.02], [0., -0.12]);
            },
            0.03,
            0.02,
        );
        let m = k.mr(C(0xff5a4f), [1.5, 1.5]);
        k.put(p, g, m, en(0.1, 0.5, 0.33).r(-0.05, 0.2, 0.1));
    }
    if r.sig == Signature::Pelote {
        let g = k.groupe(RACINE, 0.78, 0.2, 0.42);
        let m = k.mr(r.c3, [16., 9.]);
        k.put(g, geo::ball(0.24, 40, 28), m, [0.; 3]);
        for i in 0..9 {
            let c = if i % 2 == 1 { r.c3 } else { light(r.c3, 0.2) };
            let m = k.mr(c, [20., 1.]);
            let i = f64::from(i);
            let pose = en(0., 0., 0.).r(i * 0.7, i * 1.1, i * 0.4);
            k.put(g, geo::tore(0.243, 0.022, 8, 40), m, pose);
        }
    }
    let bras = deux(&k);
    k.anime(move |m, q| {
        salue(m, q, bras, -0.45, 2.35);
        oscille(m, h, 2, (q.t * 1.5).sin() * 0.055);
        oscille(m, h, 0, -q.talk * 0.05);
        m.n(h).ech.y = 1. + q.talk * 0.015;
    });
    Bati { kit: k, haut, lum: Eclairage::blanc(1.75, 2.35, 0xffc7a8, 1.2) }
}

fn roue(k: &mut Kit, v: Noeud, p: P3, rr: f64, w: f64) -> Noeud {
    let (blanc, noir, c3) = (C(0xfffaf0), C(0x2a2338), k.r.c3);
    let g = k.m.groupe(v, p);
    let m = Materiau { rugosite: 0.7, ..Materiau::phys(noir) };
    let pose = en(0., 0., 0.).r(0., PI / 2., 0.).s(1., 1., w);
    k.put(g, geo::tore(rr * 0.68, rr * 0.36, 18, 40), m, pose);
    let pose = en(0., 0., 0.).r(0., 0., PI / 2.);
    let m = k.mt(blanc);
    k.put(g, geo::cyl(rr * 0.52, rr * 0.52, rr * 0.62 * w, 28), m, pose);
    let m = k.mt(c3);
    k.put(g, geo::cyl(rr * 0.24, rr * 0.24, rr * 0.74 * w, 20), m, pose);
    g
}
fn circuit(mut k: Kit) -> Bati {
    let r = k.r;
    k.dome = 0.02;
    k.off = Some(0.006);
    let p = k.groupe(RACINE, 0., 0., 0.);
    let mut s0 = Tete::new(r.tete, 0.98);
    let (wh, blk) = (C(0xfffaf0), C(0x2a2338));
    let v = k.groupe(RACINE, 0., 0., 0.);
    let (hy, by);
    let mut roues = Vec::new();
    let mut tourne = 0.;
    match r.sig {
        Signature::Kart => {
            tourne = -0.42;
            for (t, d, s, pose) in [
                (r.c3, [1.12, 0.3, 1.7, 0.13], 4, en(0., 0.32, 0.06)),
                (r.c3, [0.84, 0.26, 0.62, 0.12], 4, en(0., 0.47, 0.56).r(0.16, 0., 0.)),
                (wh, [0.26, 0.03, 0.66, 0.01], 1, en(0., 0.605, 0.57).r(0.16, 0., 0.)),
                (wh, [1.34, 0.16, 0.24, 0.075], 3, en(0., 0.24, 0.95)),
                (wh, [0.9, 0.46, 0.2, 0.09], 3, en(0., 0.58, -0.56).r(-0.16, 0., 0.)),
            ] {
                let m = k.mt(t);
                k.put(v, geo::rbox(d[0], d[1], d[2], d[3], s), m, pose);
            }
            for s in [-1., 1.] {
                let m = k.mt(C(0xfff6c8));
                let pose = en(s * 0.34, 0.4, 0.87).s(0.12, 0.12, 0.07);
                k.put(v, geo::ball(1., 40, 28), m, pose);
                let m = k.mt(wh);
                k.put(v, geo::rbox(0.2, 0.22, 0.78, 0.09, 3), m, [s * 0.62, 0.3, 0.05]);
                roues.push(roue(&mut k, v, [s * 0.74, 0.25, 0.62], 0.25, 1.1));
                roues.push(roue(&mut k, v, [s * 0.78, 0.29, -0.55], 0.29, 1.25));
            }
            let m = k.mt(blk);
            let pose = en(0., 0.78, 0.32).r(-0.6, 0., 0.);
            k.put(v, geo::tore(0.17, 0.035, 12, 32), m.clone(), pose);
            k.put(v, geo::cyl(0.03, 0.03, 0.3, 32), m, en(0., 0.68, 0.42).r(0.95, 0., 0.));
            by = 0.62;
            hy = 0.9;
            k.m.n(p).pos.z = -0.12;
        }
        Signature::Skate => {
            tourne = -0.5;
            let m = k.mt(r.c3);
            k.put(v, geo::rbox(0.62, 0.09, 1.7, 0.044, 4), m.clone(), [0., 0.26, 0.]);
            for s in [-1., 1.] {
                let pose = en(0., 0.33, s * 0.92).r(-s * 0.45, 0., 0.);
                k.put(v, geo::rbox(0.62, 0.09, 0.4, 0.044, 4), m.clone(), pose);
                for x in [-1., 1.] {
                    roues.push(roue(&mut k, v, [x * 0.24, 0.11, s * 0.55], 0.11, 1.2));
                }
            }
            by = 0.72;
            hy = 1.0;
        }
        _ => {
            let m = k.mt(wh);
            k.put(v, geo::cyl(0.98, 1.06, 0.2, 56), m, [0., 0.1, 0.]);
            let m = k.mt(r.c3);
            k.put(v, geo::cyl(1., 1., 0.05, 56), m, [0., 0.19, 0.]);
            by = 0.66;
            hy = 0.95;
        }
    }
    oscille(&mut k.m, p, 1, tourne);
    oscille(&mut k.m, v, 1, tourne);
    let kart = r.sig == Signature::Kart;
    let o = Corps {
        y: by,
        rx: 0.33,
        ry: 0.36,
        rz: 0.28,
        jambe: if kart { 0. } else { 0.13 },
        jambe_l: 0.06,
        bras: 0.1,
        bras_l: 0.22,
        gant: Some(wh),
        chaussure: None,
    };
    corps(&mut k, p, &r, o);
    if !kart {
        let monte = if r.sig == Signature::Skate { 0.28 } else { 0.2 };
        for n in k.m.noeuds[p].enfants.clone() {
            let x = k.m.n(n);
            if matches!(x.objet, Objet::Maille { .. }) && x.pos.y < 0.34 {
                x.pos.y += monte;
            }
        }
    }
    let haut = hy + s0.ry * 0.86;
    let h = k.groupe(p, 0., haut, 0.02);
    oscille(&mut k.m, h, 1, -tourne * 0.8);
    let m = k.peau(&r, Partie::Tete);
    k.put(h, s0.geo(), m, [0.; 3]);
    traits(&mut k, h, &mut s0, &reglages(0.98));
    let cou = Cou { cape: Some(0.75), f: 0.03, ..Cou::default() };
    tenue(&mut k, p, hy - 0.07, 0.24, cou);
    let bras = deux(&k);
    let sig = r.sig;
    k.anime(move |m, q| {
        salue(m, q, bras, -0.5, 2.35);
        if sig == Signature::Kart {
            *m.n(bras[0]).angles() = [-1.15, 0., 0.35];
            let j = (q.t * 23.).sin() * 0.006;
            m.n(v).pos.y = j;
            m.n(p).pos.y = j * 1.8;
        }
        if sig == Signature::Skate {
            let a = (q.t * 1.8).sin() * 0.05;
            oscille(m, v, 2, a);
            oscille(m, p, 2, a);
        }
        for g in &roues {
            oscille(m, *g, 0, q.t * 6.);
        }
        oscille(m, h, 2, (q.t * 1.8).sin() * 0.06);
        oscille(m, h, 0, -q.talk * 0.06);
    });
    Bati { kit: k, haut, lum: Eclairage::blanc(1.25, 2.5, 0xcfe8d8, 1.6) }
}

fn poils(mut k: Kit) -> Bati {
    let r = k.r;
    k.off = Some(0.035);
    k.fat = 1.13;
    k.dome = 0.035;
    let p = k.groupe(RACINE, 0., 0., 0.);
    let mut s0 = Tete::new(r.tete, 1.);
    let lisse = |t: Toile| t.texture(true, false, Filtre::Lisse);
    let hm = k.m.texture(lisse(crate::atelier::peau(&r, Partie::Tete, None)));
    let bm = k.m.texture(lisse(crate::atelier::peau(&r, Partie::Corps, None)));
    let m = k.mt(BLANC);
    socle(&mut k, m, 0.98, 1.02, 0.2, 56);
    let m = k.mt(r.c3);
    let s = socle(&mut k, m, 1.04, 1.08, 0.32, 56);
    k.m.n(s).pos.y = -0.24;
    let g = geo::ball(1., 40, 28).echelle([0.36, 0.38, 0.32]);
    k.poils(p, g, [0., 0.42, 0.], Some(bm), BLANC, Poil { len: 0.1, ..Poil::default() });
    if !r.habille() {
        let g = geo::ball(1., 30, 20).echelle([0.24, 0.2, 0.17]);
        let o = Poil { len: 0.13, dens: 26., ..Poil::default() };
        k.poils(p, g, [0., 0.62, 0.17], None, light(r.c2, 0.3), o);
    }
    for s in [-1., 1.] {
        let g = geo::ball(1., 26, 18).echelle([0.15, 0.13, 0.21]);
        let o = Poil { len: 0.06, n: 12, ..Poil::default() };
        k.poils(p, g, [s * 0.2, 0.13, 0.16], None, r.cote(s), o);
        for j in [-1., 0., 1.] {
            let m = k.mt(mix(r.c2, C(0xff8fb0), 0.5));
            let y = 0.1 + if j == 0. { 0.025 } else { 0. };
            k.put(p, geo::ball(0.032, 12, 10), m, [s * 0.2 + j * 0.06, y, 0.39]);
        }
    }
    for s in [-1., 1.] {
        let a = k.groupe(p, s * 0.3, 0.6, 0.05);
        let o = Poil { len: 0.07, n: 13, ..Poil::default() };
        k.poils(a, geo::caps(0.085, 0.2), [0., -0.14, 0.], None, r.cote(s), o);
        k.bras.push(a);
    }
    let queue = k.groupe(p, 0.22, 0.3, -0.24);
    let tp = if r.sig == Signature::Touffe { 1.25 } else { 0.85 };
    for [x, y, z, a, b] in [
        [0.12, 0.08, -0.02, 0.15, 0.16],
        [0.32, 0.3, -0.04, 0.2, 0.24],
        [0.42, 0.62, -0.02, 0.18, 0.24],
    ] {
        let g = geo::ball(1., 26, 20).echelle([a * tp, b * tp, a * tp]);
        let c = if y > 0.5 { r.c2 } else { r.c1 };
        let o = Poil { len: 0.16, dens: 24., n: 15, ..Poil::default() };
        k.poils(queue, g, [x * tp, y * tp, z], None, c, o);
    }
    let haut = 0.74 + s0.ry * 0.86;
    let h = k.groupe(p, 0., haut, 0.05);
    let g = s0.part(1., [0., PI], [0., TAU], 60, 44);
    let face = [0., -0.12, (s0.rx * 0.82) as f32, 0.46];
    k.poils(h, g, [0.; 3], Some(hm), BLANC, Poil { len: 0.13, n: 20, face, dens: 32. });
    traits(&mut k, h, &mut s0, &reglages(1.));
    tenue(&mut k, p, 0.68, 0.27, Cou { f: 0.22, ..Cou::default() });
    if r.sig == Signature::Gemme {
        let z = s0.z(0., s0.ry * 0.52);
        let m = k.brillant(r.c3);
        let pose = en(0., s0.ry * 0.52, z + 0.1).r(-0.3, 0., 0.).s(0.8, 1.15, 0.6);
        k.put(h, geo::octaedre(0.11), m, pose);
    }
    if r.sig == Signature::Grelot {
        let m = k.mt(r.c3);
        let pose = en(0., 0.72, 0.06).r(PI / 2., 0., 0.).s(1.25, 1.25, 1.25);
        k.put(p, k.tor(0.3, 0.04), m, pose);
        let m = k.metal(C(0xffc93c));
        k.put(p, geo::ball(0.115, 40, 28), m, [0., 0.53, 0.52]);
        let m = k.metal(C(0xe0a020));
        k.put(p, k.tor(0.115, 0.016), m, en(0., 0.53, 0.52).r(PI / 2., 0., 0.));
    }
    let bras = deux(&k);
    k.anime(move |m, q| {
        salue(m, q, bras, -0.4, 2.2);
        oscille(m, queue, 2, (q.t * 2.4).sin() * 0.16);
        let b = (q.t * 2.4).sin() * 0.014;
        m.n(h).ech = DVec3::new(1. - b, 1. + b + q.talk * 0.02, 1.);
        oscille(m, h, 2, (q.t * 1.2).sin() * 0.06);
    });
    Bati { kit: k, haut, lum: Eclairage::blanc(1.8, 2.2, 0xe8c8ff, 1.4) }
}

fn aile(k: &mut Kit, par: Noeud, s: f64) -> Noeud {
    let r = k.r;
    let g = k.groupe(par, s * 0.24, 0.66, -0.22);
    k.m.n(g).ech = DVec3::splat(1.45);
    match r.sig {
        Signature::Chauve => {
            let f = geo::extr(
                |q| {
                    q.va(0., 0.);
                    q.quad(s * 0.3, 0.5, s * 0.72, 0.42);
                    q.quad(s * 0.6, 0.22, s * 0.66, 0.06);
                    q.quad(s * 0.48, 0.14, s * 0.42, -0.06);
                    q.quad(s * 0.28, 0.06, 0., -0.08);
                },
                0.03,
                0.025,
            );
            let m = k.mt(r.c3);
            k.put(g, f, m, [0.; 3]);
        }
        Signature::Fee => {
            for [a, b, c2] in [[0.95f64, 0.4, 0.3], [1.9, 0.28, 0.22]] {
                let m = Materiau {
                    couleur: light(r.c3, 0.4).lineaire(),
                    transparent: true,
                    opacite: 0.75,
                    rugosite: 0.1,
                    irisation: 1.,
                    vernis: 1.,
                    ..Materiau::default()
                };
                let pose = en(s * a.sin() * b * 0.95, a.cos() * b * 0.95 + 0.05, -0.02)
                    .r(0., 0., -s * a)
                    .s(c2 * 0.62, b, 0.025);
                k.put(g, geo::ball(1., 28, 18), m, pose);
            }
        }
        _ => {
            for i in 0..4 {
                let m = k.mt(if i > 0 { BLANC } else { light(r.c3, 0.35) });
                let i = f64::from(i);
                let pose = en(s * (0.18 + i * 0.11), 0.2 - i * 0.1, -0.02 * i)
                    .r(0., 0., s * (-0.55 - i * 0.28))
                    .s(0.085, 0.27 - i * 0.028, 0.05);
                k.put(g, geo::ball(1., 24, 16), m, pose);
            }
        }
    }
    g
}
fn doudou(mut k: Kit) -> Bati {
    let r = k.r;
    k.dome = 0.06;
    let p = k.groupe(RACINE, 0., 0., 0.);
    let mut s0 = Tete::new(r.tete, 1.02);
    let fil = k.mt(dark(r.c1, 0.45));
    let m = k.mt(r.c3);
    k.put(RACINE, geo::rbox(1.9, 0.26, 1.7, 0.12, 5), m, [0., -0.13, 0.]);
    for s in [-1., 1.] {
        for z in [-1., 1.] {
            let m = k.mt(BLANC);
            k.put(RACINE, geo::ball(0.08, 40, 28), m, [s * 0.96, -0.13, z * 0.86]);
        }
    }
    let o = Corps {
        y: 0.46,
        rx: 0.4,
        ry: 0.42,
        rz: 0.35,
        jambe: 0.15,
        jambe_l: 0.05,
        bras: 0.12,
        bras_l: 0.22,
        gant: None,
        chaussure: None,
    };
    corps(&mut k, p, &r, o);
    for s in [-1., 1.] {
        let m = k.mt(r.c2);
        let pose = en(s * 0.22, 0.13, 0.36).r(0., s * 0.2, 0.).s(0.1, 0.08, 0.03);
        k.put(p, geo::ball(1., 40, 28), m, pose);
    }
    let ailes = [-1., 1.].map(|s| aile(&mut k, p, s));
    let haut = 0.74 + s0.ry * 0.88;
    let h = k.groupe(p, 0., haut, 0.04);
    let m = k.peau(&r, Partie::Tete);
    k.put(h, s0.geo(), m, [0.; 3]);
    // Couture sur le crâne.
    let couvre = !matches!(r.chapeau, Chapeau::Rien | Chapeau::Audio | Chapeau::Noeud);
    for i in 0..if couvre { 4 } else { 13 } {
        let (s, c) = (-1.1 + f64::from(i) * 0.16f64).sin_cos();
        let [x, y, z] = s0.at([0., c, s], 1.005);
        k.put(h, geo::caps(0.011, 0.06), fil.clone(), en(x, y, z).r(0., 0., PI / 2.));
    }
    let (px, py) = (-s0.rx * 0.5, s0.ry * 0.5);
    let g = k.groupe(h, px, py, s0.z(px, py));
    k.m.n(g).rot = Rotation::Quat(geo::aligne(DVec3::Z, s0.norm(px, py)));
    if r.sourcils == Sourcils::Rien {
        let m = k.mt(r.c3);
        k.put(g, geo::rbox(0.24, 0.22, 0.03, 0.014, 2), m, en(0., 0., 0.005).r(0., 0., 0.2));
        for i in 0..8 {
            let a = f64::from(i) / 8. * TAU;
            let m = k.mt(BLANC);
            let pose = en(a.cos() * 0.125, a.sin() * 0.115, 0.022).r(0., 0., a + PI / 2.);
            k.put(g, geo::caps(0.008, 0.035), m, pose);
        }
    }
    traits(&mut k, h, &mut s0, &reglages(1.02));
    tenue(&mut k, p, 0.7, 0.3, Cou { f: 0.08, ..Cou::default() });
    let bras = deux(&k);
    k.anime(move |m, q| {
        salue(m, q, bras, -0.45, 2.35);
        let v = 0.25 + (q.t * 7.).sin() * 0.28;
        oscille(m, ailes[0], 1, -v);
        oscille(m, ailes[1], 1, v);
        m.n(p).pos.y = 0.06 + (q.t * 2.2).sin() * 0.05;
        oscille(m, h, 2, (q.t * 1.5).sin() * 0.06);
    });
    Bati { kit: k, haut, lum: Eclairage::blanc(1.7, 2.4, 0xffc0c8, 1.8) }
}

fn mare(mut k: Kit) -> Bati {
    let r = k.r;
    k.dome = 0.03;
    let p = k.groupe(RACINE, 0., 0., 0.);
    let mut s0 = Tete::new(r.tete, 1.06);
    let pad = geo::extr(
        |s| {
            s.va(0., 0.);
            // `absarc` vient après un déplacement : le centre est relié au bord.
            let a = -PI / 2. + 0.32;
            s.ligne(1.18 * a.cos(), 1.18 * a.sin());
            s.arc(1.18, a, PI * 1.5 - 0.02);
        },
        0.05,
        0.03,
    )
    .tourne_x(-PI / 2.);
    let m = k.mt(C(0x3fb573));
    k.put(RACINE, pad, m, en(0., -0.06, 0.).r(0., 0.9, 0.));
    for i in 0..7 {
        let a = f64::from(i) * 0.85 + 0.3;
        let m = k.mt(C(0x7fdc98));
        let pose = en(a.cos() * 0.55, -0.008, a.sin() * 0.55).r(PI / 2., 0., PI / 2. - a);
        k.put(RACINE, geo::caps(0.012, 0.8), m, pose);
    }
    let fl = k.groupe(RACINE, -0.88, 0.03, 0.42);
    for i in 0..7 {
        let a = f64::from(i) / 7. * TAU;
        let m = k.mt(r.c3);
        let pose = en(a.cos() * 0.1, 0.05, a.sin() * 0.1).r(0., -a, 0.6).s(0.12, 0.035, 0.06);
        k.put(fl, geo::ball(1., 16, 12), m, pose);
    }
    let m = k.mt(C(0xffe27a));
    k.put(fl, geo::ball(0.055, 40, 28), m, [0., 0.07, 0.]);
    let m = k.peau(&r, Partie::Corps);
    k.put(p, geo::ball(1., 40, 28), m, en(0., 0.34, 0.).s(0.47, 0.4, 0.4));
    let ff = |s: f64| {
        if r.motif == Motif::Moitie && s > 0. {
            r.c2
        } else if r.habille() {
            r.c3
        } else {
            r.c1
        }
    };
    for s in [-1., 1.] {
        let m = k.mt(ff(s));
        let pose = en(s * 0.46, 0.24, -0.02).r(0., s * 0.3, s * 0.2).s(0.2, 0.25, 0.32);
        k.put(p, geo::ball(1., 40, 28), m, pose);
        let m = k.mt(r.c1);
        let pose = en(s * 0.5, 0.06, 0.3).r(0., s * 0.35, 0.).s(0.17, 0.055, 0.26);
        k.put(p, geo::ball(1., 40, 28), m.clone(), pose);
        for j in [-1f64, 0., 1.] {
            let c = [s * 0.56 + j * 0.11, 0.06, 0.53 - j.abs() * 0.05];
            k.put(p, geo::ball(0.06, 16, 12), m.clone(), c);
        }
    }
    for s in [-1., 1.] {
        let a = k.groupe(p, s * 0.36, 0.56, 0.12);
        let m = k.mt(ff(s));
        k.put(a, geo::caps(0.085, 0.24), m, [0., -0.16, 0.]);
        for j in [-1., 0., 1.] {
            let m = k.mt(r.c1);
            let y = -0.35 - if j == 0. { 0.02 } else { 0. };
            k.put(a, geo::ball(0.055, 16, 12), m, [j * 0.07, y, 0.02]);
        }
        k.bras.push(a);
    }
    let y = 0.6 + s0.ry * 0.82;
    let h = k.groupe(p, 0., y, 0.04);
    let eb: &[f64] = if r.yeux == Yeux::Cyclope { &[0.] } else { &[-1., 1.] };
    let bx = s0.w_at(s0.ry * 0.6) * 0.66 * (1. + f64::from(r.ye) * 0.07);
    let byy = s0.ry * 0.84;
    let br = 0.25 * (1. + f64::from(r.yt) * 0.1);
    let m = k.peau(&r, Partie::Tete);
    k.put(h, s0.geo(), m, [0.; 3]);
    for &s in eb {
        s0.bosses.push([s * bx, byy, 0.02, br, br, br * 1.05]);
        let m = k.mt(r.cote(s));
        let pose = en(s * bx, byy, 0.02).s(br, br, br * 1.05);
        k.put(h, geo::ball(1., 40, 28), m, pose);
    }
    let sans_nez = r.nez == Nez::Rien;
    let o = Reglages {
        k: 1.06,
        ey: Some(byy + 0.02),
        ex: Some(bx),
        er: Some(0.17),
        ny: Some(0.1),
        my: sans_nez.then_some(0.02),
        mk: Some(0.72),
        joue_y: Some(-0.02),
        chapeau_y: -0.04,
        oreille: Some(1.15),
        noeud: Some([0., s0.ry, 0.3]),
    };
    traits(&mut k, h, &mut s0, &o);
    tenue(&mut k, p, 0.54, 0.4, Cou { f: 0.06, ..Cou::default() });
    if sans_nez {
        for s in [-1., 1.] {
            let m = k.mt(dark(r.c1, 0.5));
            let c = [s * 0.05, 0.17, s0.z(0.05, 0.17) + 0.004];
            k.put(h, geo::ball(0.018, 10, 8), m, c);
        }
    }
    let feuille = (r.sig == Signature::Feuille).then(|| {
        let g = k.groupe(k.bras[1], 0., -0.36, 0.02);
        let m = k.mt(C(0x3a9a52));
        let tige = [[0., 0., 0.], [-0.06, -0.7, 0.], [-0.2, -1.36, 0.]];
        k.put(g, geo::tube(&tige, 0.025, 24, false), m, [0.; 3]);
        let m = k.mt(C(0x5ccf6a));
        let pose = en(-0.34, -1.36, 0.).r(0., 0., -0.12).s(0.62, 0.09, 0.5);
        k.put(g, geo::ball(1., 40, 28), m, pose);
        g
    });
    let mut bulles = Vec::new();
    if r.sig == Signature::Bulles {
        for i in 0..9 {
            let m = Materiau {
                couleur: C(0xdff8ff).lineaire(),
                transparent: true,
                opacite: 0.42,
                rugosite: 0.02,
                irisation: 1.,
                vernis: 1.,
                env: 1.4,
                ..Materiau::default()
            };
            let t = 0.05 + f64::from(i % 3) * 0.035;
            let pose = en(0., 0., 0.).s(t, t, t).plat();
            bulles.push(k.put(RACINE, geo::ball(1., 20, 14), m, pose));
        }
    }
    let bras = deux(&k);
    k.anime(move |m, q| {
        salue(m, q, bras, -0.35, if feuille.is_some() { 1.9 } else { 2.3 });
        if let Some(f) = feuille {
            let a = m.n(bras[1]).angles()[2];
            oscille(m, f, 2, PI - a + 0.06);
        }
        let b = (q.t * 2.6).sin().max(0.);
        m.n(p).pos.y = b * b * 0.06;
        m.n(p).ech.y = 1. - (1. - b) * 0.025;
        oscille(m, h, 2, (q.t * 1.3).sin() * 0.05);
        m.n(h).ech = DVec3::new(1. + q.talk * 0.03, 1. - q.talk * 0.015, 1.);
        for (i, n) in bulles.iter().enumerate() {
            let i = i as f64;
            let u = (q.t * 0.22 + i * 0.37) % 1.;
            let x = m.n(*n);
            x.pos = DVec3::new(
                (i * 2.4).sin() + (q.t + i).sin() * 0.06,
                0.1 + u * 2.,
                (i * 2.4).cos() * 0.5,
            );
            x.ech = DVec3::splat(if u < 0.94 { 1. } else { 0.01 });
        }
    });
    let lum = Eclairage {
        hemi: 1.4,
        cle: 2.5,
        sol: C(0xa8e8d8),
        contour_c: C(0xeaffc0),
        contour: 2.,
        ..Eclairage::default()
    };
    Bati { kit: k, haut: y + 0.1, lum }
}

fn bonbon(mut k: Kit) -> Bati {
    let r = k.r;
    k.dome = 0.03;
    let mut rd = Rng::new(6);
    let p = k.groupe(RACINE, 0., 0., 0.);
    let mut s0 = Tete::new(r.tete, 1.02);
    let gateau =
        |c: u32| Materiau { couleur: C(c).lineaire(), rugosite: 0.9, ..Materiau::default() };
    let assiette = [
        [0., -0.06],
        [0.7, -0.06],
        [0.85, -0.03],
        [1.12, 0.05],
        [1.14, 0.],
        [0.75, -0.14],
        [0.4, -0.18],
        [0.36, -0.3],
        [0.6, -0.36],
        [0., -0.36],
    ];
    let m = Materiau { rugosite: 0.15, vernis: 1., ..Materiau::phys(BLANC) };
    k.put(RACINE, geo::lathe(&assiette, 48), m, [0., 0.03, 0.]);
    let couche = |y: f64| en(0., y, 0.).r(PI / 2., 0., 0.);
    let mut top = 0.72;
    match r.sig {
        Signature::Donut => {
            let pose = couche(0.3).s(1., 1., 0.92);
            k.put(p, geo::tore(0.42, 0.27, 24, 56), gateau(0xe8b06a), pose);
            let m = k.mt(r.c3);
            k.put(p, geo::tore(0.42, 0.283, 24, 56), m, couche(0.335).s(1., 1., 0.86));
            for i in 0..30 {
                let a = rd.tire() * TAU;
                let b = 0.5 + rd.tire() * 0.9;
                let m = k.mt([BLANC, C(0xffe27a), C(0xff8fc0), C(0x6ad0ff)][i % 4]);
                let q = 0.42 + b.cos() * 0.285;
                let [x, y, z] = [0; 3].map(|_| rd.tire() * 3.);
                let pose = en(a.sin() * q, 0.335 + b.sin() * 0.25, a.cos() * q).r(x, y, z);
                k.put(p, geo::caps(0.018, 0.05), m, pose);
            }
            top = 0.66;
        }
        Signature::Cornet => {
            let mut g = Toile::new(64, 64);
            g.fond(0xf2bb6e);
            g.remplit_rect(0., 0., 64., 64.);
            g.encre(0xc07c38);
            g.epais(8.);
            g.commence();
            g.va(0., 0.);
            g.ligne(64., 64.);
            g.va(64., 0.);
            g.ligne(0., 64.);
            g.trace();
            let rep = [12., 4.];
            let carte = k.m.texture(g.texture(true, true, Filtre::Lisse));
            let relief = k.m.texture(g.texture(false, true, Filtre::Lisse));
            let m = Materiau {
                carte: Some(Carte { tex: carte, rep }),
                relief: Some(Carte { tex: relief, rep }),
                force_relief: 4.,
                rugosite: 0.8,
                ..Materiau::default()
            };
            k.put(p, geo::cyl(0.5, 0.2, 0.66, 48), m, [0., 0.34, 0.]);
            k.put(p, geo::tore(0.49, 0.075, 14, 48), gateau(0xe0a055), couche(0.66));
        }
        _ => {
            let mut g = geo::cyl(0.56, 0.4, 0.6, 96);
            for i in 0..g.positions.len() {
                let v = g.p(i);
                let a = v.x.atan2(v.z);
                if v.x.hypot(v.z) > 0.1 {
                    let q = 1. + 0.05 * crate::atelier::signe((a * 24.).sin());
                    g.pose(i, DVec3::new(v.x * q, v.y, v.z * q));
                }
            }
            let m = Materiau {
                couleur: r.c3.lineaire(),
                rugosite: 0.6,
                facettes: true,
                ..Materiau::default()
            };
            let m = k.finit(m);
            k.put(p, g.sans_index().normales_lisses(), m, [0., 0.33, 0.]);
            let c = if r.tenue == Tenue::Raye { r.c3 } else { light(r.c2, 0.1) };
            let m = k.mt(c);
            k.put(p, geo::tore(0.5, 0.13, 16, 48), m, couche(0.64));
        }
    }
    for s in [-1., 1.] {
        let a = k.groupe(p, s * 0.5, top - 0.06, 0.06);
        let m = k.mt(r.c1);
        k.put(a, geo::caps(0.075, 0.2), m.clone(), [0., -0.12, 0.]);
        k.put(a, geo::ball(0.115, 40, 28), m, [0., -0.28, 0.]);
        k.bras.push(a);
    }
    let haut = top + s0.ry * 0.8;
    let h = k.groupe(p, 0., haut, 0.02);
    let m = k.peau(&r, Partie::Tete);
    k.put(h, s0.geo(), m, [0.; 3]);
    use Chapeau as Ch;
    let couvre =
        matches!(r.chapeau, Ch::Casquette | Ch::Bonnet | Ch::Haut | Ch::Sorcier | Ch::Course);
    if !couvre {
        let e = 1.045;
        let wv = |p: f64| 0.92 + 0.17 * (p * 6. + 1.2).sin() + 0.08 * (p * 11.).sin();
        let mut g = geo::ball(1., 96, 20);
        for i in 0..g.positions.len() {
            let ph = f64::from(g.uv[i][0]) * TAU;
            let t = (1. - f64::from(g.uv[i][1])) * wv(ph);
            let bord = if t > wv(ph) * 0.97 { 1. } else { e };
            let d = [-ph.cos() * t.sin(), t.cos(), ph.sin() * t.sin()];
            g.pose(i, s0.at(d, bord).into());
        }
        let m = k.mt(r.c2);
        k.put(h, g.normales_lisses(), m.clone().double(), [0.; 3]);
        let bord: Vec<P3> = (0..90)
            .map(|i| {
                let ph = f64::from(i) / 90. * TAU;
                let t = wv(ph);
                s0.at([-ph.cos() * t.sin(), t.cos(), ph.sin() * t.sin()], 1.02)
            })
            .collect();
        k.put(h, geo::tube(&bord, 0.045, 200, true), m, [0.; 3]);
        for i in 0..34 {
            let ph = rd.tire() * TAU;
            let t = 0.15 + rd.tire() * 0.55;
            let d = [-ph.cos() * t.sin(), t.cos(), ph.sin() * t.sin()];
            let m = k.mt([r.c3, C(0xffe27a), C(0xff6f9f), C(0x7ad7ff)][i % 4]);
            let n = k.put(h, geo::caps(0.019, 0.06), m, s0.at(d, 1.06));
            let q = geo::aligne(DVec3::Z, d.into());
            k.m.n(n).rot = Rotation::Quat(q * DQuat::from_rotation_z(rd.tire() * 3.));
        }
        if matches!(r.chapeau, Ch::Rien | Ch::Audio | Ch::Noeud) {
            let y = s0.ry * 1.05;
            let m = k.brillant(C(0xe8173f));
            k.put(h, geo::ball(0.13, 40, 28), m, [0., y + 0.11, 0.]);
            let tige = [[0., y + 0.2, 0.], [0.03, y + 0.33, 0.], [0.12, y + 0.4, 0.]];
            let m = k.mt(C(0x5a8a2a));
            k.put(h, geo::tube(&tige, 0.014, 24, false), m, [0.; 3]);
        }
    }
    let o = Reglages { ey: Some(-0.09), ny: Some(-0.25), er: Some(0.185), ..reglages(1.02) };
    traits(&mut k, h, &mut s0, &o);
    let cou = Cou { cape: Some(0.6), f: 0.1, fz: Some(1.), ..Cou::default() };
    tenue(&mut k, p, top - 0.05, 0.52, cou);
    let bras = deux(&k);
    k.anime(move |m, q| {
        salue(m, q, bras, -0.7, 2.3);
        let b = (q.t * 2.5).sin() * 0.018;
        m.n(h).ech = DVec3::new(1. - b, 1. + b + q.talk * 0.03, 1. - b);
        oscille(m, h, 2, (q.t * 1.6).sin() * 0.06);
    });
    Bati { kit: k, haut, lum: Eclairage::blanc(1.5, 2.3, 0xffc4d8, 1.7) }
}

/// Flamme tournée puis penchée, pour les farceurs et les esprits.
fn flamme(profil: &[[f64; 2]], tours: usize, b: f64, penche: f64) -> Geometrie {
    geo::lathe(profil, tours)
        .deforme(|p| {
            let k = (p.y / b).max(0.);
            DVec3::new(p.x + penche * k * k, p.y, p.z)
        })
        .normales_lisses()
}
fn farceur(mut k: Kit) -> Bati {
    let r = k.r;
    let ink = C(0x25103a);
    k.dessin = true;
    k.encre = ink;
    k.dome = 0.;
    k.off = Some(0.012);
    k.coque = Some(Materiau {
        genre: Genre::Coque { epaisseur: 0.022 },
        cote: Cote::Arriere,
        brume: false,
        ..Materiau::basique(ink)
    });
    let p = k.groupe(RACINE, 0., 0., 0.);
    let mut s0 = Tete::new(r.tete, 1.);
    let hot = r.c2;
    let m = k.mt(C(0x8b6bd0));
    k.put(RACINE, geo::cyl(1., 1.06, 0.22, 9), m, [0., -0.11, 0.]);
    let mut rc = r;
    if !r.habille() {
        rc.c1 = dark(r.c3, 0.3);
    }
    rc.rec.motif = Motif::Uni;
    let o = Corps {
        y: 0.56,
        rx: 0.31,
        ry: 0.34,
        rz: 0.26,
        jambe: 0.105,
        jambe_l: 0.12,
        bras: 0.085,
        bras_l: 0.26,
        gant: Some(r.c1),
        chaussure: Some(r.c3),
    };
    corps(&mut k, p, &rc, o);
    let m = k.mt(C(0xffcb2e));
    k.put(p, geo::rbox(0.5, 0.07, 0.44, 0.03, 2), m, [0., 0.44, 0.]);
    // Seau à bonbons.
    let bk = k.groupe(k.bras[0], 0., -0.42, 0.02);
    let m = k.mt(C(0xff8f2e));
    k.put(bk, geo::ball(1., 40, 28), m, en(0., -0.18, 0.).s(0.17, 0.15, 0.16));
    let m = k.mt(ink);
    k.put(bk, geo::tore(0.13, 0.018, 14, 48), m, en(0., -0.06, 0.).sans_coque());
    let noir = Materiau::basique(ink);
    for s in [-1., 1.] {
        let pose = en(s * 0.06, -0.15, 0.155).plat();
        k.put(bk, geo::cone(0.03, 0.06, 3), noir.clone(), pose);
    }
    let pose = en(0., -0.22, 0.155).plat();
    k.put(bk, geo::rbox(0.12, 0.025, 0.02, 0.009, 1), noir, pose);

    let y = 0.84 + s0.ry * 0.88;
    let h = k.groupe(p, 0., y, 0.03);
    let m = k.peau(&r, Partie::Tete);
    k.put(h, s0.geo(), m, [0.; 3]);
    use Chapeau as Ch;
    let couvre =
        matches!(r.chapeau, Ch::Casquette | Ch::Bonnet | Ch::Haut | Ch::Sorcier | Ch::Course);
    // Mèches : nœud, et vrai si elle flotte.
    let mut meches: Vec<(Noeud, bool)> = Vec::new();
    if !couvre {
        let mut fl = |k: &mut Kit, [x, y, z]: P3, [a, b]: [f64; 2], c: C, rz: f64, tw: f64| {
            let profil =
                [[0., -0.18 * b], [a * 0.8, 0.], [a, 0.28 * b], [a * 0.5, 0.7 * b], [0., b]];
            let g = k.groupe(h, x, y, z);
            oscille(&mut k.m, g, 2, rz);
            let m = k.mt(c);
            k.put(g, flamme(&profil, 28, b, tw), m, en(0., 0., 0.).s(1., 1., 0.7));
            meches.push((g, false));
        };
        let t = s0.ry * 0.78;
        match r.sig {
            Signature::Flamme => {
                fl(&mut k, [0., t - 0.02, -0.05], [0.34, 0.92], hot, 0., 0.24);
                fl(&mut k, [-0.32, t - 0.1, -0.03], [0.25, 0.62], hot, 0.5, -0.12);
                fl(&mut k, [0.33, t - 0.1, -0.03], [0.25, 0.66], hot, -0.45, 0.2);
                fl(&mut k, [0.02, t - 0.08, 0.2], [0.19, 0.5], light(hot, 0.55), 0., 0.13);
            }
            Signature::Goutte => {
                fl(&mut k, [0., t - 0.02, -0.02], [0.4, 0.85], hot, -0.05, 0.3);
                for [x, y, q] in [[-0.62, 0.62, 0.09], [0.72, 0.5, 0.075], [0.6, 0.82, 0.05]] {
                    fl(&mut k, [x, y, 0.], [q, q * 2.6], hot, 0., 0.);
                }
                for m in &mut meches[1..] {
                    m.1 = true;
                }
            }
            Signature::Eclair => {
                for [x, rz, q] in [[0., 0., 1.1], [-0.34, 0.5, 0.85], [0.34, -0.5, 0.85]] {
                    let g = k.groupe(h, x, t - 0.02, -0.04);
                    oscille(&mut k.m, g, 2, rz);
                    let f = geo::extr(
                        |s| {
                            s.va(-0.11, -0.1);
                            for [x, y] in [
                                [-0.15, 0.24],
                                [-0.03, 0.22],
                                [-0.1, 0.5],
                                [0.04, 0.46],
                                [0.05, 0.78],
                                [0.2, 0.32],
                                [0.07, 0.34],
                                [0.17, 0.06],
                                [0.1, -0.1],
                            ] {
                                s.ligne(x, y);
                            }
                        },
                        0.1,
                        0.03,
                    );
                    let m = k.mt(hot);
                    k.put(g, f, m, en(0., 0., 0.).s(q, q, q));
                    meches.push((g, false));
                }
            }
            _ => {
                for (x, rz, q, c) in [
                    (0., 0., 1., hot),
                    (-0.24, 0.75, 0.9, dark(hot, 0.12)),
                    (0.24, -0.75, 0.9, dark(hot, 0.12)),
                    (-0.12, 0.35, 0.8, light(hot, 0.25)),
                    (0.14, -0.4, 0.8, light(hot, 0.25)),
                ] {
                    let g = k.groupe(h, x, t, if q < 0.85 { 0.14 } else { -0.04 });
                    oscille(&mut k.m, g, 2, rz);
                    let m = k.mt(c);
                    let pose = en(0., 0.28 * q, 0.).s(0.13 * q, 0.36 * q, 0.06);
                    k.put(g, geo::ball(1., 40, 28), m, pose);
                    meches.push((g, false));
                }
            }
        }
    }
    traits(&mut k, h, &mut s0, &reglages(1.));
    let cou = Cou { cape: Some(0.72), f: 0.03, ..Cou::default() };
    tenue(&mut k, p, 0.8, 0.24, cou);
    let bras = deux(&k);
    let bases: Vec<f64> = meches.iter().map(|(n, _)| k.m.noeuds[*n].pos.y).collect();
    k.anime(move |m, q| {
        salue(m, q, bras, -0.75, 2.4);
        oscille(m, bk, 2, 0.75);
        m.n(p).pos.y = (q.t * 2.7).sin().abs() * 0.06;
        oscille(m, h, 2, (q.t * 2.7).sin() * 0.08);
        for (i, (g, flotte)) in meches.iter().enumerate() {
            let i_ = i as f64;
            let v = (q.t * 6. + i_ * 1.7).sin() * 0.05 + q.talk * 0.1;
            let n = m.n(*g);
            n.ech = DVec3::new(1. - v * 0.4, 1. + v, 1.);
            if *flotte {
                // La référence ajoute 0,0015 par image à 60 images par seconde ; ici, son intégrale.
                n.pos.y = bases[i] - (q.t * 3. + i_).cos() * 0.03;
            }
        }
    });
    let lum = Eclairage {
        ambiante: 1.35,
        hemi: 0.,
        cle: 2.5,
        cle_c: BLANC,
        contour: 0.,
        ..Eclairage::default()
    };
    Bati { kit: k, haut: y + 0.1, lum }
}

fn mouton(mut k: Kit) -> Bati {
    let r = k.r;
    k.dome = 0.035;
    let p = k.groupe(RACINE, 0., 0., 0.);
    let mut s0 = Tete::new(r.tete, 0.76);
    let mut rd = Rng::new(5);
    let h = k.groupe(p, 0., 1.16, 0.);
    let w = k.groupe(h, 0., 0.06, -0.12);
    let (lx, ly) = (s0.rx * 1.04, s0.ry * 1.16);
    let m = k.mt(r.c1);
    k.put(w, geo::ball(1., 40, 28), m, en(0., 0., 0.).s(lx * 0.98, ly * 0.98, 0.56));
    for i in 0..74 {
        let i = f64::from(i);
        let y: f64 = 1. - (i + 0.5) / 74. * 2.;
        let q = (1. - y * y).sqrt();
        let (sn, c) = (i * 2.39996).sin_cos();
        let (x, z) = (sn * q, c * q);
        if z > 0.35 && (x / 0.8).hypot((y + 0.16) / 0.78) < 1. {
            continue;
        }
        let s = 0.185 + rd.tire() * 0.06;
        let tache = r.motif == Motif::Taches && rd.tire() > 0.72;
        let raie = r.motif == Motif::Tigre && ((y + 1.) * 4.).floor() as i32 % 2 == 1;
        let m = k.mt(if tache || raie { r.c2 } else { r.cote(x) });
        k.put(w, geo::ball(s, 18, 14), m, [x * lx, y * ly, z * 0.56]);
    }
    for [x, y, s] in [
        [0., 0.5, 0.17],
        [-0.17, 0.47, 0.14],
        [0.17, 0.47, 0.14],
        [-0.05, 0.39, 0.11],
        [0.09, 0.38, 0.1],
    ] {
        let m = k.mt(r.cote(x));
        let c = [x, s0.ry * 1.62 * y + 0.06, s0.z(x, s0.ry * 0.7) + 0.03];
        k.put(h, geo::ball(s, 20, 16), m, c);
    }
    let clair = r.motif == Motif::Clair;
    let mut rt = r;
    rt.c1 = r.c2;
    rt.c2 = if clair { light(r.c1, 0.45) } else { r.c2 };
    rt.rec.motif = if clair { Motif::Clair } else { Motif::Uni };
    let m = k.peau(&rt, Partie::Tete);
    k.put(h, s0.geo(), m, [0., -0.02, 0.16]);
    let f = k.groupe(h, 0., -0.02, 0.16);
    k.r.c1 = if r.oreilles == protocole::Oreilles::Belier { r.c1 } else { r.c2 };
    k.r.c2 = light(r.c1, 0.4);
    let o = Reglages {
        er: Some(0.15),
        ex: Some(s0.rx * 0.44),
        ey: Some(0.02),
        ny: Some(-0.14),
        mk: Some(0.38),
        oreille: Some(1.05),
        chapeau_y: 0.2,
        ..reglages(0.76)
    };
    traits(&mut k, f, &mut s0, &o);
    k.r = r;
    for n in k.m.noeuds[f].enfants.clone() {
        let x = k.m.n(n);
        if x.objet == Objet::Groupe && x.pos.x.abs() > 0.3 {
            x.pos.x *= 1.22;
            x.pos.z += 0.06;
        }
    }
    let mut pattes = Vec::new();
    for s in [-1., 1.] {
        for z in [-1., 1.] {
            let g = k.groupe(h, s * 0.26, -ly * 0.86, -0.1 + z * 0.2);
            let m = k.mt(r.c2);
            k.put(g, geo::caps(0.075, 0.13), m, [0., -0.1, 0.]);
            let m = k.mt(dark(r.c3, 0.25));
            k.put(g, geo::cyl(0.085, 0.095, 0.08, 32), m, [0., -0.24, 0.]);
            pattes.push(g);
        }
    }
    let cou = Cou { z: 0.1, f: 0.06, cape: Some(0.8), ..Cou::default() };
    tenue(&mut k, h, -s0.ry * 0.82, 0.34, cou);
    if r.habille() {
        let couche = |y: f64| en(0., -ly * y, -0.06).r(PI / 2., 0., 0.).s(1., 0.9, 1.);
        let m = k.mt(r.c3);
        k.put(h, k.tor(0.42, 0.1), m, couche(0.8));
        let m = k.mt(C(if r.tenue == Tenue::Raye { 0xfffaf0 } else { 0xffcb2e }));
        k.put(h, k.tor(0.36, 0.08), m, couche(0.92));
    }
    if r.sig == Signature::Clochette {
        let g = k.groupe(h, 0., -s0.ry, 0.52);
        let cloche =
            [[0., 0.1], [0.05, 0.1], [0.08, 0.02], [0.13, -0.09], [0.12, -0.11], [0., -0.1]];
        let m = k.metal(C(0xffc93c));
        k.put(g, geo::lathe(&cloche, 48), m, [0.; 3]);
        let m = k.metal(C(0xc98a12));
        k.put(g, geo::ball(0.035, 40, 28), m, [0., -0.13, 0.]);
    }
    let nuage = r.sig == Signature::Nuage;
    if nuage {
        for [x, y, z, s] in [
            [-0.6, -0.08, 0., 0.3],
            [-0.2, 0., 0.1, 0.36],
            [0.25, 0.02, 0., 0.38],
            [0.65, -0.08, 0.05, 0.28],
            [0., -0.1, 0.4, 0.3],
            [0.4, -0.12, 0.35, 0.25],
            [-0.42, -0.12, 0.35, 0.26],
            [0., -0.1, -0.4, 0.32],
        ] {
            let m = k.mt(BLANC);
            k.put(RACINE, geo::ball(s, 28, 20), m, [x, y - 0.02, z]);
        }
    } else {
        let m = k.mt(C(0x6fd07e));
        socle(&mut k, m, 0.82, 0.5, 0.3, 40);
        for i in 0..9 {
            let (s, c) = (f64::from(i) * 0.7).sin_cos();
            let m = k.mt(C(0x4db565));
            k.put(RACINE, geo::cone(0.035, 0.12, 6), m, [c * 0.68, 0.05, s * 0.62]);
        }
        for [x, z] in [[-0.45, 0.4], [0.5, 0.35], [0.1, 0.62]] {
            let m = k.mt(r.c3);
            k.put(RACINE, geo::ball(0.04, 10, 8), m, [x, 0.04, z]);
        }
    }
    k.anime(move |m, q| {
        m.n(p).pos.y = if nuage { -0.12 } else { 0.04 } + (q.t * 1.7).sin() * 0.07;
        oscille(m, h, 2, (q.t * 1.1).sin() * 0.07);
        m.n(w).ech = DVec3::splat(1. + q.talk * 0.025);
        for (i, g) in pattes.iter().enumerate() {
            oscille(m, *g, 0, (q.t * 1.7 + i as f64).sin() * 0.2);
        }
    });
    Bati { kit: k, haut: 1.16, lum: Eclairage::blanc(1.8, 2.3, 0xcfe4ff, 1.6) }
}

fn traine(m: &mut Modele, g: Geo, t: f64) {
    const NR: usize = 26;
    const NA: usize = 30;
    let g = &mut m.geos[g];
    let mut k = 0;
    for i in 0..=NR {
        let u = i as f64 / NR as f64;
        let r = 0.43 * (1. - u).powf(0.8) * (1. + 0.22 * (u * 5.2 + 0.4).sin()) + 0.004;
        let ox = (t * 2.4 - u * 3.6).sin() * 0.24 * u * u + u * u * 0.16;
        let oy = 0.92 - u * 0.84;
        for j in 0..=NA {
            let (s, c) = (j as f64 / NA as f64 * TAU).sin_cos();
            g.pose(k, DVec3::new(ox + s * r, oy, c * r * 0.85));
            k += 1;
        }
    }
    g.recalcule_normales();
    g.version += 1;
}
fn esprit(mut k: Kit) -> Bati {
    let r = k.r;
    k.dome = 0.025;
    let p = k.groupe(RACINE, 0., 0., 0.);
    let mut s0 = Tete::new(r.tete, 1.);
    let h = k.groupe(p, 0., 1.36, 0.);
    let coupe = [[0., 0.], [0.55, 0.], [0.7, -0.03], [0.62, -0.12], [0.3, -0.2], [0., -0.22]];
    let m = Materiau { rugosite: 0.4, ..Materiau::phys(C(0x3b3190)) }.double();
    k.put(RACINE, geo::lathe(&coupe, 48), m, [0., 0.02, 0.]);
    let m = Materiau::basique(light(r.c1, 0.4));
    let pose = en(0., 0.05, 0.).r(PI / 2., 0., 0.);
    let anneau = k.put(RACINE, geo::tore(0.56, 0.022, 10, 60), m, pose);
    let m = k.peau(&r, Partie::Tete);
    k.put(h, s0.geo(), m, [0.; 3]);
    // Traîne souple.
    let b2 = if r.habille() { r.c3 } else { r.c1 };
    let cb = if r.motif == Motif::Uni { light(r.c1, 0.35) } else { r.c2 };
    let mut tg =
        geo::Cylindre { etages: 26, ouvert: true, ..geo::Cylindre::new(1., 1., 1., 30) }.geo();
    let (ca, cb, cw) = (b2.lineaire(), cb.lineaire(), C(0xfffaf0).lineaire());
    for i in 0..=26 {
        let u = (f64::from(i) / 26.).powf(1.6) as f32;
        let c = if r.tenue == Tenue::Raye && i / 3 % 2 == 1 {
            cw
        } else {
            [0, 1, 2].map(|j| ca[j] + (cb[j] - ca[j]) * u)
        };
        tg.couleurs.extend([c; 31]);
    }
    let m = Materiau { couleurs_sommets: true, ..k.mt(BLANC) }.double();
    let queue = k.put(p, tg, m, [0.; 3]);
    let Objet::Maille { geo: tg, .. } = k.m.noeuds[queue].objet else {
        unreachable!("`put` pose une maille")
    };
    let mains = [-1., 1.].map(|s| {
        let g = k.groupe(p, s * 0.8, 0.95, 0.2);
        let m = k.mt(r.cote(s));
        k.put(g, geo::ball(1., 40, 28), m.clone(), en(0., 0., 0.).s(0.13, 0.14, 0.12));
        k.put(g, geo::ball(0.055, 40, 28), m, [-s * 0.1, 0.07, 0.02]);
        g
    });
    use Chapeau as Ch;
    let couvre = matches!(
        r.chapeau,
        Ch::Casquette
            | Ch::Bonnet
            | Ch::Haut
            | Ch::Sorcier
            | Ch::Course
            | Ch::Couronne
            | Ch::Fete
            | Ch::Oeuf
    );
    let mut cr: Vec<Noeud> = Vec::new();
    let t = s0.ry * 0.84;
    let tip = r.c3;
    if !couvre {
        let mut lick = |k: &mut Kit, [x, z]: [f64; 2], [a, b]: [f64; 2], c: C, rz: f64, tw: f64| {
            let profil = [[0., -0.1], [a * 0.85, 0.], [a, 0.22 * b], [a * 0.5, 0.66 * b], [0., b]];
            let g = k.groupe(h, x, t, z);
            oscille(&mut k.m, g, 2, rz);
            let m = k.mt(c);
            k.put(g, flamme(&profil, 30, b, tw), m, en(0., 0., 0.).s(1., 1., 0.75));
            cr.push(g);
        };
        match r.sig {
            Signature::Braise => {
                lick(&mut k, [0., 0.], [0.26, 0.8], r.c1, 0., 0.2);
                lick(&mut k, [-0.3, 0.], [0.19, 0.5], r.c1, 0.5, -0.1);
                lick(&mut k, [0.3, 0.], [0.19, 0.56], r.c1, -0.5, 0.16);
                lick(&mut k, [0., 0.2], [0.14, 0.46], tip, 0., 0.12);
            }
            Signature::Vague => {
                let g = k.groupe(h, 0., t - 0.06, 0.);
                let pts: Vec<P3> = (0..=30)
                    .map(|i| {
                        let u = f64::from(i) / 30.;
                        let (a, rr) = (u * 4.9, 0.3 * (1. - u * 0.68));
                        let y = 0.42 - a.cos() * rr + f64::from(i) * 0.002;
                        [-0.06 + a.sin() * rr * 1.1, y, 0.]
                    })
                    .collect();
                let courbe = geo::Courbe::new(&pts, false);
                let m = k.mt(r.c1);
                k.put(g, effile(&courbe, 70, 0.15, 18, |u| 1.15 - u * 0.85), m, [0.; 3]);
                let m = k.mt(tip);
                k.put(g, geo::ball(0.1, 40, 28), m, [0.02, 0.42, 0.06]);
                cr.push(g);
            }
            Signature::Bourgeon => {
                for (rz, q, c) in [
                    (0.95, 0.5, r.c1),
                    (-0.95, 0.5, r.c1),
                    (0.45, 0.56, light(r.c1, 0.2)),
                    (-0.45, 0.56, light(r.c1, 0.2)),
                ] {
                    let g = k.groupe(h, 0., t + 0.02, 0.);
                    oscille(&mut k.m, g, 2, rz);
                    let m = k.mt(c);
                    let pose = en(0., q * 0.6, 0.).s(0.14, q * 0.62, 0.07);
                    k.put(g, geo::ball(1., 40, 28), m, pose);
                    cr.push(g);
                }
                let g = k.groupe(h, 0., t + 0.1, 0.08);
                let m = k.mt(tip);
                k.put(g, geo::ball(0.17, 40, 28), m, en(0., 0.1, 0.).s(1., 1.25, 1.));
                cr.push(g);
            }
            Signature::Ombre => {
                lick(&mut k, [-0.36, 0.], [0.16, 0.56], r.c1, 0.3, -0.24);
                lick(&mut k, [0.36, 0.], [0.16, 0.56], r.c1, -0.3, 0.24);
                for s in [-1., 1.] {
                    let g = k.groupe(h, s * 0.13, t + 0.2, 0.);
                    let m = k.mt(tip);
                    k.put(g, geo::ball(0.06, 40, 28), m, [0.; 3]);
                    cr.push(g);
                }
            }
            _ => {
                let g = k.groupe(h, 0., t + 0.38, 0.);
                let f = geo::extr(
                    |s| {
                        for i in 0..10 {
                            let (sn, c) = (PI / 2. + f64::from(i) * PI / 5.).sin_cos();
                            let q = if i % 2 == 1 { 0.15 } else { 0.33 };
                            if i == 0 {
                                s.va(c * q, sn * q);
                            } else {
                                s.ligne(c * q, sn * q);
                            }
                        }
                    },
                    0.08,
                    0.06,
                );
                let m = k.mt(tip);
                k.put(g, f, m.clone(), [0.; 3]);
                let pose = en(0., 0.1, -0.02).r(1.25, 0.18, 0.);
                k.put(h, geo::tore(0.98, 0.035, 12, 80), m, pose);
                cr.push(g);
            }
        }
    }
    let orbes: Vec<Noeud> = (0..5)
        .map(|i| {
            let impair = i % 2 == 1;
            let g = if impair { geo::octaedre(0.06) } else { geo::ball(0.045, 14, 10) };
            let m = Materiau::basique(light(if impair { tip } else { r.c1 }, 0.45));
            k.put(RACINE, g, m, en(0., 0., 0.).plat())
        })
        .collect();
    traits(&mut k, h, &mut s0, &Reglages { er: Some(0.19), ..reglages(1.) });
    tenue(&mut k, p, 0.76, 0.38, Cou { f: 0.05, cape: Some(0.7), ..Cou::default() });
    k.anime(move |m, q: &Q| {
        m.n(p).pos.y = (q.t * 1.9).sin() * 0.06;
        oscille(m, h, 2, (q.t * 1.4).sin() * 0.07);
        oscille(m, h, 0, -q.talk * 0.05);
        traine(m, tg, q.t);
        m.n(mains[0]).pos = DVec3::new(-0.72, 0.84 + (q.t * 1.9 + 1.).sin() * 0.05, 0.28);
        let s = (q.t * 5.).sin();
        m.n(mains[1]).pos = DVec3::new(0.84 + s * 0.06, 1.12 + (q.t * 1.9).sin() * 0.04, 0.24);
        oscille(m, mains[1], 2, s * 0.3);
        for (i, g) in cr.iter().enumerate() {
            let v = (q.t * 4. + i as f64).sin() * 0.035 + q.talk * 0.09;
            m.n(*g).ech = DVec3::new(1. - v * 0.3, 1. + v, 1.);
        }
        for (i, n) in orbes.iter().enumerate() {
            let i = i as f64;
            let a = q.t * 0.7 + i * 1.257;
            let y = 1.15 + (q.t * 1.3 + i * 2.).sin() * 0.5;
            m.n(*n).pos = DVec3::new(a.cos() * 1.12, y, -0.75 + a.sin() * 0.4);
            oscille(m, *n, 1, q.t * 2.);
        }
        m.n(anneau).ech = DVec3::splat(1. + (q.t * 1.9).sin() * 0.05);
    });
    let lum = Eclairage {
        hemi: 1.3,
        cle: 1.9,
        sol: C(0x7a6aff),
        ciel: C(0xdfe6ff),
        contour_c: light(r.c3, 0.3),
        contour: 3.,
        ..Eclairage::default()
    };
    Bati { kit: k, haut: 1.46, lum }
}

// ---- Papier ----

/// Une facette : trois coins, sa couleur et celle de sa jumelle de droite.
type Facette = (P3, P3, P3, C, C);
/// `fold` : une maille par couleur, avec ses plis blancs. Rend les triangles.
fn plie(k: &mut Kit, par: Noeud, f: &[Facette], sym: bool) -> (Noeud, Vec<[DVec3; 3]>) {
    // Ordre d'arrivée des couleurs, comme les clés d'un objet JavaScript.
    let mut rangs: BTreeMap<C, usize> = BTreeMap::new();
    let mut lots: Vec<(C, Vec<P3>)> = Vec::new();
    let mut ajoute = |c: C, p: [P3; 3]| {
        let i = *rangs.entry(c).or_insert(lots.len());
        if i == lots.len() {
            lots.push((c, Vec::new()));
        }
        lots[i].1.extend(p);
    };
    let miroir = |v: P3| [-v[0], v[1], v[2]];
    for (a, b, d, c, c2) in f {
        ajoute(*c, [*a, *b, *d]);
        if sym {
            ajoute(*c2, [miroir(*a), miroir(*d), miroir(*b)]);
        }
    }
    let g = k.groupe(par, 0., 0., 0.);
    let mut tris = Vec::new();
    for (c, v) in lots {
        let mut bg = Geometrie::brute(v.iter().map(|p| p.map(|x| x as f32)).collect());
        bg.uv = v.iter().map(|p| [(p[0] + p[2] * 0.5) as f32, p[1] as f32]).collect();
        let bg = bg.normales_lisses();
        tris.extend((0..v.len() / 3).map(|i| [0, 1, 2].map(|j| bg.p(i * 3 + j))));
        let traits = geo::aretes(&bg, 1.);
        let m = k.mt(c);
        let mat = k.range(m);
        let geo = k.m.geo(bg);
        let n = k.m.ajoute(g, Objet::Maille { geo, mat }, [0.; 3]);
        let x = k.m.n(n);
        x.porte_ombre = true;
        x.recoit_ombre = true;
        k.lignes(n, traits, BLANC, 0.5);
    }
    (g, tris)
}
/// `K.muzzle` : le museau plié, avec sa mâchoire.
pub fn museau_plie(k: &mut Kit, h: Noeud, s: &Tete, ny: f64, nk: f64) {
    let r = k.r;
    let (a, b) = (r.c1, r.cote(1.));
    let z = |k: &Kit, x: f64, y: f64| k.rayon(s, x, y).map_or(0., |v| v.0.z) - 0.01;
    let fx = |k: &Kit, x: f64, y: f64| [x, y, z(k, x, y)];
    let u = fx(k, 0., ny + 0.13 * nk);
    let l = fx(k, 0.17 * nk, ny + 0.02);
    let d1 = fx(k, 0.2 * nk, ny - 0.16 * nk);
    let bt = fx(k, 0., ny - 0.2 * nk);
    let tip = [0., ny - 0.02, z(k, 0., ny) + 0.42 * nk];
    let ub = [0., ny - 0.1 * nk, z(k, 0., ny - 0.1) + 0.2];
    let w1 = if r.motif == Motif::Uni { light(a, 0.2) } else { r.c2 };
    let w2 = if r.motif == Motif::Moitie { a } else { w1 };
    plie(
        k,
        h,
        &[(u, tip, l, a, b), (l, tip, d1, w2, w1), (d1, tip, ub, w2, w1), (d1, ub, bt, w2, w1)],
        true,
    );
    let m = k.mt(C(0x3a1c2e));
    k.put(h, geo::octaedre(0.08 * nk), m, [0., ny, tip[2]]);
    let zj = z(k, 0., ny - 0.15);
    let j = k.groupe(h, 0., ny - 0.13 * nk, zj);
    let rouge = C(0xd8405c);
    plie(
        k,
        j,
        &[
            ([0., 0., 0.], [0.15 * nk, 0.02, 0.02], [0., -0.02, 0.3 * nk], rouge, rouge),
            ([0., -0.09 * nk, 0.02], [0., -0.02, 0.3 * nk], [0.15 * nk, 0.02, 0.02], w2, w1),
        ],
        true,
    );
    k.anime(move |m, q| oscille(m, j, 0, 0.04 + q.talk * 0.75));
}
fn papier(mut k: Kit) -> Bati {
    let r = k.r;
    k.low = true;
    k.dome = 0.;
    k.off = Some(0.012);
    let p = k.groupe(RACINE, 0., 0., 0.);
    let m = k.mt(BLANC);
    k.put(RACINE, geo::cyl(1., 1.12, 0.3, 7), m, en(0., -0.15, 0.).r(0., 0.2, 0.));
    let m = k.mt(C(0x7fc9a4));
    k.put(RACINE, geo::cyl(0.96, 1.01, 0.03, 7), m, en(0., 0., 0.).r(0., 0.2, 0.));
    let moitie = r.motif == Motif::Moitie;
    let combi = r.tenue == Tenue::Combi;
    let ivoire = C(0xfffaf0);
    let a = r.c1;
    let b = r.cote(1.);
    let (a2, b2) = (dark(a, 0.13), dark(b, 0.13));
    let w = r.c2;
    let bel = if combi {
        ivoire
    } else if r.motif == Motif::Uni {
        light(a, 0.15)
    } else if moitie {
        a
    } else {
        w
    };
    let bel2 = if moitie && !combi { w } else { bel };
    let k0 = dark(a, 0.55);
    let (bd, bdb) = if r.habille() { (r.c3, r.c3) } else { (a, b) };
    let raye = r.tenue == Tenue::Raye;
    let bd2 = if raye { ivoire } else { dark(bd, 0.13) };
    let bdb2 = if raye { ivoire } else { dark(bdb, 0.13) };
    let spot = if r.motif == Motif::Taches { w } else { bd };
    let tig = if r.motif == Motif::Tigre { w } else { bd2 };
    let n = [0., 1.05, 0.05];
    let sh = [0.29, 0.84, 0.16];
    let hp = [0.5, 0.3, -0.08];
    let bt = [0.42, 0., 0.14];
    let ch = [0., 0.82, 0.35];
    let bf = [0., 0.1, 0.37];
    let bk = [0., 0.68, -0.3];
    let bb = [0., 0., -0.46];
    let hb = [0.36, 0., -0.38];
    plie(
        &mut k,
        p,
        &[
            (n, ch, sh, bel, bel2),
            (ch, bf, sh, bel, bel2),
            (sh, bf, bt, bd, bdb),
            (sh, bt, hp, spot, bdb),
            (n, sh, bk, bd2, bdb2),
            (sh, hp, bk, tig, bdb),
            (hp, bt, hb, bd2, bdb2),
            (hp, hb, bk, spot, bdb),
            (hb, bb, bk, bd2, bdb2),
            (bf, [0., 0., 0.3], bt, bel, bel2),
        ],
        true,
    );
    if combi {
        let m = k.mt(BLANC);
        k.put(p, geo::cyl(0.13, 0.13, 0.02, 8), m, en(0., 0.52, 0.42).r(PI / 2. - 0.3, 0., 0.));
    }
    for s in [-1., 1.] {
        let m = k.mt(if combi { r.c3 } else { r.cote(s) });
        let pose = en(s * 0.19, 0.34, 0.37).r(-0.06, PI / 4., 0.);
        k.put(p, geo::cyl(0.12, 0.09, 0.5, 4), m, pose);
        let m = k.mt(k0);
        let pose = en(s * 0.19, 0.07, 0.42).r(0., PI / 4., 0.);
        k.put(p, geo::cyl(0.11, 0.14, 0.14, 4), m, pose);
    }
    let queue = k.groupe(p, 0.26, 0.14, -0.34);
    match r.sig {
        Signature::Panache => {
            let q = [[0.24, 0.42, 0.05], [0., 0.48, 0.26], [-0.24, 0.42, 0.], [0., 0.38, -0.22]];
            let e = [[0.2, 0.8, 0.04], [0., 0.86, 0.2], [-0.18, 0.8, 0.], [0., 0.76, -0.18]];
            let z = [0.06, 1.26, 0.];
            let mut f: Vec<Facette> = Vec::new();
            for i in 0..4 {
                let j = (i + 1) % 4;
                f.push(([0.; 3], q[i], q[j], a2, a2));
                f.push((q[i], e[i], q[j], a, a));
                f.push((q[j], e[i], e[j], a, a));
                f.push((e[i], z, e[j], w, w));
            }
            plie(&mut k, queue, &f, false);
        }
        Signature::Eventail => {
            let f: Vec<Facette> = (0..8)
                .map(|i| {
                    let a = -0.2 - f64::from(i) * 0.28 + 1.35;
                    let b = a - 0.28;
                    let z = if i % 2 == 1 { 0.1 } else { -0.1 };
                    let c = if i % 2 == 1 { r.c3 } else { w };
                    let u = [(-b).sin() * 0.95, b.cos() * 0.95, -z];
                    ([0.; 3], u, [(-a).sin() * 0.95, a.cos() * 0.95, z], c, c)
                })
                .collect();
            let (g, _) = plie(&mut k, queue, &f, false);
            let x = k.m.n(g);
            x.pos = DVec3::new(-0.2, 0.3, 0.);
            x.rot = Rotation::Xyz([0., 0., -0.45]);
        }
        _ => {
            let m = k.mt(w);
            k.put(queue, geo::icosaedre(0.24, 0), m, [0.12, 0.2, -0.05]);
        }
    }
    // Tête pliée : anneaux d'octogones, joues pointues.
    let mut s0 = Tete::new(r.tete, 0.96);
    let haut = 1.06 + s0.ry * 0.8;
    let h = k.groupe(p, 0., haut, 0.04);
    let (rx, ry, rz) = (s0.rx, s0.ry, s0.rz);
    let cfg = match r.tete {
        FormeTete::Large => [0.62, 1.08, 0.62],
        FormeTete::Haute => [0.72, 1.0, 0.7],
        FormeTete::Carree => [0.95, 1.0, 0.92],
        FormeTete::Poire => [0.5, 0.98, 0.84],
    };
    let ang = [0., 0.62, PI / 2., 2.35, PI];
    let pt = |i: usize, j: usize| {
        let y = [0.62, -0.08, -0.66][i];
        let (s, c) = f64::sin_cos(ang[j]);
        [s * cfg[i] * rx, y * ry, c * cfg[i] * rz * if j == 1 { 1.06 } else { 1. }]
    };
    let (top, bot) = ([0., ry * 0.96, -0.02], [0., -ry * 0.95, 0.06]);
    let clair = |i: usize, j: usize| match r.motif {
        Motif::Clair => i >= 1 && j < 2,
        Motif::Taches => (i * 3 + j) % 4 == 1,
        Motif::Tigre => i == 0 && j.is_multiple_of(2) || i == 1 && j == 2,
        _ => false,
    };
    let mut f: Vec<Facette> = Vec::new();
    for j in 0..4 {
        let q = |i: usize, sombre: bool| {
            if clair(i, j) {
                (w, w)
            } else if sombre {
                (a2, b2)
            } else {
                (a, b)
            }
        };
        let (p00, p01) = (pt(0, j), pt(0, j + 1));
        let (p10, p11) = (pt(1, j), pt(1, j + 1));
        let (p20, p21) = (pt(2, j), pt(2, j + 1));
        for (x, y, z, c) in [
            (top, p00, p01, q(0, true)),
            (p00, p10, p11, q(0, false)),
            (p00, p11, p01, q(0, j > 1)),
            (p10, p20, p11, q(1, false)),
            (p11, p20, p21, q(1, true)),
            (p20, bot, p21, q(2, false)),
        ] {
            f.push((x, y, z, c.0, c.1));
        }
    }
    let (_, plis) = plie(&mut k, h, &f, true);
    k.plis = Some(plis);
    let o = Reglages {
        er: Some(0.165),
        ex: Some(rx * 0.42),
        ey: Some(0.06),
        ny: Some(-0.13),
        ..reglages(0.96)
    };
    traits(&mut k, h, &mut s0, &o);
    tenue(&mut k, p, 0.98, 0.26, Cou { f: 0.1, cape: Some(0.85), ..Cou::default() });
    k.anime(move |m, q| {
        // Math.round : la moitié va vers le haut.
        let cran = ((q.t * 1.3).sin() * 5. + 0.5).floor() / 5.;
        oscille(m, h, 2, cran * 0.08);
        oscille(m, h, 0, -q.talk * 0.08);
        oscille(m, queue, 2, -0.42 + (q.t * 2.6).sin() * 0.15);
    });
    Bati { kit: k, haut, lum: Eclairage::blanc(1.85, 2.2, 0xffd8c8, 0.9) }
}
