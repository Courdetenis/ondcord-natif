//! Un perso seul, hors des pièces.
//!
//! [`Dessin`] est `avatar().draw` de `reference/ondavatar.js` : le perso tel quel sur son socle,
//! sous les lumières de sa famille (avatars, cartes du créateur). [`Solo`] est le perso de
//! `vie`, qui regarde, respire et joue des gestes : `solo()` de `reference/images.js` pour le menu
//! des gestes, et l'aperçu vivant du créateur.
pub mod fonds;

use glam::DVec3;
use protocole::{
    Bouche, Chapeau, Couleur, Effet, Extra, Famille, FormeTete, Motif, Nez, Oreilles, Recette,
    Signature, Tenue, Yeux,
};

use crate::{
    atelier::{Anim, Q, R},
    couleur::{BLANC, C},
    familles::{self, Eclairage},
    gpu::Rendu,
    graphe::*,
    pixel,
    toile::Toile,
    vie::{Etat, Geste, Instant, Particules, Perso, atlas},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cadrage {
    /// La tête, pour les avatars (`zoom`).
    #[default]
    Tete,
    /// De la tête aux pieds, au plus près.
    Entier,
    /// Un peu plus loin, pour laisser la place aux gestes.
    Geste,
}

/// La caméra de `v.draw` pour un format largeur sur hauteur ; celle de `solo()` pour les gestes.
fn camera(cadrage: Cadrage, r: &Recette, haut: f64, format: f64) -> Camera {
    use Chapeau as Ch;
    let haut_de_forme = matches!(
        r.chapeau,
        Ch::Couronne | Ch::Haut | Ch::Sorcier | Ch::Fete | Ch::Pousse | Ch::Bonnet
    );
    let oreilles = matches!(r.oreilles, Oreilles::Lapin | Oreilles::Antennes | Oreilles::Cornes);
    let q: f64 = if haut_de_forme {
        1.
    } else if oreilles {
        0.6
    } else {
        0.
    };
    let (cy, loin) = familles::cadre(r.style);
    let (cible, monte, d) = match cadrage {
        Cadrage::Tete => (haut + 0.12 + q * 0.08, 0.12, 4.75 + q * 0.5),
        Cadrage::Entier => (cy + q * 0.13, 0.45, (loin + q * 0.62) / (format * 1.1).min(1.)),
        Cadrage::Geste => (1.55, 0.4, 8.6),
    };
    Camera {
        position: DVec3::new(0., cible + monte, d),
        cible: DVec3::new(0., cible, 0.),
        angle: 25.,
        format,
        pres: 0.1,
        loin: 40.,
    }
}

/// `lights` de la référence. La clé ne porte une ombre que dans `v.draw`.
fn lumieres(e: Eclairage, ombre: Option<Ombre>) -> Modele {
    let mut m = Modele::new();
    let mut pose = |l, p| m.ajoute(RACINE, Objet::Lumiere(l), p);
    let (ciel, sol) = (e.ciel.lineaire(), e.sol.lineaire());
    pose(Lumiere::Hemisphere { ciel, sol, force: e.hemi }, [0., 1., 0.]);
    // Une ambiante est un ciel et un sol de la même couleur.
    let blanc = BLANC.lineaire();
    pose(Lumiere::Hemisphere { ciel: blanc, sol: blanc, force: e.ambiante }, [0., 1., 0.]);
    let dir = |c: C, force, cible, ombre| Lumiere::Directionnelle {
        couleur: c.lineaire(),
        force,
        cible,
        ombre,
    };
    pose(dir(e.cle_c, e.cle, [0., 0.8, 0.], ombre), [-2.6, 5., 4.2]);
    pose(dir(e.contour_c, e.contour, [0.; 3], None), [3., 2.5, -3.5]);
    m.maj();
    m
}

/// `avatar().draw` : ni regard, ni geste, ni clignement. Le temps fait saluer et respirer.
pub struct Dessin {
    recette: Recette,
    m: Modele,
    ups: Vec<Anim>,
    /// Tout le perso et son socle, pour la rotation.
    tourne: Noeud,
    haut: f64,
    lumieres: Modele,
    /// Les effets autour de lui, figés : [`Dessin::entoure`].
    particules: Particules,
    atlas: Texture,
}

/// Les effets d'une carte ordinaire.
pub const SOBRE: [f64; 2] = [1.6, 1.2];
/// Ceux d'une carte qui sert à choisir l'effet, réglés sur `reference/images/ef/`.
pub const VITRINE: [f64; 2] = [5., 1.8];

impl Dessin {
    pub fn new(recette: Recette) -> Self {
        let b = familles::batit(R::new(recette));
        let mut m = b.kit.m;
        let tourne = m.groupe(RACINE, [0.; 3]);
        for n in std::mem::take(&mut m.noeuds[RACINE].enfants) {
            if n != tourne {
                m.noeuds[n].parent = Some(tourne);
                m.noeuds[tourne].enfants.push(n);
            }
        }
        m.noeuds[RACINE].enfants.push(tourne);
        let ombre = Ombre {
            taille: 1024,
            cadre: [-2., 2., 2.6, -1.6, 1., 12.],
            biais: -0.0006,
            biais_normale: 0.025,
        };
        Self {
            recette,
            m,
            ups: b.kit.ups,
            tourne,
            haut: b.haut,
            lumieres: lumieres(b.lum, Some(ombre)),
            particules: Particules::new(400),
            atlas: atlas(),
        }
    }

    /// Entoure le perso de ses effets, à la densité et à la taille de [`SOBRE`] ou [`VITRINE`], comme `portrait()` de `reference/images.js`.
    pub fn entoure(&mut self, [dense, gros]: [f64; 2]) {
        // La figurine plate n'a que ceux qu'on lui a choisis.
        if self.recette.style == Famille::Pixel {
            return;
        }
        let mut v = Perso::new(self.recette, 1);
        for i in 0..90 {
            let p = Some(&mut self.particules);
            let (t, dt) = (3. + f64::from(i) / 30., 1. / 30.);
            v.avance(Instant { t, dt, regarde: None, p, aura: true, dense, gros });
            self.particules.avance(dt);
        }
    }

    /// Dessine à l'instant `t`, la bouche ouverte de `talk`, tourné de `rot` radians. Rend des
    /// pixels BVRA, sur le fond de sa famille ou sur du transparent.
    pub fn image(
        &mut self,
        rendu: &mut Rendu,
        [t, talk, rot]: [f64; 3],
        cadrage: Cadrage,
        taille: [u32; 2],
        fond: bool,
    ) -> Result<Vec<u8>, String> {
        let [l, h] = taille;
        let q = Q { t, talk, blink: false, rot, bras: None };
        if self.recette.style == Famille::Pixel {
            let mut toile = if fond { fonds::fond(Famille::Pixel, l, h) } else { Toile::new(l, h) };
            pixel::portrait(&mut toile, &R::new(self.recette), &q, cadrage == Cadrage::Tete);
            let mut pixels = toile.pixels();
            for p in pixels.as_chunks_mut::<4>().0 {
                p.swap(0, 2);
            }
            return Ok(pixels);
        }
        for f in &mut self.ups {
            f(&mut self.m, &q);
        }
        self.m.n(self.tourne).rot = Rotation::Xyz([0., rot, 0.]);
        self.m.maj();
        let format = f64::from(l) / f64::from(h);
        let vue = Vue {
            modeles: vec![&self.lumieres, &self.m],
            points: self.particules.points(),
            atlas: Some(&self.atlas),
            camera: camera(cadrage, &self.recette, self.haut, format),
            fond: None,
            brume: None,
        };
        let mut pixels = rendu.image(&vue, taille)?;
        if fond {
            fonds::pose_dessus(&fonds::fond(self.recette.style, l, h).pixels(), &mut pixels);
        }
        Ok(pixels)
    }

    /// Les modèles à oublier du GPU quand le dessin disparaît.
    pub fn modeles(&self) -> [u64; 2] {
        [self.lumieres.id, self.m.id]
    }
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
    /// Le socle, montré par [`Solo::sur_socle`] seulement.
    socle: Option<Noeud>,
}

impl Solo {
    pub fn new(recette: Recette, graine: u64) -> Self {
        // `solo()` éclaire tout le monde pareil ; les farceurs ont en plus une ambiante.
        let ambiante = if recette.style == Famille::Farceur { 0.8 } else { 0. };
        let e = Eclairage { ambiante, cle: 2.4, ..Eclairage::default() };
        Self {
            perso: Perso::new(recette, graine),
            lumieres: lumieres(e, None),
            particules: Particules::new(400),
            atlas: atlas(),
            camera: camera(Cadrage::Geste, &recette, 1., 1.),
            t: 3.,
            tourne: 0.,
            socle: None,
        }
    }
    /// Le même, vivant, mais posé et éclairé comme [`Dessin`] : l'aperçu du créateur.
    pub fn sur_socle(recette: Recette, graine: u64) -> Self {
        let mut s = Self::new(recette, graine);
        // shortcut: le perso est bâti une seconde fois pour lire ses lumières ; les garder dans
        // `Perso` si la création devient lente.
        s.lumieres = lumieres(familles::batit(R::new(recette)).lum, None);
        let (racine, m) = (s.perso.racine, &mut s.perso.m);
        let socle = m.groupe(RACINE, [0.; 3]);
        for n in std::mem::take(&mut m.noeuds[RACINE].enfants) {
            if n == racine || n == socle {
                m.noeuds[RACINE].enfants.push(n);
            } else {
                m.noeuds[n].visible = true;
                m.noeuds[n].parent = Some(socle);
                m.noeuds[socle].enfants.push(n);
            }
        }
        s.socle = Some(socle);
        s
    }
    pub fn etat(&mut self, etat: Etat) {
        self.perso.etat = etat;
    }
    pub fn joue(&mut self, g: Geste) {
        self.perso.joue(g);
    }
    pub fn avance(&mut self, dt: f64, particules: bool) {
        self.t += dt;
        let rot = Rotation::Xyz([0., self.tourne, 0.]);
        for n in [Some(self.perso.racine), self.socle].into_iter().flatten() {
            self.perso.m.n(n).rot = rot;
        }
        let p = particules.then_some(&mut self.particules);
        let (t, dense, gros) = (self.t, 1., 1.);
        self.perso.avance(Instant { t, dt, regarde: None, p, aura: true, dense, gros });
        self.particules.avance(dt);
    }
    pub fn cadre(&mut self, cadrage: Cadrage, format: f64) {
        self.camera = camera(cadrage, &self.perso.recette, self.perso.haut, format);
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

/// Les amis fictifs des maquettes (`reference/gens.js`), dans leur ordre : Alexis, Zélie, Nono,
/// Baptou, Kiwi, Marlo, Inès, Tim, Doudou, Turbo, Zappy.
pub fn amis() -> [Recette; 11] {
    use Couleur as C;
    let de = Recette::de;
    let teintes = |f, c1, c2, c3| Recette { c1, c2, c3, ..de(f) };
    [
        Recette {
            oreilles: Oreilles::Pointues,
            motif: Motif::Clair,
            yeux: Yeux::Iris,
            nez: Nez::Truffe,
            bouche: Bouche::Chat,
            chapeau: Chapeau::Casquette,
            tenue: Tenue::Rien,
            ..teintes(Famille::Poils, C::Orange, C::Creme, C::Bleu)
        },
        Recette {
            oreilles: Oreilles::Pointues,
            nez: Nez::Moustaches,
            bouche: Bouche::Chat,
            yeux: Yeux::Perles,
            motif: Motif::Clair,
            tenue: Tenue::Echarpe,
            tete: FormeTete::Large,
            ..teintes(Famille::Laine, C::Jaune, C::Creme, C::Rose)
        },
        Recette {
            sig: Signature::Astre,
            yeux: Yeux::Iris,
            motif: Motif::Clair,
            bouche: Bouche::Chat,
            effet: Effet::Cosmos,
            ..teintes(Famille::Esprit, C::Bleu, C::Ciel, C::Jaune)
        },
        Recette {
            sig: Signature::Bulles,
            yeux: Yeux::Ronds,
            chapeau: Chapeau::Audio,
            bouche: Bouche::Sourire,
            motif: Motif::Clair,
            ..teintes(Famille::Mare, C::Vert, C::Creme, C::Orange)
        },
        Recette {
            sig: Signature::Cupcake,
            yeux: Yeux::Contents,
            effet: Effet::Coeurs,
            ..teintes(Famille::Bonbon, C::Rose, C::Creme, C::Turquoise)
        },
        Recette {
            sig: Signature::Nuage,
            yeux: Yeux::Ronds,
            extra: Extra::Rondes,
            bouche: Bouche::Sourire,
            oreilles: Oreilles::Belier,
            ..teintes(Famille::Mouton, C::Creme, C::Nuit, C::Rouge)
        },
        Recette {
            oreilles: Oreilles::Lapin,
            nez: Nez::Truffe,
            yeux: Yeux::Ronds,
            tenue: Tenue::Papillon,
            motif: Motif::Clair,
            sig: Signature::Pompon,
            ..teintes(Famille::Papier, C::Turquoise, C::Creme, C::Rose)
        },
        Recette {
            sig: Signature::Dragon,
            oreilles: Oreilles::Cornes,
            bouche: Bouche::Crocs,
            yeux: Yeux::Perles,
            effet: Effet::Rien,
            ..teintes(Famille::Pixel, C::Rouge, C::Creme, C::Jaune)
        },
        Recette { sig: Signature::Fee, ..de(Famille::Doudou) },
        de(Famille::Circuit),
        Recette {
            sig: Signature::Flamme,
            yeux: Yeux::Ronds,
            bouche: Bouche::Grand,
            ..teintes(Famille::Farceur, C::Ciel, C::Jaune, C::Rouge)
        },
    ]
}
