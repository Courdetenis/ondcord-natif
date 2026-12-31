//! La scène 3D dans GPUI : une image à la fois, préparée hors du fil d'affichage.
use std::{
    cell::Cell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::*;
use image::{Frame, RgbaImage};
use protocole::{IdUtilisateur, Recette};
use scene3d::{
    pieces::Piece,
    vie::{Etat, Geste},
    vivante::{Nom, Scene},
};

use super::{Etiquette, VueSalon, ZONE, dessiner_etiquette};
use crate::{moteur, qualite::Regulateur};

/// Fenêtre active, puis visible sans le focus : 60 et 30 images par seconde. Un peu moins de
/// temps que la durée exacte, pour qu'un écran à 60,2 images ne saute jamais un tour.
const ACTIVE: Duration = Duration::from_micros(16_400);
const VISIBLE: Duration = Duration::from_micros(32_800);
/// Au-delà, l'écran agrandit : la copie vers l'affichage coûterait plus que le rendu.
const LARGEUR_MAX: f32 = 2560.;

/// Scène vivante, passée d'une tâche à l'autre.
struct Vivante {
    scene: Scene,
    dernier: Option<Instant>,
    regulateur: Regulateur,
}
impl Drop for Vivante {
    fn drop(&mut self) {
        moteur::oublie(self.scene.modeles());
    }
}
struct Voulu {
    piece: Piece,
    nuit: bool,
    gens: Vec<(i64, Recette, Etat)>,
    gestes: Vec<(Option<i64>, Geste)>,
}
impl Vivante {
    fn accorde(&mut self, v: &Voulu) {
        let s = &mut self.scene;
        s.change_piece(v.piece, v.nuit);
        for id in s.presents() {
            if !v.gens.iter().any(|(i, ..)| *i == id) {
                s.sort(id);
            }
        }
        // Les gens déjà là quand on ouvre la vue n'arrivent pas en sautant.
        let anime = self.dernier.is_some();
        for (id, recette, etat) in &v.gens {
            s.entre(*id, *recette, anime);
            s.change(*id, *recette);
            s.etat(*id, *etat);
        }
        for (qui, g) in &v.gestes {
            match qui {
                Some(id) => s.joue(*id, *g),
                None => s.joue_tous(*g),
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Etat3d {
    vivante: Option<Vivante>,
    image: Option<Arc<RenderImage>>,
    noms: Rc<[Nom]>,
    pub(super) images: u64,
    travail: Option<Task<()>>,
    /// Un prochain tour de l'écran est déjà demandé.
    attend: bool,
    /// Moment de l'image suivante. Il suit l'horloge et non l'écran : la moyenne reste juste à 144
    /// comme à 280 images par seconde.
    prevue: Option<Instant>,
    revision: u64,
    /// Gestes à jouer à la prochaine image ; sans personne : tout le monde.
    gestes: Vec<(Option<i64>, Geste)>,
    affichee: Option<(u64, [u32; 2])>,
    /// Taille de la zone, mesurée pendant la mise en page.
    zone: Rc<Cell<Size<Pixels>>>,
    /// Aucune carte graphique compatible.
    refusee: bool,
}

impl Etat3d {
    pub(super) fn actualiser(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
    pub(super) fn en_cours(&self) -> bool {
        self.travail.is_some()
    }
    pub(super) fn liberer(&mut self, cx: &mut App) {
        if let Some(image) = self.image.take() {
            cx.drop_image(image, None);
        }
    }
}

impl VueSalon {
    /// Le geste d'une personne, ou de tout le monde en vague.
    pub fn geste(
        &mut self,
        qui: Option<IdUtilisateur>,
        geste: impl Into<Geste>,
        cx: &mut Context<Self>,
    ) {
        self.scene.gestes.push((qui.map(|id| id.0), geste.into()));
        self.scene.actualiser();
        cx.notify();
    }

    fn voulu(&mut self) -> Voulu {
        let gens = self
            .presents
            .iter()
            .map(|p| {
                let etat = Etat {
                    parle: p.niveau.into(),
                    muet: p.personne.micro_coupe,
                    sourd: p.personne.sourdine,
                    ..Etat::default()
                };
                (p.personne.id.0, p.personne.recette, etat)
            })
            .collect();
        let gestes = std::mem::take(&mut self.scene.gestes);
        // Les quatre autres pièces arrivent avec l'étape 2.
        Voulu { piece: Piece::Salon, nuit: self.nuit, gens, gestes }
    }

    /// Revient au prochain tour de l'écran, sans redessiner la fenêtre.
    fn attendre(&mut self, window: &Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.scene.attend, true) {
            return;
        }
        let vue = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            let _ = vue.update(cx, |vue, cx| {
                vue.scene.attend = false;
                vue.preparer(window, cx);
            });
        });
    }

    fn preparer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let zone = self.scene.zone.get();
        let (l, h) = (f32::from(zone.width), f32::from(zone.height));
        if self.scene.refusee || self.scene.en_cours() || l < 1. || h < 1. {
            return;
        }
        let echelle = window.scale_factor().min(LARGEUR_MAX / l);
        let taille = [l, h].map(|v| ((v * echelle).round() as u32).max(1));
        let revision = self.scene.revision;
        if !self.anime && self.scene.affichee == Some((revision, taille)) {
            return;
        }
        if !window.is_visible() {
            return self.attendre(window, cx);
        }
        let maintenant = Instant::now();
        let prevue = self.scene.prevue.unwrap_or(maintenant);
        if maintenant < prevue {
            return self.attendre(window, cx);
        }
        let pas = if window.is_window_active() { ACTIVE } else { VISIBLE };
        self.scene.prevue = Some((prevue + pas).max(maintenant));
        let voulu = self.voulu();
        let anime = self.anime;
        let vivante = self.scene.vivante.take();
        let travail = cx.background_executor().spawn(async move {
            let mut v = vivante.unwrap_or_else(|| Vivante {
                scene: Scene::new(voulu.piece, voulu.nuit),
                dernier: None,
                regulateur: Regulateur::default(),
            });
            v.accorde(&voulu);
            let maintenant = Instant::now();
            // Après une pause, la scène reprend où elle en était. Animations coupées : elle est
            // juste posée, chacun à sa place.
            let dt = match v.dernier {
                Some(d) if anime => maintenant.duration_since(d).as_secs_f64().min(0.1),
                _ => 1.,
            };
            v.dernier = Some(maintenant);
            v.scene.dense = v.regulateur.dense();
            v.scene.avance(dt);
            v.scene.cadre(f64::from(taille[0]) / f64::from(taille[1]));
            moteur::oublie(v.scene.jetes());
            let vie = maintenant.elapsed();
            let (bgra, dessin) = moteur::scene(&v.scene.vue(), taille, v.regulateur.qualite())?;
            if anime {
                v.regulateur.note(Instant::now(), vie + dessin, pas);
            }
            let pixels = RgbaImage::from_raw(taille[0], taille[1], bgra)
                .ok_or("Dimensions du salon invalides")?;
            let noms: Vec<_> = v.scene.noms();
            Ok::<_, String>((v, Arc::new(RenderImage::new(vec![Frame::new(pixels)])), noms))
        });
        self.scene.travail = Some(cx.spawn(async move |vue, cx| {
            let resultat = travail.await;
            let _ = vue.update(cx, |vue, cx| {
                vue.scene.travail = None;
                match resultat {
                    Ok((vivante, image, noms)) => {
                        vue.scene.liberer(cx);
                        vue.scene.vivante = Some(vivante);
                        vue.scene.image = Some(image);
                        vue.scene.images += 1;
                        vue.scene.noms = noms.into();
                        vue.scene.affichee = Some((revision, taille));
                    }
                    Err(erreur) => {
                        eprintln!("Salon 3D indisponible : {erreur}");
                        vue.scene.refusee = true;
                        vue.scene.liberer(cx);
                    }
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn scene_3d(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.preparer(window, cx);
        let image = self.scene.image.clone();
        let noms = self.scene.noms.clone();
        let gens: Vec<_> =
            self.presents.iter().map(|p| (p.personne.clone(), p.voix.parle)).collect();
        let zone = self.scene.zone.clone();
        let vue = cx.entity().downgrade();
        let fond = if self.nuit { 0x4a2456 } else { 0xffb7d2 };
        div()
            .size_full()
            .overflow_hidden()
            .bg(rgb(fond))
            .child(container_query(move |taille, _, cx| {
                if zone.replace(taille) != taille {
                    let _ = vue.update(cx, |_, cx| cx.notify());
                }
                let (l, h) = (f32::from(taille.width), f32::from(taille.height));
                let mut scene = div().relative().size_full().overflow_hidden();
                if let Some(image) = &image {
                    let image = img(image.clone()).absolute().size_full();
                    scene = scene.child(image.object_fit(ObjectFit::Fill));
                }
                scene.children(noms.iter().filter_map(|n| {
                    let (p, parle) = gens.iter().find(|(p, _)| p.id.0 == n.id)?;
                    let e = Etiquette {
                        x: n.x as f32 * l,
                        y: n.y as f32 * h + HAUTEUR,
                        limite: ZONE,
                        nom: p.nom.clone(),
                        parle: *parle,
                        micro_coupe: p.micro_coupe,
                        sourdine: p.sourdine,
                        enceinte: p.enceinte,
                    };
                    Some(dessiner_etiquette(e, l))
                }))
            }))
            .into_any_element()
    }
}
/// Bas de l'étiquette, sous le point visé au-dessus de la tête.
const HAUTEUR: f32 = 2.;
