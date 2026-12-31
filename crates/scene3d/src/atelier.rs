//! Outils et pièces communes de `reference/ondavatar.js` : têtes, peaux, visages, chapeaux, tenues.
use std::{
    collections::HashMap,
    f64::consts::{PI, TAU},
    ops::Deref,
    sync::{Arc, OnceLock},
};

use glam::{DMat3, DQuat, DVec3};
use protocole::{
    Bouche, Chapeau, Extra, Famille, Finition, Motif, Nez, Oreilles, Recette, Sourcils, Tenue, Yeux,
};

use crate::{
    couleur::{BLANC, C, Rng, dark, light, mix},
    geometrie::{self as geo, Geometrie},
    graphe::*,
    toile::{Encre, Teinte, Toile},
};

pub(crate) fn signe(v: f64) -> f64 {
    if v == 0. { 0. } else { v.signum() }
}

/// Ce que chaque image donne au perso.
#[derive(Clone, Copy, Debug, Default)]
pub struct Q {
    pub t: f64,
    pub talk: f64,
    pub blink: bool,
    /// Orientation de l'aperçu, pour la famille Pixel.
    pub rot: f64,
    /// Bras commandés par `vie` : angles z et x de chacun. Absent : ils saluent.
    pub bras: Option<[[f64; 2]; 2]>,
}
pub type Anim = Box<dyn FnMut(&mut Modele, &Q) + Send>;

/// La recette avec ses couleurs après la finition.
#[derive(Clone, Copy)]
pub struct R {
    pub rec: Recette,
    pub c1: C,
    pub c2: C,
    pub c3: C,
}
impl Deref for R {
    type Target = Recette;
    fn deref(&self) -> &Recette {
        &self.rec
    }
}
impl R {
    pub fn new(rec: Recette) -> Self {
        let f = |c: protocole::Couleur| finition(rec.fin, C(c.rvb()));
        Self { rec, c1: f(rec.c1), c2: f(rec.c2), c3: f(rec.c3) }
    }
    /// Seconde couleur du côté droit quand le motif est « Moitié ».
    pub fn cote(&self, s: f64) -> C {
        if self.motif == Motif::Moitie && s > 0. { self.c2 } else { self.c1 }
    }
    pub fn habille(&self) -> bool {
        matches!(self.tenue, Tenue::Raye | Tenue::Combi)
    }
}
/// `FIN`
pub fn finition(f: Finition, c: C) -> C {
    match f {
        Finition::Normal => c,
        Finition::Givre => mix(mix(c, C(0xbfeaff), 0.58), BLANC, 0.18),
        Finition::Or => mix(C(0xe09a12), C(0xfff3b0), (c.clarte() * 1.2 - 0.2).clamp(0., 1.)),
        Finition::Holo => mix(c, C(0xf2ecff), 0.42),
        Finition::Cosmos if c.clarte() > 0.85 => C(0xb9a8ff),
        Finition::Cosmos => mix(c, C(0x1b1050), 0.62),
    }
}

// ================= Tête : superellipsoïde, donc on sait où coller chaque pièce =================

#[derive(Clone)]
pub struct Tete {
    pub rx: f64,
    pub ry: f64,
    pub rz: f64,
    n: f64,
    tp: f64,
    /// Bosses posées sur le visage : x, y, z, puis demi-axes.
    pub bosses: Vec<[f64; 6]>,
}
impl Tete {
    pub fn new(forme: protocole::FormeTete, k: f64) -> Self {
        use protocole::FormeTete as F;
        let (a, b, c, n, tp) = match forme {
            F::Large => (0.80, 0.63, 0.64, 2.5, 0.),
            F::Haute => (0.62, 0.76, 0.58, 2.5, 0.),
            F::Carree => (0.72, 0.64, 0.60, 4.4, 0.),
            F::Poire => (0.76, 0.68, 0.64, 2.4, 0.2),
        };
        Self { rx: a * k, ry: b * k, rz: c * k, n, tp, bosses: Vec::new() }
    }
    fn pw(&self, v: f64) -> f64 {
        v.abs().powf(self.n)
    }
    pub fn at(&self, [dx, dy, dz]: P3, e: f64) -> P3 {
        let q = (self.pw(dx) + self.pw(dy) + self.pw(dz)).powf(-1. / self.n);
        let y = dy * q;
        [
            dx * q * self.rx * e * (1. - self.tp * y),
            y * self.ry * e,
            dz * q * self.rz * e * (1. - 0.4 * self.tp * y),
        ]
    }
    pub fn z(&self, x: f64, y: f64) -> f64 {
        let yy = (y / self.ry).clamp(-0.97, 0.97);
        let q = (self.pw(x / (self.rx * (1. - self.tp * yy))) + self.pw(yy)).min(0.97);
        let mut v = self.rz * (1. - 0.4 * self.tp * yy) * (1. - q).powf(1. / self.n);
        for [bx, by, bz, ax, ay, az] in &self.bosses {
            let d = ((x - bx) / ax).powi(2) + ((y - by) / ay).powi(2);
            if d < 1. {
                v = v.max(bz + az * (1. - d).sqrt());
            }
        }
        v
    }
    pub fn norm(&self, x: f64, y: f64) -> DVec3 {
        let e = 0.02;
        let dx = (self.z(x + e, y) - self.z(x - e, y)) / (2. * e);
        let dy = (self.z(x, y + e) - self.z(x, y - e)) / (2. * e);
        DVec3::new(-dx, -dy, 1.).normalize()
    }
    pub fn geo(&self) -> Geometrie {
        self.part(1., [0., PI], [0., TAU], 64, 44)
    }
    /// `geo(e, th0, th1, ph0, ph1, sx, sy)`
    pub fn part(&self, e: f64, th: [f64; 2], ph: [f64; 2], sx: usize, sy: usize) -> Geometrie {
        let mut g = geo::sphere(1., sx, sy, ph[0], ph[1], th[0], th[1]);
        let sg = |v: f64, r: f64| signe(v) * v.abs().powf(self.n - 1.) / r;
        for i in 0..g.positions.len() {
            let d = g.p(i);
            let k = (self.pw(d.x) + self.pw(d.y) + self.pw(d.z)).powf(-1. / self.n);
            let n = DVec3::new(sg(d.x * k, self.rx), sg(d.y * k, self.ry), sg(d.z * k, self.rz));
            g.pose(i, self.at(d.into(), e).into());
            g.normales[i] = n.normalize_or_zero().as_vec3().to_array();
        }
        g
    }
    pub fn ring(&self, y: f64, e: f64, m: usize) -> Vec<P3> {
        let yy = y / self.ry;
        let w = (1. - self.pw(yy)).max(0.02).powf(1. / self.n);
        (0..m)
            .map(|i| {
                let (s, c) = (i as f64 / m as f64 * TAU).sin_cos();
                let k = (self.pw(s) + self.pw(c)).powf(-1. / self.n);
                [s * k * w * self.rx * e * (1. - self.tp * yy), y, c * k * w * self.rz * e]
            })
            .collect()
    }
    pub fn w_at(&self, y: f64) -> f64 {
        let v = (1. - self.pw(y / self.ry)).max(0.02).powf(1. / self.n);
        v * self.rx * (1. - self.tp * y / self.ry)
    }
}

// ================= Dessins (toile 256) =================

const ENCRE: C = C(0x1f0f26);
struct Oeil {
    encre: C,
    iris: C,
    paupiere: C,
}
fn rond(g: &mut Toile, x: f64, y: f64, a: f64, b: f64, c: impl Into<Encre>) {
    g.fond(c);
    g.commence();
    g.ellipse(x, y, a, b, 0., 0., 7.);
    g.remplit();
}
fn dessine_oeil(g: &mut Toile, ty: Yeux, s: f64, ferme: bool, o: &Oeil) {
    let k = o.encre;
    g.garde();
    g.deplace(128., 128.);
    g.rond();
    g.encre(k);
    g.fond(k);
    if ferme && ty != Yeux::Contents {
        g.epais(20.);
        g.commence();
        g.va(-70., 4.);
        g.quad(0., 44., 70., 4.);
        g.trace();
        g.rend();
        return;
    }
    let eclat = |g: &mut Toile, k: f64| {
        rond(g, -26., -34., 24. * k, 28. * k, BLANC);
        rond(g, 26., 34., 11. * k, 12. * k, BLANC);
    };
    match ty {
        Yeux::Contents => {
            g.epais(26.);
            g.commence();
            g.va(-72., 34.);
            g.quad(0., -86., 72., 34.);
            g.trace();
        }
        Yeux::Perles => {
            rond(g, 0., 0., 74., 88., k);
            eclat(g, 1.);
        }
        Yeux::Cils => {
            g.epais(15.);
            for (a, l) in [(-0.45, 46.), (-0.05, 50.), (0.35, 44.)] {
                let (sn, c) = (-PI / 2. + s * (0.75 + a)).sin_cos();
                g.commence();
                g.va(c * 60., 12. + sn * 74.);
                g.ligne(c * (62. + l), 12. + sn * (74. + l));
                g.trace();
            }
            rond(g, 0., 14., 66., 78., k);
            g.deplace(0., 12.);
            eclat(g, 0.9);
        }
        Yeux::Iris => {
            rond(g, 0., 0., 84., 98., k);
            let d = Encre::Droite(
                [0., -70., 0., 90.],
                vec![
                    (0., dark(o.iris, 0.62).into()),
                    (0.5, o.iris.into()),
                    (1., light(o.iris, 0.6).into()),
                ],
            );
            rond(g, 0., 8., 68., 80., d);
            rond(g, 0., -4., 30., 38., k);
            rond(g, -28., -42., 28., 32., BLANC);
            rond(g, 30., 38., 15., 16., BLANC);
            rond(g, -20., 52., 8., 8., (0xffffff, 0.85));
        }
        Yeux::Boutons => {
            rond(g, 0., 8., 90., 90., dark(o.iris, 0.45));
            rond(g, 0., 0., 90., 90., o.iris);
            rond(g, 0., 0., 66., 66., dark(o.iris, 0.16));
            rond(g, 0., 3., 62., 62., o.iris);
            for x in [-22., 22.] {
                for y in [-22., 22.] {
                    rond(g, x, y, 11., 11., k);
                }
            }
            g.encre(0xfff6e6);
            g.epais(11.);
            g.commence();
            g.va(-22., -22.);
            g.ligne(22., 22.);
            g.va(22., -22.);
            g.ligne(-22., 22.);
            g.trace();
        }
        Yeux::Etoiles => {
            rond(g, 0., 0., 84., 92., k);
            g.fond(0xffd84a);
            g.commence();
            etoile(g, 5, 0., 4., 66., 30.);
            g.ferme();
            g.remplit();
            g.epais(12.);
            g.encre(0xffd84a);
            g.trace();
            rond(g, -20., -22., 11., 13., BLANC);
        }
        Yeux::Ronds | Yeux::Blases | Yeux::Fous | Yeux::Cyclope => {
            let (c, f) = (ty == Yeux::Cyclope, ty == Yeux::Fous);
            let px = if f {
                s * 26.
            } else if c {
                0.
            } else {
                -s * 14.
            };
            let py = if f { s * 24. } else { 10. };
            rond(g, 0., 0., 86., 98., k);
            rond(g, 0., 0., 73., 85., C(0xfffdf8));
            g.garde();
            g.commence();
            g.ellipse(0., 0., 73., 85., 0., 0., 7.);
            g.decoupe();
            if f {
                rond(g, px, py, 24., 27., k);
            } else {
                if c {
                    rond(g, px, py, 58., 64., o.iris);
                    rond(g, px, py, 34., 40., k);
                } else {
                    rond(g, px, py, 50., 60., k);
                }
                rond(g, px - 17., py - 22., 16., 19., BLANC);
                rond(g, px + 18., py + 24., 7., 8., BLANC);
            }
            if ty == Yeux::Blases {
                g.fond(o.paupiere);
                g.remplit_rect(-100., -120., 200., 122.);
                g.fond(k);
                g.remplit_rect(-100., -4., 200., 15.);
            }
            g.rend();
            if ty == Yeux::Blases {
                g.epais(13.);
                g.commence();
                g.ellipse(0., 0., 80., 91., 0., 0., 7.);
                g.trace();
            }
        }
    }
    g.rend();
}
/// Étoile à `n` branches, pointe en haut, ajoutée au chemin en cours.
pub(crate) fn etoile(g: &mut Toile, n: usize, x: f64, y: f64, grand: f64, petit: f64) {
    for i in 0..n * 2 {
        let (s, c) = (-PI / 2. + i as f64 * PI / n as f64).sin_cos();
        let q = if i % 2 == 1 { petit } else { grand };
        g.ligne(x + c * q, y + s * q);
    }
}
fn sourire(g: &mut Toile) {
    g.commence();
    g.va(-62., 0.);
    g.quad(0., 56., 62., 0.);
}
fn dessine_bouche(g: &mut Toile, ty: Bouche, tk: f64, encre: C) {
    g.garde();
    g.deplace(128., 84.);
    g.rond();
    g.encre(encre);
    g.epais(13.);
    let ouvert = tk.max(if ty == Bouche::Grand { 0.42 } else { 0. });
    if ouvert < 0.12 {
        g.commence();
        match ty {
            Bouche::Chat => {
                g.va(-54., 0.);
                g.cubique([-52., 40.], [-6., 40.], [0., 2.]);
                g.cubique([6., 40.], [52., 40.], [54., 0.]);
            }
            Bouche::Moue => {
                g.va(-34., 24.);
                g.quad(0., 2., 34., 24.);
            }
            _ => sourire(g),
        }
        match ty {
            Bouche::Langue => {
                let courbe = g.prend();
                g.garde();
                g.fond(0xff6d8d);
                g.epais(9.);
                g.va(-4., 26.);
                g.ligne(-4., 54.);
                g.cubique([-4., 86.], [48., 82.], [46., 50.]);
                g.ligne(44., 13.);
                g.quad(20., 28., -4., 26.);
                g.remplit();
                g.trace();
                g.rend();
                g.reprend(&courbe);
            }
            Bouche::Lapin => {
                g.garde();
                g.fond(BLANC);
                g.epais(7.);
                g.commence();
                g.rect_rond(-21., 22., 20., 28., 5.);
                g.rect_rond(1., 22., 20., 28., 5.);
                g.remplit();
                g.trace();
                g.rend();
                sourire(g);
            }
            Bouche::Crocs => {
                g.garde();
                g.fond(BLANC);
                g.epais(7.);
                for s in [-1., 1.] {
                    g.commence();
                    g.va(s * 46., 12.);
                    g.ligne(s * 34., 44.);
                    g.ligne(s * 20., 24.);
                    g.ferme();
                    g.remplit();
                    g.trace();
                }
                g.rend();
                sourire(g);
            }
            _ => {}
        }
        g.trace();
    } else {
        let h = 30. + ouvert * 105.;
        let w = if matches!(ty, Bouche::Chat | Bouche::Moue) { 48. } else { 70. };
        g.commence();
        g.va(-w, -4.);
        g.quad(0., 14., w, -4.);
        g.cubique([w + 4., h * 0.8], [w * 0.5, h], [0., h]);
        g.cubique([-w * 0.5, h], [-w - 4., h * 0.8], [-w, -4.]);
        g.ferme();
        g.fond(0x6b1234);
        g.remplit();
        g.garde();
        g.decoupe();
        let contour = g.prend();
        rond(g, 0., h, w * 0.62, h * 0.42, C(0xff6d8d));
        g.fond(BLANC);
        match ty {
            Bouche::Grand => g.remplit_rect(-90., -20., 180., 40.),
            Bouche::Lapin => {
                g.commence();
                g.rect_rond(-22., 0., 21., 30., 5.);
                g.rect_rond(1., 0., 21., 30., 5.);
                g.remplit();
            }
            Bouche::Crocs => {
                for s in [-1., 1.] {
                    g.commence();
                    g.va(s * 60., -6.);
                    g.ligne(s * 44., 36.);
                    g.ligne(s * 24., 0.);
                    g.remplit();
                }
            }
            _ => {}
        }
        g.rend();
        g.reprend(&contour);
        g.trace();
    }
    g.rend();
}
fn dessine_sourcil(g: &mut Toile, ty: Sourcils, s: f64, encre: C) {
    g.garde();
    g.deplace(128., 128.);
    g.echelle(s, 1.);
    g.rond();
    g.encre(encre);
    g.epais(if ty == Sourcils::Epais { 46. } else { 26. });
    g.commence();
    match ty {
        Sourcils::Faches => {
            g.va(-66., 26.);
            g.quad(10., 10., 66., -24.);
        }
        Sourcils::Inquiets => {
            g.va(-66., -24.);
            g.quad(0., -10., 66., 26.);
        }
        _ => {
            g.va(-60., 14.);
            g.quad(0., -30., 60., 14.);
        }
    }
    g.trace();
    g.rend();
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Partie {
    Tete,
    Corps,
}
/// Peau : couleur et motif, dépliés autour de la tête ou du corps (avant en x = 256).
pub fn peau(r: &R, partie: Partie, dessus: Option<Encre>) -> Toile {
    let (w, h) = (1024., 512.);
    let mut toile = Toile::new(1024, 512);
    let g = &mut toile;
    let b = r.c2;
    let mut rd = Rng::new(7);
    g.fond(r.c1);
    g.remplit_rect(0., 0., w, h);
    g.fond(b);
    match r.motif {
        Motif::Uni => {}
        Motif::Clair => {
            g.commence();
            if partie == Partie::Tete {
                g.ellipse(256., 402., 150., 122., 0., 0., 7.);
            } else {
                g.ellipse(256., 290., 96., 150., 0., 0., 7.);
            }
            g.remplit();
        }
        Motif::Moitie => g.remplit_rect(256., 0., 512., h),
        Motif::Taches => {
            for [x, y, q] in [
                [150., 170., 62.],
                [395., 330., 40.],
                [330., 90., 46.],
                [560., 260., 70.],
                [760., 170., 60.],
                [900., 330., 66.],
                [690., 390., 44.],
                [40., 330., 48.],
            ] {
                g.commence();
                for i in 0..9 {
                    let (s, c) = (f64::from(i) / 9. * TAU).sin_cos();
                    let k = q * (0.8 + rd.tire() * 0.4);
                    g.ligne(x + c * k, y + s * k * 0.8);
                }
                g.ferme();
                g.garde();
                g.rond();
                g.epais(q * 0.5);
                g.encre(b);
                g.remplit();
                g.trace();
                g.rend();
            }
        }
        Motif::Tigre => {
            for [x, w, h] in [[256., 22., 150.], [196., 18., 118.], [316., 18., 118.]] {
                let y = 20.;
                g.commence();
                g.va(x - w, y);
                g.quad(x, y + h * 0.4, x, y + h);
                g.quad(x + w * 0.2, y + h * 0.4, x + w, y);
                g.remplit();
            }
            for i in 0..4 {
                let i = f64::from(i);
                for s in [-1., 1.] {
                    let (y, x) = (190. + i * 62., 256. + s * 232.);
                    g.commence();
                    g.va(x + s * 70., y - 16.);
                    g.quad(x, y - 6., x - s * (74. - i * 8.), y + 6.);
                    g.quad(x, y + 14., x + s * 70., y + 18.);
                    g.remplit();
                }
            }
        }
    }
    if partie == Partie::Corps {
        match r.tenue {
            Tenue::Raye => {
                for i in 0..7 {
                    g.fond(if i % 2 == 1 { C(0xfff8ea) } else { r.c3 });
                    g.remplit_rect(0., 96. + f64::from(i) * 46., w, 47.);
                }
            }
            Tenue::Combi => {
                for (c, r) in [
                    (r.c3, [0., 0., w, h]),
                    (BLANC, [0., 118., w, 26.]),
                    (dark(r.c3, 0.5), [0., 330., w, 40.]),
                    (C(0xffd34d), [232., 324., 48., 52.]),
                ] {
                    g.fond(c);
                    g.remplit_rect(r[0], r[1], r[2], r[3]);
                }
                rond(g, 256., 238., 40., 56., BLANC);
                g.garde();
                g.deplace(256., 244.);
                g.echelle(0.75, 1.);
                sept(g);
                g.rend();
            }
            _ => {}
        }
    }
    if let Some(m) = dessus {
        g.garde();
        g.multiplie();
        g.fond(m);
        g.remplit_rect(0., 0., w, h);
        g.rend();
    }
    toile
}
/// Le « 7 » du maillot, en graisse 900, 78 pixels, centré sur l'origine.
fn sept(g: &mut Toile) {
    let k = 78. / 2048.;
    let p = |x: f64, y: f64| [(x - 569.5) * k, (710. - y) * k];
    let quad = |g: &mut Toile, c: [f64; 2], b: [f64; 2]| {
        let (c, b) = (p(c[0], c[1]), p(b[0], b[1]));
        g.quad(c[0], c[1], b[0], b[1]);
    };
    g.fond(0x1f0f26);
    g.commence();
    for v in [[726., 1185.], [87., 1185.], [87., 1446.], [1048., 1446.], [1048., 1242.]] {
        let v = p(v[0], v[1]);
        g.ligne(v[0], v[1]);
    }
    quad(g, [929., 1125.], [806., 906.]);
    quad(g, [683., 687.], [618.5, 440.5]);
    quad(g, [554., 194.], [555., 0.]);
    let v = p(284., 0.);
    g.ligne(v[0], v[1]);
    quad(g, [291., 304.], [409.5, 620.]);
    quad(g, [528., 936.], [726., 1185.]);
    g.ferme();
    g.remplit();
}

/// Tricot (`knit`), en couleur puis en relief : une seule image pour toute l'application.
fn tricot() -> &'static (Texture, Texture, Arc<tiny_skia::Pixmap>) {
    static T: OnceLock<(Texture, Texture, Arc<tiny_skia::Pixmap>)> = OnceLock::new();
    T.get_or_init(|| {
        let mut g = Toile::new(32, 32);
        g.fond(0xc4bcc4);
        g.remplit_rect(0., 0., 32., 32.);
        for oy in [-32., 0., 32.] {
            for s in [-1., 1.] {
                g.garde();
                g.deplace(16. + s * 7.6, 16. + oy);
                g.tourne(s * -0.5);
                let d = Encre::Ronde(
                    [-1., -2., 1., 0., 0., 17.],
                    vec![(0., BLANC.into()), (0.65, C(0xf6f2f6).into()), (1., C(0xcfc6cf).into())],
                );
                rond(&mut g, 0., 0., 7.4, 18., d);
                g.rend();
            }
        }
        let (a, b) = (g.texture(true, true, Filtre::Lisse), g.texture(false, true, Filtre::Lisse));
        (a, b, g.motif())
    })
}
/// Ciel étoilé de la finition cosmique (`stars`).
fn ciel() -> &'static Texture {
    static T: OnceLock<Texture> = OnceLock::new();
    T.get_or_init(|| {
        let mut g = Toile::new(256, 256);
        let mut r = Rng::new(3);
        g.fond(0);
        g.remplit_rect(0., 0., 256., 256.);
        for i in 0..9 {
            let [a, b, c, d] = [0; 4].map(|_| r.tire() * 256.);
            let t = [Teinte(C(0xff50be), 0.22), Teinte(C(0x4682ff), 0.25)][i % 2];
            // Vers « transparent noir » : le dégradé du canvas passe aussi par des couleurs sombres.
            g.fond(Encre::Ronde([a, b, 0., c, d, 90.], vec![(0., t), (1., Teinte(C(0), 0.))]));
            g.remplit_rect(0., 0., 256., 256.);
        }
        for _ in 0..70 {
            g.fond(if r.tire() > 0.5 { BLANC } else { C(0xbfe0ff) });
            let (x, y) = (r.tire() * 256., r.tire() * 256.);
            let q = 0.5 + r.tire() * r.tire() * 2.6;
            g.commence();
            g.arc(x, y, q, 0., 7.);
            g.remplit();
        }
        g.texture(true, true, Filtre::Lisse)
    })
}
/// Peluche des doudous : 2600 poils clairs et sombres.
fn peluche() -> &'static Texture {
    static T: OnceLock<Texture> = OnceLock::new();
    T.get_or_init(|| {
        let mut g = Toile::new(128, 128);
        let mut r = Rng::new(4);
        g.fond(0x888888);
        g.remplit_rect(0., 0., 128., 128.);
        for _ in 0..2600 {
            g.fond(if r.tire() > 0.5 { (0xffffff, 0.4) } else { (0, 0.35) });
            let (x, y) = (r.tire() * 128., r.tire() * 128.);
            g.remplit_rect(x, y, 1.6, 2.6);
        }
        g.texture(false, true, Filtre::Lisse)
    })
}
/// Grain du papier.
fn papier() -> &'static Texture {
    static T: OnceLock<Texture> = OnceLock::new();
    T.get_or_init(|| {
        let mut g = Toile::new(256, 256);
        let mut r = Rng::new(2);
        g.fond(0xf4f4f4);
        g.remplit_rect(0., 0., 256., 256.);
        for _ in 0..2600 {
            g.encre(if r.tire() > 0.5 { (0xffffff, 0.5) } else { (0x786e6e, 0.14) });
            let (x, y, a) = (r.tire() * 256., r.tire() * 256., r.tire() * 6.);
            g.commence();
            g.va(x, y);
            g.ligne(x + a.cos() * 8., y + a.sin() * 8.);
            g.trace();
        }
        // La même image sert de couleur et de relief dans la référence.
        g.texture(true, true, Filtre::Lisse)
    })
}

// ================= Visage redessiné seulement quand il change =================

type Peintre = Box<dyn Fn(&mut Toile, bool, f64) + Send>;
pub struct Visage {
    pub tex: Tex,
    toile: Toile,
    vu: (bool, i32),
    peint: Peintre,
}
impl Visage {
    pub fn maj(&mut self, m: &mut Modele, blink: bool, talk: f64) {
        let q = (talk * 6.).round() as i32;
        if self.vu == (blink, q) {
            return;
        }
        self.vu = (blink, q);
        self.toile.vide();
        (self.peint)(&mut self.toile, blink, f64::from(q) / 6.);
        let t = &mut m.textures[self.tex];
        t.pixels = Arc::new(self.toile.pixels());
        t.version += 1;
    }
}

// ================= Kit : la matière et les pièces d'une famille =================

#[derive(Clone, Copy, Default)]
pub struct Pose {
    pub p: P3,
    pub r: P3,
    pub s: Option<P3>,
    pub plat: bool,
    pub sans_coque: bool,
    /// Nombre de brins, pour la laine.
    pub brins: usize,
}
pub fn en(x: f64, y: f64, z: f64) -> Pose {
    Pose { p: [x, y, z], ..Pose::default() }
}
impl From<P3> for Pose {
    fn from(p: P3) -> Self {
        Pose { p, ..Pose::default() }
    }
}
impl Pose {
    pub fn r(self, x: f64, y: f64, z: f64) -> Self {
        Self { r: [x, y, z], ..self }
    }
    pub fn s(self, x: f64, y: f64, z: f64) -> Self {
        Self { s: Some([x, y, z]), ..self }
    }
    pub fn plat(self) -> Self {
        Self { plat: true, ..self }
    }
    pub fn sans_coque(self) -> Self {
        Self { sans_coque: true, ..self }
    }
    pub fn brins(self, brins: usize) -> Self {
        Self { brins, ..self }
    }
}
impl Materiau {
    pub fn double(self) -> Self {
        Self { cote: Cote::Double, ..self }
    }
}

pub struct Decalque {
    pub off: Option<f64>,
    pub lift: f64,
    pub dome: f64,
    pub brillant: bool,
    pub ordre: i32,
}
impl Decalque {
    fn ordre(ordre: i32) -> Self {
        Self { off: None, lift: 0., dome: 0., brillant: false, ordre }
    }
}

pub struct Kit {
    pub m: Modele,
    pub r: R,
    pub dessin: bool,
    pub low: bool,
    pub coque: Option<Materiau>,
    pub encre: C,
    pub dome: f64,
    pub off: Option<f64>,
    pub fat: f64,
    /// Têtes pliées : les triangles sur lesquels coller le visage.
    pub plis: Option<Vec<[DVec3; 3]>>,
    pub ups: Vec<Anim>,
    /// Le nœud « tete », donné par `traits`.
    pub tete: Noeud,
    /// Les bras, une fois posés.
    pub bras: Vec<Noeud>,
    brins: Rng,
    mats: HashMap<u64, Vec<Mat>>,
}

impl Kit {
    pub fn new(r: R) -> Self {
        Self {
            m: Modele::new(),
            r,
            dessin: false,
            low: false,
            coque: None,
            encre: ENCRE,
            dome: 0.045,
            off: None,
            fat: 1.,
            plis: None,
            ups: Vec::new(),
            tete: RACINE,
            bras: Vec::new(),
            brins: Rng::new(8),
            mats: HashMap::new(),
        }
    }

    // ---- matières ----

    /// Partage les matières identiques : le rendu y gagne des regroupements.
    pub fn range(&mut self, m: Materiau) -> Mat {
        let cle = u64::from(m.couleur[0].to_bits())
            ^ u64::from(m.couleur[1].to_bits()) << 16
            ^ u64::from(m.couleur[2].to_bits()) << 32;
        let v = self.mats.entry(cle).or_default();
        if let Some(i) = v.iter().find(|i| self.m.mats[**i] == m) {
            return *i;
        }
        let i = self.m.mat(m);
        v.push(i);
        i
    }
    fn matiere(&mut self, c: C, rep: Option<[f32; 2]>, pose_peau: bool) -> Materiau {
        let b = Materiau::default();
        let lustre = |k: f64| if pose_peau { light(self.r.c1, 0.4) } else { light(c, k) };
        match self.r.style {
            Famille::Laine => {
                let rep = rep.unwrap_or([30., 18.]);
                let (couleur, relief, _) = tricot();
                Materiau {
                    couleur: c.lineaire(),
                    couleur_lustre: lustre(0.45).lineaire(),
                    carte: (!pose_peau)
                        .then(|| Carte { tex: self.m.texture(couleur.clone()), rep }),
                    relief: Some(Carte {
                        tex: self.m.texture(relief.clone()),
                        rep: if pose_peau { [32., 16.] } else { rep },
                    }),
                    force_relief: 1.3,
                    lustre: 1.,
                    rugosite_lustre: 0.45,
                    env: 0.3,
                    ..b
                }
            }
            Famille::Circuit => Materiau {
                rugosite: 0.26,
                vernis: 1.,
                rugosite_vernis: 0.06,
                env: 0.75,
                ..Materiau::phys(c)
            },
            Famille::Poils => Materiau {
                couleur: c.lineaire(),
                rugosite: 0.9,
                lustre: 1.,
                couleur_lustre: light(c, 0.5).lineaire(),
                env: 0.3,
                ..b
            },
            Famille::Doudou => Materiau {
                couleur: c.lineaire(),
                relief: Some(Carte { tex: self.m.texture(peluche().clone()), rep: [7., 5.] }),
                force_relief: 0.9,
                lustre: 1.,
                rugosite_lustre: 0.3,
                couleur_lustre: light(if pose_peau { self.r.c1 } else { c }, 0.55).lineaire(),
                env: 0.25,
                ..b
            },
            Famille::Mare => Materiau {
                rugosite: 0.3,
                vernis: 1.,
                rugosite_vernis: 0.12,
                env: 0.65,
                lustre: 0.4,
                couleur_lustre: light(c, 0.5).lineaire(),
                ..Materiau::phys(c)
            },
            Famille::Bonbon => Materiau {
                rugosite: 0.32,
                vernis: 0.8,
                rugosite_vernis: 0.18,
                lustre: 0.5,
                couleur_lustre: light(c, 0.5).lineaire(),
                env: 0.6,
                ..Materiau::phys(c)
            },
            Famille::Farceur => Materiau { genre: Genre::Dessin, couleur: c.lineaire(), ..b },
            Famille::Mouton => Materiau {
                couleur: c.lineaire(),
                rugosite: 0.85,
                lustre: 1.,
                rugosite_lustre: 0.4,
                couleur_lustre: light(c, 0.55).lineaire(),
                env: 0.35,
                ..b
            },
            Famille::Esprit => Materiau {
                rugosite: 0.28,
                vernis: 0.7,
                env: 0.5,
                lueur: Some(
                    if pose_peau { light(self.r.c1, 0.25) } else { light(c, 0.2) }.lineaire(),
                ),
                ..Materiau::phys(c)
            },
            Famille::Papier | Famille::Pixel => {
                let carte = Some(Carte { tex: self.m.texture(papier().clone()), rep: [1.6, 1.6] });
                Materiau {
                    couleur: c.lineaire(),
                    carte,
                    relief: carte,
                    force_relief: 0.5,
                    rugosite: 0.95,
                    facettes: true,
                    cote: Cote::Double,
                    env: 0.3,
                    ..b
                }
            }
        }
    }
    /// `finish` : la finition choisie par la personne.
    pub fn finit(&mut self, mut m: Materiau) -> Materiau {
        let physique = m.genre == Genre::Physique;
        match self.r.fin {
            Finition::Normal => {}
            Finition::Givre => {
                if physique {
                    m.rugosite = 0.16;
                    m.vernis = 1.;
                    m.rugosite_vernis = 0.1;
                    m.env = 1.1;
                    m.lustre = 0.;
                }
                m.emission = C(0x7fd0ff).lineaire();
                m.force_emission = 0.1;
            }
            Finition::Or if physique => {
                m.rugosite = 0.26;
                m.metal = 0.55;
                m.vernis = 0.8;
                m.env = 1.5;
                m.lustre = 0.;
            }
            Finition::Holo if physique => {
                m.rugosite = 0.16;
                m.metal = 0.35;
                m.irisation = 1.;
                m.ior_irisation = 1.9;
                m.epaisseur_irisation = [180., 620.];
                m.vernis = 1.;
                m.env = 1.35;
                m.lustre = 0.;
            }
            Finition::Or | Finition::Holo => {}
            Finition::Cosmos => {
                m.emission = [1.; 3];
                m.force_emission = 1.;
                m.carte_emission =
                    Some(Carte { tex: self.m.texture(ciel().clone()), rep: [2.4, 1.6] });
            }
        }
        m
    }
    /// `K.M(couleur, { rep })`
    pub fn mr(&mut self, c: C, rep: [f32; 2]) -> Materiau {
        let m = self.matiere(c, Some(rep), false);
        self.finit(m)
    }
    pub fn mt(&mut self, c: C) -> Materiau {
        let m = self.matiere(c, None, false);
        self.finit(m)
    }
    /// `K.skin`
    pub fn peau(&mut self, r: &R, partie: Partie) -> Materiau {
        let dessus = (r.style == Famille::Laine).then(|| Encre::Motif(tricot().2.clone()));
        let t = peau(r, partie, dessus).texture(true, false, Filtre::Lisse);
        let tex = self.m.texture(t);
        let m = self.matiere(BLANC, None, true);
        self.finit(Materiau { carte: Some(Carte { tex, rep: [1., 1.] }), ..m })
    }
    /// Papier et dessin animé n'ont ni brillant ni métal : leur matière ordinaire, sans finition.
    pub fn brillant(&mut self, c: C) -> Materiau {
        if self.low || self.dessin {
            return self.matiere(c, None, false);
        }
        Materiau { rugosite: 0.16, vernis: 1., ..Materiau::phys(c) }
    }
    pub fn metal(&mut self, c: C) -> Materiau {
        if self.low || self.dessin {
            return self.matiere(c, None, false);
        }
        Materiau { rugosite: 0.24, metal: 0.75, env: 1.5, ..Materiau::phys(c) }
    }
    fn decal(&self, tex: Tex, brillant: bool) -> Materiau {
        let b = Materiau {
            carte: Some(Carte { tex, rep: [1., 1.] }),
            transparent: true,
            ecrit_profondeur: false,
            ..Materiau::default()
        };
        if self.dessin {
            Materiau { genre: Genre::Basique, ..b }
        } else if self.low {
            Materiau { env: 0.2, ..b }
        } else if brillant {
            Materiau {
                rugosite: 0.14,
                vernis: 1.,
                rugosite_vernis: 0.05,
                env: 0.8,
                alpha_test: 0.02,
                ..b
            }
        } else {
            Materiau { rugosite: 0.75, env: 0.3, ..b }
        }
    }

    // ---- formes lisses ou taillées, selon la famille ----

    pub fn ball(&self, r: f64) -> Geometrie {
        if self.low { geo::icosaedre(r, 1) } else { geo::ball(r, 32, 22) }
    }
    pub fn cyl(&self, a: f64, b: f64, h: f64) -> Geometrie {
        geo::cyl(a, b, h, if self.low { 7 } else { 36 })
    }
    pub fn cone(&self, r: f64, h: f64) -> Geometrie {
        if self.low {
            return geo::cone(r, h, 4);
        }
        let k = r * 0.28;
        let p = [
            [0., -h / 2.],
            [r * 0.82, -h / 2.],
            [r * 0.97, -h / 2. + k * 0.35],
            [r * 0.93, -h / 2. + k * 1.1],
            [r * 0.2, h / 2. - k * 0.9],
            [r * 0.1, h / 2. - k * 0.35],
            [0.0001, h / 2. - k * 0.2],
        ];
        geo::tour(&p.map(Into::into), 32)
    }
    pub fn tor(&self, grand: f64, petit: f64) -> Geometrie {
        if self.low { geo::tore(grand, petit, 4, 9) } else { geo::tore(grand, petit, 14, 48) }
    }
    pub fn tube(&self, p: &[P3], r: f64) -> Geometrie {
        if self.low {
            geo::Courbe::new(p, false).tube(6, r, 4)
        } else {
            geo::tube(p, r, (p.len() * 5).max(12), false)
        }
    }
    pub fn boucle(&self, p: &[P3], r: f64) -> Geometrie {
        if self.low {
            geo::Courbe::new(p, true).tube(10, r, 4)
        } else {
            geo::tube(p, r, (p.len() * 3).max(60), true)
        }
    }

    // ---- pose ----

    pub fn groupe(&mut self, par: Noeud, x: f64, y: f64, z: f64) -> Noeud {
        self.m.groupe(par, [x, y, z])
    }
    pub fn lignes(&mut self, par: Noeud, g: Geometrie, c: C, opacite: f32) -> Noeud {
        let mat = self.range(Materiau { opacite, transparent: true, ..Materiau::basique(c) });
        let geo = self.m.geo(g);
        self.m.ajoute(par, Objet::Lignes { geo, mat }, [0.; 3])
    }
    /// `put` : l'échelle est cuite dans la géométrie, pour garder des normales justes.
    pub fn put(&mut self, par: Noeud, g: Geometrie, m: Materiau, pose: impl Into<Pose>) -> Noeud {
        let o = pose.into();
        let g = if self.low { g.sans_index() } else { g };
        let g = match o.s {
            Some(s) => g.echelle(s),
            None => g,
        };
        let traits = self.low.then(|| geo::aretes(&g, 14.));
        let fuzz = (o.brins > 0 && self.r.style == Famille::Laine).then(|| self.duvet(&g, o.brins));
        let mat = self.range(m);
        let geo = self.m.geo(g);
        let n = self.m.ajoute(par, Objet::Maille { geo, mat }, o.p);
        let x = self.m.n(n);
        x.rot = Rotation::Xyz(o.r);
        x.porte_ombre = !o.plat;
        x.recoit_ombre = !o.plat;
        if let Some(c) = self.coque.clone()
            && !o.plat
            && !o.sans_coque
        {
            let mat = self.range(c);
            self.m.ajoute(n, Objet::Maille { geo, mat }, [0.; 3]);
        }
        if let Some(t) = traits {
            self.lignes(n, t, BLANC, 0.28);
        }
        if let Some(f) = fuzz {
            let c = light(self.r.c1, 0.5);
            self.lignes(n, f, c, 0.55);
        }
        n
    }
    /// Brins de laine qui dépassent.
    fn duvet(&mut self, g: &Geometrie, nb: usize) -> Geometrie {
        let mut v = Vec::with_capacity(nb * 2);
        let rd = &mut self.brins;
        for _ in 0..nb {
            let j = (rd.tire() * g.positions.len() as f64) as usize;
            let l = 0.015 + rd.tire() * 0.03;
            let mut ecart = || {
                DVec3::new(
                    (rd.tire() - 0.5) * 0.03,
                    (rd.tire() - 0.5) * 0.03,
                    (rd.tire() - 0.5) * 0.03,
                )
            };
            let a = g.p(j) + ecart();
            let b = a + g.normale(j) * l + ecart();
            v.extend([a, b].map(|p| p.as_vec3().to_array()));
        }
        Geometrie::brute(v)
    }
    pub fn anime(&mut self, f: impl FnMut(&mut Modele, &Q) + Send + 'static) {
        self.ups.push(Box::new(f));
    }
    pub fn visage(&mut self, peint: impl Fn(&mut Toile, bool, f64) + Send + 'static) -> Visage {
        let mut toile = Toile::new(256, 256);
        peint(&mut toile, false, 0.);
        let tex = self.m.texture(toile.texture(true, false, Filtre::Lisse));
        Visage { tex, toile, vu: (false, 0), peint: Box::new(peint) }
    }
    fn dessin_fixe(&mut self, peint: impl FnOnce(&mut Toile)) -> Tex {
        let mut toile = Toile::new(256, 256);
        peint(&mut toile);
        self.m.texture(toile.texture(true, false, Filtre::Lisse))
    }
    /// `K.rays` : le point de la tête pliée devant (x, y), et sa normale.
    pub fn rayon(&self, s: &Tete, x: f64, y: f64) -> Option<(DVec3, DVec3)> {
        let plis = self.plis.as_ref()?;
        let mut mieux: Option<(DVec3, DVec3)> = None;
        for [a, b, c] in plis {
            let d = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
            if d == 0. {
                continue;
            }
            let u = ((b.y - c.y) * (x - c.x) + (c.x - b.x) * (y - c.y)) / d;
            let v = ((c.y - a.y) * (x - c.x) + (a.x - c.x) * (y - c.y)) / d;
            let w = 1. - u - v;
            if u < 0. || v < 0. || w < 0. {
                continue;
            }
            let z = u * a.z + v * b.z + w * c.z;
            if z <= 5. && mieux.is_none_or(|m| z > m.0.z) {
                let mut n = (*c - *b).cross(*a - *b).normalize_or_zero();
                if n.z < 0. {
                    n = -n;
                }
                mieux = Some((DVec3::new(x, y, z), n));
            }
        }
        Some(mieux.unwrap_or((DVec3::new(x, y, s.z(x, y) * 0.8), DVec3::Z)))
    }

    /// `decalOn` : une image posée sur la courbure de la tête.
    fn colle(
        &mut self,
        h: Noeud,
        s: &Tete,
        [x, y]: [f64; 2],
        [w, ht]: [f64; 2],
        t: Tex,
        o: Decalque,
    ) -> Noeud {
        let off = o.off.or(self.off).unwrap_or(0.006);
        let (g, pos, rot, mat);
        if let Some((cp, _)) = self.rayon(s, x, y) {
            let q = [[-0.32, -0.3], [0.32, -0.3], [0.32, 0.3], [-0.32, 0.3]]
                .map(|[a, b]| self.rayon(s, x + a * w, y + b * ht).map_or(DVec3::ZERO, |v| v.0));
            let n =
                ((q[1] - q[0]) + (q[2] - q[3])).cross((q[3] - q[0]) + (q[2] - q[1])).normalize();
            let mx = q.iter().fold(0f64, |m, p| m.max((*p - cp).dot(n)));
            g = geo::plan(w, ht, 1, 1);
            pos = cp + n * (mx + 0.012 + o.lift);
            let ax = DVec3::Y.cross(n).normalize();
            rot = Rotation::Quat(DQuat::from_mat3(&DMat3::from_cols(ax, n.cross(ax), n)));
            mat = self.decal(t, false);
        } else {
            let n0 = s.norm(x, y).lerp(DVec3::Z, 0.25).normalize();
            let u = DVec3::Y.cross(n0).normalize();
            let v = n0.cross(u);
            g = geo::plan(w, ht, 16, 16)
                .deforme(|p| {
                    let (a, b) = (p.x, p.y);
                    let (px, py) = (x + u.x * a + v.x * b, y + u.y * a + v.y * b);
                    let n = s.norm(px, py);
                    let q = 1. - (a / w * 2.7).powi(2) - (b / ht * 2.6).powi(2);
                    let d = o.dome * q.max(0.).sqrt() + off;
                    DVec3::new(px + n.x * d, py + n.y * d, s.z(px, py) + n.z * d)
                })
                .normales_lisses();
            pos = DVec3::ZERO;
            rot = Rotation::Xyz([0.; 3]);
            mat = self.decal(t, o.brillant);
        }
        let geo = self.m.geo(g);
        let mat = self.range(mat);
        let n = self.m.ajoute(h, Objet::Maille { geo, mat }, pos.into());
        let x = self.m.n(n);
        x.rot = rot;
        x.ordre = o.ordre;
        n
    }

    /// `fur` : coques de poils.
    pub fn poils(
        &mut self,
        par: Noeud,
        g: Geometrie,
        p: P3,
        tex: Option<Tex>,
        c: C,
        o: Poil,
    ) -> Noeud {
        let geo = self.m.geo(g);
        let mat = self.range(Materiau {
            genre: Genre::Fourrure {
                couches: o.n,
                longueur: o.len,
                densite: o.dens,
                visage: o.face,
            },
            couleur: c.lineaire(),
            carte: tex.map(|tex| Carte { tex, rep: [1., 1.] }),
            cote: Cote::Double,
            brume: false,
            ..Materiau::default()
        });
        let n = self.m.ajoute(par, Objet::Maille { geo, mat }, p);
        self.m.n(n).porte_ombre = true;
        n
    }
}
#[derive(Clone, Copy)]
pub struct Poil {
    pub n: u32,
    pub len: f32,
    pub dens: f32,
    pub face: [f32; 4],
}
impl Default for Poil {
    fn default() -> Self {
        Self { n: 18, len: 0.12, dens: 32., face: [0.; 4] }
    }
}

// ================= Traits du visage, oreilles, chapeau =================

#[derive(Clone, Default)]
pub struct Reglages {
    pub k: f64,
    pub er: Option<f64>,
    pub ex: Option<f64>,
    pub ey: Option<f64>,
    pub ny: Option<f64>,
    pub mk: Option<f64>,
    pub my: Option<f64>,
    pub joue_y: Option<f64>,
    pub chapeau_y: f64,
    pub oreille: Option<f64>,
    pub noeud: Option<P3>,
}

/// `features`
pub fn traits(k: &mut Kit, h: Noeud, s: &mut Tete, o: &Reglages) {
    k.tete = h;
    let r = k.r;
    let fat = k.fat;
    let off = k.off.unwrap_or(0.);
    let ink = k.encre;
    let cyc = r.yeux == Yeux::Cyclope;
    let er = o.er.unwrap_or(0.178) * (1. + f64::from(r.yt) * 0.13) * if cyc { 1.5 } else { 1. };
    let ex = if cyc {
        0.
    } else {
        (er * 0.82).max(o.ex.unwrap_or(s.rx * 0.43) * (1. + f64::from(r.ye) * 0.1))
    };
    let ey = o.ey.unwrap_or(-0.01)
        + f64::from(r.yh) * 0.035
        + if cyc && o.ey.is_none_or(|v| v <= 0.3) { 0.1 } else { 0. };
    let nk = 1. + f64::from(r.nt) * 0.15;
    let ny = o.ny.unwrap_or(-0.19) + f64::from(r.nh) * 0.03;
    let (nm, dk) = (r.nez, C(0x3a1c2e));
    let mut bec = None;

    // ---- nez ----
    let mut pad_off = None;
    let museau_plie = nm == Nez::Museau && k.low;
    match nm {
        Nez::Museau if museau_plie => crate::familles::museau_plie(k, h, s, ny, nk),
        Nez::Museau | Nez::Moustaches => {
            let a = if nm == Nez::Museau { 1. } else { 0.72 };
            let py = ny - 0.085 * nk;
            let bz = s.z(0., py) + off * 0.6 - 0.05;
            let e = [0.27 * nk * a, 0.185 * nk * a, 0.19 * nk * a];
            s.bosses.push([0., py, bz, e[0], e[1], e[2]]);
            let m = k.mr(r.c2, [16., 9.]);
            k.put(h, k.ball(1.), m, en(0., py, bz).s(e[0], e[1], e[2]));
            let z = s.z(0., ny + 0.02);
            let m = k.brillant(dk);
            let p = en(0., ny + 0.02, z + 0.015).s(0.085 * nk, 0.06 * nk, 0.055 * nk);
            k.put(h, k.ball(1.), m, p);
            pad_off = Some(0.008);
            if nm == Nez::Moustaches {
                for c in [-1., 1.] {
                    for j in [-1., 0., 1.] {
                        let y0 = py + j * 0.045;
                        let p = [
                            [c * 0.15, y0, s.z(c * 0.15, y0) + 0.01],
                            [c * 0.36, y0 + j * 0.03 + 0.02, s.z(c * 0.33, y0) + 0.11 + off],
                            [c * 0.56, y0 + j * 0.075, s.z(c * 0.5, y0) + 0.1 + off],
                        ];
                        let m = k.mr(ink, [2., 2.]);
                        k.put(h, k.tube(&p, 0.011), m, [0.; 3]);
                    }
                }
            }
        }
        Nez::Rond => {
            let g = pique(k, h, s, 0., ny, 0.03);
            let m = k.brillant(r.c3);
            k.put(g, k.ball(0.095 * nk), m, [0.; 3]);
        }
        Nez::Truffe => {
            let g = pique(k, h, s, 0., ny, 0.012);
            let m = k.brillant(dk);
            k.put(g, k.ball(1.), m, en(0., 0., 0.).s(0.085 * nk, 0.058 * nk, 0.05 * nk));
        }
        Nez::Groin => {
            let g = pique(k, h, s, 0., ny - 0.02, 0.03);
            let c = if r.motif == Motif::Uni { light(r.c1, 0.28) } else { r.c2 };
            let m = k.mr(c, [10., 3.]);
            let p = en(0., 0., 0.).r(PI / 2., 0., 0.).s(1., 1., 0.78);
            k.put(g, k.cyl(0.16 * nk, 0.175 * nk, 0.13), m, p);
            for c in [-1., 1.] {
                let m = k.brillant(dk);
                let p = en(c * 0.058 * nk, 0., 0.062).s(0.026 * nk, 0.044 * nk, 0.016);
                k.put(g, k.ball(1.), m, p);
            }
        }
        Nez::Bec => {
            let g = pique(k, h, s, 0., ny - 0.03, 0.);
            let m = k.mr(C(0xffa928), [8., 5.]);
            let p = en(0., 0.03, 0.1 * nk).r(PI / 2., 0., 0.).s(1., 1., 0.5);
            k.put(g, k.cone(0.19 * nk, 0.3 * nk), m, p);
            let j = k.groupe(g, 0., -0.02, 0.);
            let m = k.mr(C(0xe98514), [8., 5.]);
            let p = en(0., -0.02, 0.07 * nk).r(PI / 2., 0., 0.).s(1., 1., 0.4);
            k.put(j, k.cone(0.16 * nk, 0.22 * nk), m, p);
            bec = Some(j);
        }
        Nez::Long => {
            let g = pique(k, h, s, 0., ny, 0.);
            let m = k.mr(r.c3, [8., 8.]);
            let p = en(0., 0.02, 0.27 * nk).r(PI / 2. - 0.12, 0., 0.);
            k.put(g, k.cone(0.09 * nk, 0.6 * nk), m, p);
        }
        Nez::Rien => {}
    }

    // ---- masque, joues ----
    if r.extra == Extra::Masque {
        let w = s.rx * 1.75;
        let t = k.dessin_fixe(|g| {
            g.fond(r.c3);
            g.commence();
            g.va(8., 92.);
            g.quad(128., 62., 248., 92.);
            g.quad(250., 176., 190., 178.);
            g.quad(148., 176., 128., 150.);
            g.quad(108., 176., 66., 178.);
            g.quad(6., 176., 8., 92.);
            g.remplit();
        });
        k.colle(h, s, [0., ey], [w, w * 0.82], t, Decalque::ordre(1));
    }
    if r.extra == Extra::Joues {
        let c: Encre = if k.dessin { C(0xff6f8f).into() } else { (0xff5c80, 0.62).into() };
        let t = k.dessin_fixe(|g| rond(g, 128., 128., 100., 66., c));
        // `K.fat` absent et `K.fat` présent diffèrent : seule la boule de poils en a un.
        let gros = fat > 1.;
        for c in [-1., 1.] {
            let x = (s.w_at(ey - er) * 0.8).min(ex + er * 1.12 + if cyc { 0.16 } else { 0. });
            let y = o.joue_y.unwrap_or(ey - er * 1.12);
            let d = Decalque { off: gros.then_some(0.075), ..Decalque::ordre(1) };
            k.colle(h, s, [c * x, y], [if gros { 0.24 } else { 0.2 }, 0.2], t, d);
        }
    }

    // ---- yeux ----
    let cache = r.extra == Extra::Cache;
    let cotes: &[f64] = if cyc { &[0.] } else { &[-1., 1.] };
    for &c in cotes {
        if cache && c == 1. && !cyc {
            continue;
        }
        let ty = r.yeux;
        let oeil = Oeil { encre: ink, iris: r.c3, paupiere: r.cote(c) };
        let mut f = k.visage(move |g, b, _| dessine_oeil(g, ty, c, b, &oeil));
        let d = Decalque { dome: k.dome, brillant: true, ..Decalque::ordre(3) };
        k.colle(h, s, [c * ex, ey], [er * 2.55; 2], f.tex, d);
        k.anime(move |m, q| f.maj(m, q.blink, 0.));
    }
    if r.sourcils != Sourcils::Rien {
        let cotes: &[f64] = if cyc { &[1.] } else { &[-1., 1.] };
        for &c in cotes {
            if cache && c == 1. && !cyc {
                continue;
            }
            let e = if k.dessin { ink } else { dark(r.c1, 0.62) };
            let t = k.dessin_fixe(|g| dessine_sourcil(g, r.sourcils, c, e));
            let p = [c * ex * 1.03, ey + er * 1.32];
            let n = k.colle(h, s, p, [er * 1.9; 2], t, Decalque::ordre(4));
            let y0 = k.m.noeuds[n].pos.y;
            k.anime(move |m, q| m.n(n).pos.y = y0 + q.talk * 0.025);
        }
    }

    // ---- bouche ----
    if nm != Nez::Bec && !museau_plie {
        let ty = r.bouche;
        let mut f = k.visage(move |g, _, tk| dessine_bouche(g, ty, tk, ink));
        let kk = o.mk.unwrap_or(0.46)
            * match nm {
                Nez::Museau => 0.72,
                Nez::Moustaches => 0.74,
                _ => 1.,
            };
        let my = o.my.unwrap_or(
            ny - match nm {
                Nez::Rien => 0.07,
                Nez::Museau | Nez::Moustaches => 0.085 * nk,
                _ => 0.15,
            },
        );
        let d = Decalque { off: pad_off.or(k.off), lift: 0.01, ..Decalque::ordre(2) };
        k.colle(h, s, [0., my - kk * 0.17], [kk; 2], f.tex, d);
        k.anime(move |m, q| f.maj(m, false, q.talk));
    }
    if let Some(j) = bec {
        k.anime(move |m, q| m.n(j).angles()[0] = q.talk * 0.75);
    }

    // ---- moustache, lunettes ----
    if r.extra == Extra::Moustache {
        let y = ny - 0.075;
        let z = s.z(0., y) + off + if nm == Nez::Museau { 0.05 } else { 0.035 };
        for c in [-1., 1.] {
            let p = [
                [c * 0.01, y, z + 0.03],
                [c * 0.12, y - 0.035, z + 0.01],
                [c * 0.22, y, z - 0.03],
                [c * 0.28, y + 0.07, z - 0.07],
            ];
            let m = k.mr(C(0x4a2a24), [6., 2.]);
            k.put(h, k.tube(&p, 0.045), m, [0.; 3]);
        }
    }
    let gz =
        |k: &Kit, x: f64| k.rayon(s, x, ey).map_or_else(|| s.z(x, ey), |v| v.0.z) + off + 0.075;
    if matches!(r.extra, Extra::Rondes | Extra::Soleil) {
        let sun = r.extra == Extra::Soleil;
        let col = if sun { C(0x241430) } else { r.c3 };
        let rr = er * 1.18;
        let zz = if cyc { gz(k, 0.) + 0.03 } else { gz(k, ex * 0.75) + 0.02 };
        for &c in cotes {
            let g = k.groupe(h, c * ex, ey, zz);
            k.m.n(g).rot = Rotation::Xyz([0., c * 0.22, 0.]);
            if sun {
                let (a, b) = if k.low { (8, 6) } else { (40, 28) };
                let v =
                    Tete::new(protocole::FormeTete::Carree, 1.).part(1., [0., PI], [0., TAU], a, b);
                let m = k.brillant(col);
                let p = en(0., 0., 0.01).s(rr * 1.12 / 0.72, rr * 0.86 / 0.64, 0.055 / 0.6);
                k.put(g, v, m, p);
                let m = k.brillant(C(0x8b7bb0));
                let p = en(-rr * 0.3, rr * 0.3, 0.062).r(0., 0., 0.3).sans_coque();
                k.put(g, geo::rbox(rr * 0.8, rr * 0.16, 0.02, 0.008, 1), m, p);
            } else {
                let m = k.metal(col);
                k.put(g, geo::tore(rr, 0.027, 10, if k.low { 8 } else { 40 }), m, [0.; 3]);
            }
            if c != 0. {
                let p = [
                    [c * (ex + rr * 0.98), ey, zz - 0.02],
                    [c * s.w_at(ey) * 1.04 * fat, ey + 0.02, zz * 0.35],
                    [c * s.w_at(ey) * 0.95 * fat, ey + 0.02, 0.],
                ];
                let m = k.metal(col);
                k.put(h, k.tube(&p, 0.02), m, [0.; 3]);
            }
        }
        if !cyc {
            let p = [
                [-ex + rr * 0.95, ey + 0.02, zz + 0.02],
                [0., ey + 0.06, zz + 0.05],
                [ex - rr * 0.95, ey + 0.02, zz + 0.02],
            ];
            let m = k.metal(col);
            k.put(h, k.tube(&p, 0.024), m, [0.; 3]);
        }
    }
    if cache {
        let q = pique(k, h, s, if cyc { 0. } else { ex }, ey, 0.04);
        let m = k.brillant(C(0x241430));
        k.put(q, k.ball(1.), m.clone(), en(0., 0., 0.).s(er * 1.12, er * 1.1, 0.05));
        if k.plis.is_none() && ey < s.ry * 0.6 {
            let e = 1.02 * if fat > 1. { 1.06 } else { 1. };
            let p: Vec<P3> = (0..56)
                .map(|i| {
                    let (sn, c) = (i as f64 / 56. * TAU).sin_cos();
                    let y = ey + 0.03 + sn * s.rx * if c > 0. { 0.3 } else { 0.12 };
                    s.ring((y / s.ry).clamp(-0.8, 0.8) * s.ry, e, 56)[i]
                })
                .collect();
            k.put(h, k.boucle(&p, 0.02), m, [0.; 3]);
        }
    }
    oreilles(k, h, s, o);
    chapeau(k, h, s, o);
}

/// `stick` : un groupe posé sur le visage, tourné comme sa surface.
fn pique(k: &mut Kit, h: Noeud, s: &Tete, x: f64, y: f64, e: f64) -> Noeud {
    let (p, n) = k.rayon(s, x, y).unwrap_or_else(|| (DVec3::new(x, y, s.z(x, y)), s.norm(x, y)));
    let p = p + n * (k.off.unwrap_or(0.) + e);
    let g = k.m.groupe(h, p.into());
    k.m.n(g).rot = Rotation::Quat(geo::aligne(DVec3::Z, n.lerp(DVec3::Z, 0.4).normalize()));
    g
}

fn oreilles(k: &mut Kit, h: Noeud, s: &Tete, o: &Reglages) {
    let r = k.r;
    let fat = k.fat;
    let grand = !matches!(
        r.chapeau,
        Chapeau::Rien
            | Chapeau::Audio
            | Chapeau::Pousse
            | Chapeau::Oeuf
            | Chapeau::Noeud
            | Chapeau::Couronne
            | Chapeau::Fete
    );
    let th = o.oreille.unwrap_or(if grand { 0.98 } else { 0.66 });
    let inn = if k.dessin { light(r.c2, 0.1) } else { mix(r.c2, C(0xff9fb4), 0.35) };
    for c in [-1f64, 1.] {
        let a = if k.plis.is_some() {
            [c * s.w_at(s.ry * th.cos() * 0.7) * 0.8, s.ry * th.cos() * 0.9, -0.04]
        } else {
            s.at([th.sin() * c, th.cos(), -0.12], 0.95)
        };
        let g = k.m.groupe(h, a);
        let mut z0 = -c * th * 0.72;
        k.m.n(g).rot = Rotation::Xyz([0., 0., z0]);
        let col = r.cote(c);
        let mut bouge = Some(g);
        match r.oreilles {
            Oreilles::Rien => bouge = None,
            Oreilles::Pointues => {
                let tour = if k.low { PI / 4. } else { 0. };
                let m = k.mr(col, [12., 8.]);
                let p = en(0., 0.18, 0.).r(0., tour, 0.).s(1., 1., 0.5);
                k.put(g, k.cone(0.23, 0.5), m, p);
                let m = k.mr(inn, [7., 5.]);
                k.put(g, k.cone(0.135, 0.33), m, en(0., 0.13, 0.075).s(1., 1., 0.4));
            }
            Oreilles::Ours => {
                let m = k.mr(col, [14., 9.]);
                k.put(g, k.ball(1.), m, en(0., 0.1, 0.).s(0.2, 0.2, 0.11));
                let m = k.mr(inn, [8., 5.]);
                k.put(g, k.ball(1.), m, en(0., 0.1, 0.07).s(0.12, 0.12, 0.06));
            }
            Oreilles::Tombantes => {
                let e = if fat > 1. { 1.07 } else { 1. };
                let g3 = k.m.groupe(h, s.at([0.98f64.sin() * c, 0.98f64.cos(), -0.02], e));
                k.m.n(g3).rot = Rotation::Xyz([0.05, 0., c * 0.3]);
                for ([rx, ry, rz], z, col, rep, y) in [
                    ([0.19, 0.36, 0.085], 0., col, [14., 12.], -0.24),
                    ([0.115, 0.24, 0.05], 0.055, inn, [8., 8.], -0.28),
                ] {
                    let g = if k.low { geo::ball(1., 6, 6) } else { geo::ball(1., 28, 30) }
                        .deforme(|p| DVec3::new(p.x * (1. - p.y * 0.32), p.y, p.z))
                        .echelle([rx, ry, rz])
                        .normales_lisses();
                    let m = k.mr(col, rep);
                    k.put(g3, g, m, [c * 0.05, y, z]);
                }
                k.m.n(g).visible = false;
                z0 = c * 0.3;
                bouge = Some(g3);
            }
            Oreilles::Lapin => {
                let (par, l) = (g, 0.52);
                for ([rx, ry, rz], z, col, rep) in [
                    ([0.16, l, 0.085], 0., col, [14., 16.]),
                    ([0.16 * 0.58, l * 0.78, 0.05], 0.055, inn, [8., 12.]),
                ] {
                    let (y0, qq, mx) = (0.52f64, 0.13f64, 2.2f64);
                    let g = if k.low { geo::ball(1., 6, 7) } else { geo::ball(1., 32, 44) }
                        .echelle([rx, ry, rz])
                        .translate([0., l * 0.86, z])
                        .deforme(|p| {
                            if p.y <= y0 || c < 0. {
                                return p;
                            }
                            let f = mx.min((p.y - y0) / qq);
                            let reste = (p.y - y0 - mx * qq).max(0.);
                            let w = p.x * c;
                            DVec3::new(
                                c * (qq + (w - qq) * f.cos() + reste * f.sin()),
                                y0 + (qq - w) * f.sin() + reste * f.cos(),
                                p.z,
                            )
                        })
                        .normales_lisses();
                    let m = k.mr(col, rep);
                    k.put(par, g, m, [0.; 3]);
                }
            }
            Oreilles::Cornes => {
                for i in 0..5 {
                    let f = f64::from(i);
                    let col = if i % 2 == 1 { r.c3 } else { C(0xfff3dc) };
                    let m = k.mr(col, [8., 2.]);
                    let p = en(c * f * f * 0.012, 0.06 + f * 0.1, 0.).r(0., 0., -c * f * 0.09);
                    k.put(g, k.cyl(0.115 - f * 0.021, 0.135 - f * 0.021, 0.11), m, p);
                }
                let m = k.mt(r.c3);
                k.put(g, k.ball(0.032), m, [c * 0.2, 0.55, 0.]);
            }
            Oreilles::Belier => {
                let g2 = k.m.groupe(h, s.at([1.12f64.sin() * c, 1.12f64.cos(), 0.1], 1.02));
                k.m.n(g2).rot = Rotation::Xyz([0., -c * 0.75, 0.]);
                let p: Vec<P3> = (0..=26)
                    .map(|i| {
                        let u = f64::from(i) / 26.;
                        let (a, rr) = (u * 5.2, 0.26 * (1. - u * 0.72));
                        [c * (0.1 + u * 0.13), a.cos() * rr - 0.06, a.sin() * rr - 0.02]
                    })
                    .collect();
                let (seg, rad) = if k.low { (14, 5) } else { (60, 14) };
                let courbe = geo::Courbe::new(&p, false);
                let g = effile(&courbe, seg, 0.115, rad, |u| {
                    (1. - u * 0.72) * (1. + 0.06 * (u * 70.).sin())
                });
                let m = k.mr(C(0xffe9c4), [20., 4.]);
                k.put(g2, g, m, [0.; 3]);
            }
            Oreilles::Antennes => {
                let p = [[0., 0., 0.], [c * 0.02, 0.25, 0.02], [c * 0.14, 0.46, 0.06]];
                let e = if k.encre == ENCRE { dark(r.c1, 0.4) } else { k.encre };
                let m = k.mr(e, [3., 6.]);
                k.put(g, k.tube(&p, 0.024), m, [0.; 3]);
                let m = k.brillant(r.c3);
                k.put(g, k.ball(0.085), m, [c * 0.15, 0.5, 0.07]);
            }
        }
        if let Some(g) = bouge {
            k.anime(move |m, q| {
                m.n(g).angles()[2] = z0 + (q.t * 2.1 + c).sin() * 0.045 - c * q.talk * 0.07;
            });
        }
    }
}
/// Tube dont le rayon change le long de la courbe.
pub fn effile(
    c: &geo::Courbe,
    seg: usize,
    r: f64,
    rad: usize,
    k: impl Fn(f64) -> f64,
) -> Geometrie {
    let mut g = c.tube(seg, r, rad);
    for i in 0..=seg {
        let u = i as f64 / seg as f64;
        let (p0, k) = (c.a(u), k(u));
        for j in 0..=rad {
            let d = i * (rad + 1) + j;
            let p = p0 + (g.p(d) - p0) * k;
            g.pose(d, p);
        }
    }
    g.normales_lisses()
}

fn chapeau(k: &mut Kit, tete: Noeud, s: &Tete, o: &Reglages) {
    let r = k.r;
    let fat = k.fat;
    let h = k.groupe(tete, 0., 0., 0.);
    let hy = s.ry * 0.9 * if fat > 1. { 1.05 } else { 1. } + o.chapeau_y;
    let h3 = r.c3;
    let hk = (s.w_at(s.ry * 0.82) * 1.02).max(0.36);
    let creme = C(0xfff6e6);
    let coque = |k: &mut Kit, e: f64, t1: f64, m: Materiau| {
        let (a, b) = if k.low { (8, 4) } else { (48, 22) };
        k.put(h, s.part(e * fat, [0., t1], [0., TAU], a, b), m, [0.; 3])
    };
    let anneau = |k: &mut Kit, y: f64, e: f64, q: f64, m: Materiau| {
        let p = s.ring(y, e * fat, if k.low { 8 } else { 40 });
        k.put(h, k.boucle(&p, q), m, [0.; 3])
    };
    match r.chapeau {
        Chapeau::Rien => {}
        Chapeau::Casquette => {
            let m = k.mr(h3, [26., 8.]).double();
            coque(k, 1.07, 1.16, m);
            let [_, y, z] = s.at([0., 1.16f64.cos(), 1.16f64.sin()], 1.07 * fat);
            let v = geo::Cylindre {
                debut: -PI / 2.,
                angle: PI,
                ..geo::Cylindre::new(s.rx * 0.78, s.rx * 0.78, 0.075, if k.low { 8 } else { 40 })
            };
            let m = k.mr(dark(h3, 0.3), [14., 2.]);
            k.put(h, v.geo(), m, en(0., y + 0.02, z * 0.78).r(0.2, 0., 0.));
            let m = k.mr(creme, [5., 3.]);
            k.put(h, k.ball(0.06), m, en(0., s.ry * 1.07 * fat, 0.).s(1., 0.6, 1.));
            let t = k.dessin_fixe(|g| {
                g.fond(creme);
                g.commence();
                etoile(g, 5, 128., 134., 108., 50.);
                g.remplit();
            });
            let s2 = Tete::new(r.tete, o.k * 1.075 * fat);
            let plis = k.plis.take();
            let d = Decalque { off: Some(0.012), ..Decalque::ordre(2) };
            k.colle(h, &s2, [0., s2.ry * 0.72], [0.2; 2], t, d);
            k.plis = plis;
        }
        Chapeau::Bonnet => {
            let m = k.mr(h3, [28., 9.]).double();
            coque(k, 1.08, 1.12, m);
            let y = s.at([0., 1.12f64.cos(), 1.12f64.sin()], 1.)[1];
            let m = k.mr(creme, [44., 3.]);
            anneau(k, y, 1.08, 0.085, m);
            let m = k.mr(creme, [9., 6.]);
            k.put(h, k.ball(0.15), m, en(0., s.ry * 1.08 * fat + 0.1, 0.).brins(200));
        }
        Chapeau::Couronne => {
            let g = k.groupe(h, 0., hy + 0.02, -0.02);
            k.m.n(g).rot = Rotation::Xyz([0., 0., -0.1]);
            let au = k.metal(C(0xffc93c));
            let kk = hk * 0.8;
            k.put(g, k.cyl(kk * 1.06, kk, 0.2), au.clone(), [0., 0.06, 0.]);
            for i in 0..6 {
                let (sn, c) = (f64::from(i) / 6. * TAU).sin_cos();
                let p = [sn * kk * 0.86, 0.26, c * kk * 0.86];
                k.put(g, k.cone(kk * 0.34, 0.28), au.clone(), p);
                let m = k.brillant(if i % 2 == 1 { r.c3 } else { C(0xff5d8f) });
                k.put(g, k.ball(0.052), m, [sn * kk * 0.88, 0.41, c * kk * 0.88]);
            }
            let m = k.brillant(r.c3);
            k.put(g, k.ball(0.06), m, [0., 0.07, kk * 1.03]);
        }
        Chapeau::Haut => {
            let g = k.groupe(h, 0., hy, -0.02);
            k.m.n(g).rot = Rotation::Xyz([0., 0., -0.12]);
            let c = if h3 == C(0xfff0d8) { h3 } else { mix(h3, C(0x1f0f26), 0.35) };
            let m = k.mr(c, [26., 10.]);
            k.put(g, k.cyl(hk * 1.55, hk * 1.55, 0.06), m.clone(), [0.; 3]);
            k.put(g, k.cyl(hk * 1.02, hk * 0.9, 0.56), m, [0., 0.29, 0.]);
            let m = k.mr(creme, [26., 2.]);
            k.put(g, k.cyl(hk * 0.945, hk * 0.925, 0.13), m, [0., 0.1, 0.]);
        }
        Chapeau::Sorcier => {
            let g = k.groupe(h, 0., hy - 0.03, -0.03);
            k.m.n(g).rot = Rotation::Xyz([-0.1, 0., -0.1]);
            let m = k.mr(h3, [26., 9.]);
            k.put(g, k.cyl(hk * 1.75, hk * 1.85, 0.06), m.clone(), [0.; 3]);
            k.put(g, k.cyl(hk * 0.62, hk * 1.02, 0.34), m.clone(), [0., 0.19, 0.]);
            let or = k.mr(C(0xffc93c), [26., 2.]);
            k.put(g, k.cyl(hk * 1.03, hk * 1.06, 0.1), or, [0., 0.08, 0.]);
            let p = en(0.05, 0.48, 0.).r(0., 0., -0.24);
            k.put(g, k.cyl(hk * 0.3, hk * 0.63, 0.28), m.clone(), p);
            k.put(g, k.cone(hk * 0.33, 0.32), m, en(0.17, 0.72, 0.).r(0., 0., -0.72));
        }
        Chapeau::Audio => {
            let p: Vec<P3> = (0..=22)
                .map(|i| {
                    let (sn, c) = (-PI / 2. + f64::from(i) / 22. * PI).sin_cos();
                    s.at([sn, c.max(0.) + 0.05, -0.02], 1.1 * fat)
                })
                .collect();
            let m = k.mr(C(0x2b1838), [30., 3.]);
            k.put(h, k.tube(&p, 0.055), m, [0.; 3]);
            for c in [-1., 1.] {
                let x = s.w_at(0.02) * 1.07 * fat;
                let m = k.mr(h3, [14., 3.]);
                k.put(h, k.cyl(0.21, 0.21, 0.15), m, en(c * x, 0.02, 0.).r(0., 0., PI / 2.));
                let m = k.mr(creme, [9., 2.]);
                let p = en(c * (x + 0.012), 0.02, 0.).r(0., 0., PI / 2.);
                k.put(h, k.cyl(0.13, 0.13, 0.2), m, p);
            }
        }
        Chapeau::Course => {
            let m = k.mr(h3, [26., 8.]).double();
            coque(k, 1.075, 1.18, m);
            let (a, b) = if k.low { (6, 3) } else { (40, 14) };
            let g = s.part(1.075 * fat, [1.15, 0.82], [PI * 0.86, PI * 1.28], a, b);
            let m = k.mr(h3, [16., 6.]).double();
            k.put(h, g, m, [0.; 3]);
            if !k.low {
                let g = geo::plan(1., 1., 4, 36)
                    .deforme(|p| {
                        let (sn, c) = (-1.1 + (p.y + 0.5) * 2.9f64).sin_cos();
                        s.at([p.x * 0.24, c, -sn], 1.082 * fat).into()
                    })
                    .normales_lisses();
                let m = k.mr(C(0xfffaf0), [3., 18.]).double();
                k.put(h, g, m, en(0., 0., 0.).sans_coque());
            }
            let y = s.at([0., 1.18f64.cos(), 1.18f64.sin()], 1.075 * fat)[1];
            let s2 = Tete::new(r.tete, o.k * 1.08 * fat);
            let gy = s2.ry * 0.68;
            if !k.dessin {
                let m = k.mr(dark(h3, 0.4), [40., 2.]);
                anneau(k, y, 1.075, 0.028, m);
            }
            for c in [-1., 1.] {
                let g = k.groupe(h, c * 0.19, gy, s2.z(c * 0.19, gy) + 0.01);
                k.m.n(g).rot = Rotation::Xyz([-0.62, c * 0.3, 0.]);
                let m = k.mr(C(0x2b1838), [12., 2.]);
                k.put(g, k.cyl(0.165, 0.175, 0.09), m, en(0., 0., 0.02).r(PI / 2., 0., 0.));
                let m = k.brillant(C(0x8fe6ff));
                k.put(g, k.ball(1.), m, en(0., 0., 0.06).s(0.125, 0.125, 0.035));
                let m = k.brillant(BLANC);
                let p = en(-0.04, 0.045, 0.09).s(0.028, 0.036, 0.012).sans_coque();
                k.put(g, k.ball(1.), m, p);
            }
        }
        Chapeau::Pousse => {
            let g = k.groupe(h, 0., hy + 0.04, 0.);
            let m = k.mr(C(0x4a9a4a), [3., 6.]);
            let p = [[0., -0.08, 0.], [0.02, 0.1, 0.], [0., 0.26, 0.02]];
            k.put(g, k.tube(&p, 0.03), m, [0.; 3]);
            for (c, col) in [(-1., 0x7ddc6a), (1., 0x5cc85c)] {
                let m = k.mr(C(col), [10., 6.]);
                let p = en(c * 0.17, 0.33, 0.02).r(0., 0., c * 0.5).s(0.2, 0.055, 0.11);
                k.put(g, k.ball(1.), m, p);
            }
            k.anime(move |m, q| m.n(g).angles()[2] = (q.t * 2.2).sin() * 0.1 + q.talk * 0.08);
        }
        Chapeau::Oeuf => {
            let g = k.groupe(h, 0., 0., 0.);
            let (a, b) = if k.low { (10, 5) } else { (64, 18) };
            let ge = geo::sphere(1., a, b, 0., TAU, 0., PI / 2.)
                .deforme(|p| {
                    let (a, rr) = (p.z.atan2(p.x), p.x.hypot(p.z));
                    let kk = 0.86 + 0.14 * (a * 3. + 1.).sin() + 0.09 * (a * 5.).sin();
                    let t = rr * kk * 0.82;
                    let e = fat * (1. + 0.075 * (1. - rr * rr * 0.98).max(0.).sqrt());
                    let d = [a.cos() * t.sin(), t.cos(), a.sin() * t.sin() + 0.1 * t.cos()];
                    s.at(d, e).into()
                })
                .normales_lisses();
            let m = k.brillant(C(0xfffdf6)).double();
            k.put(g, ge, m, [0.; 3]);
            let m = k.brillant(C(0xffb81f));
            let p = en(0.02, s.ry * 1.06 * fat, 0.1).r(0.2, 0., 0.).s(0.21, 0.14, 0.21);
            k.put(g, k.ball(1.), m, p);
        }
        Chapeau::Fete => {
            let g = k.groupe(h, 0., hy, 0.);
            k.m.n(g).rot = Rotation::Xyz([0., 0., -0.16]);
            let m = k.mr(h3, [16., 10.]);
            k.put(g, k.cone(hk * 0.78, 0.72), m, [0., 0.3, 0.]);
            for (y, q) in [(0.08, 0.67), (0.3, 0.43)] {
                let m = k.mr(creme, [18., 2.]);
                k.put(g, k.tor(hk * q, 0.034), m, en(0., y, 0.).r(PI / 2., 0., 0.));
            }
            let m = k.mr(C(0xffcb2e), [7., 5.]);
            k.put(g, k.ball(0.105), m, [0., 0.69, 0.]);
        }
        Chapeau::Noeud => {
            let a = o.noeud.unwrap_or_else(|| s.at([0.5, 0.8, 0.34], 1.07 * fat));
            let g = k.m.groupe(h, a);
            let n = k.m.n(g);
            n.ech = DVec3::splat(1.2);
            n.rot = Rotation::Xyz([-0.1, 0.3, -0.45]);
            for c in [-1., 1.] {
                let m = k.mr(h3, [10., 7.]);
                let p = en(c * 0.17, 0., 0.).r(0., 0., c * 0.32).s(0.18, 0.13, 0.085);
                k.put(g, k.ball(1.), m, p);
            }
            let m = k.mr(dark(h3, 0.18), [6., 4.]);
            k.put(g, k.ball(0.075), m, [0., 0., 0.05]);
        }
    }
}

// ================= Tenue, corps =================

#[derive(Clone, Copy, Default)]
pub struct Cou {
    pub z: f64,
    pub f: f64,
    pub fz: Option<f64>,
    pub cape: Option<f64>,
}
/// `wear` : écharpe, cape, nœud papillon.
pub fn tenue(k: &mut Kit, p: Noeud, y: f64, rr: f64, o: Cou) {
    let r = k.r;
    let c = r.c3;
    let creme = C(0xfff6e6);
    match r.tenue {
        Tenue::Echarpe => {
            let m = k.mr(c, [30., 4.]);
            let pose = en(0., y, o.z).r(PI / 2., 0., 0.).s(1., 0.9, 0.9);
            k.put(p, k.tor(rr, rr * 0.3), m, pose);
            let m = k.mr(c, [6., 8.]);
            let pose = en(-rr * 0.55, y - 0.2, o.z + rr * 0.98 + o.f).r(-0.12, -0.3, 0.16);
            k.put(p, geo::rbox(0.19, 0.4, 0.08, 0.035, 2), m, pose);
            let m = k.mr(creme, [6., 1.]);
            let pose = en(-rr * 0.5, y - 0.3, o.z + rr + o.f).r(-0.12, -0.3, 0.16);
            k.put(p, geo::rbox(0.2, 0.06, 0.09, 0.02, 1), m, pose);
        }
        Tenue::Papillon => {
            let g = k.groupe(p, 0., y - 0.03, o.z + rr * o.fz.unwrap_or(1.12) + o.f);
            for s in [-1., 1.] {
                let m = k.mr(c, [9., 6.]);
                let pose = en(s * 0.13, 0., 0.).r(0., 0., s * 0.28).s(0.14, 0.1, 0.065);
                k.put(g, k.ball(1.), m, pose);
            }
            let m = k.mr(dark(c, 0.2), [5., 4.]);
            k.put(g, k.ball(0.06), m, [0., 0., 0.04]);
        }
        Tenue::Cape => {
            let h = o.cape.unwrap_or(0.95);
            let (tours, etages) = if k.low { (7, 2) } else { (40, 10) };
            let g = geo::Cylindre {
                etages,
                ouvert: true,
                debut: PI - 1.35,
                angle: 2.7,
                ..geo::Cylindre::new(rr * 1.02, rr * 1.02 + 0.5, h, tours)
            }
            .geo()
            .deforme(|p| {
                let a = p.x.atan2(-p.z);
                let q = 1. + (0.5 - p.y / h) * 0.07 * (a * 9.).sin();
                DVec3::new(p.x * q, p.y, p.z * q)
            })
            .normales_lisses();
            let m = k.mr(c, [22., 12.]).double();
            let cp = k.groupe(p, 0., y, o.z);
            k.put(cp, g, m, [0., -h / 2., 0.]);
            let m = k.mr(c, [26., 2.]);
            k.put(p, k.tor(rr * 0.98, 0.05), m, en(0., y, o.z).r(PI / 2., 0., 0.));
            let m = k.metal(C(0xffc93c));
            k.put(p, k.ball(0.07), m, [0., y - 0.02, o.z + rr * 1.05 + o.f]);
            k.anime(move |m, q| m.n(cp).angles()[0] = 0.07 + (q.t * 1.9).sin() * 0.05);
        }
        Tenue::Rien | Tenue::Raye | Tenue::Combi => {}
    }
}

#[derive(Clone, Copy)]
pub struct Corps {
    pub y: f64,
    pub rx: f64,
    pub ry: f64,
    pub rz: f64,
    /// Zéro : pas de jambes.
    pub jambe: f64,
    pub jambe_l: f64,
    pub bras: f64,
    pub bras_l: f64,
    pub gant: Option<C>,
    pub chaussure: Option<C>,
}
/// `bodyStd` : tronc, bras, jambes. `r` peut différer de la recette du kit.
pub fn corps(k: &mut Kit, p: Noeud, r: &R, o: Corps) {
    let m = k.peau(r, Partie::Corps);
    k.put(p, geo::ball(1., 48, 34), m, en(0., o.y, 0.).s(o.rx, o.ry, o.rz).brins(220));
    if o.jambe != 0. {
        for s in [-1., 1.] {
            let c = if r.tenue == Tenue::Combi { r.c3 } else { r.cote(s) };
            let m = k.mr(c, [10., 6.]);
            let y = o.jambe + o.jambe_l * 0.5 + 0.04;
            k.put(p, geo::caps(o.jambe, o.jambe_l), m, [s * o.rx * 0.52, y, 0.]);
            let m = match o.chaussure {
                Some(c) => k.mt(c),
                None => k.mr(r.cote(s), [12., 7.]),
            };
            let pose = en(s * o.rx * 0.56, o.jambe * 0.62, 0.1).r(0., s * 0.2, 0.).s(
                o.jambe * 1.25,
                o.jambe * 0.72,
                o.jambe * 1.75,
            );
            k.put(p, k.ball(1.), m, pose);
        }
    }
    for s in [-1., 1.] {
        let a = k.groupe(p, s * o.rx * 0.84, o.y + o.ry * 0.46, 0.);
        let m = k.mr(if r.habille() { r.c3 } else { r.cote(s) }, [8., 9.]);
        k.put(a, geo::caps(o.bras, o.bras_l), m, [0., -o.bras_l * 0.5, 0.]);
        let m = k.mr(o.gant.unwrap_or(r.cote(s)), [10., 6.]);
        let pose = en(0., -o.bras_l - o.bras * 0.5, 0.)
            .s(o.bras * 1.32, o.bras * 1.28, o.bras * 1.15)
            .brins(50);
        k.put(a, k.ball(1.), m, pose);
        k.bras.push(a);
    }
}
/// `wave` : les bras suivent `vie`, ou saluent dans l'aperçu.
pub fn salue(m: &mut Modele, q: &Q, bras: [Noeud; 2], a: f64, b: f64) {
    if let Some(v) = q.bras {
        for (n, [z, x]) in bras.into_iter().zip(v) {
            *m.n(n).angles() = [x, 0., z];
        }
        return;
    }
    m.n(bras[0]).angles()[2] = a + (q.t * 1.7).sin() * 0.07;
    m.n(bras[1]).angles()[2] = b + (q.t * 5.2).sin() * 0.22;
}
