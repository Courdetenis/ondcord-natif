//! Un perso seul sur fond transparent : avatars, cartes du créateur, menu des gestes.
//! `solo()` de `reference/images.js` et cadrages de `avatar()` dans `ondavatar.js`.
pub mod fonds;

use glam::DVec3;
use protocole::{Chapeau, Famille, Oreilles, Recette};

use crate::{
    couleur::C,
    familles,
    graphe::*,
    vie::{Etat, Geste, Instant, Particules, Perso, atlas},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cadrage {
    /// La tête, pour les avatars.
    #[default]
    Tete,
    /// De la tête aux pieds, au plus près.
    Entier,
    /// Un peu plus loin, pour laisser la place aux gestes.
    Geste,
}

pub struct Solo {
    perso: Perso,
    lumieres: Modele,
    particules: Particules,
    atlas: Texture,
    camera: Camera,
    t: f64,
    /// Rotation demandée à la souris, en radians.
    pub tourne: f64,
}

impl Solo {
    pub fn new(recette: Recette, graine: u64) -> Self {
        let mut lumieres = Modele::new();
        let mut pose = |l, p| lumieres.ajoute(RACINE, Objet::Lumiere(l), p);
        let ciel = C(0xfff4ff).lineaire();
        // Les farceurs ont en plus une lumière ambiante.
        let plus = if recette.style == Famille::Farceur { 0.8 } else { 0. };
        pose(Lumiere::Hemisphere { ciel, sol: C(0x8a5a8f).lineaire(), force: 1.5 }, [0., 1., 0.]);
        let blanc = C(0xffffff).lineaire();
        pose(Lumiere::Hemisphere { ciel: blanc, sol: blanc, force: plus }, [0., 1., 0.]);
        let mut dir = |c, force, p| {
            let couleur = C(c).lineaire();
            pose(Lumiere::Directionnelle { couleur, force, cible: [0.; 3], ombre: None }, p);
        };
        dir(0xfff3e2, 2.4, [-2.6, 5., 4.2]);
        dir(0xff9ecb, 1.6, [3., 2.5, -3.5]);
        lumieres.maj();
        Self {
            perso: Perso::new(recette, graine),
            lumieres,
            particules: Particules::new(400),
            atlas: atlas(),
            camera: Camera {
                position: DVec3::ZERO,
                cible: DVec3::ZERO,
                angle: 25.,
                format: 1.,
                pres: 0.1,
                loin: 40.,
            },
            t: 3.,
            tourne: 0.,
        }
    }
    pub fn etat(&mut self, etat: Etat) {
        self.perso.etat = etat;
    }
    pub fn joue(&mut self, g: Geste) {
        self.perso.joue(g);
    }
    pub fn avance(&mut self, dt: f64, particules: bool) {
        self.t += dt;
        let racine = self.perso.racine;
        self.perso.m.n(racine).rot = Rotation::Xyz([0., self.tourne, 0.]);
        let p = particules.then_some(&mut self.particules);
        let (t, dense, gros) = (self.t, 1., 1.);
        self.perso.avance(Instant { t, dt, regarde: None, p, aura: true, dense, gros });
        self.particules.avance(dt);
    }
    pub fn cadre(&mut self, cadrage: Cadrage, format: f64) {
        let r = &self.perso.recette;
        use Chapeau as Ch;
        let haut = matches!(
            r.chapeau,
            Ch::Couronne | Ch::Haut | Ch::Sorcier | Ch::Fete | Ch::Pousse | Ch::Bonnet
        );
        let oreilles =
            matches!(r.oreilles, Oreilles::Lapin | Oreilles::Antennes | Oreilles::Cornes);
        let q: f64 = if haut {
            1.
        } else if oreilles {
            0.6
        } else {
            0.
        };
        let (cy, loin) = familles::cadre(r.style);
        let (cible, monte, d) = match cadrage {
            Cadrage::Tete => (self.perso.haut + 0.12 + q * 0.08, 0.12, 4.75 + q * 0.5),
            Cadrage::Entier => (cy + q * 0.13, 0.45, (loin + q * 0.62) / (format * 1.1).min(1.)),
            Cadrage::Geste => (1.25, 0.4, 7.2),
        };
        self.camera.position = DVec3::new(0., cible + monte, d);
        self.camera.cible = DVec3::new(0., cible, 0.);
        self.camera.format = format;
    }
    pub fn vue(&self) -> Vue<'_> {
        Vue {
            modeles: vec![&self.lumieres, &self.perso.m],
            points: self.particules.points(),
            atlas: Some(&self.atlas),
            camera: self.camera,
            fond: None,
            brume: None,
        }
    }
    pub fn modeles(&self) -> [u64; 2] {
        [self.lumieres.id, self.perso.m.id]
    }
}
