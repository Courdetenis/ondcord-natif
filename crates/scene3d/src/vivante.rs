//! Une scène vivante : `scene()` de `reference/ondpieces.js`.
use std::{f64::consts::PI, sync::Arc};

use glam::DVec3;
use protocole::{Famille, Recette};

use crate::{
    couleur::C,
    graphe::*,
    pieces::{Ambiance, Mouvement, Piece, Tic},
    vie::{Etat, Geste, Hasard, Instant, Particules, Perso, atlas},
};

/// Le plus de personnes dans une pièce.
pub const PLACES: usize = 10;

struct Assis {
    /// Gardée tant que la personne reste : un départ ne déplace personne.
    place: usize,
    id: i64,
    v: Perso,
    base: DVec3,
    /// Retard d'un geste collectif.
    attente: Option<(Geste, f64)>,
    /// Temps restant avant de quitter la scène.
    sortie: Option<f64>,
}
/// Ce que la personne accepte de voir bouger dans la pièce.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reglages {
    /// Bulles, braises, pétales, et les effets autour des persos.
    pub particules: bool,
    /// Train, robot, poissons, feu : à l'arrêt, ils restent à leur place.
    pub objets: bool,
    /// Animations réduites : bouches, états et étiquettes seulement.
    pub reduites: bool,
}
impl Default for Reglages {
    fn default() -> Self {
        Self { particules: true, objets: true, reduites: false }
    }
}
/// Étiquette d'une personne, en part de l'image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nom {
    pub id: i64,
    pub x: f64,
    pub y: f64,
    pub parle: bool,
}

pub struct Scene {
    piece: Piece,
    nuit: bool,
    decor: Modele,
    ups: Vec<Mouvement>,
    ambiance: Ambiance,
    gens: Vec<Assis>,
    pub particules: Particules,
    atlas: Texture,
    camera: Camera,
    t: f64,
    /// Temps des objets de la pièce, qui s'arrête avec eux.
    t_objets: f64,
    reglages: Reglages,
    qui: Option<i64>,
    silence: f64,
    inactif: f64,
    h: Hasard,
    /// Modèles jetés, à oublier du GPU.
    jetes: Vec<u64>,
    /// Densité des effets, baissée quand la machine ne suit pas.
    pub dense: f64,
}

fn lumiere(m: &mut Modele, l: Lumiere, p: P3) {
    m.ajoute(RACINE, Objet::Lumiere(l), p);
}
fn monte(piece: Piece, nuit: bool) -> (Modele, Vec<Mouvement>, Ambiance) {
    let (mut u, a) = piece.batit(nuit);
    let (ciel, sol, force) = a.ciel;
    let hemi = Lumiere::Hemisphere { ciel: ciel.lineaire(), sol: sol.lineaire(), force };
    lumiere(&mut u.m, hemi, [0., 1., 0.]);
    let ombre = Ombre {
        taille: 2048,
        cadre: [-13., 13., 11., -9., 2., 34.],
        biais: -0.0008,
        biais_normale: 0.04,
    };
    let dir = |(c, force): (C, f32), cible, ombre| Lumiere::Directionnelle {
        couleur: c.lineaire(),
        force,
        cible,
        ombre,
    };
    lumiere(&mut u.m, dir(a.cle, [0., 0.5, 1.], Some(ombre)), [-6., 13., 11.]);
    lumiere(&mut u.m, dir(a.bord, [0.; 3], None), [7., 6., -9.]);
    (u.m, u.ups, a)
}

impl Scene {
    pub fn new(piece: Piece, nuit: bool) -> Self {
        let (decor, ups, ambiance) = monte(piece, nuit);
        let mut s = Self {
            piece,
            nuit,
            decor,
            ups,
            ambiance,
            gens: Vec::new(),
            particules: Particules::new(1100),
            atlas: atlas(),
            camera: Camera {
                position: DVec3::ZERO,
                cible: DVec3::ZERO,
                angle: 27.,
                format: 1.3,
                pres: 0.5,
                loin: 90.,
            },
            t: 0.,
            t_objets: 0.,
            reglages: Reglages::default(),
            qui: None,
            silence: 0.,
            inactif: 5.,
            h: Hasard::new(numero()),
            jetes: Vec::new(),
            dense: 1.,
        };
        s.cadre(1.3);
        s
    }
    pub fn piece(&self) -> (Piece, bool) {
        (self.piece, self.nuit)
    }
    pub fn change_piece(&mut self, piece: Piece, nuit: bool) {
        if self.piece() == (piece, nuit) {
            return;
        }
        // De jour ou de nuit, personne ne bouge ; dans une autre pièce, tout le monde arrive.
        let change = self.piece != piece;
        self.jetes.push(self.decor.id);
        (self.decor, self.ups, self.ambiance) = monte(piece, nuit);
        (self.piece, self.nuit) = (piece, nuit);
        self.particules.vide();
        self.pose();
        if change {
            self.joue_tous(Geste::Arrive);
        }
    }
    pub fn regle(&mut self, r: Reglages) {
        self.reglages = r;
        let actives = r.particules && !r.reduites;
        if self.particules.actives && !actives {
            self.particules.vide();
        }
        self.particules.actives = actives;
        for a in &mut self.gens {
            a.v.calme = r.reduites;
        }
    }
    pub fn presents(&self) -> Vec<i64> {
        self.gens.iter().filter(|a| a.sortie.is_none()).map(|a| a.id).collect()
    }
    /// Jette les pixels que la carte graphique vient de recevoir. Une texture repeinte en apporte
    /// de nouveaux, entiers. Une texture partagée garde les siens : un autre modèle peut la retirer
    /// de la carte en partant, et les jeter ici ne libérerait rien.
    pub fn allege(&mut self) {
        let gens = self.gens.iter_mut().map(|a| &mut a.v.m);
        for t in gens.chain([&mut self.decor]).flat_map(|m| &mut m.textures) {
            if Arc::strong_count(&t.pixels) == 1 {
                t.pixels = Default::default();
            }
        }
    }
    /// Tous les modèles, pour libérer la carte graphique quand la scène disparaît.
    pub fn modeles(&self) -> Vec<u64> {
        let gens = self.gens.iter().map(|a| a.v.m.id);
        gens.chain([self.decor.id]).chain(self.jetes.iter().copied()).collect()
    }
    /// Modèles que le rendu peut oublier.
    pub fn jetes(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.jetes)
    }

    fn pose(&mut self) {
        let places = self.piece.places();
        for a in &mut self.gens {
            let [x, y, z, ry] = &places[a.place % places.len()];
            let v = &mut a.v;
            let style = v.recette.style;
            let h = match style {
                Famille::Esprit => -0.1,
                Famille::Mouton => -0.35,
                _ => 0.,
            };
            v.ry = if style == Famille::Pixel { ry * 0.35 } else { *ry };
            a.base = DVec3::new(*x, y + h, *z);
            let n = v.m.n(v.racine);
            n.pos = a.base;
            n.rot = Rotation::Xyz([0., v.ry, 0.]);
            v.assis(1.);
        }
    }
    fn trouve(&mut self, id: i64) -> Option<&mut Assis> {
        self.gens.iter_mut().find(|a| a.id == id && a.sortie.is_none())
    }
    pub fn present(&self, id: i64) -> Option<&Perso> {
        self.gens.iter().find(|a| a.id == id && a.sortie.is_none()).map(|a| &a.v)
    }
    pub fn entre(&mut self, id: i64, recette: Recette, anime: bool) {
        if self.present(id).is_some() {
            return;
        }
        // Une personne qui revient aussitôt chasse son propre départ.
        if let Some(i) = self.gens.iter().position(|a| a.id == id) {
            self.jetes.push(self.gens.remove(i).v.m.id);
        }
        if self.gens.len() >= PLACES {
            // Quelqu'un qui part laisse sa place tout de suite.
            let Some(i) = self.gens.iter().position(|a| a.sortie.is_some()) else { return };
            self.jetes.push(self.gens.remove(i).v.m.id);
        }
        let mut v = Perso::new(recette, id as u64 ^ numero() << 32);
        v.calme = self.reglages.reduites;
        if anime && !v.calme {
            v.joue(Geste::Arrive);
            // Tout le monde se tourne vers lui, et plus d'un sur deux fait coucou.
            (self.qui, self.silence) = (Some(id), 0.);
            for a in self.gens.iter_mut().filter(|a| !a.v.etat.absent) {
                if self.h.tire() < 0.6 {
                    a.attente = Some((Geste::Salut, 0.5 + self.h.tire() * 0.7));
                }
            }
        }
        let prise = |p: &usize| self.gens.iter().any(|a| a.place == *p);
        let place = (0..).find(|p| !prise(p)).unwrap_or(0);
        self.gens.push(Assis { place, id, v, base: DVec3::ZERO, attente: None, sortie: None });
        self.pose();
    }
    pub fn sort(&mut self, id: i64) {
        let duree = if self.reglages.reduites { 0. } else { 0.62 };
        if let Some(a) = self.trouve(id) {
            a.v.joue(Geste::Part);
            a.sortie = Some(duree);
        }
    }
    /// Nouvelle tenue, même place.
    pub fn change(&mut self, id: i64, recette: Recette) {
        let Some(a) = self.trouve(id) else { return };
        if a.v.recette == recette {
            return;
        }
        let mut v = Perso::new(recette, id as u64 ^ numero() << 32);
        v.etat = a.v.etat;
        v.calme = a.v.calme;
        v.joue(Geste::Saut);
        let ancien = std::mem::replace(&mut a.v, v);
        self.jetes.push(ancien.m.id);
        self.pose();
    }
    pub fn etat(&mut self, id: i64, etat: Etat) {
        if let Some(a) = self.trouve(id) {
            a.v.etat = etat;
        }
    }
    pub fn joue(&mut self, id: i64, g: Geste) {
        if let Some(a) = self.trouve(id) {
            a.v.joue(g);
        }
    }
    /// Un geste pour tous, chacun un peu après l'autre.
    pub fn joue_tous(&mut self, g: Geste) {
        for (i, a) in self.gens.iter_mut().filter(|a| a.sortie.is_none()).enumerate() {
            a.attente = Some((g, i as f64 * 0.055));
        }
    }

    pub fn avance(&mut self, dt: f64) {
        let Reglages { objets, reduites, .. } = self.reglages;
        if !reduites {
            self.t += dt;
            if objets {
                self.t_objets += dt;
            }
        }
        let t = self.t;
        // Les départs finis libèrent leur place.
        for a in &mut self.gens {
            if let Some(s) = &mut a.sortie {
                *s -= dt;
            }
            if let Some((g, s)) = a.attente {
                a.attente = (s > dt).then_some((g, s - dt));
                if s <= dt {
                    a.v.joue(g);
                }
            }
        }
        let jetes = &mut self.jetes;
        self.gens.retain(|a| {
            let reste = a.sortie.is_none_or(|s| s > 0.);
            if !reste {
                jetes.push(a.v.m.id);
            }
            reste
        });
        // Qui parle ?
        let mut fort = (0.1, None);
        for a in &self.gens {
            if !a.v.etat.muet && a.v.vol() > fort.0 {
                fort = (a.v.vol(), Some(a.id));
            }
        }
        if fort.1.is_some() {
            self.qui = fort.1;
            self.silence = 0.;
        } else {
            self.silence += dt;
            if self.silence > 1.6 {
                self.qui = None;
            }
        }
        let vise = self.gens.iter().find(|a| Some(a.id) == self.qui).map(|a| (a.id, a.base));
        let mut tic = Tic { t: self.t_objets, dt, p: &mut self.particules, h: &mut self.h };
        for f in &mut self.ups {
            f(&mut self.decor, &mut tic);
        }
        self.decor.maj();
        for a in &mut self.gens {
            let (mut dy, mut rz) = (0., 0.);
            if self.piece.flotte() {
                dy = 0.12 + (t * 0.9 + a.v.ph).sin() * 0.1;
                rz = (t * 0.6 + a.v.ph).sin() * 0.035;
            }
            let racine = a.v.racine;
            let n = a.v.m.n(racine);
            n.pos.y = a.base.y + dy;
            n.angles()[2] = rz;
            let regarde = vise.filter(|(id, _)| *id != a.id).map(|(id, p)| {
                let d = p - a.base;
                let angle = d.x.atan2(d.z) - a.v.ry;
                let angle = (angle + PI * 3.) % (2. * PI) - PI;
                (angle.clamp(-0.85, 0.85) * 0.8, id)
            });
            let p = Some(&mut self.particules);
            let dense = self.dense;
            a.v.avance(Instant { t, dt, regarde, p, aura: true, dense, gros: 1. });
        }
        // Une envie passe de temps en temps.
        self.inactif -= dt;
        if self.inactif < 0. && !reduites {
            self.inactif = self.h.al(5., 11.);
            let libres: Vec<usize> = (0..self.gens.len())
                .filter(|i| {
                    let v = &self.gens[*i].v;
                    v.geste().is_none() && !v.etat.absent && v.lent < 0.2
                })
                .collect();
            if !libres.is_empty() {
                let g = [Geste::Etirement, Geste::Saut, Geste::Rire, Geste::Salut];
                let (i, g) = (self.h.un(&libres), self.h.un(&g));
                self.gens[i].v.joue(g);
            }
        }
        self.particules.avance(dt);
    }

    /// Cadre la pièce pour un format largeur sur hauteur, avec un léger balancement.
    pub fn cadre(&mut self, format: f64) {
        let [x, y, z, vise, f] = self.piece.camera();
        let l = (f * PI / 360.).tan() * 2.05;
        let angle = if format < 2.05 { (l / format).atan() * 360. / PI } else { f };
        let k = if format < 1.05 { 1.05 / format } else { 1. };
        let dx = (self.t * 0.09).sin() * 0.45;
        let dy = (self.t * 0.13).sin() * 0.12;
        self.camera = Camera {
            position: DVec3::new(x + dx, y + dy, z * k),
            cible: DVec3::new(0., vise, 0.),
            angle: angle.min(46.),
            format,
            ..self.camera
        };
    }
    /// Où poser les noms, pour le dernier cadre.
    pub fn noms(&self) -> Vec<Nom> {
        let m = self.camera.projection() * self.camera.vue();
        self.gens
            .iter()
            .filter(|a| a.sortie.is_none())
            .map(|a| {
                let p = m.project_point3(a.v.sommet(0.32));
                let (x, y) = ((p.x + 1.) / 2., (1. - p.y) / 2.);
                Nom { id: a.id, x, y, parle: a.v.lent > 0.4 }
            })
            .collect()
    }
    pub fn vue(&self) -> Vue<'_> {
        Vue {
            modeles: std::iter::once(&self.decor).chain(self.gens.iter().map(|a| &a.v.m)).collect(),
            points: self.particules.points(),
            atlas: Some(&self.atlas),
            camera: self.camera,
            fond: Some(self.piece.fond(self.nuit).lineaire()),
            brume: self.ambiance.brume,
        }
    }
    #[cfg(test)]
    pub fn decor(&self) -> &Modele {
        &self.decor
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passe(s: &mut Scene, secondes: f64) {
        for _ in 0..(secondes * 30.).round() as usize {
            s.avance(1. / 30.);
        }
    }
    fn trois(piece: Piece) -> Scene {
        let mut s = Scene::new(piece, true);
        for id in 1..=3 {
            s.entre(id, Recette::de(Famille::Laine), false);
        }
        s
    }
    fn gestes(s: &Scene) -> Vec<Option<Geste>> {
        s.gens.iter().map(|a| a.v.geste()).collect()
    }
    /// Toutes les matrices, pour voir ce qui bouge.
    fn poses(m: &Modele) -> Vec<glam::DMat4> {
        m.noeuds.iter().map(|n| n.monde).collect()
    }

    #[test]
    fn on_arrive_et_on_part() {
        let mut s = trois(Piece::Salon);
        assert_eq!(gestes(&s), [None; 3], "déjà là : personne ne tombe du plafond");
        s.entre(4, Recette::default(), true);
        assert_eq!(gestes(&s)[3], Some(Geste::Arrive));
        s.avance(1. / 30.);
        assert_eq!(s.qui, Some(4), "tout le monde regarde le nouveau");
        let place = s.gens[3].base;
        s.sort(1);
        assert_eq!(s.presents(), [2, 3, 4]);
        assert_eq!(s.gens.len(), 4, "il disparaît sous nos yeux");
        passe(&mut s, 0.7);
        assert_eq!(s.gens.len(), 3);
        assert_eq!(s.jetes().len(), 1);
        assert_eq!(s.gens[2].base, place, "les autres ne bougent pas");
        s.entre(5, Recette::default(), true);
        assert_eq!(s.gens[3].place, 0, "le nouveau prend la première place libre");
        s.sort(5);
        passe(&mut s, 1.);
        // Le même revient pendant son départ.
        s.sort(2);
        s.entre(2, Recette::default(), true);
        passe(&mut s, 1.);
        assert_eq!(s.presents(), [3, 4, 2]);
    }
    /// Critères 1 et 2 de `docs/09-animation.md`.
    #[test]
    fn personne_n_est_immobile_et_on_se_regarde() {
        let mut s = Scene::new(Piece::Salon, true);
        for (id, famille) in (1..).zip(Famille::TOUS.iter().copied().take(5)) {
            s.entre(id, Recette::de(famille), false);
        }
        passe(&mut s, 1.);
        let tetes =
            |s: &Scene| -> Vec<_> { s.gens.iter().map(|a| a.v.m.noeuds[a.v.tete].monde).collect() };
        let mut clins = [false; 5];
        for seconde in 0..10 {
            let avant = tetes(&s);
            let mut bouge = [false; 5];
            for _ in 0..30 {
                s.avance(1. / 30.);
                for (i, (a, t)) in s.gens.iter().zip(&avant).enumerate() {
                    clins[i] |= a.v.clin_fin > 0.;
                    bouge[i] |= !a.v.m.noeuds[a.v.tete].monde.abs_diff_eq(*t, 2e-3);
                }
            }
            assert_eq!(bouge, [true; 5], "immobile pendant la seconde {seconde}");
        }
        assert_eq!(clins, [true; 5], "chacun a cligné");

        let avant = poses(&s.gens[0].v.m);
        s.etat(1, Etat { parle: 0.6, ..Etat::default() });
        passe(&mut s, 0.9);
        assert_eq!(s.qui, Some(1));
        let vers = |s: &Scene| s.gens[1..].iter().filter(|a| a.v.cible != 0.).count();
        assert!(vers(&s) >= 3, "{} le regardent", vers(&s));
        let bouges = poses(&s.gens[0].v.m)
            .iter()
            .zip(&avant)
            .filter(|(a, b)| !a.abs_diff_eq(**b, 1e-3))
            .count();
        assert!(bouges > avant.len() / 2, "tout le corps suit la voix");
    }
    #[test]
    fn alleger_garde_les_textures_partagees() {
        for famille in Famille::TOUS {
            let mut s = Scene::new(Piece::Campement, true);
            for id in 1..=2 {
                s.entre(id, Recette::de(*famille), false);
            }
            s.allege();
            let [a, b] = [0, 1].map(|i| &s.gens[i].v.m.textures);
            for t in a.iter().filter(|t| b.iter().any(|u| u.id == t.id)) {
                assert!(!t.pixels.is_empty(), "{famille:?}");
            }
            assert!(s.decor.textures.iter().all(|t| t.pixels.is_empty()), "le décor est seul");
        }
    }
    #[test]
    fn changer_de_piece() {
        let mut s = trois(Piece::Salon);
        s.change_piece(Piece::Salon, false);
        s.avance(1. / 30.);
        assert_eq!(gestes(&s), [None; 3], "du jour à la nuit, personne ne bouge");
        s.change_piece(Piece::Station, false);
        passe(&mut s, 0.2);
        assert_eq!(gestes(&s), [Some(Geste::Arrive); 3]);
        assert_eq!(s.jetes().len(), 2, "les deux décors quittés");
        for (a, p) in s.gens.iter().zip(Piece::Station.places()) {
            assert_eq!([a.base.x, a.base.y, a.base.z], p[..3]);
        }
        passe(&mut s, 2.);
        let haut = |s: &Scene| s.gens[0].v.m.noeuds[s.gens[0].v.racine].monde.w_axis.y;
        // Sur toute la seconde : deux instants seuls tombent parfois à la même hauteur.
        let depart = haut(&s);
        let flotte = (0..30).any(|_| {
            passe(&mut s, 1. / 30.);
            (depart - haut(&s)).abs() > 0.005
        });
        assert!(flotte, "la station flotte");
    }
    #[test]
    fn reglages() {
        let mut s = trois(Piece::Lagon);
        passe(&mut s, 2.);
        assert!(!s.particules.points().is_empty());
        s.regle(Reglages { particules: false, ..Reglages::default() });
        assert!(s.particules.points().is_empty());
        let decor = poses(&s.decor);
        passe(&mut s, 1.);
        assert!(s.particules.points().is_empty());
        assert!(decor != poses(&s.decor), "les poissons nagent encore");

        s.regle(Reglages { objets: false, ..Reglages::default() });
        passe(&mut s, 3.);
        let (decor, perso) = (poses(&s.decor), poses(&s.gens[0].v.m));
        passe(&mut s, 1.);
        // Le couvercle du coffre finit de se poser, puis s'arrête.
        for (a, b) in decor.iter().zip(&poses(&s.decor)) {
            assert!(a.abs_diff_eq(*b, 2e-3), "un objet bouge encore");
        }
        assert!(perso != poses(&s.gens[0].v.m), "les persos vivent toujours");
        assert!(!s.particules.points().is_empty());

        // Animations réduites : la bouche et l'étiquette, rien d'autre.
        s.regle(Reglages { reduites: true, ..Reglages::default() });
        passe(&mut s, 5.);
        let vues = |s: &mut Scene| {
            s.cadre(2.);
            let gens: Vec<_> = s.gens.iter().map(|a| poses(&a.v.m)).collect();
            (poses(&s.decor), gens, s.camera.position)
        };
        let avant = vues(&mut s);
        s.joue_tous(Geste::Danse);
        passe(&mut s, 12.);
        let (decor, gens, camera) = vues(&mut s);
        assert_eq!(camera, avant.2);
        let pareil = |a: &[glam::DMat4], b: &[glam::DMat4]| {
            a.iter().zip(b).all(|(a, b)| a.abs_diff_eq(*b, 1e-4))
        };
        assert!(pareil(&decor, &avant.0), "un objet bouge");
        for (a, b) in gens.iter().zip(&avant.1) {
            assert!(pareil(a, b), "un corps bouge");
        }
        s.etat(1, Etat { parle: 0.8, ..Etat::default() });
        passe(&mut s, 1.);
        assert!(s.noms()[0].parle && s.present(1).is_some_and(|v| v.vol() > 0.7));
    }
}
