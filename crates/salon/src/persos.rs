//! Portraits, avatars et vignettes hors des vues vivantes : dessinés en tâche de fond par le
//! moteur 3D, gardés en mémoire et partagés par tout ce qui demande la même chose à la même taille.
mod memoire;

use std::{collections::HashMap, sync::Arc, time::Duration};

use gpui_kit::*;
use image::{Frame, RgbaImage};
use protocole::{Decor, Famille, Geste, Recette};
pub use scene3d::portrait::Cadrage;
use scene3d::{
    pieces::Piece,
    portrait::{Dessin, SOBRE, Solo, VITRINE, amis, fonds},
    vie::{self, Etat},
    vivante::Scene,
};

use crate::moteur;

/// Octets d'images gardés.
const PLAFOND: usize = 64 << 20;
/// Images de la bouche d'un avatar qui parle, jouées en aller et retour.
const BOUCHES: usize = 12;
/// Leur cadence, et le plus souvent que la vue est redessinée pour eux.
const CADENCE: f64 = 15.;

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
    /// Bouche ouverte, image fixe. Pour une bouche qui bouge : [`avatar`].
    pub parle: bool,
    /// La carte sert à choisir l'effet : il se montre plus.
    pub effets: bool,
}
impl Portrait {
    /// L'avatar : la tête sur le fond de sa famille.
    pub fn tete(recette: Recette) -> Self {
        Self {
            recette,
            cadrage: Cadrage::Tete,
            fond: Fond::Famille,
            geste: None,
            parle: false,
            effets: false,
        }
    }
    /// Une carte de choix du créateur : en pied, sur le fond de sa famille.
    pub fn entier(recette: Recette) -> Self {
        Self { cadrage: Cadrage::Entier, ..Self::tete(recette) }
    }
    /// Une case du menu des gestes : saisi en plein geste, sur fond transparent.
    pub fn geste(recette: Recette, geste: Geste) -> Self {
        let geste = Some(geste);
        Self { cadrage: Cadrage::Geste, fond: Fond::Transparent, geste, ..Self::tete(recette) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Quoi {
    Portrait(Portrait),
    /// Les images d'un avatar qui parle.
    Parle(Recette),
    /// La même pose, la bouche plus ou moins ouverte : voir [`tete`].
    Bouches(Recette),
    /// Le fond peint d'une famille, seul.
    Fond(Famille),
    /// Rang du décor dans `Decor::TOUS`, et la nuit.
    Piece(usize, bool),
}
type Cle = (Quoi, [u32; 2]);

struct Images {
    memoire: memoire::Memoire<Cle, Arc<RenderImage>>,
    /// Vues à redessiner quand une image arrive.
    attendent: HashMap<Cle, Vec<EntityId>>,
}
impl Default for Images {
    fn default() -> Self {
        Self { memoire: memoire::Memoire::new(PLAFOND), attendent: HashMap::new() }
    }
}
impl Global for Images {}

fn trame(pixels: Vec<u8>, [l, h]: [u32; 2]) -> Result<Frame, String> {
    Ok(Frame::new(RgbaImage::from_raw(l, h, pixels).ok_or("taille du portrait")?))
}

/// Instant et rotation des portraits fixes (`portrait()` de `reference/images.js`).
const POSE: [f64; 2] = [1.1, 0.12];

/// Un [`Dessin`] qui libère ses modèles en partant.
struct Jetable(Dessin);
impl Drop for Jetable {
    fn drop(&mut self) {
        moteur::oublie(self.0.modeles());
    }
}

fn portrait(p: &Portrait, taille: [u32; 2]) -> Result<Vec<Frame>, String> {
    let fond = p.fond == Fond::Famille;
    let talk = if p.parle { 0.75 } else { 0. };
    let pixels = if p.geste.is_none() && p.cadrage != Cadrage::Geste {
        let mut d = Jetable(Dessin::new(p.recette));
        if p.cadrage == Cadrage::Entier && fond {
            d.0.entoure(if p.effets { VITRINE } else { SOBRE });
        }
        let [t, rot] = POSE;
        moteur::avec(|r| d.0.image(r, [t, talk, rot], p.cadrage, taille, fond))?
    } else {
        en_geste(p, talk, taille)?
    };
    Ok(vec![trame(pixels, taille)?])
}

/// Saisi au milieu de son geste, comme `solo()` de `reference/images.js`.
fn en_geste(p: &Portrait, talk: f64, taille: [u32; 2]) -> Result<Vec<u8>, String> {
    let mut solo = Solo::new(p.recette, 1);
    solo.etat(Etat { parle: talk, ..Etat::default() });
    let duree = p.geste.map_or(3., |g| {
        let g = vie::Geste::from(g);
        solo.joue(g);
        g.duree()
    });
    for _ in 0..(duree * 0.5 * 30.).round() as usize {
        solo.avance(1. / 30., p.cadrage != Cadrage::Tete);
    }
    solo.cadre(p.cadrage, f64::from(taille[0]) / f64::from(taille[1]));
    let pixels = moteur::avec(|r| r.image(&solo.vue(), taille));
    moteur::oublie(solo.modeles());
    let mut pixels = pixels?;
    if p.fond == Fond::Famille {
        fonds::pose_dessus(&peint(p.recette.style, taille), &mut pixels);
    }
    Ok(pixels)
}

/// Le fond d'une famille, en RVBA.
fn peint(famille: Famille, [l, h]: [u32; 2]) -> Vec<u8> {
    fonds::fond(famille, l, h).pixels()
}

/// Les images d'un avatar qui parle : des syllabes, tout le perso continuant à vivre.
fn parole(recette: Recette, taille: [u32; 2]) -> Result<Vec<Frame>, String> {
    const SYLLABES: [f64; BOUCHES] = [0.2, 0.6, 0.9, 0.5, 0.15, 0.4, 0.8, 0.7, 0.3, 0.6, 0.35, 0.1];
    let mut d = Jetable(Dessin::new(recette));
    let [t, rot] = POSE;
    let images = SYLLABES.iter().enumerate().map(|(i, talk)| {
        let t = t + i as f64 / CADENCE;
        let q = [t, *talk, rot];
        let pixels = moteur::avec(|r| d.0.image(r, q, Cadrage::Tete, taille, true))?;
        trame(pixels, taille)
    });
    images.collect()
}

/// Bouche fermée, puis de plus en plus ouverte.
const OUVERTURES: [f64; 4] = [0., 0.3, 0.6, 0.9];

fn bouches(recette: Recette, taille: [u32; 2]) -> Result<Vec<Frame>, String> {
    let mut d = Jetable(Dessin::new(recette));
    let [t, rot] = POSE;
    let images = OUVERTURES.iter().map(|talk| {
        let pixels = moteur::avec(|r| d.0.image(r, [t, *talk, rot], Cadrage::Tete, taille, true))?;
        trame(pixels, taille)
    });
    images.collect()
}

/// L'image de [`OUVERTURES`] pour une voix de 0 à 1.
fn ouverture(niveau: f32) -> usize {
    (niveau.clamp(0., 1.) * 3.).ceil() as usize
}

/// Une pièce avec ses habitués, posée comme dans `piece()` de `reference/images.js`.
fn piece(decor: Decor, nuit: bool, taille: [u32; 2]) -> Result<Vec<Frame>, String> {
    let mut scene = Scene::new(Piece::from(decor), nuit);
    // La distribution de chaque carte de la maquette 53, en rangs dans `amis()`.
    let qui: &[usize] = match decor {
        Decor::Salon => &[0, 1, 2, 3, 4],
        Decor::Campement => &[0, 1, 2, 3, 5],
        Decor::Toit | Decor::Lagon => &[0, 1, 2, 3, 4, 5, 7],
        Decor::Station => &[0, 1, 2, 3, 4, 5, 6, 7],
    };
    let gens = amis();
    for &i in qui {
        scene.entre(i as i64, gens[i], false);
    }
    // Zélie et Nono parlent.
    for i in [1, 2] {
        scene.etat(i, Etat { parle: 0.75, ..Etat::default() });
    }
    for _ in 0..100 {
        scene.avance(1. / 30.);
    }
    // La maquette montre une image 1720 sur 1280, rognée en haut plus qu'en bas.
    let [l, h] = taille;
    let entiere = (l * 1280 / 1720).max(h);
    scene.cadre(f64::from(l) / f64::from(entiere));
    let pixels = moteur::avec(|r| r.image(&scene.vue(), [l, entiere]));
    moteur::oublie(scene.modeles());
    let mut pixels = pixels?;
    let debut = ((entiere - h) * 3 / 5 * l * 4) as usize;
    pixels.drain(..debut);
    pixels.truncate((l * h * 4) as usize);
    Ok(vec![trame(pixels, taille)?])
}

fn prepare((quoi, taille): Cle) -> Result<Arc<RenderImage>, String> {
    let images = match quoi {
        Quoi::Portrait(p) => portrait(&p, taille)?,
        Quoi::Parle(recette) => parole(recette, taille)?,
        Quoi::Bouches(recette) => bouches(recette, taille)?,
        Quoi::Fond(famille) => {
            let mut pixels = peint(famille, taille);
            for p in pixels.as_chunks_mut::<4>().0 {
                p.swap(0, 2);
            }
            vec![trame(pixels, taille)?]
        }
        Quoi::Piece(rang, nuit) => piece(Decor::TOUS[rang], nuit, taille)?,
    };
    Ok(Arc::new(RenderImage::new(images)))
}

fn demande(cle: Cle, vue: EntityId, cx: &mut App) -> Option<Arc<RenderImage>> {
    let images = cx.default_global::<Images>();
    if let Some(trouvee) = images.memoire.cherche(&cle) {
        if trouvee.is_none()
            && let Some(vues) = images.attendent.get_mut(&cle)
            && !vues.contains(&vue)
        {
            vues.push(vue);
        }
        return trouvee;
    }
    images.memoire.reserve(cle);
    images.attendent.insert(cle, vec![vue]);
    let travail = cx.background_executor().spawn(async move { prepare(cle) });
    cx.spawn(async move |cx| {
        let resultat = travail.await;
        cx.update(|cx| {
            if let Err(erreur) = &resultat {
                eprintln!("portrait impossible : {erreur}");
            }
            let image = resultat.ok();
            let octets = image.as_ref().map_or(0, |i| {
                (0..i.frame_count()).filter_map(|n| i.as_bytes(n)).map(<[u8]>::len).sum()
            });
            let images = cx.default_global::<Images>();
            let jetees = images.memoire.range(cle, image, octets);
            let vues = images.attendent.remove(&cle).unwrap_or_default();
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

/// L'image d'un portrait, en pixels réels. `None` tant qu'elle se prépare : `vue` est redessinée
/// à son arrivée.
pub fn image(
    p: &Portrait,
    taille: [u32; 2],
    vue: EntityId,
    cx: &mut App,
) -> Option<Arc<RenderImage>> {
    demande((Quoi::Portrait(*p), taille), vue, cx)
}

/// La tête de la surcouche en jeu, et le numéro de l'image à montrer pour cette voix. Les quatre
/// images se préparent une fois ; ensuite, aucune scène 3D ne tourne. `cote` en pixels réels.
pub fn tete(
    recette: Recette,
    niveau: f32,
    cote: u32,
    vue: EntityId,
    cx: &mut App,
) -> Option<(Arc<RenderImage>, usize)> {
    Some((demande((Quoi::Bouches(recette), [cote; 2]), vue, cx)?, ouverture(niveau)))
}

#[derive(IntoElement)]
struct Vignette {
    quoi: Quoi,
    taille: Size<Pixels>,
    style: StyleRefinement,
    /// Identifiant de l'animation d'un avatar qui parle.
    parle: Option<ElementId>,
}
impl Styled for Vignette {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// L'image `image` d'un aller et retour sur les [`BOUCHES`] images.
fn aller_retour(avance: f32) -> usize {
    let pas = 2 * (BOUCHES - 1);
    let i = (avance * pas as f32) as usize % pas;
    i.min(pas - i)
}

fn pose(image: Arc<RenderImage>, numero: usize, coins: Corners<Pixels>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bornes, (), fenetre, _| {
            let coins = coins.clamp_radii_for_quad_size(bornes.size);
            // Un échec ne laisse qu'un vide.
            let _ = fenetre.paint_image(bornes, bornes, coins, image, numero, false);
        },
    )
    .size_full()
}

impl RenderOnce for Vignette {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let echelle = window.scale_factor();
        let cote = |v: Pixels| ((f32::from(v) * echelle).round() as u32).max(1);
        let taille = [cote(self.taille.width), cote(self.taille.height)];
        let mut style = Style::default();
        style.refine(&self.style);
        let coins = style.corner_radii.to_pixels(window.rem_size());
        let vue = window.current_view();
        let cadre = div().flex_none().w(self.taille.width).h(self.taille.height);
        if let (Some(id), Quoi::Portrait(p)) = (&self.parle, self.quoi)
            && let Some(images) = demande((Quoi::Parle(p.recette), taille), vue, cx)
        {
            let boucle = Duration::from_secs_f64(2. * (BOUCHES - 1) as f64 / CADENCE);
            let boucle = Animation::new(boucle).repeat().with_max_fps(CADENCE as f32);
            return cadre
                .with_animation(id.clone(), boucle, move |d, t| {
                    d.child(pose(images.clone(), aller_retour(t), coins))
                })
                .into_any_element();
        }
        let image = demande((self.quoi, taille), vue, cx);
        cadre.children(image.map(|i| pose(i, 0, coins))).into_any_element()
    }
}

fn dessin(quoi: Quoi, taille: Size<Pixels>) -> Vignette {
    Vignette { quoi, taille, style: StyleRefinement::default(), parle: None }
}

/// Un portrait à cette taille, net sur tous les écrans. Ses coins s'arrondissent comme ceux d'un
/// `div` (`.rounded_full()`, `.rounded(px(12.))`).
pub fn perso(p: Portrait, taille: Size<Pixels>) -> impl IntoElement + Styled {
    dessin(Quoi::Portrait(p), taille)
}

/// Un avatar rond de `cote` pixels, qui bouge la bouche tant que `parle` est vrai. `id` distingue
/// les avatars d'une même vue.
pub fn avatar(
    id: impl Into<ElementId>,
    recette: Recette,
    parle: bool,
    cote: Pixels,
) -> impl IntoElement + Styled {
    let mut d = dessin(Quoi::Portrait(Portrait::tete(recette)), size(cote, cote));
    d.parle = parle.then(|| id.into());
    d.rounded_full()
}

/// L'image carrée d'un geste, sur fond transparent.
pub fn geste(recette: Recette, geste: Geste, cote: Pixels) -> impl IntoElement + Styled {
    dessin(Quoi::Portrait(Portrait::geste(recette, geste)), size(cote, cote))
}

/// Le fond peint d'une famille, sans perso : derrière [`VuePerso`](crate::VuePerso).
pub fn fond(famille: Famille, taille: Size<Pixels>) -> impl IntoElement + Styled {
    dessin(Quoi::Fond(famille), taille)
}

/// La vignette d'une pièce, de jour ou de nuit.
pub fn vignette_piece(decor: Decor, nuit: bool, taille: Size<Pixels>) -> impl IntoElement + Styled {
    dessin(Quoi::Piece(decor as usize, nuit), taille)
}

#[cfg(test)]
mod tests {
    // Pas de `super::*` : `gpui_kit::test` masquerait `#[test]`.
    use super::{aller_retour, ouverture};

    #[test]
    fn la_bouche_suit_la_voix() {
        assert_eq!([0., 0.06, 0.34, 0.9, 2.].map(ouverture), [0, 1, 2, 3, 3]);
    }

    #[test]
    fn la_bouche_va_et_vient_sans_saut() {
        let suite: Vec<usize> = (0..22).map(|i| aller_retour((i as f32 + 0.5) / 22.)).collect();
        assert_eq!(&suite[..3], [0, 1, 2]);
        assert_eq!(suite[11], 11);
        assert_eq!(suite[21], 1, "revient au départ");
        assert_eq!(aller_retour(1.), 0);
    }
}
