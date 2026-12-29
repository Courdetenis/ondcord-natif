//! Portraits et avatars hors de la vue Salon, dessinés une fois puis gardés en mémoire.
use std::{collections::HashMap, sync::Arc};

use gpui_kit::*;
use image::{Frame, RgbaImage};
use protocole::{Geste, Recette};
pub use scene3d::portrait::Cadrage;
use scene3d::{portrait::Solo, vie::Etat};

use crate::moteur;

/// Images gardées. Une image d'avatar en 64 pixels pèse 16 Kio.
const GARDEES: usize = 400;

/// Derrière le perso.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Fond {
    #[default]
    Transparent,
    /// Le fond peint de sa famille (`backOf`).
    Famille,
}

/// Ce que montre un portrait.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Portrait {
    pub recette: Recette,
    pub cadrage: Cadrage,
    pub fond: Fond,
    /// Saisi au milieu de ce geste.
    pub geste: Option<Geste>,
    pub parle: bool,
}
impl Portrait {
    pub fn tete(recette: Recette) -> Self {
        Self { recette, cadrage: Cadrage::Tete, fond: Fond::Famille, geste: None, parle: false }
    }
}

type Cle = (Portrait, [u32; 2]);
#[derive(Default)]
struct Persos {
    /// `None` : en préparation, ou impossible sans carte graphique.
    images: HashMap<Cle, (u64, Option<Arc<RenderImage>>)>,
    /// Vues à redessiner quand une image arrive.
    attendent: HashMap<Cle, Vec<EntityId>>,
    tour: u64,
}
impl Global for Persos {}

fn dessiner(p: &Portrait, taille: [u32; 2]) -> Result<Arc<RenderImage>, String> {
    let mut solo = Solo::new(p.recette, 1);
    solo.etat(Etat { parle: if p.parle { 0.75 } else { 0. }, ..Etat::default() });
    let duree = p.geste.map_or(3., |g| {
        let g = scene3d::vie::Geste::from(g);
        solo.joue(g);
        g.duree()
    });
    for _ in 0..(duree * 0.5 * 30.).round() as usize {
        solo.avance(1. / 30., p.cadrage != Cadrage::Tete);
    }
    solo.cadre(p.cadrage, f64::from(taille[0]) / f64::from(taille[1]));
    let pixels = moteur::avec(|r| r.image(&solo.vue(), taille));
    moteur::oublie(solo.modeles());
    let pixels = RgbaImage::from_raw(taille[0], taille[1], pixels?).ok_or("taille du portrait")?;
    Ok(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
}

/// L'image d'un portrait, en pixels réels. `None` tant qu'elle se prépare : `vue` est redessinée
/// à son arrivée.
pub fn image(
    p: &Portrait,
    taille: [u32; 2],
    vue: EntityId,
    cx: &mut App,
) -> Option<Arc<RenderImage>> {
    let cle = (*p, taille);
    let persos = cx.default_global::<Persos>();
    persos.tour += 1;
    let tour = persos.tour;
    if let Some((vu, image)) = persos.images.get_mut(&cle) {
        *vu = tour;
        if image.is_none()
            && let Some(vues) = persos.attendent.get_mut(&cle)
            && !vues.contains(&vue)
        {
            vues.push(vue);
        }
        return image.clone();
    }
    persos.images.insert(cle, (tour, None));
    persos.attendent.insert(cle, vec![vue]);
    let travail = cx.background_executor().spawn(async move { dessiner(&cle.0, cle.1) });
    cx.spawn(async move |cx| {
        let resultat = travail.await;
        cx.update(|cx| {
            let persos = cx.default_global::<Persos>();
            if let Err(erreur) = &resultat {
                eprintln!("portrait impossible : {erreur}");
            }
            if let Some((_, image)) = persos.images.get_mut(&cle) {
                *image = resultat.ok();
            }
            let vues = persos.attendent.remove(&cle).unwrap_or_default();
            // Les images les plus anciennes laissent leur place.
            let mut jetees = Vec::new();
            while persos.images.len() > GARDEES {
                let vieille = persos
                    .images
                    .iter()
                    .filter(|(_, (_, i))| i.is_some())
                    .min_by_key(|(_, (vu, _))| *vu)
                    .map(|(c, _)| *c);
                let Some(c) = vieille else { break };
                jetees.extend(persos.images.remove(&c).and_then(|(_, i)| i));
            }
            for image in jetees {
                cx.drop_image(image, None);
            }
            for vue in vues {
                cx.notify(vue);
            }
        });
    })
    .detach();
    None
}

/// Un portrait à cette taille, net sur tous les écrans.
pub fn perso(p: Portrait, taille: Size<Pixels>) -> impl IntoElement {
    Perso { p, taille }
}
#[derive(IntoElement)]
struct Perso {
    p: Portrait,
    taille: Size<Pixels>,
}
impl RenderOnce for Perso {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let echelle = window.scale_factor();
        let cote = |v: Pixels| ((f32::from(v) * echelle).round() as u32).max(1);
        let taille = [cote(self.taille.width), cote(self.taille.height)];
        let image = image(&self.p, taille, window.current_view(), cx);
        div()
            .flex_none()
            .w(self.taille.width)
            .h(self.taille.height)
            .children(image.map(|i| img(i).size_full()))
    }
}
