//! Toile 2D : la part de l'API `canvas` dont la référence se sert, sur `tiny-skia`.
use std::sync::Arc;

use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient,
    Mask, Paint, Path, PathBuilder, Pattern, Pixmap, Point, RadialGradient, Rect, Shader,
    SpreadMode, Stroke, StrokeDash, Transform,
};

use crate::{
    couleur::C,
    graphe::{Filtre, Texture, numero},
};

/// Couleur sRGB et opacité.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Teinte(pub C, pub f64);
impl From<C> for Teinte {
    fn from(c: C) -> Self {
        Self(c, 1.)
    }
}
impl Teinte {
    fn skia(self, alpha: f64) -> Color {
        let [r, v, b] = self.0.canaux();
        let a = (self.1 * alpha).clamp(0., 1.) as f32;
        let n = |v: u8| f32::from(v) / 255.;
        Color::from_rgba(n(r), n(v), n(b), a).unwrap_or(Color::BLACK)
    }
}

#[derive(Clone)]
pub enum Encre {
    Unie(Teinte),
    /// x0, y0, x1, y1
    Droite([f64; 4], Vec<(f64, Teinte)>),
    /// x0, y0, r0, x1, y1, r1
    Ronde([f64; 6], Vec<(f64, Teinte)>),
    Motif(Arc<Pixmap>),
}
impl From<C> for Encre {
    fn from(c: C) -> Self {
        Self::Unie(c.into())
    }
}
impl From<u32> for Encre {
    fn from(c: u32) -> Self {
        C(c).into()
    }
}
impl From<Teinte> for Encre {
    fn from(c: Teinte) -> Self {
        Self::Unie(c)
    }
}
impl From<(u32, f64)> for Encre {
    fn from((c, a): (u32, f64)) -> Self {
        Self::Unie(Teinte(C(c), a))
    }
}

/// Tracé réutilisable (`Path2D`), noté dans le repère de la toile entière.
#[derive(Clone, Default)]
pub struct Trace {
    b: Option<PathBuilder>,
    courant: Option<(f32, f32)>,
}

#[derive(Clone)]
struct Etat {
    ts: Transform,
    fond: Encre,
    trait_: Encre,
    epaisseur: f64,
    rond: bool,
    alpha: f64,
    tirets: Option<[f64; 2]>,
    masque: Option<Arc<Mask>>,
    multiplie: bool,
    /// `shadowColor` et `shadowBlur`.
    ombre: Option<(C, f64)>,
}

pub struct Toile {
    pix: Pixmap,
    e: Etat,
    pile: Vec<Etat>,
    chemin: Trace,
}

impl Toile {
    pub fn new(l: u32, h: u32) -> Self {
        // Toutes les tailles viennent du code et sont non nulles.
        let pix = Pixmap::new(l.max(1), h.max(1)).unwrap_or_else(|| unreachable!("toile {l}×{h}"));
        Self {
            pix,
            e: Etat {
                ts: Transform::identity(),
                fond: 0.into(),
                trait_: 0.into(),
                epaisseur: 1.,
                rond: false,
                alpha: 1.,
                tirets: None,
                masque: None,
                multiplie: false,
                ombre: None,
            },
            pile: Vec::new(),
            chemin: Trace::default(),
        }
    }
    pub fn largeur(&self) -> u32 {
        self.pix.width()
    }
    pub fn hauteur(&self) -> u32 {
        self.pix.height()
    }
    pub fn motif(self) -> Arc<Pixmap> {
        Arc::new(self.pix)
    }
    /// Pixels RVBA, alpha non prémultiplié.
    pub fn pixels(&self) -> Vec<u8> {
        self.pix
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect()
    }
    /// `tex` de la référence. `rep` vaut sur la `Carte` ; ici, il dit seulement si l'image se répète.
    pub fn texture(&self, srgb: bool, repete: bool, filtre: Filtre) -> Texture {
        Texture {
            id: numero(),
            version: 0,
            largeur: self.largeur(),
            hauteur: self.hauteur(),
            pixels: Arc::new(self.pixels()),
            srgb,
            repete,
            filtre,
        }
    }

    pub fn garde(&mut self) {
        self.pile.push(self.e.clone());
    }
    pub fn rend(&mut self) {
        if let Some(e) = self.pile.pop() {
            self.e = e;
        }
    }
    pub fn fond(&mut self, c: impl Into<Encre>) {
        self.e.fond = c.into();
    }
    pub fn encre(&mut self, c: impl Into<Encre>) {
        self.e.trait_ = c.into();
    }
    pub fn epais(&mut self, l: f64) {
        self.e.epaisseur = l;
    }
    /// Bouts et angles ronds.
    pub fn rond(&mut self) {
        self.e.rond = true;
    }
    pub fn alpha(&mut self, a: f64) {
        self.e.alpha = a;
    }
    pub fn tirets(&mut self, t: Option<[f64; 2]>) {
        self.e.tirets = t;
    }
    pub fn multiplie(&mut self) {
        self.e.multiplie = true;
    }
    pub fn ombre(&mut self, o: Option<(C, f64)>) {
        self.e.ombre = o;
    }
    pub fn deplace(&mut self, x: f64, y: f64) {
        self.e.ts = self.e.ts.pre_translate(x as f32, y as f32);
    }
    pub fn tourne(&mut self, a: f64) {
        self.e.ts = self.e.ts.pre_rotate(a.to_degrees() as f32);
    }
    pub fn echelle(&mut self, x: f64, y: f64) {
        self.e.ts = self.e.ts.pre_scale(x as f32, y as f32);
    }

    pub fn commence(&mut self) {
        self.chemin = Trace::default();
    }
    pub fn prend(&mut self) -> Trace {
        std::mem::take(&mut self.chemin)
    }
    pub fn reprend(&mut self, t: &Trace) {
        self.chemin = t.clone();
    }
    fn pt(&self, x: f64, y: f64) -> Point {
        let mut p = Point::from_xy(x as f32, y as f32);
        self.e.ts.map_point(&mut p);
        p
    }
    fn b(&mut self) -> &mut PathBuilder {
        self.chemin.b.get_or_insert_with(PathBuilder::new)
    }
    pub fn va(&mut self, x: f64, y: f64) {
        let p = self.pt(x, y);
        self.b().move_to(p.x, p.y);
        self.chemin.courant = Some((p.x, p.y));
    }
    pub fn ligne(&mut self, x: f64, y: f64) {
        if self.chemin.courant.is_none() {
            return self.va(x, y);
        }
        let p = self.pt(x, y);
        self.b().line_to(p.x, p.y);
        self.chemin.courant = Some((p.x, p.y));
    }
    pub fn quad(&mut self, cx: f64, cy: f64, x: f64, y: f64) {
        if self.chemin.courant.is_none() {
            self.va(cx, cy);
        }
        let (c, p) = (self.pt(cx, cy), self.pt(x, y));
        self.b().quad_to(c.x, c.y, p.x, p.y);
        self.chemin.courant = Some((p.x, p.y));
    }
    pub fn cubique(&mut self, c: [f64; 2], d: [f64; 2], p: [f64; 2]) {
        if self.chemin.courant.is_none() {
            self.va(c[0], c[1]);
        }
        let (c, d, p) = (self.pt(c[0], c[1]), self.pt(d[0], d[1]), self.pt(p[0], p[1]));
        self.b().cubic_to(c.x, c.y, d.x, d.y, p.x, p.y);
        self.chemin.courant = Some((p.x, p.y));
    }
    pub fn ferme(&mut self) {
        if self.chemin.courant.is_some() {
            self.b().close();
        }
    }
    /// `ellipse(x, y, a, b, rot, a0, a1)`, sens horaire à l'écran. Au-delà d'un tour : un tour.
    #[allow(clippy::too_many_arguments)]
    pub fn ellipse(&mut self, x: f64, y: f64, a: f64, b: f64, rot: f64, a0: f64, a1: f64) {
        use std::f64::consts::{FRAC_PI_2, TAU};
        let ecart = (a1 - a0).clamp(-TAU, TAU);
        let n = (ecart.abs() / FRAC_PI_2 - 1e-9).ceil().max(1.);
        let pas = ecart / n;
        let k = 4. / 3. * (pas / 4.).tan();
        let (s, c) = rot.sin_cos();
        let vers = |u: f64, v: f64| [x + u * a * c - v * b * s, y + u * a * s + v * b * c];
        let p = vers(a0.cos(), a0.sin());
        self.ligne(p[0], p[1]);
        for i in 0..n as usize {
            let t0 = a0 + pas * i as f64;
            let t1 = t0 + pas;
            let ((s0, c0), (s1, c1)) = (t0.sin_cos(), t1.sin_cos());
            self.cubique(
                vers(c0 - k * s0, s0 + k * c0),
                vers(c1 + k * s1, s1 - k * c1),
                vers(c1, s1),
            );
        }
    }
    pub fn arc(&mut self, x: f64, y: f64, r: f64, a0: f64, a1: f64) {
        self.ellipse(x, y, r, r, 0., a0, a1);
    }
    pub fn rect(&mut self, x: f64, y: f64, l: f64, h: f64) {
        self.va(x, y);
        self.ligne(x + l, y);
        self.ligne(x + l, y + h);
        self.ligne(x, y + h);
        self.ferme();
    }
    pub fn rect_rond(&mut self, x: f64, y: f64, l: f64, h: f64, r: f64) {
        use std::f64::consts::{FRAC_PI_2, PI};
        let r = r.min(l / 2.).min(h / 2.);
        self.va(x + r, y);
        self.ligne(x + l - r, y);
        self.arc(x + l - r, y + r, r, -FRAC_PI_2, 0.);
        self.ligne(x + l, y + h - r);
        self.arc(x + l - r, y + h - r, r, 0., FRAC_PI_2);
        self.ligne(x + r, y + h);
        self.arc(x + r, y + h - r, r, FRAC_PI_2, PI);
        self.ligne(x, y + r);
        self.arc(x + r, y + r, r, PI, PI * 1.5);
        self.ferme();
    }

    /// Le chemin, ramené dans le repère courant pour que la plume et les dégradés le suivent.
    fn local(&self) -> Option<Path> {
        let p = self.chemin.b.clone()?.finish()?;
        p.transform(self.e.ts.invert()?)
    }
    fn peint(&mut self, trace: Option<&Path>, contour: Option<&Stroke>, encre: &Encre) {
        let Some(trace) = trace else { return };
        let alpha = self.e.alpha;
        let arrets = |v: &[(f64, Teinte)]| -> Vec<GradientStop> {
            v.iter().map(|(p, c)| GradientStop::new(*p as f32, c.skia(alpha))).collect()
        };
        let p = |x: f64, y: f64| Point::from_xy(x as f32, y as f32);
        let ident = Transform::identity();
        let shader = match encre {
            Encre::Unie(c) => Some(Shader::SolidColor(c.skia(alpha))),
            Encre::Droite([x0, y0, x1, y1], a) => {
                LinearGradient::new(p(*x0, *y0), p(*x1, *y1), arrets(a), SpreadMode::Pad, ident)
            }
            Encre::Ronde([x0, y0, r0, x1, y1, r1], a) => RadialGradient::new(
                p(*x0, *y0),
                *r0 as f32,
                p(*x1, *y1),
                *r1 as f32,
                arrets(a),
                SpreadMode::Pad,
                ident,
            ),
            Encre::Motif(m) => Some(Pattern::new(
                (**m).as_ref(),
                SpreadMode::Repeat,
                FilterQuality::Nearest,
                alpha as f32,
                ident,
            )),
        };
        let Some(shader) = shader else { return };
        let (ts, masque) = (self.e.ts, self.e.masque.as_deref());
        if let Some((c, flou)) = self.e.ombre
            && let Some(mut calque) = Pixmap::new(self.largeur(), self.hauteur())
        {
            let shader = Shader::SolidColor(Teinte::from(c).skia(alpha));
            let peinture = Paint { shader, anti_alias: true, ..Paint::default() };
            match contour {
                Some(s) => calque.stroke_path(trace, &peinture, s, ts, None),
                None => calque.fill_path(trace, &peinture, FillRule::Winding, ts, None),
            }
            // L'écart type d'une ombre de canvas vaut la moitié de `shadowBlur`.
            floute(&mut calque, flou / 2.);
            self.pix.draw_pixmap(0, 0, calque.as_ref(), &Default::default(), ident, masque);
        }
        let peinture = Paint {
            shader,
            blend_mode: if self.e.multiplie { BlendMode::Multiply } else { BlendMode::SourceOver },
            anti_alias: true,
            ..Paint::default()
        };
        match contour {
            Some(s) => self.pix.stroke_path(trace, &peinture, s, ts, masque),
            None => self.pix.fill_path(trace, &peinture, FillRule::Winding, ts, masque),
        }
    }
    pub fn remplit(&mut self) {
        let (p, e) = (self.local(), self.e.fond.clone());
        self.peint(p.as_ref(), None, &e);
    }
    pub fn trace(&mut self) {
        let s = Stroke {
            width: self.e.epaisseur as f32,
            miter_limit: 10.,
            line_cap: if self.e.rond { LineCap::Round } else { LineCap::Butt },
            line_join: if self.e.rond { LineJoin::Round } else { LineJoin::Miter },
            dash: self.e.tirets.and_then(|t| StrokeDash::new(t.map(|v| v as f32).to_vec(), 0.)),
        };
        let (p, e) = (self.local(), self.e.trait_.clone());
        self.peint(p.as_ref(), Some(&s), &e);
    }
    /// `clip` : le chemin réduit la zone peinte jusqu'au prochain `rend`.
    pub fn decoupe(&mut self) {
        self.masque(FillRule::Winding);
    }
    /// `clip('evenodd')`
    pub fn decoupe_pair(&mut self) {
        self.masque(FillRule::EvenOdd);
    }
    fn masque(&mut self, regle: FillRule) {
        let Some(p) = self.chemin.b.clone().and_then(PathBuilder::finish) else { return };
        let id = Transform::identity();
        let masque = match &self.e.masque {
            Some(m) => {
                let mut m = (**m).clone();
                m.intersect_path(&p, regle, true, id);
                m
            }
            None => {
                let Some(mut m) = Mask::new(self.largeur(), self.hauteur()) else { return };
                m.fill_path(&p, regle, true, id);
                m
            }
        };
        self.e.masque = Some(Arc::new(masque));
    }
    pub fn remplit_rect(&mut self, x: f64, y: f64, l: f64, h: f64) {
        let r = Rect::from_ltrb(
            x.min(x + l) as f32,
            y.min(y + h) as f32,
            x.max(x + l) as f32,
            y.max(y + h) as f32,
        );
        let e = self.e.fond.clone();
        self.peint(r.map(PathBuilder::from_rect).as_ref(), None, &e);
    }
    pub fn vide(&mut self) {
        self.pix.fill(Color::TRANSPARENT);
    }
    /// `drawImage` sans lissage : `src` et `dst` valent x, y, largeur, hauteur.
    pub fn image_proche(&mut self, image: &[[u8; 4]], l: usize, src: [f64; 4], dst: [f64; 4]) {
        let h = image.len() / l.max(1);
        let (w, haut) = (i64::from(self.largeur()), i64::from(self.hauteur()));
        let borne = |v: f64, max: i64| ((v - 0.5).ceil() as i64).clamp(0, max);
        for y in borne(dst[1], haut)..borne(dst[1] + dst[3], haut) {
            let v = src[1] + (y as f64 + 0.5 - dst[1]) / dst[3] * src[3];
            for x in borne(dst[0], w)..borne(dst[0] + dst[2], w) {
                let u = src[0] + (x as f64 + 0.5 - dst[0]) / dst[2] * src[2];
                if u < 0. || v < 0. || u as usize >= l || v as usize >= h {
                    continue;
                }
                let c = image[v as usize * l + u as usize];
                if c[3] == 0 {
                    continue;
                }
                let p = tiny_skia::ColorU8::from_rgba(c[0], c[1], c[2], 255).premultiply();
                self.pix.pixels_mut()[(y * w + x) as usize] = p;
            }
        }
    }
}

/// Flou gaussien, en trois moyennes glissantes par axe.
fn floute(p: &mut Pixmap, ecart: f64) {
    let (l, h) = (p.width() as usize, p.height() as usize);
    let r = ((ecart * ecart * 4. + 1.).sqrt() / 2.).round() as usize;
    let mut ligne = Vec::new();
    let v = p.data_mut();
    for (n, pas, lignes, saut) in [(l, 4, h, l * 4), (h, l * 4, l, 4)] {
        for i in 0..lignes {
            for c in 0..4 {
                let debut = i * saut + c;
                for _ in 0..3 {
                    ligne.clear();
                    ligne.extend((0..n).map(|j| u32::from(v[debut + j * pas])));
                    let mut somme: u32 = ligne.iter().take(r).sum();
                    for j in 0..n {
                        somme += ligne.get(j + r).copied().unwrap_or(0);
                        v[debut + j * pas] = (somme as f64 / (2 * r + 1) as f64).round() as u8;
                        somme -= if j >= r { ligne[j - r] } else { 0 };
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(t: &Toile, x: usize, y: usize) -> [u8; 4] {
        let p = t.pixels();
        let i = (y * t.largeur() as usize + x) * 4;
        [p[i], p[i + 1], p[i + 2], p[i + 3]]
    }

    #[test]
    fn repere_masque_et_plume() {
        let mut t = Toile::new(64, 64);
        t.garde();
        t.deplace(32., 32.);
        t.echelle(2., 1.);
        t.commence();
        t.ellipse(0., 0., 10., 10., 0., 0., 7.);
        t.decoupe();
        t.fond(0xff0000);
        t.remplit_rect(-32., -32., 64., 64.);
        t.rend();
        assert_eq!(pixel(&t, 32, 32), [255, 0, 0, 255]);
        assert_eq!(pixel(&t, 50, 32), [255, 0, 0, 255], "élargi deux fois");
        assert_eq!(pixel(&t, 32, 50), [0; 4], "hors du masque");
        // La plume suit l'échelle, comme un canvas.
        t.garde();
        t.echelle(4., 4.);
        t.commence();
        t.va(0., 14.);
        t.ligne(16., 14.);
        t.epais(1.);
        t.encre(0x0000ff);
        t.trace();
        t.rend();
        assert_eq!(pixel(&t, 5, 57), [0, 0, 255, 255]);
        assert_eq!(pixel(&t, 5, 60), [0; 4]);
    }
}
