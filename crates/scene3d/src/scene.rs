use crate::Mouvement;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Acteur {
    mouvement: Mouvement,
    regard: f32,
}

fn siege(i: usize, n: usize) -> (f32, f32) {
    if n == 5 && i < n {
        ([214., 430., 575., 720., 865.][i], if i == 0 { 443. } else { 382. })
    } else {
        (640. + (i as f32 - n.saturating_sub(1) as f32 / 2.) * 114., 382.)
    }
}

/// Centre horizontal et hauteur libre au-dessus du personnage, en pixels dans le rendu 1280 × 600.
pub fn position(i: usize, n: usize) -> (f32, f32) {
    let (x, y) = siege(i, n);
    (x, y - 205.)
}

pub(super) fn image(
    t: f32,
    acteurs: &mut HashMap<i64, Acteur>,
    dt: f32,
    personnes: &[(i64, f32, u32)],
    nuit: bool,
    campement: bool,
) -> Vec<[f32; 8]> {
    let n = personnes.len();
    acteurs.retain(|id, _| personnes.iter().any(|(cle, _, _)| cle == id));
    let mut formes = Vec::with_capacity(600);
    let mut b = |x: f32, y: f32, w: f32, h: f32, c: u32, m: f32| {
        formes.push([
            x,
            y,
            w,
            h,
            ((c >> 16) & 255) as f32 / 255.,
            ((c >> 8) & 255) as f32 / 255.,
            (c & 255) as f32 / 255.,
            m,
        ]);
    };
    if campement {
        b(640., 165., 640., 170., if nuit { 0x883ba2 } else { 0x8dd3ff }, -1.);
        b(1060., -15., 86., 86., if nuit { 0xffedb5 } else { 0xffd043 }, 0.);
        if nuit {
            for j in 0..27 {
                b((j * 241 % 1280) as f32, (j * 103 % 172) as f32, 1.8, 1.8, 0xffedde, 0.);
            }
        }
        for j in 0..6 {
            b(j as f32 * 255., 182., 286., 117., if nuit { 0x653699 } else { 0x8c9cd1 }, 7.);
            b(j as f32 * 255., 237., 240., 91., if nuit { 0x482773 } else { 0x687aae }, 7.);
        }
        b(640., 449., 640., 151., if nuit { 0x347565 } else { 0x80b765 }, -1.);
        b(640., 530., 546., 148., 0xe97f65, 0.);
        for (x, y) in [
            (32., -80.),
            (200., 57.),
            (360., 120.),
            (730., 165.),
            (902., 118.),
            (1098., 65.),
            (1270., -75.),
        ] {
            b(x, 321., 22., 84., 0x763e36, 2.);
            for j in (0..3).rev() {
                let h = (350. - y) * 0.27;
                b(
                    x,
                    y + h * (1. + j as f32 * 0.9),
                    h * (1.12 + j as f32 * 0.15),
                    h,
                    if nuit {
                        [0x155861, 0x405a70, 0x23505a][j]
                    } else {
                        [0x299472, 0x247865, 0x1e6654][j]
                    },
                    7.,
                );
            }
        }
        for j in 0..180 {
            let x = 205. + j as f32 * 4.99;
            let y = 130. - 0.00042 * (x - 650.).powi(2);
            b(x, y, 3., 1.4, 0x342040, -1.);
            if j % 10 == 0 {
                b(
                    x,
                    y + 7.,
                    6.,
                    8. + (t * 3. + x).sin(),
                    [0xffaf3f, 0xff8ace, 0xffeeaf][j / 10 % 3],
                    0.,
                );
            }
        }
        for (x, signe, c) in [(270., -1., 0xf35379), (1005., 1., 0xeb8b35)] {
            b(x, 216., 2., 26., 0xffdac0, 2.);
            b(x + 19., 203., 20., 9., 0x4abbb8, 7.);
            b(x + signe * 46., 325., 121., 110., c, 7.);
            b(x, 335., 116., 111., 0xffc7b4, 7.);
            b(x, 353., 97., 91., c, 7.);
            b(x, 372., 61., 62., 0xffdf68, 7.);
        }
        for x in [206., 1074.] {
            b(x, 490., 71., 32., 0x894637, 2.);
            b(x, 463., 69., 19., 0xffbc92, 0.);
        }
        b(640., 415., 360., 25., 0xcb5632, 2.);
        b(640., 401., 355., 11., 0xff945e, 2.);
    } else {
        for i in 0..14 {
            b(
                i as f32 * 100.,
                180.,
                51.,
                200.,
                match (nuit, i % 2) {
                    (true, 0) => 0x58294d,
                    (true, _) => 0x472241,
                    (false, 0) => 0xffc7a6,
                    _ => 0xf2a99a,
                },
                -1.,
            );
        }
        b(640., 510., 650., 134., if nuit { 0xb85951 } else { 0xe59970 }, -1.);
        b(245., 60., 177., 105., 0xffdab2, 2.);
        b(245., 56., 170., 100., if nuit { 0x492c89 } else { 0x76ceff }, 2.);
        b(290., 44., 22., 22., if nuit { 0xffecba } else { 0xffd24f }, 0.);
        for i in 0..15 {
            let x = 88. + i as f32 * 22.;
            let y = 80. + (i * 53 % 55) as f32;
            b(
                x,
                (y + 154.) / 2.,
                11.,
                (154. - y) / 2.,
                if nuit { 0x211948 } else { 0x8679c2 },
                -1.,
            );
            for j in 0..3 {
                b(x, y + 5. + j as f32 * 9., 2., 2., 0xffce73, -1.);
            }
        }
        for x in [80., 420.] {
            for j in 0..4 {
                b(x + j as f32 * 12., 65., 13., 116., 0xf25379, 2.);
            }
        }
        b(119., 270., 4., 133., 0xf8a544, 2.);
        b(119., 397., 41., 9., 0x372039, 0.);
        b(119., 129., 52., 39., 0xffdf82, 2.);
        b(1040., 108., 142., 7., 0xffbb88, 2.);
        for j in 0..6 {
            b(
                941. + j as f32 * 19.,
                70.,
                9.,
                32. + (j * 7 % 12) as f32,
                [0xf85745, 0x24baba, 0xffbb36, 0xb555cf, 0xff7299, 0x5494ff][j],
                2.,
            );
        }
        b(1170., 297., 72., 130., 0xf14758, 2.);
        b(1170., 189., 74., 29., 0xffbf57, 2.);
        b(1170., 277., 53., 43., 0x22173d, 2.);
        for j in 0..8 {
            b(
                1130. + (t * 22. + j as f32 * 11.) % 80.,
                249. + (j * 29 % 57) as f32,
                1.6,
                1.6,
                0xffda73,
                0.,
            );
        }
        for (w, c) in [
            (500., 0xffbb55),
            (445., 0xff678e),
            (388., 0x44b3bd),
            (330., 0xffeddb),
            (253., 0xff8647),
        ] {
            b(640., 520., w, w * 0.184, c, 0.);
        }
        b(640., 341., 315., 84., 0xa55afa, 2.);
        b(640., 404., 327., 41., 0x6736a5, 2.);
        for j in 0..3 {
            b(455. + 185. * j as f32, 384., 94., 27., 0xbc76ff, 2.);
        }
        for x in [321., 959.] {
            b(x, 390., 34., 58., 0x9141d6, 2.);
        }
        b(214., 470., 90., 43., 0xff5796, 0.);
        b(1066., 470., 90., 43., 0x34c8ca, 0.);
    }
    let orateur = personnes
        .iter()
        .enumerate()
        .filter(|(_, (_, v, _))| v.is_finite() && *v > 0.06)
        .max_by(|(_, a), (_, b)| a.1.total_cmp(&b.1))
        .map(|(i, _)| i);
    for (i, &(id, niveau, c)) in personnes.iter().enumerate() {
        let acteur = acteurs.entry(id).or_default();
        let k = id.rem_euclid(5) as usize;
        let phase = id.rem_euclid(997) as f32 * 1.73;
        let a = t + phase;
        let voice = if niveau.is_finite() { niveau.clamp(0., 1.) } else { 0. };
        let age = (t + phase) % 9.;
        if age < dt {
            acteur.mouvement.declenche();
        }
        let geste = ["salut", "etirement", "rire", "applaudir", "danse"][k];
        let p = acteur.mouvement.avance(
            t.into(),
            dt.into(),
            phase.into(),
            voice.into(),
            if age < 4.3 { geste } else { "" },
        );
        let (x, y) = siege(i, n);
        let m = [0., 0., 3., 5., 4.][k];
        let dark = 0x291832;
        let cy = y - 31. - p[0] * 80.;
        let hx = x - 45. * p[4] + 3. * a.sin();
        let hy = cy - 41. - (p[2] - 1.) * 56.
            + 2. * (a * 1.9).sin()
            + p[5] * 13.
            + if k == 1 { 6. * (a * 2.).sin() - 5. } else { 0. };
        let cible =
            orateur.filter(|&j| j != i).map_or(0., |j| (j as f32 - i as f32).signum() * 11.);
        acteur.regard += (cible - acteur.regard) * (1. - (-4.5 * dt).exp());
        let look = acteur.regard;
        let fx = hx + p[6] * 28. + look + 3. * (a * 1.3).sin();
        b(x, y, 45., 7., 0x593060, 0.);
        match k {
            0 => {
                for j in -8..=8 {
                    b(x + j as f32 * 3.6, cy + 10., 4., 22., 0x239ead, 2.);
                }
                b(x, cy - 5., 42., 12., 0xffe6e2, 0.);
            }
            1 => {
                for j in 0..28 {
                    let u = j as f32;
                    b(hx + 5. * (a + u * 0.1).sin(), hy + 30. + u * 1.6, 31. - u, 5., 0xb6ccff, 0.);
                }
            }
            _ => {
                b(x, cy, 32. * p[1], 34. * p[2], c, m);
                b(x, cy + 6., 19., 23., 0xffe6c6, 0.);
            }
        }
        for (j, s) in [-1., 1.].into_iter().enumerate() {
            let theta = p[8 + 2 * j].abs() + 0.3 + voice * 0.75;
            if k >= 2 {
                b(x + s * 18., cy + 29., 14., 9., c, m);
            }
            if k == 1 {
                b(hx + s * 61., hy + 29. + s * theta * 13., 10., 10., c, m);
                continue;
            }
            for l in 0..5 {
                let d = l as f32 * 7.;
                b(
                    x + s * (25. + d * theta.sin()),
                    cy - 10. + d * theta.cos() + p[9 + j * 2] * 12.,
                    10.,
                    11.,
                    c,
                    m,
                );
            }
            if k == 2 || k == 3 {
                for j in 0..17 {
                    let u = j as f32;
                    b(hx + s * (44. - 0.5 * u), hy - 56. + u * 2., 2. + u, 3., c, m);
                }
                continue;
            }
            b(hx + s * 36., hy - 33., 13., 16., c, m);
            b(hx + s * 36., hy - 34., 8., 10., 0xffb6ac, 0.);
        }
        b(hx, hy, 56., 46., c, m);
        if k == 1 {
            for j in 0..140 {
                let angle = j as f32 * std::f32::consts::TAU / 140.;
                b(
                    hx + 66. * angle.cos(),
                    hy - 20. + angle.sin() * 10. - 12. * angle.cos(),
                    2.,
                    2.,
                    0xffc550,
                    0.,
                );
            }
            b(hx, hy - 64., 22., 22., 0xffc548, 6.);
        }
        if k == 2 || k == 3 {
            b(fx, hy + 22., 27., 15., 0xffdcaf, 0.);
            b(fx, hy + 13., 5., 4., dark, 0.);
        }
        if k == 2 {
            b(hx, hy - 34., 56., 21., 0x5351c6, 0.);
            b(hx + 22., hy - 26., 46., 7., 0x7774eb, 0.);
        }
        if k == 0 {
            for j in -3..=3 {
                b(hx + j as f32 * 12., hy - 33., 10., 12. + 4. * (j as f32).cos(), 0xffede8, 0.);
            }
            b(hx, hy - 36., 43., 12., 0xffede8, 0.);
            b(hx, hy - 54., 10., 10., 0xe91e4f, 0.);
        }
        if k == 4 {
            for j in 0..3 {
                b(
                    hx - 14. + 14. * j as f32,
                    hy - 46.,
                    10.,
                    17. + (j % 2) as f32 * 9.,
                    0xffc42c,
                    4.,
                );
            }
        }
        for s in [-1., 1.] {
            let ex = fx + s * 23.;
            let ey = hy + 4. + s * p[7] * 20. + p[5] * 8.;
            let blink = (a % 3.47 - 1.).abs() < 0.085;
            b(ex, ey, 10., if blink { 1.6 } else { 13. }, dark, 0.);
            if !blink {
                b(ex - 3., ey - 5., 3.8, 4., 0xffffff, 0.);
                b(ex + 4., ey + 6., 2., 2., 0xffecac, 0.);
            }
            b(fx + s * 32., ey + 12., 6., 3., 0xe96378, 0.);
        }
        b(fx, hy + 21., 7., 2.8 + voice * 9., dark, 0.);
        if voice > 0.2 {
            b(fx, hy + 23. + voice * 4., 4., voice * 4., 0xff6685, 0.);
        }
        for j in 0..6 {
            let u = (t * 0.45 + j as f32 / 6. + phase).fract();
            let px = x + 61. * (a + j as f32 * 7.).sin();
            let py = hy - 49. - u * 65.;
            let r = 3. * (u * std::f32::consts::PI).sin();
            b(px, py, r, r, 0xffeb9b, 0.);
        }
    }
    if campement {
        for j in 0..12 {
            let a = j as f32 * std::f32::consts::TAU / 12.;
            b(640. + 90. * a.cos(), 492. + 20. * a.sin(), 23., 15., 0x896392, 0.);
        }
        for (x, h, c) in [(642., 79., 0xff752e), (622., 53., 0xffbe28), (647., 31., 0xffeb59)] {
            let h = h * (1. + 0.08 * (t * 9. + x).sin());
            b(x + 6. * (t * 5. + x).sin(), 490. - h, 0.42 * h + 19., h, c, 8.);
        }
        for j in 0..24 {
            let u = (t * 0.45 + j as f32 / 24.).fract();
            let x = 640. + (t * 2. + j as f32 * 13.).sin() * (20. + u * 50.);
            b(x, 425. - 260. * u, 2., 2., 0xffb042, 0.);
        }
    } else {
        b(640., 499., 40., 18., 0x99512c, 0.);
        b(640., 451., 122., 41., 0xd19472, 0.);
        b(640., 441., 122., 37., 0xffd0aa, 0.);
        b(592., 422., 36., 17., 0xcb3040, 0.);
        for i in 0..14 {
            b(568. + (i * 19 % 51) as f32, 402. + (i * 11 % 17) as f32, 8., 8., 0xffefcf, 0.);
        }
        b(712., 415., 12., 13., 0x33b5b6, 2.);
    }
    formes
}
