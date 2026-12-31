//! L'aperçu vivant du créateur : un perso seul, qu'on tourne à la souris.
use std::{
    cell::Cell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::*;
use image::{Frame, RgbaImage};
use protocole::{Famille, Geste, Recette};
use scene3d::{
    portrait::{Cadrage, Dessin, Solo},
    vie::{self, Etat},
};

use crate::moteur;

/// Un écran à 60 images par seconde ne tombe jamais pile : on accepte un peu d'avance.
const AVANCE: Duration = Duration::from_millis(3);
/// Au-delà, l'écran agrandit.
const LARGEUR_MAX: f32 = 1600.;
/// Rotation par pixel de souris, en radians.
const TOURNE: f64 = 0.012;

/// Temps entre deux images : 60 par seconde fenêtre active, 30 sans le focus, aucune cachée.
fn pas(active: bool, visible: bool) -> Option<Duration> {
    visible.then(|| Duration::from_micros(if active { 16_667 } else { 33_333 }))
}

struct Atelier {
    solo: Solo,
    /// La famille Pixel se dessine à plat, comme dans la démo, sauf le temps d'un geste.
    plat: Option<Dessin>,
    fin_geste: f64,
    recette: Recette,
    dernier: Option<Instant>,
    temps: f64,
}
impl Drop for Atelier {
    fn drop(&mut self) {
        moteur::oublie(self.solo.modeles());
        if let Some(d) = &self.plat {
            moteur::oublie(d.modeles());
        }
    }
}

/// Vue GPUI du créateur. Elle remplit sa zone ; le fond vient de la vue qui la contient.
///
/// Glisser à la souris la fait tourner. Le niveau de voix vient de l'appelant.
pub struct VuePerso {
    recette: Recette,
    cadrage: Cadrage,
    niveau: f32,
    rotation: f64,
    souris: Option<Pixels>,
    gestes: Vec<Geste>,
    anime: bool,
    atelier: Option<Atelier>,
    image: Option<Arc<RenderImage>>,
    zone: Rc<Cell<Size<Pixels>>>,
    travail: Option<Task<()>>,
    reveil: Option<Task<()>>,
    debut: Option<Instant>,
    /// Change dès que ce qui est demandé change.
    revision: u64,
    affichee: Option<(u64, [u32; 2])>,
    images: u64,
    /// Aucune carte graphique compatible.
    refusee: bool,
}

impl VuePerso {
    pub fn new(recette: Recette, cx: &mut Context<Self>) -> Self {
        cx.on_release(|vue: &mut Self, cx| vue.liberer(cx)).detach();
        Self {
            recette,
            cadrage: Cadrage::Entier,
            niveau: 0.,
            // Légèrement de trois quarts, comme la démo.
            rotation: 0.2,
            souris: None,
            gestes: Vec::new(),
            anime: true,
            atelier: None,
            image: None,
            zone: Rc::default(),
            travail: None,
            reveil: None,
            debut: None,
            revision: 0,
            affichee: None,
            images: 0,
            refusee: false,
        }
    }

    pub fn recette(&self) -> Recette {
        self.recette
    }
    pub fn set_recette(&mut self, recette: Recette, cx: &mut Context<Self>) {
        if self.recette != recette {
            self.recette = recette;
            self.change(cx);
        }
    }
    /// En pied par défaut ; `Cadrage::Tete` pour régler le visage.
    pub fn set_cadrage(&mut self, cadrage: Cadrage, cx: &mut Context<Self>) {
        if self.cadrage != cadrage {
            self.cadrage = cadrage;
            self.change(cx);
        }
    }
    /// Niveau de voix de 0 à 1, silences compris.
    pub fn niveau(&mut self, niveau: f32, cx: &mut Context<Self>) {
        let niveau = if niveau.is_finite() { niveau.clamp(0., 1.) } else { 0. };
        if self.niveau != niveau {
            self.niveau = niveau;
            self.change(cx);
        }
    }
    pub fn joue(&mut self, geste: Geste, cx: &mut Context<Self>) {
        self.gestes.push(geste);
        self.change(cx);
    }
    /// Coupe les mouvements d'attente, par exemple quand la personne a réduit les animations.
    pub fn animer(&mut self, anime: bool, cx: &mut Context<Self>) {
        if self.anime != anime {
            self.anime = anime;
            self.change(cx);
        }
    }
    /// Nombre d'images 3D affichées.
    pub fn images(&self) -> u64 {
        self.images
    }
    /// Faux tant qu'une image est en préparation.
    pub fn pret(&self) -> bool {
        self.travail.is_none()
    }

    fn change(&mut self, cx: &mut Context<Self>) {
        self.revision = self.revision.wrapping_add(1);
        cx.notify();
    }
    fn liberer(&mut self, cx: &mut App) {
        if let Some(image) = self.image.take() {
            cx.drop_image(image, None);
        }
    }
    fn glisse(&mut self, x: Pixels, cx: &mut Context<Self>) {
        if let Some(avant) = self.souris.replace(x) {
            self.rotation += f64::from(f32::from(x - avant)) * TOURNE;
            self.change(cx);
        }
    }

    fn preparer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let zone = self.zone.get();
        let (l, h) = (f32::from(zone.width), f32::from(zone.height));
        if self.refusee || self.travail.is_some() || l < 1. || h < 1. {
            return;
        }
        let active = window.is_window_active();
        let Some(pas) = pas(active, window.is_visible()) else { return };
        let echelle = window.scale_factor().min(LARGEUR_MAX / l);
        let taille = [l, h].map(|v| ((v * echelle).round() as u32).max(1));
        let revision = self.revision;
        if !self.anime && self.affichee == Some((revision, taille)) {
            return;
        }
        let maintenant = cx.background_executor().now();
        if let Some(debut) = self.debut {
            let reste = pas.saturating_sub(maintenant.duration_since(debut));
            if reste > AVANCE {
                if active {
                    window.request_animation_frame();
                } else if self.reveil.is_none() {
                    self.reveil = Some(cx.spawn(async move |vue, cx| {
                        cx.background_executor().timer(reste).await;
                        let _ = vue.update(cx, |vue, cx| {
                            vue.reveil = None;
                            cx.notify();
                        });
                    }));
                }
                return;
            }
        }
        self.debut = Some(maintenant);
        let (recette, cadrage, anime) = (self.recette, self.cadrage, self.anime);
        let (niveau, rotation) = (f64::from(self.niveau), self.rotation);
        let gestes = std::mem::take(&mut self.gestes);
        let atelier = self.atelier.take();
        let travail = cx.background_executor().spawn(async move {
            // Une autre recette se rebâtit, sans perdre le fil du temps.
            let temps = atelier.as_ref().map_or(0., |a| a.temps);
            let mut a = atelier.filter(|a| a.recette == recette).unwrap_or_else(|| Atelier {
                solo: Solo::sur_socle(recette, 1),
                plat: (recette.style == Famille::Pixel).then(|| Dessin::new(recette)),
                fin_geste: 0.,
                recette,
                dernier: None,
                temps,
            });
            let maintenant = Instant::now();
            let dt = match a.dernier {
                Some(d) if anime => maintenant.duration_since(d).as_secs_f64().min(0.1),
                Some(_) => 1.,
                None => 1. / 30.,
            };
            a.dernier = Some(maintenant);
            a.temps += dt;
            a.solo.etat(Etat { parle: niveau, ..Etat::default() });
            for g in gestes {
                let g = vie::Geste::from(g);
                a.fin_geste = a.temps + g.duree();
                a.solo.joue(g);
            }
            // Le léger balancement de la démo.
            let balance = if anime { (a.temps * 0.6).sin() * 0.12 } else { 0. };
            a.solo.tourne = rotation + balance;
            a.solo.avance(dt, true);
            a.solo.cadre(cadrage, f64::from(taille[0]) / f64::from(taille[1]));
            let q = [a.temps, niveau, a.solo.tourne];
            let bgra = moteur::avec(|r| match &mut a.plat {
                Some(d) if a.temps >= a.fin_geste => d.image(r, q, cadrage, taille, false),
                _ => r.image(&a.solo.vue(), taille),
            })?;
            let pixels = RgbaImage::from_raw(taille[0], taille[1], bgra).ok_or("taille")?;
            Ok::<_, String>((a, Arc::new(RenderImage::new(vec![Frame::new(pixels)]))))
        });
        self.travail = Some(cx.spawn(async move |vue, cx| {
            let resultat = travail.await;
            let _ = vue.update(cx, |vue, cx| {
                vue.travail = None;
                match resultat {
                    Ok((atelier, image)) => {
                        vue.liberer(cx);
                        vue.atelier = Some(atelier);
                        vue.image = Some(image);
                        vue.images += 1;
                        vue.affichee = Some((revision, taille));
                    }
                    Err(erreur) => {
                        eprintln!("Aperçu 3D indisponible : {erreur}");
                        vue.refusee = true;
                        vue.liberer(cx);
                    }
                }
                cx.notify();
            });
        }));
    }
}

impl Render for VuePerso {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.preparer(window, cx);
        let image = self.image.clone();
        let zone = self.zone.clone();
        let vue = cx.entity().downgrade();
        div()
            .id("apercu-perso")
            .size_full()
            .overflow_hidden()
            .cursor(CursorStyle::OpenHand)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|vue, e: &MouseDownEvent, _, _| vue.souris = Some(e.position.x)),
            )
            .on_mouse_move(cx.listener(|vue, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button == Some(MouseButton::Left) {
                    vue.glisse(e.position.x, cx);
                } else {
                    vue.souris = None;
                }
            }))
            .child(container_query(move |taille, _, cx| {
                if zone.replace(taille) != taille {
                    let _ = vue.update(cx, |_, cx| cx.notify());
                }
                let image = image.clone().map(|i| img(i).size_full().object_fit(ObjectFit::Fill));
                div().size_full().children(image)
            }))
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    // Pas de `super::*` : `gpui_kit::test` masquerait `#[test]`.
    use super::pas;

    #[test]
    fn cadence_selon_la_fenetre() {
        assert_eq!(pas(true, true), Some(Duration::from_micros(16_667)));
        assert_eq!(pas(false, true), Some(Duration::from_micros(33_333)));
        assert_eq!(pas(true, false), None);
        assert_eq!(pas(false, false), None);
    }
}
