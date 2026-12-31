//! Les pièces vocales de `reference/ondpieces.js`, de jour et de nuit.
mod campement;
mod lagon;
mod salon;
mod station;
mod toit;

use std::f64::consts::PI;

use glam::DVec3;
use protocole::Decor;

use crate::{
    atelier::Pose,
    couleur::{BLANC, C},
    geometrie::{self as geo, Geometrie},
    graphe::*,
    toile::{Encre, Teinte, Toile},
    vie::{Hasard, Particules},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Piece {
    Salon,
    Campement,
    Toit,
    Station,
    Lagon,
}
impl From<Decor> for Piece {
    fn from(d: Decor) -> Self {
        match d {
            Decor::Salon => Self::Salon,
            Decor::Campement => Self::Campement,
            Decor::Toit => Self::Toit,
            Decor::Station => Self::Station,
            Decor::Lagon => Self::Lagon,
        }
    }
}

/// Une place : x, y, z, angle.
pub type Place = [f64; 4];
/// Ce qu'une pièce demande à la scène.
pub struct Ambiance {
    pub brume: Option<Brume>,
    pub cle: (C, f32),
    /// Ciel, sol, force.
    pub ciel: (C, C, f32),
    pub bord: (C, f32),
}
/// Le temps, pour les mouvements de la pièce.
pub struct Tic<'a> {
    pub t: f64,
    pub dt: f64,
    pub p: &'a mut Particules,
    pub h: &'a mut Hasard,
}
impl Tic<'_> {
    /// Vrai `n` fois par seconde en moyenne.
    pub fn sort(&mut self, n: f64) -> bool {
        self.h.tire() < self.dt * n
    }
}
pub type Mouvement = Box<dyn FnMut(&mut Modele, &mut Tic) + Send>;

impl Piece {
    /// x, y, z, hauteur visée, angle.
    pub fn camera(self) -> [f64; 5] {
        match self {
            Self::Salon => [0., 5.6, 17.2, 2.35, 27.],
            Self::Campement => [0., 5.2, 17.4, 2.5, 27.],
            Self::Toit => [0., 5.6, 17.4, 2.6, 27.],
            Self::Station => [0., 5.3, 17.4, 2.75, 27.],
            Self::Lagon => [0., 5.2, 17.4, 2.7, 27.],
        }
    }
    /// Les premières places se remplissent d'abord.
    pub fn places(self) -> &'static [Place; 10] {
        match self {
            Self::Salon => &salon::PLACES,
            Self::Campement => &campement::PLACES,
            Self::Toit => &toit::PLACES,
            Self::Station => &station::PLACES,
            Self::Lagon => &lagon::PLACES,
        }
    }
    /// Couleur derrière tout le reste.
    pub fn fond(self, nuit: bool) -> C {
        let (n, j) = match self {
            Self::Salon => (0x4a2456, 0xffb7d2),
            Self::Campement => (0x2a1a6a, 0x9adcff),
            Self::Toit => (0x2a1a6a, 0xffc0b0),
            Self::Station => (0x0d0b33, 0x0d0b33),
            Self::Lagon => (0x1a2a7c, 0x6fdcf5),
        };
        C(if nuit { n } else { j })
    }
    /// En apesanteur, tout le monde flotte.
    pub fn flotte(self) -> bool {
        self == Self::Station
    }
    pub fn batit(self, nuit: bool) -> (Outils, Ambiance) {
        let mut u = Outils::new();
        let a = match self {
            Self::Salon => salon::batit(&mut u, nuit),
            Self::Campement => campement::batit(&mut u, nuit),
            Self::Toit => toit::batit(&mut u, nuit),
            Self::Station => station::batit(&mut u, nuit),
            Self::Lagon => lagon::batit(&mut u, nuit),
        };
        (u, a)
    }
}

/// `mat(couleur)` : la matière ordinaire des pièces.
pub fn mat(c: impl Into<C>) -> Materiau {
    Materiau {
        couleur: c.into().lineaire(),
        rugosite: 0.5,
        vernis: 0.35,
        rugosite_vernis: 0.3,
        env: 0.4,
        ..Materiau::default()
    }
}
/// `mat(couleur, { roughness: 1, clearcoat: 0 })`
pub fn mate(c: impl Into<C>, rugosite: f32) -> Materiau {
    Materiau { rugosite, vernis: 0., ..mat(c) }
}
/// `lum(couleur)` : une couleur sans éclairage.
pub fn lum(c: impl Into<C>) -> Materiau {
    Materiau::basique(c.into())
}
/// `emissive` et `emissiveIntensity`.
pub fn luit(m: Materiau, c: impl Into<C>, force: f32) -> Materiau {
    Materiau { emission: c.into().lineaire(), force_emission: force, ..m }
}
/// Change la force d'une lumière posée par `lueur`.
pub fn regle_lueur(m: &mut Modele, n: Noeud, k: f32) {
    if let Objet::Lumiere(Lumiere::Ponctuelle { force, .. }) = &mut m.n(n).objet {
        *force = k;
    }
}
/// Une maille dont les sommets bougent à partir de leur place de départ.
pub struct Souple {
    geo: Geo,
    depart: Vec<DVec3>,
}
impl Souple {
    pub fn deforme(&self, m: &mut Modele, f: impl Fn(DVec3) -> DVec3) {
        let g = &mut m.geos[self.geo];
        for (i, p) in self.depart.iter().enumerate() {
            g.pose(i, f(*p));
        }
        g.version += 1;
    }
}
impl From<u32> for C {
    fn from(c: u32) -> Self {
        C(c)
    }
}
/// Dans une pièce, une couleur seule donne la matière ordinaire.
impl From<u32> for Materiau {
    fn from(c: u32) -> Self {
        mat(c)
    }
}
impl From<C> for Materiau {
    fn from(c: C) -> Self {
        mat(c)
    }
}

pub fn ball(r: f64) -> Geometrie {
    geo::ball(r, 40, 28)
}
pub fn cyl(haut: f64, bas: f64, h: f64) -> Geometrie {
    geo::cyl(haut, bas, h, 32)
}
pub fn disque(r: f64, h: f64) -> Geometrie {
    geo::cyl(r, r, h, 64)
}
pub fn bloc(l: f64, h: f64, p: f64) -> Geometrie {
    geo::boite(l, h, p, [1, 1, 1])
}
pub fn rond(g: &mut Toile, x: f64, y: f64, r: f64, c: impl Into<Encre>) {
    g.fond(c);
    g.commence();
    g.arc(x, y, r, 0., 7.);
    g.remplit();
}

/// `outils(G)` : bâtit une pièce dans son modèle.
pub struct Outils {
    pub m: Modele,
    pub ups: Vec<Mouvement>,
    halo: Option<Tex>,
}
impl Outils {
    fn new() -> Self {
        Self { m: Modele::new(), ups: Vec::new(), halo: None }
    }
    pub fn put(
        &mut self,
        par: Noeud,
        g: Geometrie,
        m: impl Into<Materiau>,
        pose: impl Into<Pose>,
    ) -> Noeud {
        let (m, o) = (m.into(), pose.into());
        let ombre = m.genre != Genre::Basique;
        let mat = self.m.mats.iter().position(|x| *x == m).unwrap_or_else(|| self.m.mat(m));
        let geo = self.m.geo(g);
        let n = self.m.ajoute(par, Objet::Maille { geo, mat }, o.p);
        let x = self.m.n(n);
        x.rot = Rotation::Xyz(o.r);
        x.ech = o.s.map_or(DVec3::ONE, DVec3::from);
        x.porte_ombre = ombre;
        x.recoit_ombre = ombre;
        n
    }
    pub fn grp(&mut self, par: Noeud, x: f64, y: f64, z: f64) -> Noeud {
        self.m.groupe(par, [x, y, z])
    }
    /// Donne au nœud sa propre matière, pour l'animer sans toucher les autres.
    pub fn propre(&mut self, n: Noeud) -> Mat {
        let copie = match self.m.noeuds[n].objet {
            Objet::Maille { mat, .. } | Objet::Sprite { mat } => self.m.mats[mat].clone(),
            _ => Materiau::default(),
        };
        let neuve = self.m.mat(copie);
        if let Objet::Maille { mat, .. } | Objet::Sprite { mat } = &mut self.m.n(n).objet {
            *mat = neuve;
        }
        neuve
    }
    /// Prépare une maille posée par `put` à se déformer.
    pub fn souple(&self, n: Noeud) -> Souple {
        let geo = match self.m.noeuds[n].objet {
            Objet::Maille { geo, .. } => geo,
            _ => unreachable!("seules les mailles se déforment"),
        };
        let g = &self.m.geos[geo];
        Souple { geo, depart: (0..g.positions.len()).map(|i| g.p(i)).collect() }
    }
    /// Le paysage peint, au fond de la pièce.
    pub fn fond(&mut self, px: [u32; 2], peint: impl FnOnce(&mut Toile), p: P3, taille: [f64; 2]) {
        let carte = self.toile(px[0], px[1], peint);
        let m = Materiau { brume: false, ..Self::image(carte) };
        self.put(RACINE, geo::plan(taille[0], taille[1], 1, 1), m, p);
    }
    /// `toile` : une image dessinée une fois.
    pub fn toile(&mut self, l: u32, h: u32, peint: impl FnOnce(&mut Toile)) -> Carte {
        let mut t = Toile::new(l, h);
        peint(&mut t);
        let tex = self.m.texture(t.texture(true, false, Filtre::Lisse));
        Carte { tex, rep: [1.; 2] }
    }
    pub fn image(carte: Carte) -> Materiau {
        Materiau { carte: Some(carte), ..Materiau::basique(BLANC) }
    }
    pub fn lueur(&mut self, par: Noeud, c: u32, p: P3, force: f32, distance: f32) -> Noeud {
        let couleur = C(c).lineaire();
        let l = Lumiere::Ponctuelle { couleur, force, distance, decroissance: 1.6 };
        self.m.ajoute(par, Objet::Lumiere(l), p)
    }
    /// Halo peint : une lumière douce sans traitement d'image. Rend sa matière.
    pub fn halo(&mut self, par: Noeud, c: u32, p: P3, s: f64, opacite: f32) -> (Noeud, Mat) {
        let tex = *self.halo.get_or_insert_with(|| {
            let mut g = Toile::new(128, 128);
            let b = |a| Teinte(BLANC, a);
            g.fond(Encre::Ronde(
                [64., 64., 0., 64., 64., 64.],
                vec![(0., b(1.)), (0.35, b(0.35)), (1., b(0.))],
            ));
            g.remplit_rect(0., 0., 128., 128.);
            self.m.texture(g.texture(true, false, Filtre::Lisse))
        });
        let mat = self.m.mat(Materiau {
            carte: Some(Carte { tex, rep: [1.; 2] }),
            transparent: true,
            opacite,
            ecrit_profondeur: false,
            additif: true,
            ..lum(c)
        });
        let n = self.m.ajoute(par, Objet::Sprite { mat }, p);
        self.m.n(n).ech = DVec3::new(s, s, 1.);
        (n, mat)
    }
    pub fn anime(&mut self, f: impl FnMut(&mut Modele, &mut Tic) + Send + 'static) {
        self.ups.push(Box::new(f));
    }
    /// Guirlande d'ampoules entre deux points.
    pub fn guirlande(&mut self, a: P3, b: P3, n: usize, fleche: f64, cols: &'static [u32], k: f64) {
        let pts: Vec<P3> = (0..=n)
            .map(|i| {
                let t = i as f64 / n as f64;
                let mut p = [0, 1, 2].map(|j| a[j] + (b[j] - a[j]) * t);
                p[1] -= (t * PI).sin() * fleche;
                p
            })
            .collect();
        self.put(RACINE, geo::tube(&pts, 0.025, n * 3, false), 0x2a1230, [0.; 3]);
        let mats: Vec<Mat> = pts[1..n]
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let pose = crate::atelier::en(p[0], p[1] - 0.14, p[2]).s(1., 1.25, 1.);
                let l = self.put(RACINE, geo::ball(0.12, 16, 12), lum(cols[i % cols.len()]), pose);
                self.propre(l)
            })
            .collect();
        self.anime(move |m, q| {
            for (i, x) in mats.iter().enumerate() {
                let v = k * (0.72 + 0.28 * (q.t * 2. + i as f64 * 1.9).sin());
                m.mats[*x].couleur = C(cols[i % cols.len()]).fois(v);
            }
        });
    }
}
