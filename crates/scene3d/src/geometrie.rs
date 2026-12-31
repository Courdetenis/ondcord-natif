//! Géométries de three.js r160 et outils de `ondavatar.js`, avec les mêmes sommets.
//! Les positions sont gardées en `f32`, comme les tampons de three.js : quelques formes de la
//! référence dépendent de cet arrondi.
use std::{
    collections::HashMap,
    f64::consts::{PI, TAU},
};

use glam::{DMat4, DQuat, DVec2, DVec3, EulerRot};

use crate::graphe::{P3, numero};

#[derive(Clone, Default)]
pub struct Geometrie {
    pub id: u64,
    /// Augmente à chaque changement des sommets.
    pub version: u32,
    pub positions: Vec<[f32; 3]>,
    pub normales: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    /// Couleurs linéaires, vide si absentes.
    pub couleurs: Vec<[f32; 3]>,
    pub indices: Option<Vec<u32>>,
}

fn f3(v: DVec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}
fn d3(v: [f32; 3]) -> DVec3 {
    DVec3::new(v[0].into(), v[1].into(), v[2].into())
}
pub fn v3(p: P3) -> DVec3 {
    p.into()
}

impl Geometrie {
    fn vide() -> Self {
        Self { id: numero(), ..Self::default() }
    }
    fn sommet(&mut self, p: DVec3, n: DVec3, u: f64, v: f64) {
        self.positions.push(f3(p));
        self.normales.push(f3(n));
        self.uv.push([u as f32, v as f32]);
    }
    /// Segments ou triangles bruts, sans normales.
    pub fn brute(positions: Vec<[f32; 3]>) -> Self {
        Self { positions, ..Self::vide() }
    }
    pub fn p(&self, i: usize) -> DVec3 {
        d3(self.positions[i])
    }
    pub fn normale(&self, i: usize) -> DVec3 {
        d3(self.normales[i])
    }
    pub fn pose(&mut self, i: usize, p: DVec3) {
        self.positions[i] = f3(p);
    }
    /// Applique une fonction à chaque sommet.
    pub fn deforme(mut self, mut f: impl FnMut(DVec3) -> DVec3) -> Self {
        for p in &mut self.positions {
            *p = f3(f(d3(*p)));
        }
        self
    }
    pub fn transforme(mut self, m: DMat4) -> Self {
        let n = glam::DMat3::from_mat4(m).inverse().transpose();
        for p in &mut self.positions {
            *p = f3(m.transform_point3(d3(*p)));
        }
        for q in &mut self.normales {
            *q = f3((n * d3(*q)).normalize_or_zero());
        }
        self
    }
    pub fn echelle(self, s: P3) -> Self {
        if s == [1.; 3] { self } else { self.transforme(DMat4::from_scale(s.into())) }
    }
    pub fn translate(self, p: P3) -> Self {
        self.transforme(DMat4::from_translation(p.into()))
    }
    pub fn tourne_x(self, a: f64) -> Self {
        self.transforme(DMat4::from_rotation_x(a))
    }
    pub fn triangles(&self) -> usize {
        self.indices.as_ref().map_or(self.positions.len(), Vec::len) / 3
    }
    fn coins(&self) -> Vec<[usize; 3]> {
        match &self.indices {
            Some(i) => {
                i.as_chunks::<3>().0.iter().map(|c| [0, 1, 2].map(|k| c[k] as usize)).collect()
            }
            None => (0..self.positions.len() / 3).map(|i| [i * 3, i * 3 + 1, i * 3 + 2]).collect(),
        }
    }
    /// `computeVertexNormals`
    pub fn normales_lisses(mut self) -> Self {
        self.recalcule_normales();
        self
    }
    pub fn recalcule_normales(&mut self) {
        let mut n = vec![DVec3::ZERO; self.positions.len()];
        for t in self.coins() {
            let [a, b, c] = t.map(|i| self.p(i));
            let f = (c - b).cross(a - b);
            for i in t {
                n[i] += f;
            }
        }
        self.normales = n.into_iter().map(|v| f3(v.normalize_or_zero())).collect();
    }
    /// `toNonIndexed`
    pub fn sans_index(self) -> Self {
        let Some(ix) = self.indices else { return self };
        fn copie<T: Copy>(ix: &[u32], v: &[T]) -> Vec<T> {
            if v.is_empty() { Vec::new() } else { ix.iter().map(|i| v[*i as usize]).collect() }
        }
        Self {
            id: self.id,
            version: self.version,
            positions: copie(&ix, &self.positions),
            normales: copie(&ix, &self.normales),
            uv: copie(&ix, &self.uv),
            couleurs: copie(&ix, &self.couleurs),
            indices: None,
        }
    }
    /// Quadrillage de `(nx + 1) × (ny + 1)` sommets, triangles a b d puis b c d.
    fn quadrille(ix: &mut Vec<u32>, base: usize, nx: usize, ny: usize) {
        for y in 0..ny {
            for x in 0..nx {
                let a = base + x + (nx + 1) * y;
                let b = a + nx + 1;
                ix.extend([a, b, a + 1, b, b + 1, a + 1].map(|v| v as u32));
            }
        }
    }
}

pub fn plan(l: f64, h: f64, nx: usize, ny: usize) -> Geometrie {
    let mut g = Geometrie::vide();
    for y in 0..=ny {
        for x in 0..=nx {
            let (u, v) = (x as f64 / nx as f64, y as f64 / ny as f64);
            g.sommet(DVec3::new(u * l - l / 2., h / 2. - v * h, 0.), DVec3::Z, u, 1. - v);
        }
    }
    let mut ix = Vec::new();
    Geometrie::quadrille(&mut ix, 0, nx, ny);
    g.indices = Some(ix);
    g
}

pub fn boite(l: f64, h: f64, p: f64, n: [usize; 3]) -> Geometrie {
    let mut g = Geometrie::vide();
    let mut ix = Vec::new();
    let taille = [l, h, p];
    // Axes u, v, w, sens de u et v, côté de w.
    for (u, v, w, su, sv, sw) in [
        (2, 1, 0, -1., -1., 1.),
        (2, 1, 0, 1., -1., -1.),
        (0, 2, 1, 1., 1., 1.),
        (0, 2, 1, 1., -1., -1.),
        (0, 1, 2, 1., -1., 1.),
        (0, 1, 2, -1., -1., -1.),
    ] {
        let base = g.positions.len();
        let (nu, nv) = (n[u], n[v]);
        for y in 0..=nv {
            for x in 0..=nu {
                let (a, b) = (x as f64 / nu as f64, y as f64 / nv as f64);
                let mut q = [0.; 3];
                q[u] = (a * taille[u] - taille[u] / 2.) * su;
                q[v] = (b * taille[v] - taille[v] / 2.) * sv;
                q[w] = taille[w] / 2. * sw;
                let mut m = [0.; 3];
                m[w] = sw;
                g.sommet(q.into(), m.into(), a, 1. - b);
            }
        }
        Geometrie::quadrille(&mut ix, base, nu, nv);
    }
    g.indices = Some(ix);
    g
}

/// `SphereGeometry(r, w, h, phi0, phi, theta0, theta)`
pub fn sphere(r: f64, w: usize, h: usize, phi0: f64, phi: f64, th0: f64, th: f64) -> Geometrie {
    let fin = (th0 + th).min(PI);
    let mut g = Geometrie::vide();
    let mut ix = Vec::new();
    for y in 0..=h {
        let v = y as f64 / h as f64;
        let dec = if y == 0 && th0 == 0. {
            0.5 / w as f64
        } else if y == h && fin == PI {
            -0.5 / w as f64
        } else {
            0.
        };
        for x in 0..=w {
            let u = x as f64 / w as f64;
            let (a, b) = (phi0 + u * phi, th0 + v * th);
            let p = DVec3::new(-r * a.cos() * b.sin(), r * b.cos(), r * a.sin() * b.sin());
            g.sommet(p, p.normalize_or_zero(), u + dec, 1. - v);
        }
    }
    for y in 0..h {
        for x in 0..w {
            let b = (x + (w + 1) * y) as u32;
            let a = b + 1;
            let c = b + w as u32 + 1;
            let d = c + 1;
            if y != 0 || th0 > 0. {
                ix.extend([a, b, d]);
            }
            if y != h - 1 || fin < PI {
                ix.extend([b, c, d]);
            }
        }
    }
    g.indices = Some(ix);
    g
}
/// `ball` de la référence.
pub fn ball(r: f64, a: usize, b: usize) -> Geometrie {
    sphere(r, a, b, 0., TAU, 0., PI)
}

pub struct Cylindre {
    pub haut: f64,
    pub bas: f64,
    pub h: f64,
    pub tours: usize,
    pub etages: usize,
    pub ouvert: bool,
    pub debut: f64,
    pub angle: f64,
}
impl Cylindre {
    pub fn new(haut: f64, bas: f64, h: f64, tours: usize) -> Self {
        Self { haut, bas, h, tours, etages: 1, ouvert: false, debut: 0., angle: TAU }
    }
    pub fn geo(self) -> Geometrie {
        let mut g = Geometrie::vide();
        let mut ix = Vec::new();
        let pente = (self.bas - self.haut) / self.h;
        for y in 0..=self.etages {
            let v = y as f64 / self.etages as f64;
            let r = v * (self.bas - self.haut) + self.haut;
            for x in 0..=self.tours {
                let u = x as f64 / self.tours as f64;
                let (s, c) = (u * self.angle + self.debut).sin_cos();
                g.sommet(
                    DVec3::new(r * s, -v * self.h + self.h / 2., r * c),
                    DVec3::new(s, pente, c).normalize(),
                    u,
                    1. - v,
                );
            }
        }
        for x in 0..self.tours {
            for y in 0..self.etages {
                let a = (x + (self.tours + 1) * y) as u32;
                let b = a + self.tours as u32 + 1;
                ix.extend([a, b, a + 1, b, b + 1, a + 1]);
            }
        }
        if !self.ouvert {
            for (r, sens) in [(self.haut, 1.), (self.bas, -1.)] {
                if r <= 0. {
                    continue;
                }
                let n = DVec3::Y * sens;
                let centre = g.positions.len() as u32;
                for _ in 0..self.tours {
                    g.sommet(DVec3::Y * (self.h / 2. * sens), n, 0.5, 0.5);
                }
                let bord = g.positions.len() as u32;
                for x in 0..=self.tours {
                    let t = x as f64 / self.tours as f64 * self.angle + self.debut;
                    let (s, c) = t.sin_cos();
                    g.sommet(
                        DVec3::new(r * s, self.h / 2. * sens, r * c),
                        n,
                        c * 0.5 + 0.5,
                        s * 0.5 * sens + 0.5,
                    );
                }
                for x in 0..self.tours as u32 {
                    let (c, i) = (centre + x, bord + x);
                    ix.extend(if sens > 0. { [i, i + 1, c] } else { [i + 1, i, c] });
                }
            }
        }
        g.indices = Some(ix);
        g
    }
}
pub fn cyl(haut: f64, bas: f64, h: f64, n: usize) -> Geometrie {
    Cylindre::new(haut, bas, h, n).geo()
}
pub fn cone(r: f64, h: f64, n: usize) -> Geometrie {
    cyl(0., r, h, n)
}

/// `TorusGeometry(R, r, radial, tubulaire)`
pub fn tore(grand: f64, petit: f64, radial: usize, tub: usize) -> Geometrie {
    let mut g = Geometrie::vide();
    for j in 0..=radial {
        for i in 0..=tub {
            let (u, v) = (i as f64 / tub as f64 * TAU, j as f64 / radial as f64 * TAU);
            let q = grand + petit * v.cos();
            let p = DVec3::new(q * u.cos(), q * u.sin(), petit * v.sin());
            let c = DVec3::new(grand * u.cos(), grand * u.sin(), 0.);
            g.sommet(p, (p - c).normalize(), i as f64 / tub as f64, j as f64 / radial as f64);
        }
    }
    let mut ix = Vec::new();
    for j in 1..=radial {
        for i in 1..=tub {
            let a = ((tub + 1) * j + i - 1) as u32;
            let b = ((tub + 1) * (j - 1) + i - 1) as u32;
            ix.extend([a, b, a + 1, b, b + 1, a + 1]);
        }
    }
    g.indices = Some(ix);
    g
}

/// `LatheGeometry`
pub fn tour(points: &[DVec2], n: usize) -> Geometrie {
    let dernier = points.len() - 1;
    let mut normales = Vec::with_capacity(points.len());
    let mut avant = DVec2::ZERO;
    for j in 0..=dernier {
        if j == dernier {
            normales.push(avant);
            break;
        }
        let d = points[j + 1] - points[j];
        let c = DVec2::new(d.y, -d.x);
        normales.push((if j == 0 { c } else { c + avant }).normalize_or_zero());
        avant = c;
    }
    let mut g = Geometrie::vide();
    for i in 0..=n {
        let (s, c) = (i as f64 / n as f64 * TAU).sin_cos();
        for (j, (p, q)) in points.iter().zip(&normales).enumerate() {
            g.sommet(
                DVec3::new(p.x * s, p.y, p.x * c),
                DVec3::new(q.x * s, q.y, q.x * c),
                i as f64 / n as f64,
                j as f64 / dernier as f64,
            );
        }
    }
    let l = points.len() as u32;
    let mut ix = Vec::new();
    for i in 0..n as u32 {
        for j in 0..dernier as u32 {
            let a = j + i * l;
            let b = a + l;
            ix.extend([a, b, a + 1, b + 1, a + 1, b]);
        }
    }
    g.indices = Some(ix);
    g
}

/// `SplineCurve.getPoint`
fn spline2(p: &[DVec2], t: f64) -> DVec2 {
    let n = p.len();
    let q = (n - 1) as f64 * t;
    let i = q.floor() as usize;
    let w = q - i as f64;
    let p0 = p[i.saturating_sub(1)];
    let p1 = p[i];
    let p2 = p[(i + 1).min(n - 1)];
    let p3 = p[(i + 2).min(n - 1)];
    let (v0, v1) = ((p2 - p0) * 0.5, (p3 - p1) * 0.5);
    (p1 * 2. - p2 * 2. + v0 + v1) * w * w * w
        + (p1 * -3. + p2 * 3. - v0 * 2. - v1) * w * w
        + v0 * w
        + p1
}
/// `lathe` de la référence : une spline de 40 pas, tournée.
pub fn lathe(pts: &[[f64; 2]], n: usize) -> Geometrie {
    let p: Vec<DVec2> = pts.iter().map(|p| (*p).into()).collect();
    let q: Vec<DVec2> = (0..=40)
        .map(|i| {
            let v = spline2(&p, f64::from(i) / 40.);
            DVec2::new(v.x.max(0.0001), v.y)
        })
        .collect();
    tour(&q, n)
}

/// `CapsuleGeometry(r, l, 10, 22)`
pub fn caps(r: f64, l: f64) -> Geometrie {
    capsule(r, l, 10, 22)
}
fn capsule(r: f64, l: f64, arc: usize, n: usize) -> Geometrie {
    let mut p: Vec<DVec2> = Vec::new();
    let mut pousse = |v: DVec2| {
        if p.last() != Some(&v) {
            p.push(v);
        }
    };
    // EllipseCurve de 1,5 π à 0 : l'écart négatif est ramené à π / 2.
    for (y, a0) in [(-l / 2., PI * 1.5), (l / 2., 0.)] {
        for i in 0..=arc * 2 {
            let a = a0 + i as f64 / (arc * 2) as f64 * PI * 0.5;
            pousse(DVec2::new(r * a.cos(), y + r * a.sin()));
        }
    }
    tour(&p, n)
}

/// `CatmullRomCurve3` centripète, avec sa table de longueurs.
pub struct Courbe {
    p: Vec<DVec3>,
    fermee: bool,
    longueurs: Vec<f64>,
}
impl Courbe {
    pub fn new(p: &[P3], fermee: bool) -> Self {
        let mut c = Self { p: p.iter().map(|v| v3(*v)).collect(), fermee, longueurs: vec![0.] };
        let (mut avant, mut somme) = (c.point(0.), 0.);
        for i in 1..=200 {
            let q = c.point(f64::from(i) / 200.);
            somme += q.distance(avant);
            c.longueurs.push(somme);
            avant = q;
        }
        c
    }
    pub fn point(&self, t: f64) -> DVec3 {
        let (p, l) = (&self.p, self.p.len());
        let q = (l - usize::from(!self.fermee)) as f64 * t;
        let mut i = q.floor() as usize;
        let mut w = q - i as f64;
        if self.fermee {
            if i == 0 {
                i = l;
            }
        } else if w == 0. && i == l - 1 {
            i = l - 2;
            w = 1.;
        }
        let p0 = if self.fermee || i > 0 { p[(i - 1) % l] } else { p[0] - p[1] + p[0] };
        let (p1, p2) = (p[i % l], p[(i + 1) % l]);
        let p3 =
            if self.fermee || i + 2 < l { p[(i + 2) % l] } else { p[l - 1] - p[l - 2] + p[l - 1] };
        let pas = |a: DVec3, b: DVec3| a.distance_squared(b).powf(0.25);
        let (mut d0, mut d1, mut d2) = (pas(p0, p1), pas(p1, p2), pas(p2, p3));
        if d1 < 1e-4 {
            d1 = 1.;
        }
        if d0 < 1e-4 {
            d0 = d1;
        }
        if d2 < 1e-4 {
            d2 = d1;
        }
        let t1 = ((p1 - p0) / d0 - (p2 - p0) / (d0 + d1) + (p2 - p1) / d1) * d1;
        let t2 = ((p2 - p1) / d1 - (p3 - p1) / (d1 + d2) + (p3 - p2) / d2) * d1;
        let c2 = p1 * -3. + p2 * 3. - t1 * 2. - t2;
        let c3 = p1 * 2. - p2 * 2. + t1 + t2;
        p1 + t1 * w + c2 * w * w + c3 * w * w * w
    }
    fn parametre(&self, u: f64) -> f64 {
        let n = self.longueurs.len() - 1;
        let but = u * self.longueurs[n];
        let i = self.longueurs.partition_point(|v| *v <= but).saturating_sub(1);
        if self.longueurs[i] == but || i == n {
            return i as f64 / n as f64;
        }
        let (a, b) = (self.longueurs[i], self.longueurs[i + 1]);
        (i as f64 + (but - a) / (b - a)) / n as f64
    }
    /// `getPointAt` : points à distance égale.
    pub fn a(&self, u: f64) -> DVec3 {
        self.point(self.parametre(u))
    }
    fn tangente(&self, u: f64) -> DVec3 {
        let t = self.parametre(u);
        (self.point((t + 0.0001).min(1.)) - self.point((t - 0.0001).max(0.))).normalize_or_zero()
    }
    /// `TubeGeometry(courbe, n, r, radial, fermee)`
    pub fn tube(&self, n: usize, r: f64, radial: usize) -> Geometrie {
        let t: Vec<DVec3> = (0..=n).map(|i| self.tangente(i as f64 / n as f64)).collect();
        let a = t[0].abs();
        let mut normal = DVec3::ZERO;
        let mut min = f64::MAX;
        if a.x <= min {
            min = a.x;
            normal = DVec3::X;
        }
        if a.y <= min {
            min = a.y;
            normal = DVec3::Y;
        }
        if a.z <= min {
            normal = DVec3::Z;
        }
        let mut normales = vec![t[0].cross(t[0].cross(normal).normalize_or_zero())];
        for i in 1..=n {
            let v = t[i - 1].cross(t[i]);
            let mut q = normales[i - 1];
            if v.length() > f64::EPSILON {
                let angle = t[i - 1].dot(t[i]).clamp(-1., 1.).acos();
                q = DQuat::from_axis_angle(v.normalize(), angle) * q;
            }
            normales.push(q);
        }
        if self.fermee {
            let mut th = normales[0].dot(normales[n]).clamp(-1., 1.).acos() / n as f64;
            if t[0].dot(normales[0].cross(normales[n])) > 0. {
                th = -th;
            }
            for i in 1..=n {
                normales[i] = DQuat::from_axis_angle(t[i], th * i as f64) * normales[i];
            }
        }
        let mut g = Geometrie::vide();
        for i in 0..=n {
            let k = if self.fermee && i == n { 0 } else { i };
            let c = self.a(k as f64 / n as f64);
            let (nn, b) = (normales[k], t[k].cross(normales[k]));
            for j in 0..=radial {
                let v = j as f64 / radial as f64 * TAU;
                let d = (nn * -v.cos() + b * v.sin()).normalize_or_zero();
                g.sommet(c + d * r, d, i as f64 / n as f64, j as f64 / radial as f64);
            }
        }
        let mut ix = Vec::new();
        let l = radial as u32 + 1;
        for j in 1..=n as u32 {
            for i in 1..l {
                let a = l * (j - 1) + i - 1;
                let b = l * j + i - 1;
                ix.extend([a, b, a + 1, b, b + 1, a + 1]);
            }
        }
        g.indices = Some(ix);
        g
    }
}
/// `tube` de la référence, dix côtés.
pub fn tube(p: &[P3], r: f64, n: usize, ferme: bool) -> Geometrie {
    Courbe::new(p, ferme).tube(n, r, 10)
}

fn polyedre(sommets: &[P3], faces: &[usize], r: f64, detail: usize) -> Geometrie {
    let mut brut = Vec::new();
    let n = detail + 1;
    for f in faces.as_chunks::<3>().0 {
        let [a, b, c] = [0, 1, 2].map(|i| v3(sommets[f[i]]));
        let grille: Vec<Vec<DVec3>> = (0..=n)
            .map(|i| {
                let k = i as f64 / n as f64;
                let (aj, bj) = (a.lerp(c, k), b.lerp(c, k));
                (0..=n - i)
                    .map(|j| if i == n { aj } else { aj.lerp(bj, j as f64 / (n - i) as f64) })
                    .collect()
            })
            .collect();
        for i in 0..n {
            for j in 0..2 * (n - i) - 1 {
                let k = j / 2;
                brut.push(grille[i][k + 1]);
                if j % 2 == 0 {
                    brut.extend([grille[i + 1][k], grille[i][k]]);
                } else {
                    brut.extend([grille[i + 1][k + 1], grille[i + 1][k]]);
                }
            }
        }
    }
    let mut g = Geometrie::vide();
    let azimut = |v: DVec3| v.z.atan2(-v.x);
    for t in brut.as_chunks::<3>().0 {
        let p = [0, 1, 2].map(|i| t[i].normalize() * r);
        let azi = azimut((p[0] + p[1] + p[2]) / 3.);
        let mut u = p.map(|v| {
            let u = azimut(v) / TAU + 0.5;
            if v.x == 0. && v.z == 0. {
                azi / TAU + 0.5
            } else if azi < 0. && u == 1. {
                0.
            } else {
                u
            }
        });
        if u.iter().any(|v| *v > 0.9) && u.iter().any(|v| *v < 0.1) {
            for v in &mut u {
                if *v < 0.2 {
                    *v += 1.;
                }
            }
        }
        for i in 0..3 {
            let v = (-p[i].y).atan2(p[i].x.hypot(p[i].z)) / PI + 0.5;
            g.sommet(p[i], p[i].normalize(), u[i], 1. - v);
        }
    }
    if detail == 0 { g.normales_lisses() } else { g }
}
pub fn octaedre(r: f64) -> Geometrie {
    let s = [[1., 0., 0.], [-1., 0., 0.], [0., 1., 0.], [0., -1., 0.], [0., 0., 1.], [0., 0., -1.]];
    let f = [0, 2, 4, 0, 4, 3, 0, 3, 5, 0, 5, 2, 1, 2, 5, 1, 5, 3, 1, 3, 4, 1, 4, 2];
    polyedre(&s, &f, r, 0)
}
pub fn icosaedre(r: f64, detail: usize) -> Geometrie {
    let t = (1. + 5f64.sqrt()) / 2.;
    let s = [
        [-1., t, 0.],
        [1., t, 0.],
        [-1., -t, 0.],
        [1., -t, 0.],
        [0., -1., t],
        [0., 1., t],
        [0., -1., -t],
        [0., 1., -t],
        [t, 0., -1.],
        [t, 0., 1.],
        [-t, 0., -1.],
        [-t, 0., 1.],
    ];
    let f = [
        0, 11, 5, 0, 5, 1, 0, 1, 7, 0, 7, 10, 0, 10, 11, 1, 5, 9, 5, 11, 4, 11, 10, 2, 10, 7, 6, 7,
        1, 8, 3, 9, 4, 3, 4, 2, 3, 2, 6, 3, 6, 8, 3, 8, 9, 4, 9, 5, 2, 4, 11, 6, 2, 10, 8, 6, 7, 9,
        8, 1,
    ];
    polyedre(&s, &f, r, detail)
}

/// `EdgesGeometry` : les arêtes vives, en segments.
pub fn aretes(g: &Geometrie, seuil: f64) -> Geometrie {
    type Cle = [i64; 3];
    let limite = seuil.to_radians().cos();
    // Numéro d'arrivée, extrémités et normale de chaque arête encore seule.
    /// Triangle, ses deux coins, sa normale ; rien une fois l'arête partagée.
    type Vue = Option<(usize, [usize; 2], DVec3)>;
    let mut vues: HashMap<(Cle, Cle), Vue> = HashMap::new();
    let mut sortie = Vec::new();
    for t in g.coins() {
        let p = t.map(|i| g.p(i));
        let n = (p[2] - p[1]).cross(p[0] - p[1]).normalize_or_zero();
        // Math.round : la moitié va vers le haut.
        let h = p.map(|v| [v.x, v.y, v.z].map(|c| (c * 1e4 + 0.5).floor() as i64));
        if h[0] == h[1] || h[1] == h[2] || h[2] == h[0] {
            continue;
        }
        for j in 0..3 {
            let k = (j + 1) % 3;
            if let Some(Some((_, _, autre))) = vues.get(&(h[k], h[j])) {
                if n.dot(*autre) <= limite {
                    sortie.extend([g.positions[t[j]], g.positions[t[k]]]);
                }
                vues.insert((h[k], h[j]), None);
            } else {
                let rang = vues.len();
                vues.entry((h[j], h[k])).or_insert(Some((rang, [t[j], t[k]], n)));
            }
        }
    }
    let mut reste: Vec<_> = vues.into_values().flatten().collect();
    reste.sort_by_key(|(rang, ..)| *rang);
    for (_, [a, b], _) in reste {
        sortie.extend([g.positions[a], g.positions[b]]);
    }
    Geometrie::brute(sortie)
}
/// `WireframeGeometry` : toutes les arêtes, une fois.
pub fn fil(g: &Geometrie) -> Geometrie {
    let mut vues = std::collections::HashSet::new();
    let mut sortie = Vec::new();
    for t in g.coins() {
        for j in 0..3 {
            let (a, b) = (g.positions[t[j]], g.positions[t[(j + 1) % 3]]);
            let (x, y) = (a.map(f32::to_bits), b.map(f32::to_bits));
            if vues.insert(if x < y { (x, y) } else { (y, x) }) {
                sortie.extend([a, b]);
            }
        }
    }
    Geometrie::brute(sortie)
}

/// `Shape` et `Path` : les courbes sont échantillonnées tout de suite, 18 pas par défaut.
#[derive(Default)]
pub struct Forme {
    points: Vec<DVec2>,
    courant: DVec2,
    trous: Vec<Vec<DVec2>>,
}
const PAS_COURBE: usize = 18;
impl Forme {
    fn pousse(&mut self, p: DVec2) {
        if self.points.last() != Some(&p) {
            self.points.push(p);
        }
    }
    pub fn va(&mut self, x: f64, y: f64) {
        self.courant = DVec2::new(x, y);
    }
    pub fn ligne(&mut self, x: f64, y: f64) {
        self.pousse(self.courant);
        self.courant = DVec2::new(x, y);
        self.pousse(self.courant);
    }
    pub fn quad(&mut self, cx: f64, cy: f64, x: f64, y: f64) {
        let (a, c, b) = (self.courant, DVec2::new(cx, cy), DVec2::new(x, y));
        for i in 0..=PAS_COURBE {
            let t = i as f64 / PAS_COURBE as f64;
            self.pousse(a * (1. - t) * (1. - t) + c * 2. * (1. - t) * t + b * t * t);
        }
        self.courant = b;
    }
    pub fn cubique(&mut self, c: [f64; 2], d: [f64; 2], b: [f64; 2]) {
        let (a, c, d, b): (_, DVec2, DVec2, DVec2) = (self.courant, c.into(), d.into(), b.into());
        for i in 0..=PAS_COURBE {
            let t = i as f64 / PAS_COURBE as f64;
            let k = 1. - t;
            self.pousse(a * k * k * k + c * 3. * k * k * t + d * 3. * k * t * t + b * t * t * t);
        }
        self.courant = b;
    }
    /// Arc absolu, sens direct.
    pub fn arc(&mut self, r: f64, a0: f64, a1: f64) {
        let a = |t: f64| {
            let v = a0 + (a1 - a0) * t;
            DVec2::new(r * v.cos(), r * v.sin())
        };
        // `Path.absarc` relie le point courant par une ligne, sauf en tout début de tracé.
        let debut = a(0.);
        if !self.points.is_empty() {
            self.ligne(debut.x, debut.y);
        }
        for i in 0..=PAS_COURBE * 2 {
            self.pousse(a(i as f64 / (PAS_COURBE * 2) as f64));
        }
        self.courant = a(1.);
    }
    /// `closePath`
    pub fn ferme(&mut self) {
        if let Some(p) = self.points.first().copied()
            && p != self.courant
        {
            self.ligne(p.x, p.y);
        }
    }
    pub fn trou(&mut self, f: impl FnOnce(&mut Forme)) {
        let mut t = Forme::default();
        f(&mut t);
        self.trous.push(t.points);
    }
}
fn horaire(p: &[DVec2]) -> bool {
    let mut a = 0.;
    let mut q = p[p.len() - 1];
    for v in p {
        a += q.x * v.y - v.x * q.y;
        q = *v;
    }
    a < 0.
}
fn biseau(p: DVec2, avant: DVec2, apres: DVec2) -> DVec2 {
    let (a, b) = (p - avant, apres - p);
    let croix = a.x * b.y - a.y * b.x;
    if croix.abs() > f64::EPSILON {
        let (la, lb) = (a.length(), b.length());
        let sa = avant + DVec2::new(-a.y, a.x) / la;
        let sb = apres + DVec2::new(-b.y, b.x) / lb;
        let k = ((sb.x - sa.x) * b.y - (sb.y - sa.y) * b.x) / croix;
        let t = sa + a * k - p;
        let l = t.length_squared();
        return if l <= 2. { t } else { t / (l / 2.).sqrt() };
    }
    let e = f64::EPSILON;
    let meme = if a.x > e {
        b.x > e
    } else if a.x < -e {
        b.x < -e
    } else {
        // Math.sign(0) vaut 0.
        let s = |v: f64| if v == 0. { 0. } else { v.signum() };
        s(a.y) == s(b.y)
    };
    if meme { DVec2::new(-a.y, a.x) / a.length() } else { a / (a.length_squared() / 2.).sqrt() }
}
/// `extr` : extrusion avec biseau en trois pas, centrée en profondeur.
pub fn extr(f: impl FnOnce(&mut Forme), d: f64, bev: f64) -> Geometrie {
    let mut s = Forme::default();
    f(&mut s);
    let mut anneaux = vec![s.points];
    anneaux.append(&mut s.trous);
    // `extractPoints` ferme le contour ; `triangulateShape` retire le point en double.
    for a in &mut anneaux {
        if a.len() > 2 && a.first() == a.last() {
            a.pop();
        }
    }
    if !horaire(&anneaux[0]) {
        anneaux[0].reverse();
        for t in &mut anneaux[1..] {
            if horaire(t) {
                t.reverse();
            }
        }
    }
    let mut debuts = Vec::new();
    let mut plats: Vec<[f64; 2]> = Vec::new();
    for a in &anneaux {
        debuts.push(plats.len());
        plats.extend(a.iter().map(|p| p.to_array()));
    }
    let mut faces: Vec<u32> = Vec::new();
    let trous: Vec<u32> = debuts[1..].iter().map(|v| *v as u32).collect();
    earcut::Earcut::new().earcut(plats.iter().copied(), &trous, &mut faces);
    let pas: Vec<DVec2> = anneaux
        .iter()
        .flat_map(|a| {
            let n = a.len();
            (0..n).map(move |i| biseau(a[i], a[(i + n - 1) % n], a[(i + 1) % n]))
        })
        .collect();
    let nb = if bev > 0. { 3 } else { 0 };
    let mut couches: Vec<(f64, f64)> = Vec::new();
    let angle = |b: usize| (b as f64 / 3. * PI / 2.).sin_cos();
    couches.extend((0..nb).map(|b| (bev * angle(b).0, -bev * angle(b).1)));
    couches.extend([(bev, 0.), (bev, d)]);
    couches.extend((0..nb).rev().map(|b| (bev * angle(b).0, d + bev * angle(b).1)));
    let point = |c: usize, i: usize| {
        let p = DVec2::from(plats[i]) + pas[i] * couches[c].0;
        DVec3::new(p.x, p.y, couches[c].1)
    };
    let mut g = Geometrie::vide();
    let mut pousse = |p: DVec3, uv: [f64; 2]| {
        g.positions.push(f3(p));
        g.uv.push(uv.map(|v| v as f32));
    };
    for t in faces.as_chunks::<3>().0 {
        for i in [2, 1, 0] {
            let p = point(0, t[i] as usize);
            pousse(p, [p.x, p.y]);
        }
    }
    for t in faces.as_chunks::<3>().0 {
        for i in t {
            let p = point(couches.len() - 1, *i as usize);
            pousse(p, [p.x, p.y]);
        }
    }
    for (debut, a) in debuts.iter().zip(&anneaux) {
        for i in (0..a.len()).rev() {
            let k = (i + a.len() - 1) % a.len();
            for c in 0..couches.len() - 1 {
                let q = [
                    point(c, debut + i),
                    point(c, debut + k),
                    point(c + 1, debut + k),
                    point(c + 1, debut + i),
                ];
                let en_x = (q[0].y - q[1].y).abs() < (q[0].x - q[1].x).abs();
                for j in [0, 1, 3, 1, 2, 3] {
                    pousse(q[j], [if en_x { q[j].x } else { q[j].y }, 1. - q[j].z]);
                }
            }
        }
    }
    g.normales_lisses().translate([0., 0., -d / 2.])
}

/// Boîte aux coins ronds.
pub fn rbox(l: f64, h: f64, p: f64, r: f64, s: usize) -> Geometrie {
    let n = s * 2 + 1;
    let mut g = boite(1., 1., 1., [n; 3]).sans_index();
    for i in 0..g.positions.len() {
        let v = g.p(i);
        // Math.sign(0) vaut 0 ; n est impair, aucun sommet n'est au milieu.
        let s = v.signum();
        let v = v.normalize();
        g.positions[i] = f3(s * (DVec3::new(l, h, p) / 2. - r) + v * r);
        g.normales[i] = f3(v);
    }
    g
}

/// Quaternion de `setFromUnitVectors`.
pub fn aligne(de: DVec3, vers: DVec3) -> DQuat {
    DQuat::from_rotation_arc(de, vers)
}
pub fn euler(x: f64, y: f64, z: f64) -> DQuat {
    DQuat::from_euler(EulerRot::XYZ, x, y, z)
}

/// Portion de sphère tournée vers l'avant : support du visage. 28 pas.
pub fn patch(aw: f64, ah: f64, incline: f64) -> Geometrie {
    sphere(1., 28, 28, PI / 2. - aw, aw * 2., PI / 2. - incline - ah, ah * 2.)
}
/// Sphère poussée vers le cube.
pub fn squircle(g: Geometrie, e: f64) -> Geometrie {
    let f = |v: f64| if v == 0. { 0. } else { v.signum() * v.abs().powf(e) };
    g.deforme(|p| {
        let l = p.length();
        let v = DVec3::new(f(p.x / l), f(p.y / l), f(p.z / l));
        let a = v.abs();
        v * (l / (a.x.powf(2.6) + a.y.powf(2.6) + a.z.powf(2.6)).powf(1. / 2.6))
    })
    .normales_lisses()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nom, sommets, indices, puis sommes pondérées des indices, positions, normales et uv,
    /// relevées avec three.js r160 et les outils de `reference/ondavatar.js`.
    type Releve = (&'static str, usize, usize, f64, f64, f64, f64);
    #[rustfmt::skip]
    const RELEVES: [Releve; 20] = [
("boite", 52, 132, 9119.0, 3.105, 0.33, 143.055),
("plan", 12, 36, 603.0, 1.617, 31.62, 31.397),
("sphere", 1189, 6480, 11549600.0, -34.861, -49.801, 3279.578),
("patch", 841, 4704, 5926982.0, 2287.638, 2287.638, 2319.275),
("cyl", 196, 384, 96995.0, 4.691, 41.482, 543.21),
("cylo", 66, 192, 18753.0, 2.887, 41.132, 181.685),
("cone", 99, 216, 27446.0, -60.54, -75.551, 273.325),
("tore", 275, 1440, 592340.0, 29.405, 1.467, 759.487),
("caps", 966, 5412, 7832910.0, 21.753, 29.372, 2683.081),
("lathe", 2009, 11520, 34702080.0, 2808.961, 466.577, 5545.327),
("tube", 275, 1440, 592320.0, 659.127, 74.321, 774.899),
("tubef", 451, 2400, 1620800.0, 28.225, -44.205, 1272.826),
("octa", 24, 0, 0.0, -1.52, -4.284, 62.989),
("ico", 540, 0, 0.0, 1.131, 2.262, 1513.281),
("rbox", 1764, 0, 0.0, 15.888, 8.055, 4899.07),
("squircle", 1189, 6480, 11549600.0, -53.425, -48.887, 3279.578),
("edges", 48, 0, 0.0, 3.475, 0.0, 0.0),
("fil", 240, 0, 0.0, 1.332, 0.0, 0.0),
("extr", 996, 0, 0.0, 380.507, 1026.098, 2371.583),
("anneau", 3552, 0, 0.0, 94.055, 10.894, 7688.399),
    ];

    fn somme<const N: usize>(v: &[[f32; N]]) -> f64 {
        v.iter()
            .flatten()
            .enumerate()
            .map(|(i, x)| f64::from(*x) * (1. + (i % 7) as f64 * 0.37 + (i % 11) as f64 * 0.13))
            .sum()
    }

    #[test]
    fn memes_sommets_que_three() {
        let ligne = [[0., 0., 0.], [0.2, 0.5, 0.1], [-0.1, 0.8, 0.4], [0.3, 1., 0.]];
        let boucle = [[1., 0., 0.], [0., 0.2, 1.], [-1., 0., 0.], [0., -0.2, -1.]];
        let formes = [
            boite(1., 2., 3., [1, 2, 3]),
            plan(2., 1., 3, 2),
            ball(0.7, 40, 28),
            patch(0.6, 0.5, 0.1),
            cyl(0.3, 0.5, 1., 32),
            Cylindre { ouvert: true, ..Cylindre::new(0.3, 0.5, 1., 32) }.geo(),
            cone(0.4, 0.9, 24),
            tore(1., 0.2, 10, 24),
            caps(0.2, 0.5),
            lathe(&[[0., 0.], [0.5, 0.1], [0.6, 0.5], [0.2, 0.9], [0., 1.]], 48),
            tube(&ligne, 0.05, 24, false),
            tube(&boucle, 0.05, 40, true),
            octaedre(0.5),
            icosaedre(0.5, 2),
            rbox(1., 0.8, 0.6, 0.15, 3),
            squircle(ball(1., 40, 28), 0.78),
            aretes(&boite(1., 2., 3., [2, 2, 2]), 1.),
            fil(&icosaedre(1., 1)),
            extr(
                |s| {
                    s.va(-0.4, 0.);
                    s.quad(0., 0.6, 0.4, 0.);
                    s.ligne(0.2, -0.4);
                    s.ligne(-0.2, -0.4);
                },
                0.1,
                0.02,
            ),
            extr(
                |s| {
                    s.arc(0.5, 0., TAU);
                    s.trou(|t| t.arc(0.3, 0., -TAU));
                },
                0.2,
                0.03,
            ),
        ];
        let mut ecarts = Vec::new();
        for (g, (nom, n, ni, ix, p, no, uv)) in formes.iter().zip(RELEVES) {
            let i = g.indices.as_deref().unwrap_or(&[]);
            let si: f64 =
                i.iter().enumerate().map(|(k, v)| f64::from(*v) * (1 + k % 5) as f64).sum();
            let (gp, gn, gu) = (somme(&g.positions), somme(&g.normales), somme(&g.uv));
            let ok = g.positions.len() == n
                && i.len() == ni
                && si == ix
                && (gn - no).abs() < 0.05
                // Les faces plates des extrusions sont découpées en d'autres triangles.
                && (matches!(nom, "extr" | "anneau")
                    || (gp - p).abs() < 0.02 && (gu - uv).abs() < 0.02);
            if !ok {
                ecarts.push(format!(
                    "{nom}: {} {} {si} {gp:.3} {gn:.3} {gu:.3} au lieu de {n} {ni} {ix} {p} {no} {uv}",
                    g.positions.len(),
                    i.len()
                ));
            }
        }
        assert!(ecarts.is_empty(), "{}", ecarts.join("\n"));
    }
}
