//! La famille Pixel de `reference/ondavatar.js` : une image de 80 × 78 points, sans volume.
use std::{
    collections::HashMap,
    f64::consts::{PI, TAU},
    sync::Arc,
};

use protocole::{
    Bouche, Chapeau, Extra, Finition, FormeTete, Motif, Nez, Oreilles, Signature, Sourcils, Tenue,
    Yeux,
};

use crate::{
    atelier::{Kit, Q, R},
    couleur::{BLANC, C, Rng, dark, light, mix},
    familles::{Bati, Eclairage},
    geometrie as geo,
    graphe::*,
    toile::Toile,
};

pub const L: usize = 80;
pub const H: usize = 78;
const K: C = C(0x1c0b2c);

struct Grille {
    col: Vec<Option<C>>,
    rampes: HashMap<C, [C; 4]>,
    fin: Finition,
    contour: C,
}
#[derive(Clone, Copy)]
struct Oval {
    n: f64,
    t: f64,
    nl: bool,
}
const ROND: Oval = Oval { n: 2., t: 0., nl: false };
const NU: Oval = Oval { n: 2., t: 0., nl: true };

impl Grille {
    fn rampe(&mut self, c: C) -> [C; 4] {
        let fin = self.fin;
        *self.rampes.entry(c).or_insert_with(|| {
            let clair = C(if fin == Finition::Or { 0xffffff } else { 0xfff6c8 });
            let k = if fin == Finition::Normal { 0.42 } else { 0.65 };
            [mix(c, C(0x24104a), 0.58), mix(c, C(0x3a1a6a), 0.28), c, mix(c, clair, k)]
        })
    }
    fn i(x: f64, y: f64) -> Option<usize> {
        let (x, y) = (x.floor(), y.floor());
        (x >= 0. && y >= 0. && x < L as f64 && y < H as f64).then(|| y as usize * L + x as usize)
    }
    fn px(&mut self, x: f64, y: f64, c: C) {
        if let Some(i) = Self::i(x, y) {
            self.col[i] = Some(c);
        }
    }
    fn lit(&self, x: f64, y: f64) -> Option<C> {
        Self::i(x, y).and_then(|i| self.col[i])
    }
    /// Un point déjà peint, hors contour.
    fn plein(&self, x: f64, y: f64) -> bool {
        self.lit(x, y).is_some_and(|c| c != self.contour)
    }
    fn ell(&mut self, x: f64, y: f64, rx: f64, ry: f64, c: C, o: Oval) {
        self.ell_f(x, y, rx, ry, |_, _, _| c, o);
    }
    fn ell_f(
        &mut self,
        ex: f64,
        ey: f64,
        rx: f64,
        ry: f64,
        m: impl Fn(f64, f64, i32) -> C,
        o: Oval,
    ) {
        const TRAME: [f64; 4] = [0., 2., 3., 1.];
        let mut y = (ey - ry - 1.).floor();
        while y <= ey + ry + 1. {
            let mut x = (ex - rx - 2.).floor();
            while x <= ex + rx + 2. {
                let v = (y + 0.5 - ey) / ry;
                let k = 1. + o.t * v;
                let u = (x + 0.5 - ex) / (rx * k);
                if u.abs().powf(o.n) + v.abs().powf(o.n) < 1. {
                    let q = self.rampe(m(u, v, y as i32));
                    let l = -u * 0.55 - v * 0.7
                        + (1. - u * u * 0.8 - v * v * 0.8).max(0.).sqrt() * 0.35;
                    let t = TRAME[((y as i32 & 1) * 2 + (x as i32 & 1)) as usize];
                    let z = (l + 0.62) * 2.35 + (t / 4. - 0.4) * 0.5;
                    self.px(x, y, q[z.floor().clamp(0., 3.) as usize]);
                } else if !o.nl {
                    let u = (x + 0.5 - ex) / (rx * k + 1.);
                    let v = (y + 0.5 - ey) / (ry + 1.);
                    if u.abs().powf(o.n) + v.abs().powf(o.n) < 1. {
                        self.px(x, y, self.contour);
                    }
                }
                x += 1.;
            }
            y += 1.;
        }
    }
    fn tri(&mut self, [a, b, c]: [[f64; 2]; 3], m: C) {
        let q = self.rampe(m);
        let e = |a: [f64; 2], b: [f64; 2], x: f64, y: f64| {
            (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
        };
        let s = if e(a, b, c[0], c[1]) < 0. { -1. } else { 1. };
        let dans = |x: f64, y: f64| {
            e(a, b, x, y) * s >= 0. && e(b, c, x, y) * s >= 0. && e(c, a, x, y) * s >= 0.
        };
        for passe in 0..2 {
            for y in 0..H {
                for x in 0..L {
                    let (fx, fy) = (x as f64, y as f64);
                    let (px, py) = (fx + 0.5, fy + 0.5);
                    if passe == 0 {
                        if dans(px + 1., py)
                            || dans(px - 1., py)
                            || dans(px, py + 1.)
                            || dans(px, py - 1.)
                        {
                            self.px(fx, fy, self.contour);
                        }
                    } else if dans(px, py) {
                        self.px(fx, fy, if dans(px + 1.6, py + 1.2) { q[2] } else { q[1] });
                    }
                }
            }
        }
    }
    fn rect(&mut self, x0: f64, y0: f64, w: i32, h: i32, m: C, nl: bool) {
        let q = self.rampe(m);
        for y in -1..=h {
            for x in -1..=w {
                let (bx, by) = (x < 0 || x == w, y < 0 || y == h);
                if (bx || by) && (nl || bx && by) {
                    continue;
                }
                let c = if bx || by {
                    self.contour
                } else if y == 0 {
                    q[3]
                } else if f64::from(x) > f64::from(w) * 0.7 || y == h - 1 {
                    q[1]
                } else {
                    q[2]
                };
                self.px(x0 + f64::from(x), y0 + f64::from(y), c);
            }
        }
    }
}

fn motif_oeil(y: Option<Yeux>) -> &'static [&'static str] {
    match y {
        None => &["......", "......", "......", "K....K", "KKKKKK", ".KKKK.", "......", "......"],
        Some(y) => match y {
            Yeux::Perles => {
                &[".KKKK.", "KWWKKK", "KWWKKK", "KKKKKK", "KKKKKK", "KKKKWK", "KKKKKK", ".KKKK."]
            }
            Yeux::Ronds => {
                &[".KKKK.", "KWWWWK", "KWKKKK", "KWKWKK", "KWKKKK", "KWKKKK", "KWWWWK", ".KKKK."]
            }
            Yeux::Iris => {
                &[".KKKK.", "KWWKKK", "KWWKKK", "KKKKKK", "KIIIIK", "KIIIWK", "KLLLLK", ".KKKK."]
            }
            Yeux::Blases => {
                &["......", "......", "KKKKKK", "KWKKWK", "KWKKWK", "KWKKWK", ".KKKK.", "......"]
            }
            Yeux::Contents => {
                &["......", "..KK..", ".KKKK.", "KK..KK", "K....K", "......", "......", "......"]
            }
            Yeux::Cils => {
                &["K.K..K", ".KKKK.", "KWWKKK", "KWWKKK", "KKKKKK", "KKKKWK", "KKKKKK", ".KKKK."]
            }
            Yeux::Boutons => {
                &[".KKKK.", "KIIIIK", "KIKIKK", "KIIIIK", "KIIIIK", "KIKIKK", "KIIIIK", ".KKKK."]
            }
            Yeux::Etoiles => {
                &["......", "..YY..", "..YY..", "YYYYYY", ".YYYY.", ".YYYY.", "YY..YY", "......"]
            }
            Yeux::Fous => {
                &[".KKKK.", "KWWWWK", "KWWWWK", "KWWWWK", "KWWKKK", "KWWKKK", "KWWWWK", ".KKKK."]
            }
            Yeux::Cyclope => &[
                "..KKKKK..",
                ".KWWWWWK.",
                "KWWIIIWWK",
                "KWIWWKIWK",
                "KWIWKKIWK",
                "KWIKKKIWK",
                "KWWIIIWWK",
                ".KWWWWWK.",
                "..KKKKK..",
            ],
        },
    }
}

/// `draw2d` : l'image de 80 × 78 points, RVBA, et la hauteur du dessus de la tête.
pub fn dessine(r: &R, st: &Q, flammes: bool) -> (Vec<[u8; 4]>, f64) {
    let (c1, c2, c3) = (r.c1, r.c2, r.c3);
    let mut g = Grille {
        col: vec![None; L * H],
        rampes: HashMap::new(),
        fin: r.fin,
        contour: mix(c1, C(0x170826), 0.84),
    };
    let g = &mut g;
    let cx = 40.;
    let (t, talk) = (st.t, st.talk);
    // Math.round : la moitié va vers le haut.
    let rnd = |v: f64| (v + 0.5).floor();
    let up = rnd((t * 3.4).sin() * 0.5 + 0.5);
    let mut rd = Rng::new(3);
    let (hx, hyr, n, tp) = match r.tete {
        FormeTete::Large => (18., 13.5, 2., 0.),
        FormeTete::Haute => (14., 17., 2., 0.),
        FormeTete::Carree => (16., 14., 4.5, 0.),
        FormeTete::Poire => (17., 15., 2.1, 0.16),
    };
    let hxi = hx as i32;
    let hy = 55. - hyr + up;
    let top = hy - hyr;
    let habille = r.habille();
    let cote = |s: f64| r.cote(s);

    // ---- dos : ailes, cape, queue ----
    let fl = rnd((t * 6.8).sin() * 3.);
    for s in [-1., 1.] {
        if r.sig == Signature::Dragon {
            let wm = mix(c1, C(0xff7a9a), 0.5);
            g.tri(
                [[cx + s * 8., 50. + up], [cx + s * 29., 31. + fl + up], [cx + s * 19., 54. + up]],
                wm,
            );
            g.tri(
                [[cx + s * 9., 49. + up], [cx + s * 31., 45. + fl + up], [cx + s * 16., 59. + up]],
                wm,
            );
        }
        if r.sig == Signature::Ange {
            for i in (0..4).rev() {
                let c = if i % 2 == 1 { C(0xdfe8ff) } else { BLANC };
                let i = f64::from(i);
                let y = 48. + i * 2.6 + up + fl * (i / 3.) * 0.7;
                g.ell(cx + s * (15. + i * 3.6), y, 4.4 - i * 0.4, 6.4 - i * 0.7, c, ROND);
            }
        }
    }
    if r.tenue == Tenue::Cape {
        let sw = rnd((t * 2.4).sin() * 1.5);
        let q = g.rampe(c3);
        for y in 53..69 {
            let v = f64::from(y - 53);
            let l = 10. + v * 0.62;
            let mut x = -l - 1.;
            while x <= l + 1. {
                let c = if x.abs() > l || y == 68 {
                    g.contour
                } else if ((x + 40.).floor() as i32 % 6) < 2 {
                    q[1]
                } else {
                    q[2]
                };
                g.px(cx + x + sw * v / 16., f64::from(y), c);
                x += 1.;
            }
        }
    }
    let tw = rnd((t * 3.4).sin() * 1.4);
    let et = r.oreilles;
    match et {
        Oreilles::Cornes | Oreilles::Antennes | Oreilles::Rien => {
            for i in 0..7 {
                let i = f64::from(i);
                let y = 64. - i * i * 0.28 + if i > 4. { tw } else { 0. };
                g.ell(cx + 9. + i * 2.6, y, 4.4 - i * 0.45, 3.8 - i * 0.38, cote(1.), ROND);
            }
            g.tri([[cx + 24., 55. + tw], [cx + 31., 47. + tw], [cx + 30., 57. + tw]], c3);
        }
        Oreilles::Pointues => {
            g.ell(cx + 15., 61., 6., 4.5, cote(1.), ROND);
            g.ell(cx + 21., 55. + tw, 5.5, 7., cote(1.), ROND);
            g.ell(cx + 22.5, 48. + tw, 3.4, 4., c2, NU);
        }
        _ => g.ell(cx + 13., 61., 4.6, 4.6, c2, ROND),
    }

    // ---- corps ----
    let bm = |u: f64, _: f64, y: i32| match r.tenue {
        Tenue::Raye if (y - up as i32) % 4 < 2 => c3,
        Tenue::Raye => C(0xfff8ea),
        Tenue::Combi => c3,
        _ => cote(u),
    };
    g.ell_f(cx, 60., 11., 8.6, bm, ROND);
    if !habille && r.motif == Motif::Clair {
        g.ell(cx, 61.5, 7., 6.2, c2, NU);
    }
    if r.tenue == Tenue::Combi {
        for y in 54..68 {
            g.px(cx, f64::from(y), BLANC);
        }
        for y in -3..3 {
            for x in -3..3 {
                g.px(cx + 5. + f64::from(x), 59. + f64::from(y), BLANC);
            }
        }
        for [x, y] in [[4., 57.], [5., 57.], [6., 57.], [6., 58.], [5., 59.], [5., 60.]] {
            g.px(cx + x, y, K);
        }
    }
    for s in [-1., 1.] {
        g.ell(cx + s * 7.5, 66.4, 5., 2.8, cote(s), ROND);
        for i in [-3., 0., 3.] {
            g.px(cx + s * 7.5 + i, 67., BLANC);
        }
        let wv = if s > 0. { rnd((t * 5.).sin() * 2.) } else { 0. };
        let y = if s > 0. { 54. - wv } else { 60. } + up * 0.5;
        g.ell(cx + s * 12.5, y, 3.2, 3.8, if habille { c3 } else { cote(s) }, ROND);
        if habille {
            let y = if s > 0. { 51. - wv } else { 63. } + up * 0.5;
            g.ell(cx + s * 13., y, 2.2, 2., cote(s), NU);
        }
    }

    // ---- oreilles, derrière la tête ----
    use Chapeau as Ch;
    let grand =
        matches!(r.chapeau, Ch::Casquette | Ch::Bonnet | Ch::Haut | Ch::Sorcier | Ch::Course);
    let eo = if grand { 1. } else { 0.7 };
    for s in [-1., 1.] {
        let ax = cx + s * hx * eo;
        let ay = top + hyr * if grand { 0.5 } else { 0.34 };
        let c = cote(s);
        let inn = mix(c2, C(0xff8fb0), 0.4);
        match et {
            Oreilles::Pointues => {
                g.tri([[ax - s * 7., ay + 2.], [ax + s * 3., ay - 14.], [ax + s * 6., ay + 7.]], c);
                g.tri(
                    [[ax - s * 3., ay + 1.], [ax + s * 2.4, ay - 8.], [ax + s * 3.4, ay + 4.]],
                    inn,
                );
            }
            Oreilles::Ours => {
                g.ell(ax, ay - 3., 5.4, 5.4, c, ROND);
                g.ell(ax, ay - 2.4, 2.8, 2.8, inn, NU);
            }
            Oreilles::Lapin => {
                let by = if s > 0. { tw } else { 0. };
                g.ell(ax - s * 4., ay - 12. + by, 4., 12., c, ROND);
                g.ell(ax - s * 4., ay - 11. + by, 1.8, 8., inn, NU);
            }
            Oreilles::Tombantes => {
                let y = hy - 1. + if s > 0. { tw * 0.5 } else { 0. };
                g.ell(cx + s * (hx + 0.5), y, 4.6, 10., mix(c, C(0x3a1a6a), 0.16), ROND);
            }
            Oreilles::Cornes => g.tri(
                [[ax - s * 5., ay + 3.], [ax + s * 7., ay - 14.], [ax + s * 3., ay + 6.]],
                C(0xfff0d2),
            ),
            Oreilles::Belier => {
                for i in 0..16 {
                    let i = f64::from(i);
                    let (a, q) = (i / 16. * 5., 6.5 * (1. - i / 16. * 0.7));
                    let x = cx + s * (hx + 1. + i * 0.12);
                    let y = hy - 4. - f64::cos(a) * q;
                    g.ell(x, y, 3.2 - i * 0.13, 3. - i * 0.12, C(0xffe2b0), ROND);
                }
            }
            Oreilles::Antennes => {
                for i in 0..9 {
                    let i = f64::from(i);
                    let x = ax - s * 4. + s * i * 0.45;
                    g.px(x, ay - i * 1.3, g.contour);
                    g.px(x + 1., ay - i * 1.3, g.contour);
                }
                g.ell(ax + s * 0.5, ay - 13., 2.8, 2.8, c3, ROND);
            }
            Oreilles::Rien => {}
        }
    }

    // ---- tête et motif ----
    let taches = [
        [-0.55, -0.45, 0.3],
        [0.6, 0.1, 0.26],
        [0.1, -0.75, 0.24],
        [-0.75, 0.4, 0.2],
        [0.55, -0.6, 0.16],
    ];
    let peau = |u: f64, v: f64, _: i32| {
        let seconde = match r.motif {
            Motif::Moitie => u > 0.,
            Motif::Clair => u * u / 0.4 + (v - 0.62).powi(2) / 0.3 < 1.,
            Motif::Taches => taches.iter().any(|[a, b, q]| (u - a).hypot(v - b) < *q),
            Motif::Tigre => {
                v < -0.42 && u.abs() < 0.5 && ((u + 0.56) * 9.).floor() as i32 % 3 == 1
                    || u.abs() > 0.68 && ((v + 1.) * 7.).floor() as i32 % 3 == 1
            }
            Motif::Uni => false,
        };
        if seconde { c2 } else { c1 }
    };
    g.ell_f(cx, hy, hx, hyr, peau, Oval { n, t: tp, nl: false });
    if r.fin == Finition::Cosmos {
        for i in 0..60 {
            let (x, y) = (rd.tire() * L as f64, rd.tire() * H as f64);
            if g.plein(x, y) {
                g.px(x, y, if i % 3 > 0 { BLANC } else { C(0xff9df0) });
            }
        }
    }
    if matches!(r.fin, Finition::Or | Finition::Holo | Finition::Givre) {
        let sw = (t * 22.) % 130. - 25.;
        for y in 0..H {
            for x in 0..L {
                let (x, y) = (x as f64, y as f64);
                let Some(q) = g.lit(x, y).filter(|c| *c != g.contour) else { continue };
                if r.fin == Finition::Holo {
                    let arc = [0xff8ad0, 0xffe27a, 0x8affc8, 0x7ab8ff, 0xc48aff];
                    let i = ((x + y + t * 8.) / 5.).floor().rem_euclid(5.) as usize;
                    g.px(x, y, mix(q, C(arc[i]), 0.34));
                }
                let d = x + y * 0.6 - sw;
                if d > 0. && d < 4. {
                    g.px(x, y, mix(q, BLANC, 0.6));
                }
            }
        }
    }

    // ---- visage ----
    let ex = 9. + f64::from(r.ye) + if r.tete == FormeTete::Haute { -2. } else { 0. };
    let ey = rnd(hy - 1. - f64::from(r.yh) * 1.2);
    let ny = rnd(hy + 4. - f64::from(r.nh) * 0.8);
    let ek = 1. + f64::from(r.yt) * 0.13;
    let ty = if st.blink && r.yeux != Yeux::Contents { None } else { Some(r.yeux) };
    let q3 = g.rampe(c3);
    if r.extra == Extra::Masque {
        for y in -6..=5 {
            for x in -hxi - 3..=hxi + 3 {
                let (fx, fy) = (f64::from(x), f64::from(y));
                if fx.abs() + fy.abs() * 0.6 < hx + 2.
                    && g.plein(cx + fx, ey + fy)
                    && !(x.abs() < 3 && y > 2)
                {
                    g.px(cx + fx, ey + fy, if y < -4 { q3[3] } else { q3[2] });
                }
            }
        }
    }
    if r.extra == Extra::Joues {
        for s in [-1., 1.] {
            for i in 0..4 {
                for j in 0..2 {
                    if !((i == 0 || i == 3) && j == 1) {
                        let x = cx + s * (ex + 4.5) - 2. + f64::from(i);
                        g.px(x, ey + 6. + f64::from(j), C(0xff8fa8));
                    }
                }
            }
        }
    }
    let cotes: &[f64] = if r.yeux == Yeux::Cyclope { &[0.] } else { &[-1., 1.] };
    let deux = cotes.len() > 1;
    let miroir = matches!(ty, None | Some(Yeux::Fous | Yeux::Cils | Yeux::Blases | Yeux::Contents));
    for &s in cotes {
        if r.extra == Extra::Cache && s == 1. {
            continue;
        }
        let p = motif_oeil(ty);
        let (wp, hp) = (p[0].len(), p.len());
        let k = ek * if wp > 6 { 1.35 } else { 1. };
        let (ew, eh) = (rnd(wp as f64 * k), rnd(hp as f64 * k));
        for j in 0..eh as usize {
            for i in 0..ew as usize {
                let ii = ((i as f64 + 0.5) / ew * wp as f64) as usize;
                let jj = ((j as f64 + 0.5) / eh * hp as f64) as usize;
                let ii = if s > 0. && miroir { wp - 1 - ii } else { ii };
                let c = match p[jj].as_bytes()[ii] {
                    b'K' => K,
                    b'W' => BLANC,
                    b'I' => c3,
                    b'L' => light(c3, 0.5),
                    b'Y' => C(0xffd84a),
                    _ => continue,
                };
                let x = cx + s * ex - (ew / 2.).floor() + i as f64;
                g.px(x, ey - (eh / 2.).floor() + j as f64, c);
            }
        }
    }
    if r.sourcils != Sourcils::Rien {
        let c = mix(c1, K, 0.72);
        for &s in if deux { cotes } else { &[1.] } {
            for i in -3..=3 {
                let i = f64::from(i);
                let o = match r.sourcils {
                    Sourcils::Faches => -i * s * 0.55,
                    Sourcils::Inquiets => i * s * 0.5,
                    _ if i.abs() > 2. => 1.,
                    _ => 0.,
                };
                for j in 0..if r.sourcils == Sourcils::Epais { 3 } else { 2 } {
                    let x = cx + s * if deux { ex } else { 0. } + i;
                    g.px(x, ey - 7. * ek + o + f64::from(j), c);
                }
            }
        }
    }

    // ---- nez ----
    let nk = 1. + f64::from(r.nt) * 0.13;
    let mut my = Some(ny + 4.);
    match r.nez {
        Nez::Rien => {}
        Nez::Museau => {
            g.ell(cx, ny + 3., 9.5 * nk, 5.6 * nk, c2, NU);
            let c = g.rampe(c2)[0];
            for s in [-1., 1.] {
                g.px(cx - 0.5 + s * 3., ny, c);
                g.px(cx - 0.5 + s * 3., ny + 1., c);
            }
        }
        Nez::Rond => {
            g.ell(cx, ny + 1., 2.8 * nk, 2.6 * nk, c3, ROND);
            my = Some(ny + 6.);
        }
        Nez::Truffe | Nez::Moustaches => {
            for j in 0..3 {
                for i in -2 + j..=1 - j {
                    let c = if j == 0 && i == -2 { C(0x8a5a7a) } else { K };
                    g.px(cx + f64::from(i), ny + f64::from(j), c);
                }
            }
            if r.nez == Nez::Moustaches {
                for s in [-1., 1.] {
                    for y in [0., 3.] {
                        for i in 0..8 {
                            let i = f64::from(i);
                            let x = cx + s * (hx - 4. + i) - if s < 0. { 1. } else { 0. };
                            let penche = if y > 0. { i * 0.3 } else { -i * 0.3 };
                            g.px(x, ny + 1. + y + penche, K);
                        }
                    }
                }
            }
        }
        Nez::Groin => {
            g.ell(cx, ny + 1., 5. * nk, 3.5 * nk, mix(c1, C(0xff9fb4), 0.6), ROND);
            for s in [-1., 1.] {
                g.px(cx - 0.5 + s * 2., ny, K);
                g.px(cx - 0.5 + s * 2., ny + 1., K);
            }
            my = Some(ny + 7.);
        }
        Nez::Bec => {
            let o = rnd(talk * 3.);
            if o > 0. {
                let p = [[cx - 4., ny + 3. + o], [cx, ny + 7. + o], [cx + 4., ny + 3. + o]];
                g.tri(p, C(0xe98514));
            }
            g.tri([[cx - 6., ny], [cx, ny + 7.], [cx + 6., ny]], C(0xffa928));
            my = None;
        }
        Nez::Long => {
            g.ell(cx + 5., ny, 7. * nk, 1.8, c3, ROND);
            my = Some(ny + 5.);
        }
    }

    // ---- bouche ----
    let bo = r.bouche;
    let mo = rnd(talk * 5.).max(if bo == Bouche::Grand { 3. } else { 0. });
    if let Some(my) = my {
        if mo < 1. {
            if bo == Bouche::Chat {
                for [x, y] in [
                    [-4., 0.],
                    [-4., 1.],
                    [-3., 2.],
                    [-2., 2.],
                    [-1., 1.],
                    [0., 1.],
                    [1., 2.],
                    [2., 2.],
                    [3., 1.],
                    [3., 0.],
                ] {
                    g.px(cx + x, my + y, K);
                }
            } else if bo == Bouche::Moue {
                for x in -3..3 {
                    let d = if x == -3 || x == 2 { 1. } else { 0. };
                    g.px(cx + f64::from(x), my + 1. + d, K);
                }
            } else {
                for x in -4..4 {
                    let d = if x == -4 || x == 3 { -1. } else { 0. };
                    g.px(cx + f64::from(x), my + 1. + d, K);
                }
                for y in 0..3 {
                    let fy = my + 2. + f64::from(y);
                    match bo {
                        Bouche::Langue => {
                            for x in 0..3 {
                                let c = C(if y == 2 { 0xd84a70 } else { 0xff7f96 });
                                g.px(cx + f64::from(x), fy, c);
                            }
                        }
                        Bouche::Lapin => {
                            g.px(cx - 1., fy, BLANC);
                            g.px(cx, fy, C(0xe8e4f4));
                        }
                        Bouche::Crocs if y < 2 => {
                            g.px(cx - 3., fy, BLANC);
                            g.px(cx + 2., fy, BLANC);
                        }
                        _ => {}
                    }
                }
            }
        } else {
            for y in 0..=mo as i32 {
                for x in -5..5 {
                    let (d, y) = ((f64::from(x) + 0.5).abs(), f64::from(y));
                    if d < 5.4 - y * 0.5 {
                        let c = if y > mo * 0.5 && d < 3. { 0xff6f86 } else { 0x5a1038 };
                        g.px(cx + f64::from(x), my + y, C(c));
                    }
                }
            }
            let dents: &[f64] = match bo {
                Bouche::Crocs => &[-4., 3.],
                Bouche::Lapin => &[-1., 0.],
                _ => &[],
            };
            for s in dents {
                g.px(cx + s, my, BLANC);
                g.px(cx + s, my + 1., BLANC);
            }
            if bo == Bouche::Grand {
                for x in -4..4 {
                    g.px(cx + f64::from(x), my, BLANC);
                }
            }
        }
    }
    // Avec un bec, la référence place la moustache hors de l'image.
    if r.extra == Extra::Moustache
        && let Some(my) = my
    {
        for s in [-1., 1.] {
            for i in 0..8 {
                for j in 0..if i < 5 { 3 } else { 2 } {
                    let x = cx + s * f64::from(i) - if s < 0. { 1. } else { 0. };
                    let leve = f64::from((i - 5).max(0));
                    g.px(x, my - 1. + f64::from(j) - leve, C(0x4a2434));
                }
            }
        }
    }
    let soleil = r.extra == Extra::Soleil;
    if soleil || r.extra == Extra::Rondes {
        let verre = C(0x241038);
        for &s in cotes {
            for y in -6i32..=5 {
                for x in -5i32..=5 {
                    let (ax, ay) = (f64::from(x).abs(), (f64::from(y) + 0.5).abs());
                    let dedans =
                        if soleil { y.abs() < 4 } else { ax.max(ay) > 4.4 && ax + ay < 9.4 };
                    if dedans {
                        let c = match (soleil, x + y) {
                            (true, -3 | -4) => C(0xa78bd8),
                            (true, _) => verre,
                            _ if y < 0 => q3[3],
                            _ => q3[1],
                        };
                        g.px(cx + s * ex + f64::from(x), ey + f64::from(y), c);
                    }
                }
            }
        }
        if deux {
            let mut x = -ex + 5.;
            while x < ex - 4. {
                g.px(cx + x, ey - 1., if soleil { verre } else { q3[2] });
                x += 1.;
            }
        }
    }
    if r.extra == Extra::Cache {
        for x in -hxi..hxi {
            let x = f64::from(x);
            let y = ey - 3. - x * 0.35;
            if g.plein(cx + x, y) {
                g.px(cx + x, y, C(0x241038));
            }
        }
        g.ell(cx + if deux { ex } else { 0. }, ey, 5., 4.6, C(0x3a2450), ROND);
    }

    // ---- cou ----
    match r.tenue {
        Tenue::Echarpe => {
            for x in -10i32..10 {
                for y in 0..4 {
                    let d = if x.abs() > 8 { 0. } else { 1. };
                    let c = q3[[3, 2, 2, 1][y]];
                    g.px(cx + f64::from(x), 54. + y as f64 + d, c);
                }
            }
            g.rect(cx - 8., 58., 4, 7, c3, false);
        }
        Tenue::Papillon => {
            g.tri([[cx, 57.], [cx - 7., 53.], [cx - 7., 61.]], c3);
            g.tri([[cx, 57.], [cx + 7., 53.], [cx + 7., 61.]], c3);
            g.ell(cx, 57., 1.6, 1.6, dark(c3, 0.2), ROND);
        }
        Tenue::Cape => {
            for x in -9..9 {
                g.px(cx + f64::from(x), 55., q3[2]);
            }
            g.ell(cx, 56., 2., 2., C(0xffc93c), ROND);
        }
        _ => {}
    }

    // ---- chapeau ----
    let ty0 = top + 2.;
    let (creme, or) = (C(0xfff6e6), C(0xffc93c));
    let calotte = |g: &mut Grille, k: f64| {
        let q = g.rampe(c3);
        let mut y = (top - 3.).floor();
        while y < hy - hyr * k {
            for x in -hxi - 3..=hxi + 3 {
                let fx = f64::from(x);
                let v = (y + 0.5 - hy) / (hyr + 2.);
                let e = 1. + tp * v;
                let u = (fx + 0.5) / ((hx + 1.6) * e);
                let v2 = (y + 0.5 - hy) / (hyr + 3.);
                let u2 = (fx + 0.5) / ((hx + 2.6) * e);
                if u.abs().powf(n) + v.abs().powf(n) < 1. {
                    let i = (2.3 - u * 1.3 - v * 0.4 - 0.4).floor().clamp(0., 3.);
                    g.px(cx + fx, y, q[i as usize]);
                } else if u2.abs().powf(n) + v2.abs().powf(n) < 1. {
                    g.px(cx + fx, y, g.contour);
                }
            }
            y += 1.;
        }
    };
    let cy0 = (hy - hyr * 0.42).floor();
    match r.chapeau {
        Ch::Rien => {}
        Ch::Couronne => {
            g.rect(cx - 8., ty0 - 3., 16, 4, or, false);
            for x in [-6.5, 0., 6.5] {
                let p = [[cx + x - 3., ty0 - 4.], [cx + x, ty0 - 12.], [cx + x + 3., ty0 - 4.]];
                g.tri(p, or);
            }
            g.rect(cx - 1., ty0 - 2., 2, 2, c3, true);
        }
        Ch::Fete => {
            g.tri([[cx - 7., ty0 + 1.], [cx + 1., ty0 - 18.], [cx + 7., ty0 + 1.]], c3);
            for x in -5..6 {
                g.px(cx + f64::from(x), ty0 - 4., creme);
            }
            g.ell(cx + 1., ty0 - 17., 2.6, 2.6, C(0xffcb2e), ROND);
        }
        Ch::Haut => {
            let c = mix(c3, C(0x1f0f26), 0.35);
            g.rect(cx - 9., ty0 - 15., 18, 14, c, false);
            g.rect(cx - 9., ty0 - 4., 18, 3, creme, true);
            g.rect(cx - 14., ty0 - 1., 28, 3, c, false);
        }
        Ch::Sorcier => {
            g.tri([[cx - 11., ty0], [cx + 9., ty0 - 20.], [cx + 11., ty0]], c3);
            g.rect(cx - 10., ty0 - 4., 20, 3, or, true);
            g.rect(cx - 18., ty0 - 1., 36, 3, c3, false);
        }
        Ch::Casquette => {
            calotte(g, 0.42);
            g.rect(cx - 10., cy0, 24, 3, dark(c3, 0.16), false);
            g.rect(cx - 1., top - 4., 3, 2, creme, false);
            g.ell(cx, cy0 - 5., 2.4, 2.4, creme, NU);
        }
        Ch::Bonnet => {
            calotte(g, 0.42);
            let mut y = top;
            while y < cy0 {
                for x in -hxi..hxi {
                    let x = f64::from(x);
                    if g.plein(cx + x, y) && (x + y).trunc() as i32 % 4 < 2 {
                        g.px(cx + x, y, q3[1]);
                    }
                }
                y += 3.;
            }
            let (dx, dl) = if n < 3. { (2., 4) } else { (0., 0) };
            g.rect(cx - hx - 1. + dx, cy0 - 1., hxi * 2 + 2 - dl, 4, creme, false);
            g.ell(cx, top - 5., 4., 4., creme, ROND);
        }
        Ch::Course => {
            calotte(g, 0.36);
            let mut y = (top - 2.).floor();
            while y < cy0 {
                for x in [-2., -1., 0., 1.] {
                    if g.lit(cx + x, y) != Some(g.contour) {
                        g.px(cx + x, y, BLANC);
                    }
                }
                y += 1.;
            }
            for s in [-1., 1.] {
                g.ell(cx + s * 5.4, cy0 - 1., 4.4, 3.2, C(0x8fe6ff), ROND);
            }
            g.rect(cx - 1., cy0 - 2., 2, 2, C(0x2b1838), true);
        }
        Ch::Audio => {
            for a in 0..=70 {
                let (s, c) = (PI + f64::from(a) / 70. * PI).sin_cos();
                for (q, col) in [(1., 0x2b1838), (2., 0x6a4a86)] {
                    g.px(cx + c * (hx + q), hy - 1. + s * (hyr + q), C(col));
                }
            }
            for s in [-1., 1.] {
                g.ell(cx + s * (hx + 1.), hy, 3.6, 5.4, c3, ROND);
            }
        }
        Ch::Pousse => {
            for y in 0..6 {
                g.px(cx, top - f64::from(y), C(0x4a9a4a));
            }
            g.ell(cx - 4.5, top - 7. + tw * 0.5, 4.2, 2.4, C(0x7ddc6a), ROND);
            g.ell(cx + 5., top - 8. - tw * 0.5, 4.6, 2.6, C(0x5cc85c), ROND);
        }
        Ch::Oeuf => {
            let blanc = C(0xfffdf6);
            g.ell(cx, top + 1.5, 11., 3.4, blanc, ROND);
            g.ell(cx + 9., top + 3., 4., 2.6, blanc, NU);
            g.ell(cx - 1., top - 0.5, 4.2, 3.2, C(0xffb81f), NU);
        }
        Ch::Noeud => {
            let (x, y) = (cx + hx * 0.5, top + 3.);
            g.tri([[x, y], [x - 7., y - 5.], [x - 7., y + 4.]], c3);
            g.tri([[x, y], [x + 7., y - 6.], [x + 7., y + 3.]], c3);
            g.ell(x, y, 2., 2., dark(c3, 0.2), ROND);
        }
    }

    let retourne = ((st.rot % TAU + 3. * PI) % TAU - PI).abs() > PI / 2.;
    let mut image = vec![[0u8; 4]; L * H];
    let rvba = |c: C| {
        let [r, v, b] = c.canaux();
        [r, v, b, 255]
    };
    for (i, c) in g.col.iter().enumerate() {
        if let Some(c) = c {
            let x = if retourne { L - 1 - i % L } else { i % L };
            image[i / L * L + x] = rvba(*c);
        }
    }
    // Le dragon crache du feu quand il parle fort.
    if talk > 0.62 && flammes && r.sig == Signature::Dragon {
        let l2 = 3. + rnd(talk * 5.);
        let s = if retourne { -1. } else { 1. };
        let my = my.unwrap_or(99.);
        for i in 0..(l2 * 3.) as i32 {
            let a = (t * 23. + f64::from(i) * 7.3) % 1.;
            let d = a * l2;
            let c = if a < 0.35 {
                0xfff3b0
            } else if a < 0.7 {
                0xffb52e
            } else {
                0xff5a3c
            };
            let x = (cx + s * f64::from(i % 3 - 1) * (1. + d * 0.3)).trunc();
            let y = (my + 5. + d * 0.9).trunc();
            for dx in 0..if a < 0.5 { 2 } else { 1 } {
                if let Some(j) = Grille::i(x + f64::from(dx), y) {
                    image[j] = rvba(C(c));
                }
            }
        }
    }
    (image, top)
}

/// Portrait plat, posé sur la toile (`zoom` cadre la tête).
pub fn portrait(t: &mut Toile, r: &R, st: &Q, zoom: bool) {
    let (image, top) = dessine(r, st, !zoom);
    let (w, h) = (f64::from(t.largeur()), f64::from(t.hauteur()));
    let (lw, lh) = (L as f64, H as f64);
    if zoom {
        let q = h / 52.;
        let hh = (top - 16.).clamp(0., lh - 52.);
        t.image_proche(&image, L, [0., hh, lw, 52.], [w / 2. - lw * q / 2., 0., lw * q, 52. * q]);
    } else {
        let k = (w / (h * lw / lh * 0.84)).min(1.);
        let l = h * lw / lh * k;
        let y = h - h * k - (1. - k) * h * 0.128;
        t.image_proche(&image, L, [0., 0., lw, lh], [w / 2. - l / 2., y, l, h * k]);
    }
}

/// Dans une pièce : une figurine plate tournée vers la caméra.
pub fn batit(mut k: Kit) -> Bati {
    let r = k.r;
    let tex = k.m.texture(Texture {
        id: numero(),
        version: 0,
        largeur: L as u32,
        hauteur: H as u32,
        pixels: Arc::new(dessine(&r, &Q::default(), true).0.concat()),
        srgb: true,
        repete: false,
        filtre: Filtre::Proche,
    });
    let m = Materiau {
        carte: Some(Carte { tex, rep: [1., 1.] }),
        alpha_test: 0.5,
        cote: Cote::Double,
        ..Materiau::basique(BLANC)
    };
    let g = k.m.geo(geo::plan(2.46, 2.4, 1, 1));
    let mat = k.m.mat(m);
    let n = k.m.ajoute(RACINE, Objet::Maille { geo: g, mat }, [0., 1., 0.]);
    k.m.n(n).porte_ombre = true;
    k.tete = n;
    let mut vu = f64::NEG_INFINITY;
    k.anime(move |m, q| {
        // Quinze images par seconde, comme la référence qui saute trois images sur quatre.
        if (q.t - vu).abs() < 1. / 15. - 1e-3 {
            return;
        }
        vu = q.t;
        let t = &mut m.textures[tex];
        t.pixels = Arc::new(dessine(&r, &Q { rot: 0., ..*q }, true).0.concat());
        t.version += 1;
    });
    Bati { kit: k, haut: 1.1, lum: Eclairage::default() }
}
