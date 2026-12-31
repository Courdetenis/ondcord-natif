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
    vivante::{Nom, Reglages, Scene},
};

use super::{Etiquette, VueSalon, ZONE, dessiner_etiquette};
use crate::moteur;

/// Fenêtre active, puis visible sans le focus.
const ACTIVE: Duration = Duration::from_micros(16_667);
const VISIBLE: Duration = Duration::from_micros(33_333);
/// Animations réduites : la bouche suit la voix, comme la démo.
const REDUITE: Duration = Duration::from_millis(110);
/// Temps pour qu'une bouche ou une pose se referme.
const REPOS: Duration = Duration::from_millis(1500);
/// Un écran à 60 images par seconde ne tombe jamais pile : on accepte un peu d'avance.
const AVANCE: Duration = Duration::from_millis(3);
/// Au-delà, l'écran agrandit : la copie vers l'affichage coûterait plus que le rendu.
const LARGEUR_MAX: f32 = 2560.;

/// Scène vivante, passée d'une tâche à l'autre.
struct Vivante {
    scene: Scene,
    dernier: Option<Instant>,
}
impl Drop for Vivante {
    fn drop(&mut self) {
        moteur::oublie(self.scene.modeles());
    }
}
struct Voulu {
    piece: Piece,
    nuit: bool,
    reglages: Reglages,
    gens: Vec<(i64, Recette, Etat)>,
    gestes: Vec<(Option<i64>, Geste)>,
}
impl Vivante {
    fn accorde(&mut self, v: &Voulu) {
        let s = &mut self.scene;
        s.regle(v.reglages);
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
    /// Attente avant l'image suivante, fenêtre sans le focus.
    reveil: Option<Task<()>>,
    debut: Option<Instant>,
    /// Dernier changement visible, pour s'arrêter au calme en animations réduites.
    change: Option<Instant>,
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
        self.remue();
    }
    pub(super) fn remue(&mut self) {
        self.change = Some(Instant::now());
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
        let (piece, reglages) = (Piece::from(self.decor), self.reglages);
        Voulu { piece, nuit: self.nuit, reglages, gens, gestes }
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
        let reduites = self.reglages.reduites;
        let calme = reduites && self.scene.change.is_none_or(|c| c.elapsed() > REPOS);
        if (calme || !self.anime) && self.scene.affichee == Some((revision, taille)) {
            return;
        }
        // L'horloge de GPUI : en test elle ne bouge pas seule, sinon la boucle ne finirait jamais.
        let maintenant = cx.background_executor().now();
        if let Some(debut) = self.scene.debut {
            let active = window.is_window_active() && !reduites;
            let pas = match (reduites, active) {
                (true, _) => REDUITE,
                (_, true) => ACTIVE,
                _ => VISIBLE,
            };
            let reste = pas.saturating_sub(maintenant.duration_since(debut));
            if reste > AVANCE {
                if active {
                    window.request_animation_frame();
                } else if self.scene.reveil.is_none() {
                    self.scene.reveil = Some(cx.spawn(async move |vue, cx| {
                        cx.background_executor().timer(reste).await;
                        let _ = vue.update(cx, |vue, cx| {
                            vue.scene.reveil = None;
                            cx.notify();
                        });
                    }));
                }
                return;
            }
        }
        self.scene.debut = Some(maintenant);
        let voulu = self.voulu();
        let anime = self.anime;
        let vivante = self.scene.vivante.take();
        let travail = cx.background_executor().spawn(async move {
            let mut v = vivante.unwrap_or_else(|| Vivante {
                scene: Scene::new(voulu.piece, voulu.nuit),
                dernier: None,
            });
            v.accorde(&voulu);
            let maintenant = Instant::now();
            // Après une pause, la scène reprend où elle en était. Animations coupées : elle est
            // juste posée, chacun à sa place.
            let dt = match v.dernier {
                Some(d) if anime => maintenant.duration_since(d).as_secs_f64().min(0.15),
                _ => 1.,
            };
            v.dernier = Some(maintenant);
            v.scene.avance(dt);
            v.scene.cadre(f64::from(taille[0]) / f64::from(taille[1]));
            moteur::oublie(v.scene.jetes());
            let bgra = moteur::avec(|r| r.image(&v.scene.vue(), taille))?;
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
        if window.is_visible() {
            self.preparer(window, cx);
        }
        let image = self.scene.image.clone();
        let noms = self.scene.noms.clone();
        let gens: Vec<_> =
            self.presents.iter().map(|p| (p.personne.clone(), p.voix.parle)).collect();
        let zone = self.scene.zone.clone();
        let vue = cx.entity().downgrade();
        let fond = Piece::from(self.decor).fond(self.nuit).0;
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
