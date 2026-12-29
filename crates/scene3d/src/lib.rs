//! Animation du squelette selon les douze colonnes de mouvement.json.
use std::f64::consts::{PI, TAU};
#[cfg(test)]
mod conformite;
#[cfg(test)]
mod conformite_v8;

fn doux(x: f64) -> f64 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn duree(nom: &str) -> f64 {
    match nom {
        "salut" => 2.2,
        "rire" | "facepalm" => 2.,
        "danse" => 4.2,
        "sursaut" => 1.,
        "applaudir" => 1.9,
        "saut" => 0.8,
        "coeur" => 1.7,
        "gg" => 1.8,
        "etirement" => 2.4,
        "arrive" => 0.9,
        "part" => 0.6,
        _ => 0.,
    }
}
/// Conserver une instance par participant pour lisser les transitions.
#[derive(Default)]
pub struct Mouvement {
    bras: [f64; 4],
    volume: f64,
    parole: f64,
    sommeil: f64,
    age: f64,
}
impl Mouvement {
    /// Réinitialiser le chronomètre au déclenchement d'un nouveau geste.
    pub fn declenche(&mut self) {
        self.age = 0.;
    }
    /// Temps global, pas et déphasage en secondes. Voix entre zéro et un.
    pub fn avance(&mut self, temps: f64, dt: f64, phase: f64, voix: f64, nom: &str) -> [f32; 12] {
        self.age += dt;
        let t = temps + phase;
        let d = duree(nom);
        let k = if d > 0. { self.age / d } else { 0. };
        let g = if k >= 1. { "" } else { nom };
        let e = doux(k.min(1. - k) * 5.);
        let dort = g == "absent";
        let v = if dort || g == "muet" { 0. } else { voix.clamp(0., 1.) };
        let vers = |a: f64, b: f64, r: f64| a + (b - a) * (1. - (-r * dt).exp());
        self.volume = vers(self.volume, v, 26.);
        self.parole = vers(self.parole, f64::from(v > 0.06), 3.);
        self.sommeil = vers(self.sommeil, f64::from(dort), 1.6);
        let l = self.parole;
        let mut bouche = self.volume;
        let ge = l * (0.35 + 0.65 * bouche);
        let w0 = ge * (0.5 + 0.5 * (t * 2.3).sin());
        let w1 = ge * (0.5 + 0.5 * (t * 2.9 + 2.).sin());
        let mut gauche = [-0.32 - (t * 1.7).sin() * 0.05 - w0 * 1.25, -w0 * 0.5];
        let mut droite = [0.32 + (t * 1.7 + 0.6).sin() * 0.05 + w1 * 1.35, -w1 * 0.5];
        let mut hx = self.sommeil * (0.3 + (t * 1.1).sin() * 0.05) - l * bouche * 0.1;
        let mut hz = (t * 0.55).sin() * 0.04
            + l * (t * 2.1).sin() * 0.055
            + self.sommeil * 0.16
            + (t * 1.5).sin() * 0.055 * 0.55;
        let mut y = l * bouche * 0.035;
        let mut sx = 1.;
        let mut sy = 1. + if dort { (t * 1.1).sin() * 0.02 } else { (t * 2.1).sin() * 0.009 };
        let mut rz = 0.;
        let bat = (t * 6.6).sin().abs() * e;
        match g {
            "sourd" => {
                gauche = [-2.05, -0.35];
                droite = [2.05, -0.35];
                hz += (t * 0.9).sin() * 0.04;
            }
            "ecrit" => {
                gauche = [-0.15, -1.1 + (t * 17.).sin() * 0.12];
                droite = [0.15, -1.1 + (t * 17. + 2.).sin() * 0.12];
                hx += 0.16;
            }
            "partage" => {
                gauche = [-0.45, -1.25];
                droite = [0.45, -1.25];
            }
            "absent" => {
                gauche = [-0.12, 0.];
                droite = [0.12, 0.];
            }
            "salut" => {
                droite = [0.32 + (1.23 + (t * 11.).sin() * 0.4) * e, -0.25 * e];
                hz -= 0.14 * e;
            }
            "rire" => {
                y += bat * 0.07;
                hx -= 0.2 * e;
                bouche = bouche.max((0.45 + 0.45 * (t * 19.).sin()) * e);
                gauche = [-0.55 * e - 0.3, -0.8 * e];
                droite = [0.55 * e + 0.3, -0.8 * e];
                rz += (t * 13.).sin() * 0.025 * e;
            }
            "danse" => {
                let m = temps * TAU;
                let h = m.sin().abs();
                y += h * 0.2 * e;
                sx += (0.5 - h) * 0.07 * e;
                sy -= (0.5 - h) * 0.09 * e;
                rz += m.sin() * 0.1 * e;
                hz += (m + 0.6).sin() * 0.13 * e;
                gauche = [-(0.9 + m.sin() * 1.2) * e - 0.3, 0.];
                droite = [(0.9 - m.sin() * 1.2) * e + 0.3, 0.];
            }
            "sursaut" => {
                let j = ((k * 2.4).min(1.) * PI).sin();
                y += j * 0.42;
                sy += j * 0.12;
                gauche = [-1.95 * e, -0.5 * e];
                droite = [1.95 * e, -0.5 * e];
                bouche = bouche.max(0.9 * e);
                hx -= 0.12 * e;
            }
            "applaudir" => {
                let m = 0.18 + (t * 17.).sin() * 0.2;
                gauche = [m, -1.45 * e];
                droite = [-m, -1.45 * e];
                y += bat * 0.05;
            }
            "gg" => {
                let m = (1.8 + (t * 15.).sin() * 0.3) * e;
                gauche = [-m, -0.6 * e];
                droite = [m, -0.6 * e];
                y += bat * 0.05 + (k * PI * 3.).sin().abs() * 0.22;
                bouche = bouche.max(0.7 * e);
            }
            "saut" => {
                y += (k * PI).sin() * 0.5;
                sy -= (k * TAU).cos() * 0.09;
                sx += (k * TAU).cos() * 0.06;
                gauche = [-1.7 * e, 0.];
                droite = [1.7 * e, 0.];
            }
            "coeur" => {
                gauche = [0.1, -1.3 * e];
                droite = [-0.1, -1.3 * e];
                hz += (t * 5.).sin() * 0.1 * e;
            }
            "facepalm" => {
                droite = [0.05, -2.35 * e];
                hx += 0.26 * e;
                hz += (t * 5.).sin() * 0.05 * e;
            }
            "etirement" => {
                gauche = [-2. * e, -0.3 * e];
                droite = [2. * e, -0.3 * e];
                sy += 0.06 * e;
                hx -= 0.15 * e;
                bouche = bouche.max(0.75 * doux((k * PI).sin() * 1.4 - 0.3));
            }
            "arrive" => {
                let a = (k - 0.55).max(0.);
                let z = (a * 22.).sin() * (-a * 9.).exp() * 0.2;
                y += (1. - doux(k * 1.6)) * 3.;
                sy += z;
                sx -= z * 0.7;
                gauche = [-2.3 * (1. - k), 0.];
                droite = [2.3 * (1. - k), 0.];
            }
            "part" => {
                let q = doux(k);
                sx = (1. - q).max(0.01);
                sy = sx;
                y += q * 0.3;
            }
            _ => {}
        }
        for (a, b) in self.bras.iter_mut().zip(gauche.into_iter().chain(droite)) {
            *a = vers(*a, b, 13.);
        }
        let [a, b, c, d] = self.bras;
        [y, sx, sy, l * 0.035, rz, hx - bouche * 0.05, 0., hz, a, b, c, d].map(|x| x as f32)
    }
}
/// Échantillon isolé, âge du geste en secondes. Pour un flux continu utiliser Mouvement.
pub fn pose(t: f32, phase: f32, voix: f32, geste: &str, age: f32) -> [f32; 12] {
    let mut moteur = Mouvement::default();
    let age = f64::from(age.max(0.));
    let mut dernier = [0.; 12];
    let n = (age * 30.).round().clamp(1., 60.) as usize;
    moteur.age = (age - n as f64 / 30.).max(0.);
    for i in (0..n).rev() {
        dernier = moteur.avance(
            f64::from(t) - i as f64 / 30.,
            1. / 30.,
            phase.into(),
            voix.into(),
            geste,
        );
    }
    dernier
}
pub mod atelier;
pub mod couleur;
pub mod familles;
pub mod geometrie;
pub mod gpu;
pub mod graphe;
pub mod pieces;
pub mod pixel;
mod rendu;
mod scene;
pub mod toile;
pub mod vie;
pub mod vivante;
pub use rendu::Rendu;
pub use scene::position;
