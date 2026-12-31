//! La vie des persos : traduction de `reference/ondvie.js`.
use std::{
    f64::consts::{PI, TAU},
    sync::LazyLock,
};

use glam::DVec3;
use protocole::{Effet, Famille, Finition, Recette, Signature};

use crate::{
    atelier::{Anim, Q, R},
    couleur::{BLANC, C, light},
    familles::batit,
    graphe::*,
    toile::{Encre, Teinte, Toile},
};

/// Hasard des mouvements : xorshift, une graine par perso.
#[derive(Clone)]
pub struct Hasard(u64);
impl Hasard {
    pub fn new(graine: u64) -> Self {
        Self(graine.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    pub fn tire(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn al(&mut self, a: f64, b: f64) -> f64 {
        a + self.tire() * (b - a)
    }
    pub fn un<T: Copy>(&mut self, a: &[T]) -> T {
        a[(self.tire() * a.len() as f64) as usize]
    }
    pub fn couleur(&mut self, a: &[u32]) -> C {
        C(self.un(a))
    }
}
pub fn smooth(x: f64) -> f64 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
pub fn vers(a: f64, b: f64, k: f64, dt: f64) -> f64 {
    a + (b - a) * (1. - (-k * dt).exp())
}

// ---------- particules : atlas 4 × 4 dessiné au démarrage ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forme {
    Point,
    Etoile,
    Coeur,
    Note,
    Zzz,
    Bulle,
    Flocon,
    Eclair,
    Petale,
    Flamme,
    Confetti,
    Fumee,
    Anneau,
    Goutte,
    Exclamation,
    Rond,
}
use Forme as F;
const FORMES: [Forme; 16] = [
    F::Point,
    F::Etoile,
    F::Coeur,
    F::Note,
    F::Zzz,
    F::Bulle,
    F::Flocon,
    F::Eclair,
    F::Petale,
    F::Flamme,
    F::Confetti,
    F::Fumee,
    F::Anneau,
    F::Goutte,
    F::Exclamation,
    F::Rond,
];

fn dessine_forme(g: &mut Toile, f: Forme) {
    g.commence();
    let disque = |g: &mut Toile, x: f64, y: f64, r: f64| {
        g.commence();
        g.arc(x, y, r, 0., 7.);
        g.remplit();
    };
    match f {
        F::Point => {
            let b = |a| Teinte(BLANC, a);
            g.fond(Encre::Ronde(
                [0., 0., 0., 0., 0., 54.],
                vec![(0., b(1.)), (0.25, b(0.9)), (0.45, b(0.28)), (1., b(0.))],
            ));
            g.remplit_rect(-64., -64., 128., 128.);
        }
        F::Etoile => {
            for i in 0..8 {
                let (s, c) = (f64::from(i) * PI / 4. - PI / 2.).sin_cos();
                let r = if i % 2 == 1 { 13. } else { 54. };
                g.ligne(c * r, s * r);
            }
            g.ferme();
            g.remplit();
        }
        F::Coeur => {
            g.va(0., 46.);
            g.cubique([-78., -8.], [-40., -62.], [0., -24.]);
            g.cubique([40., -62.], [78., -8.], [0., 46.]);
            g.remplit();
        }
        F::Note => {
            g.ellipse(-20., 34., 20., 15., -0.35, 0., 7.);
            g.remplit();
            g.epais(10.);
            g.commence();
            g.va(-3., 32.);
            g.ligne(-3., -40.);
            g.quad(26., -30., 28., 2.);
            g.trace();
        }
        F::Zzz => {
            g.epais(15.);
            g.va(-30., -34.);
            g.ligne(30., -34.);
            g.ligne(-30., 34.);
            g.ligne(30., 34.);
            g.trace();
        }
        F::Bulle => {
            g.epais(7.);
            g.alpha(0.85);
            g.arc(0., 0., 46., 0., 7.);
            g.trace();
            g.alpha(0.18);
            g.remplit();
            g.alpha(1.);
            g.commence();
            g.ellipse(-18., -20., 11., 7., -0.7, 0., 7.);
            g.remplit();
        }
        F::Flocon => {
            g.epais(8.);
            for i in 0..3 {
                g.garde();
                g.tourne(f64::from(i) * PI / 3.);
                g.commence();
                g.va(-46., 0.);
                g.ligne(46., 0.);
                for s in [-1., 1.] {
                    for y in [14., -14.] {
                        g.va(s * 28., 0.);
                        g.ligne(s * 42., y);
                    }
                }
                g.trace();
                g.rend();
            }
        }
        F::Eclair => {
            for [x, y] in [[10., -54.], [-30., 8.], [-4., 8.], [-12., 54.], [30., -12.], [4., -12.]]
            {
                g.ligne(x, y);
            }
            g.ferme();
            g.remplit();
        }
        F::Petale => {
            g.va(0., -46.);
            g.cubique([44., -20.], [30., 40.], [0., 46.]);
            g.cubique([-30., 40.], [-44., -20.], [0., -46.]);
            g.remplit();
        }
        F::Flamme => {
            g.va(4., -54.);
            g.cubique([48., -6.], [40., 46.], [0., 48.]);
            g.cubique([-42., 46.], [-40., 2.], [-12., -16.]);
            g.quad(-4., -30., 4., -54.);
            g.remplit();
        }
        F::Confetti => g.remplit_rect(-28., -14., 56., 28.),
        F::Fumee => {
            g.alpha(0.7);
            for [x, y, r] in [[-18., 8., 26.], [16., 10., 28.], [0., -14., 28.]] {
                disque(g, x, y, r);
            }
            g.alpha(1.);
        }
        F::Anneau => {
            g.epais(9.);
            g.arc(0., 0., 50., 0., 7.);
            g.trace();
        }
        F::Goutte => {
            g.va(0., -48.);
            g.cubique([40., 6.], [32., 44.], [0., 46.]);
            g.cubique([-32., 44.], [-40., 6.], [0., -48.]);
            g.remplit();
        }
        F::Exclamation => {
            g.va(-14., -52.);
            g.ligne(14., -52.);
            g.ligne(8., 14.);
            g.ligne(-8., 14.);
            g.ferme();
            g.remplit();
            disque(g, 0., 38., 12.);
        }
        F::Rond => disque(g, 0., 0., 44.),
    }
}
/// Atlas de 512 × 512, une forme par case de 128. Le même pour toutes les scènes : la carte
/// graphique n'en garde qu'un.
pub fn atlas() -> Texture {
    static ATLAS: LazyLock<Texture> = LazyLock::new(peint_atlas);
    ATLAS.clone()
}
fn peint_atlas() -> Texture {
    let mut g = Toile::new(512, 512);
    for (i, f) in FORMES.into_iter().enumerate() {
        let (x, y) = ((i % 4 * 128) as f64, (i / 4 * 128) as f64);
        g.garde();
        g.rond();
        g.fond(BLANC);
        g.encre(BLANC);
        g.commence();
        g.rect(x, y, 128., 128.);
        g.decoupe();
        g.deplace(x + 64., y + 64.);
        dessine_forme(&mut g, f);
        g.rend();
    }
    // Seul l'alpha est lu.
    g.texture(false, false, Filtre::Lisse)
}

/// Une particule à émettre. Mêmes valeurs par défaut que la référence.
#[derive(Clone, Copy, Debug)]
pub struct Jet {
    pub forme: Forme,
    pub couleur: C,
    pub taille: f64,
    pub vie: f64,
    pub v: P3,
    pub g: f64,
    pub flotte: f64,
    /// Angle de départ ; au hasard sinon.
    pub r: Option<f64>,
    pub tourne: f64,
    pub grossit: f64,
    pub alpha: f64,
}
pub const JET: Jet = Jet {
    forme: F::Point,
    couleur: BLANC,
    taille: 0.15,
    vie: 1.5,
    v: [0., 0.4, 0.],
    g: 0.,
    flotte: 0.,
    r: None,
    tourne: 0.,
    grossit: 0.,
    alpha: 1.,
};
struct Grain {
    j: Jet,
    p: DVec3,
    vy: f64,
    r: f64,
    ph: f64,
    t: f64,
    lin: [f32; 3],
}
pub struct Particules {
    max: usize,
    grains: Vec<Grain>,
    points: Vec<Point>,
    h: Hasard,
    /// Faux : plus rien n'est émis.
    pub actives: bool,
}
impl Particules {
    pub fn new(max: usize) -> Self {
        Self {
            max,
            grains: Vec::with_capacity(max),
            points: Vec::with_capacity(max),
            h: Hasard::new(77),
            actives: true,
        }
    }
    pub fn points(&self) -> &[Point] {
        &self.points
    }
    pub fn vide(&mut self) {
        self.grains.clear();
        self.points.clear();
    }
    pub fn emet(&mut self, p: DVec3, j: Jet) {
        if !self.actives {
            return;
        }
        if self.grains.len() >= self.max {
            self.grains.remove(0);
        }
        let ph = self.h.tire() * 7.;
        let r = j.r.unwrap_or_else(|| (self.h.tire() - 0.5) * 0.6);
        self.grains.push(Grain { j, p, vy: j.v[1], r, ph, t: 0., lin: j.couleur.lineaire() });
    }
    pub fn avance(&mut self, dt: f64) {
        self.points.clear();
        let points = &mut self.points;
        self.grains.retain_mut(|p| {
            p.t += dt;
            if p.t >= p.j.vie {
                return false;
            }
            let j = &p.j;
            p.vy += j.g * dt;
            p.p.x += (j.v[0] + (p.t * 3. + p.ph).sin() * j.flotte) * dt;
            p.p.y += p.vy * dt;
            p.p.z += j.v[2] * dt;
            p.r += j.tourne * dt;
            let k = p.t / j.vie;
            let a = (k * 7.).min((1. - k) * 3.).min(1.) * j.alpha;
            let [r, v, b] = p.lin;
            points.push(Point {
                position: p.p.as_vec3().to_array(),
                taille: (j.taille * (1. + j.grossit * k) * (0.35 + k * 9.).min(1.)) as f32,
                couleur: [r, v, b, a as f32],
                forme: f32::from(j.forme as u8),
                angle: p.r as f32,
            });
            true
        });
    }
}

// ---------- auras ----------

/// L'effet choisi, ou celui qui vient tout seul avec la recette (`AUTO`).
pub fn effet_de(r: &Recette) -> Effet {
    use Signature as S;
    match (r.effet, r.fin, r.sig) {
        (Effet::Auto, Finition::Cosmos, _) => Effet::Cosmos,
        (Effet::Auto, Finition::Givre, _) => Effet::Neige,
        (Effet::Auto, Finition::Or, _) => Effet::Etincelles,
        (Effet::Auto, _, S::Braise | S::Flamme) => Effet::Braises,
        (Effet::Auto, _, S::Eclair) => Effet::Eclairs,
        (Effet::Auto, _, S::Bulles) => Effet::Bulles,
        (Effet::Auto, _, S::Fee | S::Astre) => Effet::Etincelles,
        (Effet::Auto, _, S::Bourgeon) => Effet::Petales,
        (Effet::Auto, ..) => Effet::Rien,
        (e, ..) => e,
    }
}
/// Où naît l'aura : autour, au-dessus de la tête, ou plus haut pour ce qui tombe.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Haut {
    Autour,
    Tete,
    Ciel,
}
fn aura(e: Effet) -> Option<(f64, Haut)> {
    Some(match e {
        Effet::Rien | Effet::Auto => return None,
        Effet::Etincelles => (5., Haut::Autour),
        Effet::Bulles => (3.2, Haut::Autour),
        Effet::Coeurs => (2.4, Haut::Autour),
        Effet::Braises => (11., Haut::Tete),
        Effet::Neige => (5., Haut::Ciel),
        Effet::Notes => (1.8, Haut::Autour),
        Effet::Eclairs => (4., Haut::Autour),
        Effet::Petales => (3., Haut::Ciel),
        Effet::Cosmos => (5., Haut::Autour),
    })
}
fn jet_d_aura(h: &mut Hasard, e: Effet, c3: C) -> Jet {
    match e {
        Effet::Etincelles => Jet {
            forme: F::Etoile,
            couleur: h.un(&[BLANC, C(0xffe27a), light(c3, 0.4)]),
            taille: h.al(0.08, 0.2),
            vie: h.al(0.7, 1.4),
            v: [0., h.al(0.02, 0.2), 0.],
            tourne: 1.,
            ..JET
        },
        Effet::Bulles => Jet {
            forme: F::Bulle,
            couleur: h.couleur(&[0xdff8ff, 0xbff0ff]),
            taille: h.al(0.1, 0.24),
            vie: h.al(1.8, 3.),
            v: [0., h.al(0.4, 0.7), 0.],
            flotte: 0.3,
            ..JET
        },
        Effet::Coeurs => Jet {
            forme: F::Coeur,
            couleur: h.couleur(&[0xff5d8f, 0xff9ecb, 0xff3d6e]),
            taille: h.al(0.13, 0.24),
            vie: h.al(1.5, 2.4),
            v: [0., h.al(0.35, 0.6), 0.],
            flotte: 0.35,
            r: Some(h.al(-0.3, 0.3)),
            ..JET
        },
        Effet::Braises => Jet {
            forme: if h.tire() < 0.35 { F::Flamme } else { F::Point },
            couleur: h.couleur(&[0xffcb2e, 0xff8f2e, 0xff5a4f]),
            taille: h.al(0.07, 0.19),
            vie: h.al(0.7, 1.5),
            v: [h.al(-0.15, 0.15), h.al(0.6, 1.1), 0.],
            flotte: 0.5,
            grossit: -0.7,
            r: Some(0.),
            ..JET
        },
        Effet::Neige => Jet {
            forme: F::Flocon,
            couleur: h.couleur(&[0xffffff, 0xcdeeff]),
            taille: h.al(0.09, 0.17),
            vie: h.al(1.6, 2.6),
            v: [0., -h.al(0.3, 0.55), 0.],
            flotte: 0.35,
            tourne: 0.8,
            ..JET
        },
        Effet::Notes => Jet {
            forme: F::Note,
            couleur: h.couleur(&[0xf0c83f, 0xff9ecb, 0x8fe6ff]),
            taille: h.al(0.2, 0.3),
            vie: h.al(1.5, 2.2),
            v: [h.al(-0.2, 0.2), h.al(0.4, 0.6), 0.],
            flotte: 0.5,
            r: Some(h.al(-0.3, 0.3)),
            ..JET
        },
        Effet::Eclairs => Jet {
            forme: F::Eclair,
            couleur: h.couleur(&[0xffe94a, 0xffffff, 0x8fe6ff]),
            taille: h.al(0.14, 0.3),
            vie: h.al(0.18, 0.4),
            v: [0.; 3],
            ..JET
        },
        Effet::Petales => Jet {
            forme: F::Petale,
            couleur: h.couleur(&[0xffb8d9, 0xff9ecb, 0xffe3ef]),
            taille: h.al(0.1, 0.18),
            vie: h.al(2., 3.),
            v: [h.al(-0.25, 0.1), -h.al(0.25, 0.45), 0.],
            flotte: 0.5,
            tourne: 1.6,
            ..JET
        },
        Effet::Cosmos | Effet::Rien | Effet::Auto => Jet {
            forme: if h.tire() < 0.4 { F::Etoile } else { F::Point },
            couleur: h.couleur(&[0xffffff, 0xb9a8ff, 0xff9df0, 0x8fd0ff]),
            taille: h.al(0.05, 0.15),
            vie: h.al(1.2, 2.4),
            v: [0., h.al(0.02, 0.12), 0.],
            tourne: 0.5,
            ..JET
        },
    }
}

// ---------- gestes ----------

/// Les dix gestes, l'arrivée et le départ.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Geste {
    Salut,
    Rire,
    Danse,
    Sursaut,
    Applaudir,
    Saut,
    Coeur,
    Gg,
    Facepalm,
    Etirement,
    Arrive,
    Part,
}
impl From<protocole::Geste> for Geste {
    fn from(g: protocole::Geste) -> Self {
        use protocole::Geste as G;
        match g {
            G::Salut => Self::Salut,
            G::Rire => Self::Rire,
            G::Danse => Self::Danse,
            G::Sursaut => Self::Sursaut,
            G::Applaudir => Self::Applaudir,
            G::Saut => Self::Saut,
            G::Coeur => Self::Coeur,
            G::Gg => Self::Gg,
            G::Facepalm => Self::Facepalm,
            G::Etirement => Self::Etirement,
        }
    }
}
pub const TOUS: [Geste; 12] = [
    Geste::Salut,
    Geste::Rire,
    Geste::Danse,
    Geste::Sursaut,
    Geste::Applaudir,
    Geste::Saut,
    Geste::Coeur,
    Geste::Gg,
    Geste::Facepalm,
    Geste::Etirement,
    Geste::Arrive,
    Geste::Part,
];
impl Geste {
    /// Durée en secondes (`DUREE`).
    pub fn duree(self) -> f64 {
        match self {
            Self::Salut => 2.2,
            Self::Rire => 2.0,
            Self::Danse => 4.2,
            Self::Sursaut => 1.0,
            Self::Applaudir => 1.9,
            Self::Saut => 0.8,
            Self::Coeur => 1.7,
            Self::Gg => 1.8,
            Self::Facepalm => 2.0,
            Self::Etirement => 2.4,
            Self::Arrive => 0.9,
            Self::Part => 0.6,
        }
    }
}
struct EnCours {
    g: Geste,
    t: f64,
    d: f64,
    pouf: bool,
    fait: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Etat {
    /// Volume de la voix reçue, de 0 à 1.
    pub parle: f64,
    pub muet: bool,
    pub sourd: bool,
    pub absent: bool,
    pub ecrit: bool,
    pub partage: bool,
}

/// Ce que la pièce dit au perso pour cette image.
pub struct Instant<'a> {
    pub t: f64,
    pub dt: f64,
    /// Angle voulu vers la personne qui parle, et son identifiant.
    pub regarde: Option<(f64, i64)>,
    pub p: Option<&'a mut Particules>,
    pub aura: bool,
    /// Densité et taille des effets.
    pub dense: f64,
    pub gros: f64,
}

pub struct Perso {
    pub recette: Recette,
    pub m: Modele,
    /// Groupe posé par la pièce : place, orientation, échelle.
    pub racine: Noeud,
    corps: Noeud,
    pub etat: Etat,
    geste: Option<EnCours>,
    /// `v.ry` : orientation de la place.
    pub ry: f64,
    pub hauteur: f64,
    /// Hauteur de la tête, pour cadrer un avatar.
    pub haut: f64,
    pub sans_siege: bool,
    ups: Vec<Anim>,
    pub(crate) tete: Noeud,
    plat: bool,
    /// Animations réduites : la bouche et la pose de l'état, sans geste ni balancement.
    pub calme: bool,
    /// Décalage du temps, propre à chacun.
    pub ph: f64,
    regard: f64,
    pub(crate) cible: f64,
    prochain: f64,
    prof: f64,
    hoche: f64,
    clin: f64,
    pub(crate) clin_fin: f64,
    em: f64,
    ea: f64,
    vol: f64,
    pub lent: f64,
    bras: [[f64; 2]; 2],
    h0: f64,
    base0: f64,
    creux: f64,
    dernier: Option<i64>,
    /// Cuisse, pied, et leurs positions de départ.
    jambes: Vec<(Noeud, Noeud, DVec3, DVec3)>,
    r: R,
    h: Hasard,
}

/// Lisible par `perso` : la maille ou le groupe est-il un socle à retirer ?
fn est_socle(m: &Modele, n: Noeud, r: &Recette, groupes: usize) -> bool {
    let x = &m.noeuds[n];
    let maille = matches!(x.objet, Objet::Maille { .. });
    let groupe = x.objet == Objet::Groupe;
    let mare = r.style == Famille::Mare;
    let rayon = match x.objet {
        Objet::Maille { geo, .. } => {
            let g = &m.geos[geo];
            let (mut a, mut b) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
            for i in 0..g.positions.len() {
                a = a.min(g.p(i));
                b = b.max(g.p(i));
            }
            let c = (a + b) / 2.;
            (0..g.positions.len()).fold(0f64, |v, i| v.max(g.p(i).distance(c)))
        }
        _ => 0.,
    };
    maille && r.sig != Signature::Nuage && (x.pos.y < -0.05 || rayon > 0.5 && x.pos.y < 0.12)
        || mare && maille && x.pos.y < 0.
        || mare && groupe && x.pos.x < -0.5
        || r.style == Famille::Circuit && r.sig == Signature::Podium && groupes == 2 && groupe
}

impl Perso {
    pub fn new(recette: Recette, graine: u64) -> Self {
        let mut h = Hasard::new(graine);
        let r = R::new(recette);
        let b = batit(r);
        let mut m = b.kit.m;
        let mut tete = b.kit.tete;
        // Le corps rejoint un groupe animé ; le socle reste invisible.
        let plat = recette.style == Famille::Pixel;
        let racine = m.groupe(RACINE, [0.; 3]);
        let corps = m.groupe(racine, [0.; 3]);
        let mut groupes = 0;
        for n in std::mem::take(&mut m.noeuds[RACINE].enfants) {
            if n == racine {
                m.noeuds[RACINE].enfants.push(n);
                continue;
            }
            if m.noeuds[n].objet == Objet::Groupe {
                groupes += 1;
            }
            if est_socle(&m, n, &recette, groupes) {
                m.noeuds[n].visible = false;
                m.noeuds[RACINE].enfants.push(n);
            } else {
                m.noeuds[n].parent = Some(corps);
                m.noeuds[corps].enfants.push(n);
            }
        }
        if recette.style == Famille::Mouton
            && let Some(p) = m.noeuds[tete].parent
        {
            tete = p;
        }
        let mut jambes = Vec::new();
        let assise = matches!(
            recette.style,
            Famille::Laine | Famille::Doudou | Famille::Farceur | Famille::Circuit
        );
        if assise
            && !matches!(recette.sig, Signature::Kart | Signature::Skate)
            && let Some(p) = m.noeuds[tete].parent
        {
            let k: Vec<Noeud> = m.noeuds[p]
                .enfants
                .iter()
                .copied()
                .filter(|n| matches!(m.noeuds[*n].objet, Objet::Maille { .. }))
                .skip(1)
                .take(4)
                .collect();
            if let [a, b, c, d] = k[..] {
                jambes = [(a, b), (c, d)]
                    .map(|(a, b)| (a, b, m.noeuds[a].pos, m.noeuds[b].pos))
                    .to_vec();
            }
        }
        let podium = recette.style == Famille::Circuit && recette.sig == Signature::Podium;
        let h0 = if plat { 0. } else { m.n(tete).angles()[1] };
        Self {
            recette,
            haut: b.haut,
            racine,
            corps,
            etat: Etat::default(),
            geste: None,
            ry: 0.,
            hauteur: if plat { 2.05 } else { b.haut + 0.95 },
            sans_siege: matches!(recette.sig, Signature::Kart | Signature::Skate)
                || matches!(recette.style, Famille::Esprit | Famille::Mouton),
            ups: b.kit.ups,
            tete,
            plat,
            calme: false,
            ph: h.tire() * 40.,
            regard: 0.,
            cible: 0.,
            prochain: 0.,
            prof: 0.,
            hoche: 0.,
            clin: h.al(1., 4.),
            clin_fin: 0.,
            em: 0.,
            ea: 0.,
            vol: 0.,
            lent: 0.,
            bras: [[0.; 2]; 2],
            h0,
            base0: if podium { -0.2 } else { 0. },
            creux: 0.,
            dernier: None,
            jambes,
            r,
            h,
            m,
        }
    }

    /// Plie les jambes : 0 debout, 1 assis.
    pub fn assis(&mut self, k: f64) {
        for (c, p, c0, p0) in &self.jambes {
            let n = self.m.n(*c);
            n.pos = *c0 + DVec3::new(0., 0.1 * k, 0.2 * k);
            n.angles()[0] = -1.35 * k;
            let n = self.m.n(*p);
            n.pos = *p0 + DVec3::new(0., 0.08 * k, 0.34 * k);
            n.angles()[0] = -0.95 * k;
        }
        self.creux = if self.jambes.is_empty() { 0. } else { 0.1 * k };
    }

    pub fn joue(&mut self, g: Geste) {
        self.geste = Some(EnCours { g, t: 0., d: g.duree(), pouf: false, fait: false });
        self.em = 0.;
    }
    pub fn geste(&self) -> Option<Geste> {
        self.geste.as_ref().map(|g| g.g)
    }
    /// Volume lissé de la voix.
    pub fn vol(&self) -> f64 {
        self.vol
    }
    pub fn visible(&self) -> bool {
        self.m.noeuds[self.racine].visible
    }

    pub fn avance(&mut self, o: Instant<'_>) {
        let Instant { dt, p, .. } = o;
        let t = o.t + self.ph;
        let e = self.etat;
        let h = &mut self.h;
        if self.calme {
            self.geste = None;
            // Ni clignement, ni regard qui se promène.
            (self.clin, self.cible, self.prochain, self.hoche) = (9., 0., 9., 0.);
        }
        let (mut k, mut g) = (0., None);
        let mut poufs: [Option<f64>; 1] = [None];
        let mut exclame = false;
        if let Some(v) = &mut self.geste {
            v.t += dt;
            k = v.t / v.d;
            g = Some(v.g);
            if k >= 1. {
                if v.g == Geste::Part {
                    self.m.noeuds[self.racine].visible = false;
                }
                self.geste = None;
                g = None;
            } else {
                match v.g {
                    Geste::Arrive if k > 0.5 && !v.pouf => {
                        v.pouf = true;
                        poufs[0] = Some(0.2);
                    }
                    Geste::Part if k > 0.5 && !v.pouf => {
                        v.pouf = true;
                        poufs[0] = Some(0.8);
                    }
                    Geste::Sursaut if !v.fait => {
                        v.fait = true;
                        exclame = true;
                    }
                    _ => {}
                }
            }
        }
        let dodo = e.absent && g.is_none();
        let parle = if e.muet || dodo { 0. } else { e.parle };
        self.vol = vers(self.vol, parle, 26., dt);
        self.lent = vers(self.lent, if parle > 0.06 { 1. } else { 0. }, 3., dt);
        self.prof = vers(self.prof, if dodo { 1. } else { 0. }, 1.6, dt);
        self.clin -= dt;
        if self.clin < 0. {
            self.clin_fin = 0.13;
            self.clin = if h.tire() < 0.18 { 0.3 } else { h.al(2.2, 6.) };
        }
        self.clin_fin -= dt;
        let blink = self.prof > 0.5
            || self.clin_fin > 0.
            || g == Some(Geste::Rire) && k < 0.85
            || g == Some(Geste::Facepalm);

        // Regard : la personne qui parle, sinon la tête se promène.
        self.prochain -= dt;
        if self.prochain < 0. {
            self.prochain = h.al(1.4, 4.5);
            self.cible = match o.regarde {
                Some((a, _)) if h.tire() < 0.82 => a + h.al(-0.08, 0.08),
                _ => h.al(-0.55, 0.55),
            };
            if self.lent > 0.5 {
                self.cible = h.al(-0.4, 0.4);
            }
            if o.regarde.is_some() && h.tire() < 0.35 {
                self.hoche = 1.;
            }
        }
        if let Some((_, qui)) = o.regarde
            && self.dernier != Some(qui)
        {
            self.dernier = Some(qui);
            self.prochain = h.al(0.1, 0.6);
        }
        let but = if dodo { 0. } else { self.cible.clamp(-0.8, 0.8) };
        self.regard = vers(self.regard, but, 4.5, dt);
        self.hoche = (self.hoche - dt * 1.1).max(0.);

        let (mut y, mut sx, mut sy, mut rz, mut rx, mut hx, mut hz) = (0., 1., 1., 0., 0., 0., 0.);
        let mut talk = self.vol;
        let env = smooth((k * 5.).min((1. - k) * 5.));
        let (l, vol) = if self.calme { (0., 0.) } else { (self.lent, self.vol) };
        let bat = (t * 6.6).sin().abs();
        // Bras au repos, qui parlent avec les mains.
        let mut b0 = [-0.32 - (t * 1.7).sin() * 0.05, 0.];
        let mut b1 = [0.32 + (t * 1.7 + 0.6).sin() * 0.05, 0.];
        let ge = l * (0.35 + vol * 0.65);
        let w0 = 0.5 + 0.5 * (t * 2.3).sin();
        let w1 = 0.5 + 0.5 * (t * 2.9 + 2.).sin();
        b0[0] -= ge * w0 * 1.25;
        b1[0] += ge * w1 * 1.35;
        b0[1] -= ge * w0 * 0.5;
        b1[1] -= ge * w1 * 0.5;
        if g.is_none() {
            if e.sourd {
                b0 = [-2.05, -0.35];
                b1 = [2.05, -0.35];
                hz += (t * 0.9).sin() * 0.04;
            }
            if e.ecrit {
                b0 = [-0.15, -1.1 + (t * 17.).sin() * 0.12];
                b1 = [0.15, -1.1 + (t * 17. + 2.).sin() * 0.12];
                hx += 0.16;
            }
            if e.partage {
                b0 = [-0.45, -1.25];
                b1 = [0.45, -1.25];
            }
        }
        if dodo {
            b0 = [-0.12, 0.];
            b1 = [0.12, 0.];
        }
        hx += self.prof * (0.3 + (t * 1.1).sin() * 0.05) - l * vol * 0.1
            + if self.hoche > 0. { (self.hoche * PI * 4.).sin() * 0.11 } else { 0. };
        hz += (t * 0.55).sin() * 0.04 + l * (t * 2.1).sin() * 0.055 + self.prof * 0.16;
        y += l * vol * 0.035;
        sy += if dodo { (t * 1.1).sin() * 0.02 } else { (t * 2.1).sin() * 0.009 };
        rx += l * 0.035;
        match g {
            None => {}
            Some(Geste::Salut) => {
                b1 = [0.32 + (1.55 + (t * 11.).sin() * 0.4 - 0.32) * env, -0.25 * env];
                hz -= 0.14 * env;
            }
            Some(Geste::Rire) => {
                y += bat * 0.07 * env;
                hx -= 0.2 * env;
                talk = talk.max((0.45 + 0.45 * (t * 19.).sin()) * env);
                b0 = [-0.55 * env - 0.3, -0.8 * env];
                b1 = [0.55 * env + 0.3, -0.8 * env];
                rz += (t * 13.).sin() * 0.025 * env;
            }
            Some(Geste::Danse) => {
                // Temps commun : tout le monde danse en rythme.
                let m = o.t * PI * 2.;
                let h = m.sin().abs();
                y += h * 0.2 * env;
                sx += (0.5 - h) * 0.07 * env;
                sy -= (0.5 - h) * 0.09 * env;
                rz += m.sin() * 0.1 * env;
                hz += (m + 0.6).sin() * 0.13 * env;
                b0 = [-(0.9 + m.sin() * 1.2) * env - 0.3, 0.];
                b1 = [(0.9 - m.sin() * 1.2) * env + 0.3, 0.];
            }
            Some(Geste::Sursaut) => {
                let j = ((k * 2.4).min(1.) * PI).sin().max(0.);
                y += j * 0.42;
                sy += j * 0.12;
                b0 = [-1.95 * env, -0.5 * env];
                b1 = [1.95 * env, -0.5 * env];
                talk = talk.max(0.9 * env);
                hx -= 0.12 * env;
            }
            Some(g @ (Geste::Applaudir | Geste::Gg)) => {
                let m = (t * 17.).sin() * 0.2;
                b0 = [0.18 + m, -1.45 * env];
                b1 = [-0.18 - m, -1.45 * env];
                y += bat * 0.05 * env;
                if g == Geste::Gg {
                    let a = (1.8 + (t * 15.).sin() * 0.3) * env;
                    b0 = [-a, -0.6 * env];
                    b1 = [a, -0.6 * env];
                    y += (k * PI * 3.).sin().abs() * 0.22;
                    talk = talk.max(0.7 * env);
                }
            }
            Some(Geste::Saut) => {
                y += (k * PI).sin() * 0.5;
                sy += (k * PI * 2.).cos() * -0.09;
                sx += (k * PI * 2.).cos() * 0.06;
                b0 = [-1.7 * env, 0.];
                b1 = [1.7 * env, 0.];
            }
            Some(Geste::Coeur) => {
                b0 = [0.1, -1.3 * env];
                b1 = [-0.1, -1.3 * env];
                hz += (t * 5.).sin() * 0.1 * env;
            }
            Some(Geste::Facepalm) => {
                b1 = [0.05, -2.35 * env];
                hx += 0.26 * env;
                hz += (t * 5.).sin() * 0.05 * env;
            }
            Some(Geste::Etirement) => {
                b0 = [-2. * env, -0.3 * env];
                b1 = [2. * env, -0.3 * env];
                sy += 0.06 * env;
                hx -= 0.15 * env;
                talk = talk.max(0.75 * smooth((k * PI).sin() * 1.4 - 0.3));
            }
            Some(Geste::Arrive) => {
                let q = smooth(k * 1.6);
                let z = if k > 0.55 {
                    ((k - 0.55) * 22.).sin() * (-(k - 0.55) * 9.).exp() * 0.2
                } else {
                    0.
                };
                y += (1. - q) * 3.;
                sy += z;
                sx -= z * 0.7;
                b0 = [-2.3 * (1. - k), 0.];
                b1 = [2.3 * (1. - k), 0.];
            }
            Some(Geste::Part) => {
                let q = smooth(k);
                sx = (1. - q).max(0.01);
                sy = sx;
                y += q * 0.3;
            }
        }
        for (c, b) in self.bras.iter_mut().zip([b0, b1]) {
            c[0] = vers(c[0], b[0], 13., dt);
            c[1] = vers(c[1], b[1], 13., dt);
        }
        let q = Q { t, talk, blink, rot: 0., bras: Some(self.bras) };
        if self.plat {
            for f in &mut self.ups {
                f(&mut self.m, &q);
            }
            self.m.n(self.corps).angles()[2] = hz * 0.6 + rz;
            y += l * vol * 0.05;
        } else {
            let z = self.m.n(self.tete).angles();
            z[0] = 0.;
            z[2] = 0.;
            for f in &mut self.ups {
                f(&mut self.m, &q);
            }
            let z = self.m.n(self.tete).angles();
            z[1] = self.h0 + self.regard;
            z[0] += hx;
            z[2] = z[2] * 0.55 + hz;
            self.m.n(self.corps).angles()[2] = rz;
        }
        let c = self.m.n(self.corps);
        c.angles()[0] = rx;
        c.ech = DVec3::new(sx, sy, sx);
        c.pos.y = y + self.base0 - self.creux;
        self.m.maj();

        // Effets.
        let Some(p) = p else { return };
        if !self.m.noeuds[self.racine].visible {
            return;
        }
        let monde = self.m.noeuds[self.racine].monde;
        let ks = self.m.noeuds[self.racine].ech.x;
        let mut emet = |a: P3, mut j: Jet| {
            j.taille *= ks;
            // Sans vitesse donnée, la référence garde 0,4 vers le haut, sans la mettre à l'échelle.
            j.v = j.v.map(|n| n * ks);
            p.emet(monde.transform_point3(a.into()), j);
        };
        let ht = self.hauteur;
        for hp in poufs.into_iter().flatten() {
            for i in 0..16 {
                let (s, c) = (f64::from(i) / 16. * TAU).sin_cos();
                let fumee = i % 3 > 0;
                let j = Jet {
                    forme: if fumee { F::Fumee } else { F::Etoile },
                    couleur: C(if fumee { 0xffffff } else { 0xf0c83f }),
                    taille: h.al(0.25, 0.45),
                    vie: h.al(0.4, 0.8),
                    v: [c * 1.5, h.al(0.2, 1.), s * 1.2],
                    alpha: 0.9,
                    grossit: 0.6,
                    ..JET
                };
                emet([c * 0.5, hp, s * 0.5], j);
            }
        }
        self.em += dt;
        let em = self.em;
        let combien = |n: f64| ((em * n).floor() - ((em - dt) * n).floor()) as i32;
        if o.aura
            && let Some((n, haut)) = aura(effet_de(&self.recette))
        {
            self.ea += dt * n * 1.6 * o.dense * (1. + l * 1.2 + self.vol);
            while self.ea > 1. {
                self.ea -= 1.;
                let (s, c) = h.al(0., TAU).sin_cos();
                let rr = h.al(0.75, 1.15);
                let a = match haut {
                    Haut::Tete => [h.al(-0.4, 0.4), h.al(ht - 0.5, ht + 0.1), -0.1],
                    Haut::Ciel => [c * rr, h.al(ht * 0.8, ht + 0.5), s * 0.7],
                    Haut::Autour => [c * rr, h.al(0.3, ht + 0.2), s * 0.7],
                };
                let mut j = jet_d_aura(h, effet_de(&self.recette), self.r.c3);
                j.taille *= 1.25 * o.gros;
                emet(a, j);
            }
        }
        if self.vol > 0.72 && l > 0.5 {
            for _ in 0..combien(5.) {
                let j = Jet {
                    forme: F::Note,
                    couleur: h.couleur(&[0xf0c83f, 0xff9ecb, 0x8fe6ff]),
                    taille: h.al(0.16, 0.24),
                    vie: 1.1,
                    v: [h.al(-0.5, 0.5), h.al(0.6, 1.), 0.],
                    flotte: 0.4,
                    ..JET
                };
                emet([h.al(-0.3, 0.3), ht + 0.05, 0.3], j);
            }
        }
        if self.prof > 0.6 {
            for _ in 0..combien(0.8) {
                let j = Jet {
                    forme: F::Zzz,
                    taille: 0.26,
                    vie: 2.4,
                    v: [0.18, 0.38, 0.],
                    flotte: 0.2,
                    grossit: 0.7,
                    r: Some(-0.2),
                    ..JET
                };
                emet([0.45, ht - 0.15, 0.3], j);
            }
        }
        match g {
            Some(Geste::Coeur) => {
                for _ in 0..combien(9.) {
                    let j = jet_d_aura(h, Effet::Coeurs, BLANC);
                    emet([h.al(-0.5, 0.5), ht * 0.7, 0.6], j);
                }
            }
            Some(Geste::Gg) => {
                for _ in 0..combien(26.) {
                    let teintes = [0xff5a4f, 0xffcb2e, 0x25c4c1, 0x55b4ff, 0xff82bd, 0x8d5cf0];
                    let j = Jet {
                        forme: F::Confetti,
                        couleur: h.couleur(&teintes),
                        taille: h.al(0.1, 0.18),
                        vie: h.al(1., 1.8),
                        v: [h.al(-1.3, 1.3), h.al(1.6, 3.), h.al(-0.4, 0.6)],
                        g: -4.2,
                        tourne: h.al(-9., 9.),
                        ..JET
                    };
                    emet([h.al(-0.6, 0.6), ht, 0.1], j);
                }
            }
            Some(Geste::Danse) => {
                for _ in 0..combien(3.) {
                    let j = jet_d_aura(h, Effet::Notes, BLANC);
                    emet([h.al(-0.8, 0.8), ht, 0.2], j);
                }
            }
            Some(Geste::Rire) => {
                for _ in 0..combien(4.) {
                    let j = Jet {
                        forme: F::Goutte,
                        couleur: C(0x9fe8ff),
                        taille: 0.13,
                        vie: 0.7,
                        v: [h.al(-0.4, 0.4), 0.5, 0.],
                        g: -2.5,
                        ..JET
                    };
                    emet([h.un(&[-0.8, 0.8]), ht * 0.75, 0.4], j);
                }
            }
            _ => {}
        }
        if exclame {
            let j = Jet {
                forme: F::Exclamation,
                couleur: C(0xf0c83f),
                taille: 0.6,
                vie: 0.9,
                v: [0., 0.25, 0.],
                r: Some(0.12),
                ..JET
            };
            emet([0.05, ht + 0.4, 0.2], j);
        }
    }

    /// Point de la tête dans le monde, pour l'étiquette du nom.
    pub fn sommet(&self, dy: f64) -> DVec3 {
        self.m.noeuds[self.racine].monde.transform_point3(DVec3::new(0., self.hauteur + dy, 0.))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn les_poses_suivent_la_reference() {
        let r: serde_json::Value =
            serde_json::from_str(include_str!("../../../reference/mouvement.json")).unwrap();
        let mut n = 0;
        for groupe in ["gestes", "etats"] {
            for (nom, images) in r[groupe].as_object().unwrap() {
                let mut p = Perso::new(Recette::de(Famille::Laine), 1);
                p.ph = 0.;
                match nom.as_str() {
                    "parle" => p.etat.parle = 0.75,
                    "muet" => p.etat.muet = true,
                    "sourd" => p.etat.sourd = true,
                    "absent" => p.etat.absent = true,
                    "ecrit" => p.etat.ecrit = true,
                    "partage" => p.etat.partage = true,
                    g => p.joue(
                        TOUS.into_iter().find(|t| format!("{t:?}").to_lowercase() == g).unwrap(),
                    ),
                }
                for (i, image) in images.as_array().unwrap().iter().enumerate() {
                    // La référence fige regard, clignements et visée.
                    (p.clin, p.clin_fin, p.cible, p.prochain) = (9., 0., 0., 9.);
                    let t = 3. + i as f64 / 30.;
                    let dt = 1. / 30.;
                    p.avance(Instant {
                        t,
                        dt,
                        regarde: None,
                        p: None,
                        aura: false,
                        dense: 1.,
                        gros: 1.,
                    });
                    let (tete, corps, bras) = (p.tete, p.corps, p.bras);
                    let c = p.m.n(corps);
                    let (y, ex, ey) = (c.pos.y, c.ech.x, c.ech.y);
                    let [rx, _, rz] = *c.angles();
                    let [hx, hy, hz] = *p.m.n(tete).angles();
                    let obtenu = [
                        y, ex, ey, rx, rz, hx, hy, hz, bras[0][0], bras[0][1], bras[1][0],
                        bras[1][1],
                    ];
                    for (j, v) in obtenu.iter().enumerate() {
                        let a = image[j].as_f64().unwrap();
                        assert!(
                            (v - a).abs() < 0.02,
                            "{nom} image {i}, {} : {v} au lieu de {a}",
                            r["colonnes"][j]
                        );
                    }
                    n += 1;
                }
            }
        }
        assert_eq!(n, 1365);
    }
}
