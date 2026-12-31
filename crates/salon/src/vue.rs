//! La vue Salon. Une seule image 3D en préparation, hors du fil GPUI.

mod scene;
#[cfg(test)]
pub(crate) use scene::{ACTIVE, VISIBLE};

use std::{f32::consts::TAU, time::Duration};

use gpui_kit::{prelude::FluentBuilder, *};
use protocole::{Decor, IdUtilisateur, Recette};
use scene3d::vivante::Reglages;

use crate::bouche::Voix;

/// Une personne présente dans le salon vocal.
#[derive(Debug, Clone, PartialEq)]
pub struct Personne {
    pub id: IdUtilisateur,
    pub nom: SharedString,
    pub recette: Recette,
    pub micro_coupe: bool,
    pub sourdine: bool,
    /// Sur enceintes plutôt qu'au casque.
    pub enceinte: bool,
    /// Elle s'endort.
    pub absent: bool,
    /// Elle tape un message.
    pub ecrit: bool,
    pub partage: bool,
}

struct Present {
    personne: Personne,
    voix: Voix,
    niveau: f32,
}

/// Le plus de personnes assises.
const PLACES: usize = scene3d::vivante::PLACES;

pub struct VueSalon {
    scene: scene::Etat3d,
    decor: Decor,
    nuit: bool,
    anime: bool,
    reglages: Reglages,
    allegee: bool,
    presents: Vec<Present>,
    rendus: u64,
}

impl VueSalon {
    pub fn new(decor: Decor, nuit: bool, cx: &mut Context<Self>) -> Self {
        cx.on_release(|vue: &mut Self, cx| vue.scene.liberer(cx)).detach();
        Self {
            scene: scene::Etat3d::default(),
            decor,
            nuit,
            anime: false,
            reglages: Reglages::default(),
            allegee: false,
            presents: Vec::new(),
            rendus: 0,
        }
    }

    /// Nombre d'appels à `render`, pour vérifier que rien ne bouge au repos.
    pub fn rendus(&self) -> u64 {
        self.rendus
    }

    /// Nombre d'images 3D affichées.
    pub fn images(&self) -> u64 {
        self.scene.images
    }

    /// Faux tant qu'une image est en cours de préparation.
    pub fn pret(&self) -> bool {
        !self.scene.en_cours()
    }

    pub fn set_decor(&mut self, decor: Decor, nuit: bool, cx: &mut Context<Self>) {
        if (decor, nuit) == (self.decor, self.nuit) {
            return;
        }
        (self.decor, self.nuit) = (decor, nuit);
        self.scene.actualiser();
        cx.notify();
    }

    /// Particules, objets animés et animations réduites, appliqués en direct.
    pub fn regler(&mut self, reglages: Reglages, cx: &mut Context<Self>) {
        if self.reglages != reglages {
            self.reglages = reglages;
            self.scene.actualiser();
            cx.notify();
        }
    }
    /// Mon écran part chez les autres : 30 images par seconde et moins de points, pour laisser la
    /// carte graphique à l'encodage.
    pub fn alleger(&mut self, allegee: bool, cx: &mut Context<Self>) {
        if self.allegee != allegee {
            self.allegee = allegee;
            cx.notify();
        }
    }
    pub fn reglages(&self) -> Reglages {
        self.reglages
    }

    /// La scène vit. À couper quand la vue ne se voit pas ; pour calmer les mouvements, `regler`.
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
        let anciens = std::mem::take(&mut self.presents);
        self.presents = personnes
            .into_iter()
            .map(|personne| {
                let voix = anciens
                    .iter()
                    .find(|a| a.personne.id == personne.id && !personne.micro_coupe)
                    .map(|a| a.voix)
                    .unwrap_or_default();
                let niveau = anciens
                    .iter()
                    .find(|a| a.personne.id == personne.id && !personne.micro_coupe)
                    .map_or(0., |a| a.niveau);
                Present { personne, voix, niveau }
            })
            .collect();
        self.scene.actualiser();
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
            if p.voix.parle {
                self.scene.remue();
            }
            if p.voix.niveau(p.niveau, maintenant) {
                self.scene.actualiser();
                cx.notify();
            }
        }
    }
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
        self.scene_3d(window, cx)
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc};

    // Pas de `super::*` : `gpui_kit::test` masquerait `#[test]`.
    use super::{Personne, VueSalon};
    use gpui_kit::{AppContext, TestAppContext};
    use protocole::{Decor, IdUtilisateur, Recette};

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
            recette: Recette::default(),
            micro_coupe: false,
            sourdine: false,
            enceinte: false,
            absent: false,
            ecrit: false,
            partage: false,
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
            recette: Recette::default(),
            micro_coupe: id == 2,
            sourdine: false,
            enceinte: false,
            absent: false,
            ecrit: false,
            partage: false,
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
}
