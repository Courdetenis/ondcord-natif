//! La vue Salon. Une seule image Astra en préparation, hors du fil GPUI.

mod astra;

use std::{f32::consts::TAU, sync::Arc, time::Duration};

use gpui_kit::{prelude::FluentBuilder, *};
use protocole::{Bonhomme, Decor, IdUtilisateur, Recette};

use crate::{
    bouche::Voix,
    cache::Cache,
    images::{self, Cle, Fond, OMBRE, Sprite},
    lueurs::{self, poser},
    places::{self, PLACES, Place, Rect},
};

/// Une personne présente dans le salon vocal.
#[derive(Debug, Clone, PartialEq)]
pub struct Personne {
    pub id: IdUtilisateur,
    pub nom: SharedString,
    /// Pour l'affichage de secours, sans carte graphique.
    pub bonhomme: Bonhomme,
    pub recette: Recette,
    pub micro_coupe: bool,
    pub sourdine: bool,
    /// Sur enceintes plutôt qu'au casque.
    pub enceinte: bool,
}

struct Present {
    personne: Personne,
    /// Indice dans `places.json`, gardé tant que la personne reste.
    place: usize,
    voix: Voix,
    niveau: f32,
}

/// Arrivée : le bonhomme rebondit sur sa place, en 350 ms environ.
const REBOND: SpringConfig = SpringConfig::new(420., 24., 1.);
/// Voix : il se redresse un peu à chaque ouverture de la bouche.
const ELAN: SpringConfig = SpringConfig::new(500., 26., 1.);
/// Hauteur de l'élan, en part de celle du bonhomme.
const ELAN_HAUTEUR: f32 = 0.03;

type Charge = ((Decor, bool), Option<Arc<Fond>>);

pub struct VueSalon {
    astra: astra::Astra,
    decor: Decor,
    nuit: bool,
    anime: bool,
    presents: Vec<Present>,
    /// Un seul décor en mémoire.
    fond: Option<Charge>,
    /// `None` : fusion impossible, inutile de réessayer.
    sprites: Cache<Cle, Option<Arc<Sprite>>>,
    ombre: Arc<RenderImage>,
    chargement: Option<Task<()>>,
    rendus: u64,
}

/// Chacun garde sa place ; les nouveaux prennent la première libre.
fn attribuer(
    occupees: &[(IdUtilisateur, usize)],
    arrivants: &[IdUtilisateur],
) -> Vec<Option<usize>> {
    let garde = |id| occupees.iter().find(|(i, _)| *i == id).map(|(_, p)| *p);
    let mut prises = [false; PLACES];
    for id in arrivants {
        if let Some(p) = garde(*id) {
            prises[p] = true;
        }
    }
    arrivants
        .iter()
        .map(|id| {
            garde(*id).or_else(|| {
                let libre = prises.iter().position(|p| !p)?;
                prises[libre] = true;
                Some(libre)
            })
        })
        .collect()
}

impl VueSalon {
    pub fn new(decor: Decor, nuit: bool, cx: &mut Context<Self>) -> Self {
        cx.on_release(|vue: &mut Self, cx| vue.astra.liberer(cx)).detach();
        Self {
            astra: astra::Astra::default(),
            decor,
            nuit,
            anime: false,
            presents: Vec::new(),
            fond: None,
            // Dix personnes au plus, plus quelques départs récents.
            sprites: Cache::new(16),
            ombre: images::ombre(),
            chargement: None,
            rendus: 0,
        }
    }

    /// Nombre d'appels à `render`, pour vérifier que rien ne bouge au repos.
    pub fn rendus(&self) -> u64 {
        self.rendus
    }

    /// Nombre d'images 3D affichées.
    pub fn images(&self) -> u64 {
        self.astra.images
    }

    /// Faux tant qu'une image est en cours de préparation.
    pub fn pret(&self) -> bool {
        self.chargement.is_none() && !self.astra.en_cours()
    }

    pub fn set_decor(&mut self, decor: Decor, nuit: bool, cx: &mut Context<Self>) {
        if (decor, nuit) == (self.decor, self.nuit) {
            return;
        }
        (self.decor, self.nuit) = (decor, nuit);
        self.fond = None;
        self.charger(cx);
        cx.notify();
    }

    /// Le feu, la guirlande et les étoiles bougent. À couper quand la fenêtre ne se voit pas.
    pub fn animer(&mut self, anime: bool, cx: &mut Context<Self>) {
        if self.anime != anime {
            self.anime = anime;
            cx.notify();
        }
    }

    /// La liste complète des présents. Au-delà de dix, les derniers ne sont pas assis.
    pub fn set_personnes(&mut self, mut personnes: Vec<Personne>, cx: &mut Context<Self>) {
        // Un même identifiant ne peut pas occuper deux fauteuils lors d'une reconnexion.
        let mut ids = Vec::with_capacity(PLACES);
        personnes.retain(|p| {
            if ids.len() == PLACES || ids.contains(&p.id) {
                return false;
            }
            ids.push(p.id);
            true
        });
        let meme = personnes.len() == self.presents.len()
            && personnes.iter().zip(&self.presents).all(|(a, b)| *a == b.personne);
        if meme {
            return;
        }
        let occupees: Vec<_> = self.presents.iter().map(|p| (p.personne.id, p.place)).collect();
        let anciens = std::mem::take(&mut self.presents);
        self.presents = personnes
            .into_iter()
            .zip(attribuer(&occupees, &ids))
            .filter_map(|(personne, place)| {
                let voix = anciens
                    .iter()
                    .find(|a| a.personne.id == personne.id && !personne.micro_coupe)
                    .map(|a| a.voix)
                    .unwrap_or_default();
                let niveau = anciens
                    .iter()
                    .find(|a| a.personne.id == personne.id && !personne.micro_coupe)
                    .map_or(0., |a| a.niveau);
                Some(Present { personne, place: place?, voix, niveau })
            })
            .collect();
        self.charger(cx);
        cx.notify();
    }

    /// Niveau de voix de 0 à 1. À appeler à chaque mesure, silences compris.
    /// Ne recompose rien et ne redessine que si la bouche ou l'étiquette change.
    pub fn niveau(&mut self, id: IdUtilisateur, niveau: f32, cx: &mut Context<Self>) {
        let maintenant = cx.background_executor().now();
        if let Some(p) = self.presents.iter_mut().find(|p| p.personne.id == id)
            && !p.personne.micro_coupe
        {
            p.niveau = if niveau.is_finite() { niveau.clamp(0., 1.) } else { 0. };
            if p.voix.niveau(p.niveau, maintenant) {
                self.astra.actualiser();
                cx.notify();
            }
        }
    }

    fn cle(&self, present: &Present) -> Option<(Cle, &'static Place)> {
        let place = places::places(self.decor).get(present.place)?;
        let cle = Cle {
            bonhomme: present.personne.bonhomme,
            angle: place.angle,
            teinte: self.nuit.then(|| places::teinte_nuit(self.decor)),
        };
        Some((cle, place))
    }

    /// Prépare hors du fil d'affichage ce qui manque, une tâche à la fois.
    fn charger(&mut self, cx: &mut Context<Self>) {
        if !self.astra.repli {
            self.astra.actualiser();
            return;
        }
        if self.chargement.is_some() {
            return;
        }
        let voulu = (self.decor, self.nuit);
        let fond = self.fond.as_ref().is_none_or(|(k, _)| *k != voulu);
        let mut cles: Vec<Cle> = Vec::new();
        let assis: Vec<Cle> = self.presents.iter().filter_map(|p| Some(self.cle(p)?.0)).collect();
        for cle in assis {
            if self.sprites.servir(&cle).is_none() && !cles.contains(&cle) {
                cles.push(cle);
            }
        }
        if !fond && cles.is_empty() {
            return;
        }
        let travail = cx.background_executor().spawn(async move {
            let decor = fond.then(|| images::decor(voulu.0, voulu.1).map(Arc::new));
            let sprites: Vec<_> =
                cles.into_iter().map(|cle| (cle, images::sprite(cle).map(Arc::new))).collect();
            (decor, sprites)
        });
        self.chargement = Some(cx.spawn(async move |vue, cx| {
            let (decor, sprites) = travail.await;
            // La vue a pu être fermée entre-temps.
            let _ = vue.update(cx, |vue, cx| {
                vue.chargement = None;
                if let Some(image) = decor
                    && voulu == (vue.decor, vue.nuit)
                {
                    vue.fond = Some((voulu, image));
                }
                for (cle, sprite) in sprites {
                    vue.sprites.ranger(cle, sprite);
                }
                vue.charger(cx);
                cx.notify();
            });
        }));
    }
}

/// Le bonhomme : tombe sur sa place en arrivant, s'étire quand il parle. Ses pieds ne bougent pas.
fn bonhomme(
    image: &Arc<RenderImage>,
    r: Rect,
    id: IdUtilisateur,
    parle: bool,
) -> impl IntoElement + use<> {
    let elan = SpringAnimation::new(ELAN).to(if parle { 1. } else { 0. });
    let assis = img(image.clone())
        .absolute()
        .left(px(r.x))
        .w(px(r.l))
        .object_fit(ObjectFit::Fill)
        .with_spring("elan", elan, move |d, v| {
            let plus = r.h * ELAN_HAUTEUR * v;
            d.top(px(r.y - plus)).h(px(r.h + plus))
        });
    div().absolute().left_0().size_full().child(assis).with_spring(
        ("arrivee", id.0 as u64),
        SpringAnimation::new(REBOND).to(1.).from(0.),
        move |d, v| d.top(px(-r.h * 0.25 * (1. - v))).opacity(v.clamp(0., 1.)),
    )
}

/// Les cinq petites barres de l'étiquette. Elles ondulent pendant que la personne parle, et partent
/// avec l'étiquette jaune.
fn barres(graine: usize) -> impl IntoElement {
    let graine = graine as f32;
    let dessin = move |d: Div, t: f32| {
        d.children((0..5).map(move |i| {
            let i = i as f32;
            // Tours entiers : la boucle se referme sans saut. À 0, le dessin des maquettes.
            let v = ((i * 1.3 + graine + TAU * t).sin() * (i * 0.5 + graine).cos()).abs();
            div().w(px(2.)).h(px(14. * (0.25 + 0.75 * v))).rounded(px(1.)).bg(rgb(0x2A0F22))
        }))
    };
    let boucle = Animation::new(Duration::from_millis(1100)).repeat().with_max_fps(30.);
    div().flex().items_center().gap(px(2.)).h(px(14.)).with_animation("barres", boucle, dessin)
}

fn icone(chemin: &'static str, couleur: Rgba) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bornes, (), fenetre, cx| {
            // Icône intégrée : un échec ne laisse qu'un vide.
            let _ = fenetre.paint_svg(
                bornes,
                chemin.into(),
                crate::fichier(chemin),
                TransformationMatrix::default(),
                couleur.into(),
                cx,
            );
        },
    )
    .size(px(16.))
    .flex_none()
}

struct Etiquette {
    limite: f32,
    /// Centre et bas, en pixels de la vue.
    x: f32,
    y: f32,
    nom: SharedString,
    parle: bool,
    micro_coupe: bool,
    sourdine: bool,
    enceinte: bool,
}

/// Largeur de la zone où centrer une étiquette.
const ZONE: f32 = 240.;

fn dessiner_etiquette(e: Etiquette, largeur: f32) -> impl IntoElement {
    let (fond, texte, contour) = if e.parle {
        (rgb(0xF0C83F), rgb(0x2A0F22), rgb(0x2A0F22))
    } else {
        (rgb(0x1B0E1C), rgb(0xFFFFFF), rgb(0xFFFFFF))
    };
    // Près d'un bord, l'étiquette reste entière.
    let bord = 48_f32.min(largeur / 2.);
    let x = e.x.clamp(bord, largeur - bord);
    let y = e.y.max(36.);
    div()
        .absolute()
        .left(px(x - ZONE / 2.))
        .top(px(y - 30.))
        .w(px(ZONE))
        .flex()
        .justify_center()
        .child(
            div()
                .flex()
                .items_center()
                .max_w(px(e.limite))
                .gap(px(8.))
                .h(px(28.))
                .px(px(10.))
                .rounded(px(8.))
                .bg(fond)
                .text_color(texte)
                .shadow(vec![BoxShadow {
                    color: contour.into(),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(2.),
                    inset: false,
                }])
                .font_family("OndCord Figtree")
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(14.))
                .whitespace_nowrap()
                .when(!e.parle, |d| {
                    d.child(div().min_w_0().truncate().child(e.nom.clone()))
                        .when(e.enceinte, |d| {
                            d.child(icone("icones/fill/speaker-hifi-fill.svg", texte))
                        })
                        .when(e.sourdine, |d| {
                            d.child(icone("icones/fill/headphones-slash-fill.svg", texte))
                        })
                        .when(e.micro_coupe && !e.sourdine, |d| {
                            d.child(icone("icones/fill/microphone-slash-fill.svg", texte))
                        })
                })
                .when(e.parle, |d| {
                    d.child(div().min_w_0().truncate().child(e.nom.clone()))
                        .child(barres(e.nom.chars().count()))
                }),
        )
}

impl Render for VueSalon {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.rendus += 1;
        if !self.astra.repli {
            return self.astra(window, cx);
        }
        let decor = self.decor;
        let fond = self.fond.as_ref().and_then(|(_, image)| image.clone());
        let ombre = self.ombre.clone();
        let anime = self.anime;
        // Du fond vers l'avant.
        let mut assis: Vec<_> = self
            .presents
            .iter()
            .filter_map(|p| {
                let (cle, place) = self.cle(p)?;
                let sprite = self.sprites.lire(&cle)?.clone()?;
                Some((place, sprite, p.personne.clone(), p.voix))
            })
            .collect();
        assis.sort_by(|a, b| a.0.avant.total_cmp(&b.0.avant));

        div()
            .size_full()
            .overflow_hidden()
            .child(container_query(move |taille, _, _| {
                let (largeur, hauteur) = (f32::from(taille.width), f32::from(taille.height));
                let occupees = assis.iter().map(|(place, ..)| **place);
                let cadre = places::recadrer(decor, largeur, hauteur, occupees);
                let mut scene = div().relative().size_full().overflow_hidden();
                if let Some(fond) = &fond {
                    let d = cadre.decor();
                    let [g, dr, h, b] = &fond.bords;
                    // Un recul laisse du vide : le bord voisin le comble.
                    if d.x > 0. {
                        let droite = d.x + d.l;
                        scene = scene.child(poser(g, Rect { x: 0., l: d.x + 1., ..d })).child(
                            poser(dr, Rect { x: droite - 1., l: largeur - droite + 1., ..d }),
                        );
                    }
                    if d.y > 0. {
                        let bas = d.y + d.h;
                        scene = scene
                            .child(poser(h, Rect { y: 0., h: d.y + 1., ..d }))
                            .child(poser(b, Rect { y: bas - 1., h: hauteur - bas + 1., ..d }));
                    }
                    scene = scene
                        .child(poser(&fond.image, d))
                        .children(fond.lueurs.clone().map(|l| lueurs::dessiner(l, cadre, anime)));
                }
                let mut etiquettes = Vec::with_capacity(assis.len());
                for (place, sprite, personne, voix) in &assis {
                    let (l, h) = (OMBRE.0 * place.echelle, OMBRE.1 * place.echelle);
                    scene = scene.child(poser(
                        &ombre,
                        cadre.appliquer(Rect { x: place.x - l / 2., y: place.y - h / 2., l, h }),
                    ));
                    let boite = places::boite(place);
                    let [x, y, l, h] = sprite.cadre;
                    let ouverte = voix.bouche_ouverte && personne.bonhomme.bouche_animee;
                    scene = scene.child(bonhomme(
                        &sprite.images[usize::from(ouverte)],
                        cadre.appliquer(Rect {
                            x: boite.x + x * boite.l,
                            y: boite.y + y * boite.h,
                            l: l * boite.l,
                            h: h * boite.h,
                        }),
                        personne.id,
                        ouverte,
                    ));
                    let (x, y) = places::etiquette(decor, place);
                    etiquettes.push(Etiquette {
                        limite: ZONE,
                        x: cadre.x + x * cadre.echelle,
                        y: cadre.y + y * cadre.echelle + 4.,
                        nom: personne.nom.clone(),
                        parle: voix.parle,
                        micro_coupe: personne.micro_coupe,
                        sourdine: personne.sourdine,
                        enceinte: personne.enceinte,
                    });
                }
                // Les noms passent devant tout le monde.
                scene.children(etiquettes.into_iter().map(|e| dessiner_etiquette(e, largeur)))
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    // Pas de `super::*` : `gpui_kit::test` masquerait `#[test]`.
    use super::{Personne, VueSalon, attribuer};
    use gpui_kit::{AppContext, TestAppContext};
    use protocole::{Bonhomme, Decor, IdUtilisateur, Recette};

    /// La bouche ne fait que changer de texture : aucune fusion relancée, et
    /// rien n'est signalé quand rien ne change.
    #[test]
    fn une_bouche_ne_recompose_rien() {
        let mut cx = TestAppContext::single();
        let vue = cx.new(|cx| VueSalon::new(Decor::Salon, false, cx));
        let id = IdUtilisateur(1);
        let personne = Personne {
            id,
            nom: "Alexis".into(),
            bonhomme: Bonhomme::default(),
            recette: Recette::default(),
            micro_coupe: false,
            sourdine: false,
            enceinte: false,
        };
        vue.update(&mut cx, |v, cx| v.set_personnes(vec![personne.clone()], cx));
        cx.run_until_parked();
        assert!(vue.read_with(&cx, |v, _| v.pret()));

        let signaux = Rc::new(Cell::new(0));
        let compte = signaux.clone();
        let _abonnement =
            cx.update(|cx| cx.observe(&vue, move |_, _| compte.set(compte.get() + 1)));
        for niveau in [0., 0., 0.5, 0.5, 0.5] {
            vue.update(&mut cx, |v, cx| v.niveau(id, niveau, cx));
        }
        cx.run_until_parked();
        assert_eq!(signaux.get(), 1, "seule l'ouverture se signale");
        assert!(vue.read_with(&cx, |v, _| v.pret()), "aucune tâche relancée");

        vue.update(&mut cx, |v, cx| v.set_personnes(vec![personne.clone(), personne], cx));
        cx.run_until_parked();
        assert_eq!(signaux.get(), 1, "doublon ignoré, aucun nouveau rendu");
    }

    #[test]
    fn changer_l_ordre_garde_les_voix() {
        let mut cx = TestAppContext::single();
        let vue = cx.new(|cx| VueSalon::new(Decor::Salon, true, cx));
        let personne = |id| Personne {
            id: IdUtilisateur(id),
            nom: format!("Ami {id}").into(),
            bonhomme: Bonhomme::default(),
            recette: Recette::default(),
            micro_coupe: id == 2,
            sourdine: false,
            enceinte: false,
        };
        vue.update(&mut cx, |v, cx| {
            v.set_personnes((1..=5).map(personne).collect(), cx);
            for id in 1..=5 {
                v.niveau(IdUtilisateur(id), 0.7, cx);
            }
            v.set_personnes((1..=5).rev().map(personne).collect(), cx);
            for p in &v.presents {
                assert_eq!(p.niveau, if p.personne.micro_coupe { 0. } else { 0.7 });
            }
        });
    }

    #[test]
    fn chacun_garde_sa_place() {
        let id = IdUtilisateur;
        let debut = attribuer(&[], &[id(1), id(2), id(3)]);
        assert_eq!(debut, [Some(0), Some(1), Some(2)]);
        // 2 part, 4 arrive avant 3 dans la liste.
        let suite = attribuer(&[(id(1), 0), (id(2), 1), (id(3), 2)], &[id(1), id(4), id(3)]);
        assert_eq!(suite, [Some(0), Some(1), Some(2)]);
        let onze: Vec<_> = (0..11).map(id).collect();
        assert_eq!(attribuer(&[], &onze).last(), Some(&None));
    }
}
