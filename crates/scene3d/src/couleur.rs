//! Couleurs de three.js : notées en sRGB, mélangées en linéaire.

/// Couleur sRGB sur huit bits, `0xRRGGBB`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, PartialOrd, Ord)]
pub struct C(pub u32);

pub const BLANC: C = C(0xffffff);

fn vers_lineaire(c: f64) -> f64 {
    if c < 0.04045 { c * 0.0773993808 } else { (c * 0.9478672986 + 0.0521327014).powf(2.4) }
}
fn vers_srgb(c: f64) -> f64 {
    if c < 0.0031308 { c * 12.92 } else { 1.055 * c.powf(0.41666) - 0.055 }
}

impl C {
    /// Lit `#rrggbb` ou `#rgb`.
    pub fn lit(texte: &str) -> Option<Self> {
        let t = texte.strip_prefix('#')?;
        if !t.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let v = u32::from_str_radix(t, 16).ok()?;
        match t.len() {
            6 => Some(Self(v)),
            3 => Some(Self(((v >> 8) * 17) << 16 | ((v >> 4 & 15) * 17) << 8 | ((v & 15) * 17))),
            _ => None,
        }
    }
    pub fn canaux(self) -> [u8; 3] {
        [(self.0 >> 16) as u8, (self.0 >> 8) as u8, self.0 as u8]
    }
    fn lin(self) -> [f64; 3] {
        self.canaux().map(|v| vers_lineaire(f64::from(v) / 255.))
    }
    /// Valeurs linéaires, pour le GPU.
    pub fn lineaire(self) -> [f32; 3] {
        self.lin().map(|v| v as f32)
    }
    /// `multiplyScalar` après conversion en linéaire.
    pub fn fois(self, k: f64) -> [f32; 3] {
        self.lin().map(|v| (v * k) as f32)
    }
    /// `lum` : clarté HSL en sRGB.
    pub fn clarte(self) -> f64 {
        let c = self.canaux().map(|v| f64::from(v) / 255.);
        (c[0].max(c[1]).max(c[2]) + c[0].min(c[1]).min(c[2])) / 2.
    }
}

pub fn mix(a: C, b: C, k: f64) -> C {
    let (a, b) = (a.lin(), b.lin());
    let mut v = 0;
    for i in 0..3 {
        let x = vers_srgb(a[i] + (b[i] - a[i]) * k) * 255.;
        v = v << 8 | x.clamp(0., 255.).round() as u32;
    }
    C(v)
}
pub fn dark(c: C, k: f64) -> C {
    mix(c, C(0x1a0a2e), k)
}
pub fn light(c: C, k: f64) -> C {
    mix(c, BLANC, k)
}

/// `rng` : tirage à graine, identique au JavaScript.
#[derive(Clone)]
pub struct Rng(i32);
impl Rng {
    pub fn new(graine: i32) -> Self {
        Self(graine)
    }
    pub fn tire(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6D2B79F5);
        let s = self.0;
        let dec = |v: i32, n: u32| ((v as u32) >> n) as i32;
        let mut t = (s ^ dec(s, 15)).wrapping_mul(1 | s);
        t = t.wrapping_add((t ^ dec(t, 7)).wrapping_mul(61 | t)) ^ t;
        f64::from((t ^ dec(t, 14)) as u32) / 4294967296.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comme_en_javascript() {
        // Relevé avec three.js r160 et la fonction `rng` de référence.
        let mut r = Rng::new(7);
        let v = [r.tire(), r.tire(), r.tire()];
        assert_eq!(v, [0.011704753153026104, 0.06195825757458806, 0.97690763277933]);
        assert_eq!(mix(C(0xff5a4f), C(0x1a0a2e), 0.3), C(0xda4c47));
        assert_eq!(C::lit("#fff"), Some(BLANC));
        assert_eq!(C::lit("#ffé"), None);
    }
}
