//! Arbre d'objets, matières et lumières. Aucun appel au GPU ici : `rendu` lit cette description.
//!
//! Un `Modele` (une pièce, un perso) possède ses nœuds, ses géométries, ses matières et ses
//! textures. Le jeter suffit à tout libérer.
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use glam::{DMat4, DQuat, DVec3, EulerRot};

use crate::{couleur::C, geometrie::Geometrie};

/// Identifiant unique dans le processus, clé des caches du GPU.
pub fn numero() -> u64 {
    static SUIVANT: AtomicU64 = AtomicU64::new(1);
    SUIVANT.fetch_add(1, Ordering::Relaxed)
}

pub type Noeud = usize;
pub type Geo = usize;
pub type Mat = usize;
pub type Tex = usize;
pub type P3 = [f64; 3];

/// Image RVBA, première ligne en haut, alpha non prémultiplié.
#[derive(Clone)]
pub struct Texture {
    pub id: u64,
    /// Augmente à chaque changement de `pixels`.
    pub version: u32,
    pub largeur: u32,
    pub hauteur: u32,
    pub pixels: Arc<Vec<u8>>,
    /// Vrai pour une couleur, faux pour un relief (`data`).
    pub srgb: bool,
    pub repete: bool,
    pub filtre: Filtre,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filtre {
    /// Linéaire avec mipmaps, anisotropie 4.
    Lisse,
    /// Au plus proche en agrandissant, linéaire avec mipmaps en réduisant.
    ProcheAgrandi,
    /// Au plus proche partout, sans mipmaps.
    Proche,
}

/// Texture posée sur une matière. Le GPU lit en (u × rep.0, 1 − v × rep.1).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Carte {
    pub tex: Tex,
    pub rep: [f32; 2],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cote {
    Avant,
    Arriere,
    Double,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Genre {
    /// `MeshPhysicalMaterial` et `MeshStandardMaterial` (vernis, lustre et irisation à zéro).
    Physique,
    /// `MeshBasicMaterial`, `LineBasicMaterial`, `SpriteMaterial`.
    Basique,
    /// `MeshToonMaterial`, dégradé en trois paliers 125, 200, 255 (texture non sRGB, au plus proche).
    Dessin,
    /// `hullMat` : contour par coque inversée, sommets poussés de `epaisseur` le long des normales.
    Coque { epaisseur: f32 },
    /// `fur` : la maille est dessinée `couches` fois, h = i / (couches − 1). `couleur` si pas de `carte`.
    Fourrure { couches: u32, longueur: f32, densite: f32, visage: [f32; 4] },
}

/// Mêmes réglages et mêmes valeurs par défaut que three.js r160. Couleurs linéaires.
#[derive(Clone, PartialEq, Debug)]
pub struct Materiau {
    pub genre: Genre,
    pub couleur: [f32; 3],
    pub carte: Option<Carte>,
    pub relief: Option<Carte>,
    pub force_relief: f32,
    pub rugosite: f32,
    pub metal: f32,
    pub vernis: f32,
    pub rugosite_vernis: f32,
    /// `sheen`
    pub lustre: f32,
    pub rugosite_lustre: f32,
    pub couleur_lustre: [f32; 3],
    pub irisation: f32,
    pub ior_irisation: f32,
    pub epaisseur_irisation: [f32; 2],
    pub emission: [f32; 3],
    pub force_emission: f32,
    pub carte_emission: Option<Carte>,
    pub env: f32,
    pub opacite: f32,
    pub transparent: bool,
    pub ecrit_profondeur: bool,
    pub alpha_test: f32,
    pub cote: Cote,
    /// `flatShading`
    pub facettes: bool,
    pub couleurs_sommets: bool,
    /// Lueur de contour des Esprits (`glow`).
    pub lueur: Option<[f32; 3]>,
    pub brume: bool,
    pub additif: bool,
}
impl Default for Materiau {
    fn default() -> Self {
        Self {
            genre: Genre::Physique,
            couleur: [1.; 3],
            carte: None,
            relief: None,
            force_relief: 1.,
            rugosite: 1.,
            metal: 0.,
            vernis: 0.,
            rugosite_vernis: 0.,
            lustre: 0.,
            rugosite_lustre: 1.,
            couleur_lustre: [0.; 3],
            irisation: 0.,
            ior_irisation: 1.3,
            epaisseur_irisation: [100., 400.],
            emission: [0.; 3],
            force_emission: 1.,
            carte_emission: None,
            env: 1.,
            opacite: 1.,
            transparent: false,
            ecrit_profondeur: true,
            alpha_test: 0.,
            cote: Cote::Avant,
            facettes: false,
            couleurs_sommets: false,
            lueur: None,
            brume: true,
            additif: false,
        }
    }
}
impl Materiau {
    /// `phys(couleur)` de la référence.
    pub fn phys(c: C) -> Self {
        Self { couleur: c.lineaire(), rugosite: 0.35, env: 0.7, ..Self::default() }
    }
    pub fn basique(c: C) -> Self {
        Self { genre: Genre::Basique, couleur: c.lineaire(), ..Self::default() }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ombre {
    pub taille: u32,
    /// gauche, droite, haut, bas, près, loin
    pub cadre: [f32; 6],
    pub biais: f32,
    pub biais_normale: f32,
}
/// Position : celle du nœud, dans le monde. Unités de r160.
#[derive(Clone, PartialEq, Debug)]
pub enum Lumiere {
    Ambiante { couleur: [f32; 3], force: f32 },
    Hemisphere { ciel: [f32; 3], sol: [f32; 3], force: f32 },
    Directionnelle { couleur: [f32; 3], force: f32, cible: [f32; 3], ombre: Option<Ombre> },
    Ponctuelle { couleur: [f32; 3], force: f32, distance: f32, decroissance: f32 },
}

#[derive(Clone, PartialEq, Debug)]
pub enum Objet {
    Groupe,
    Maille {
        geo: Geo,
        mat: Mat,
    },
    /// Segments séparés, un pixel de large.
    Lignes {
        geo: Geo,
        mat: Mat,
    },
    /// Carré de côté 1 face à la caméra, à l'échelle du nœud.
    Sprite {
        mat: Mat,
    },
    Lumiere(Lumiere),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rotation {
    /// Angles en ordre XYZ, comme three.js.
    Xyz(P3),
    /// Angles x, y, z en ordre YXZ.
    Yxz(P3),
    Quat(DQuat),
}

#[derive(Clone, Debug)]
pub struct Objet3d {
    pub parent: Option<Noeud>,
    pub enfants: Vec<Noeud>,
    pub pos: DVec3,
    pub rot: Rotation,
    pub ech: DVec3,
    pub visible: bool,
    pub objet: Objet,
    pub porte_ombre: bool,
    pub recoit_ombre: bool,
    /// `renderOrder`
    pub ordre: i32,
    /// Matrice dans le monde, tenue à jour par `Modele::maj`.
    pub monde: DMat4,
    /// Visible avec tous ses parents, tenu à jour par `Modele::maj`.
    pub affiche: bool,
}
impl Objet3d {
    pub fn matrice(&self) -> DMat4 {
        let q = match self.rot {
            Rotation::Xyz([x, y, z]) => DQuat::from_euler(EulerRot::XYZ, x, y, z),
            Rotation::Yxz([x, y, z]) => DQuat::from_euler(EulerRot::YXZ, y, x, z),
            Rotation::Quat(q) => q,
        };
        DMat4::from_scale_rotation_translation(self.ech, q, self.pos)
    }
    /// Angles XYZ modifiables. Une orientation par quaternion est d'abord convertie.
    pub fn angles(&mut self) -> &mut P3 {
        if let Rotation::Quat(q) = self.rot {
            let (x, y, z) = q.to_euler(EulerRot::XYZ);
            self.rot = Rotation::Xyz([x, y, z]);
        }
        match &mut self.rot {
            Rotation::Xyz(a) | Rotation::Yxz(a) => a,
            Rotation::Quat(_) => unreachable!("converti juste au-dessus"),
        }
    }
}

/// La racine est le nœud 0.
pub struct Modele {
    pub id: u64,
    pub noeuds: Vec<Objet3d>,
    pub geos: Vec<Geometrie>,
    pub mats: Vec<Materiau>,
    pub textures: Vec<Texture>,
    pile: Vec<(Noeud, DMat4, bool)>,
}
pub const RACINE: Noeud = 0;

impl Default for Modele {
    fn default() -> Self {
        Self::new()
    }
}
impl Modele {
    pub fn new() -> Self {
        let mut m = Self {
            id: numero(),
            noeuds: Vec::new(),
            geos: Vec::new(),
            mats: Vec::new(),
            textures: Vec::new(),
            pile: Vec::new(),
        };
        m.cree(None, Objet::Groupe, [0.; 3]);
        m
    }
    fn cree(&mut self, parent: Option<Noeud>, objet: Objet, p: P3) -> Noeud {
        let n = self.noeuds.len();
        self.noeuds.push(Objet3d {
            parent,
            enfants: Vec::new(),
            pos: p.into(),
            rot: Rotation::Xyz([0.; 3]),
            ech: DVec3::ONE,
            visible: true,
            objet,
            porte_ombre: false,
            recoit_ombre: false,
            ordre: 0,
            monde: DMat4::IDENTITY,
            affiche: true,
        });
        if let Some(p) = parent {
            self.noeuds[p].enfants.push(n);
        }
        n
    }
    pub fn ajoute(&mut self, parent: Noeud, objet: Objet, p: P3) -> Noeud {
        self.cree(Some(parent), objet, p)
    }
    pub fn groupe(&mut self, parent: Noeud, p: P3) -> Noeud {
        self.ajoute(parent, Objet::Groupe, p)
    }
    pub fn geo(&mut self, g: Geometrie) -> Geo {
        self.geos.push(g);
        self.geos.len() - 1
    }
    pub fn mat(&mut self, m: Materiau) -> Mat {
        self.mats.push(m);
        self.mats.len() - 1
    }
    pub fn texture(&mut self, t: Texture) -> Tex {
        if let Some(i) = self.textures.iter().position(|x| x.id == t.id) {
            return i;
        }
        self.textures.push(t);
        self.textures.len() - 1
    }
    pub fn n(&mut self, n: Noeud) -> &mut Objet3d {
        &mut self.noeuds[n]
    }
    /// Recalcule les matrices, des parents vers les enfants.
    pub fn maj(&mut self) {
        let mut pile = std::mem::take(&mut self.pile);
        pile.push((RACINE, DMat4::IDENTITY, true));
        while let Some((i, parent, vu)) = pile.pop() {
            let n = &mut self.noeuds[i];
            n.monde = parent * n.matrice();
            n.affiche = vu && n.visible;
            let (monde, vu) = (n.monde, n.affiche);
            pile.extend(self.noeuds[i].enfants.iter().map(|e| (*e, monde, vu)));
        }
        self.pile = pile;
    }
}

/// `PerspectiveCamera`. Profondeur de projection dans [0, 1].
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub position: DVec3,
    pub cible: DVec3,
    /// Angle vertical en degrés.
    pub angle: f64,
    pub format: f64,
    pub pres: f64,
    pub loin: f64,
}
impl Camera {
    pub fn vue(&self) -> DMat4 {
        glam::dcamera::rh::view::look_at_mat4(self.position, self.cible, DVec3::Y)
    }
    pub fn projection(&self) -> DMat4 {
        glam::dcamera::rh::proj::directx::perspective(
            self.angle.to_radians(),
            self.format,
            self.pres,
            self.loin,
        )
    }
}

/// Un point du nuage de particules, tel que lu par le GPU. Couleur linéaire et alpha.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Point {
    pub position: [f32; 3],
    pub taille: f32,
    pub couleur: [f32; 4],
    /// Numéro de la forme dans l'atlas 4 × 4.
    pub forme: f32,
    pub angle: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brume {
    pub couleur: [f32; 3],
    pub pres: f32,
    pub loin: f32,
}

/// Tout ce qu'il faut pour dessiner une image.
pub struct Vue<'a> {
    pub modeles: Vec<&'a Modele>,
    pub points: &'a [Point],
    /// Atlas des formes de particules, 512 × 512, sans retournement vertical.
    pub atlas: Option<&'a Texture>,
    pub camera: Camera,
    /// Couleur de fond linéaire ; transparent sinon.
    pub fond: Option<[f32; 3]>,
    pub brume: Option<Brume>,
}
