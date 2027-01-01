//! Les bonshommes de la surcouche, leur onde et leur étiquette (maquettes 65 et 67).
//!
//! Rien ne se dessine tant que tout le monde se tait. Aucune scène 3D ne tourne : quatre bouches par
//! personne sont préparées une fois.

use std::time::Instant;

use gpui_kit::{
    App, Context, Div, EntityId, FontWeight, Hsla, Render, Rgba, SharedString, TextRun, Window,
    WindowTextSystem, canvas, div, font, prelude::*, px, rgb, rgba,
};
use protocole::{IdUtilisateur, Recette};

use super::Reglages;
use crate::{
    composants::{icone_pleine, onde},
    etat::{Etat, Present},
    ressources,
};

/// Petite, normale, grande.
pub(crate) const TAILLES: [f32; 3] = [0.8, 1., 1.25];

// Les mesures de la planche 67, taille normale.
const TETE: f32 = 36.;
const LIGNE: f32 = 44.;
const ETIQUETTE: f32 = 26.;
const TEXTE: f32 = 14.;
const ICONE: f32 = 15.;
/// Entre la tête et l'étiquette, et dans l'étiquette de chaque côté du nom.
const ECART: f32 = 10.;
/// Entre le nom et une icône.
const ECART_ICONE: f32 = 6.;
/// Entre deux têtes, sans les noms.
const ECART_TETES: f32 = 16.;
/// Autour de la liste : la place de l'onde et du saut.
pub(super) const MARGE: f32 = 10.;

/// Les durées de la planche 67, en secondes.
const ARRIVEE: f64 = 0.18;
const DEPART: f64 = 0.12;
const SILENCE: f64 = 0.3;
const REPOS: f64 = 0.2;
/// La ligne glisse depuis le bord de l'écran.
const GLISSE: f32 = 8.;

// Les mêmes sur tous les jeux et dans toutes les ambiances.
const JAUNE: u32 = 0xf0c83f;
const ENCRE: u32 = 0x2a0f22;
const FOND: u32 = 0x140a15c7;
const CONTOUR: u32 = 0x140a15b3;
const CLAIR: u32 = 0xfff1f6;

pub(crate) fn unite(r: &Reglages) -> f32 {
    TAILLES.get(r.taille).copied().unwrap_or(1.)
}

/// Vite, puis doucement : `1 - (1 - x)³`.
fn lisse(x: f64) -> f32 {
    (1. - (1. - x.clamp(0., 1.)).powi(3)) as f32
}

fn melange(a: Rgba, b: Rgba, t: f32) -> Hsla {
    let m = |a: f32, b: f32| a + (b - a) * t;
    Rgba { r: m(a.r, b.r), g: m(a.g, b.g), b: m(a.b, b.b), a: m(a.a, b.a) }.into()
}

/// Une personne. Les instants sont en secondes depuis l'ouverture de la liste.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ligne {
    pub id: IdUtilisateur,
    pub nom: SharedString,
    pub recette: Recette,
    pub icones: Vec<&'static str>,
    /// De 0 à 1.
    pub niveau: f32,
    /// La dernière fois que sa voix a été entendue.
    pub entendue: f64,
    pub arrivee: f64,
    pub depart: Option<f64>,
}

impl Ligne {
    pub fn de(etat: &Etat, p: &Present) -> Option<Self> {
        let qui = etat.utilisateur(p.id)?;
        let icones = [
            (p.partage, "screencast"),
            (p.sourdine, "headphones-slash"),
            // La sourdine coupe aussi le micro : une icône suffit.
            (p.micro_coupe && !p.sourdine, "microphone-slash"),
        ];
        Some(Self {
            id: p.id,
            nom: etat.nom(p.id),
            recette: qui.bonhomme,
            icones: icones.into_iter().filter_map(|(oui, nom)| oui.then_some(nom)).collect(),
            niveau: p.niveau,
            entendue: f64::NEG_INFINITY,
            arrivee: f64::NEG_INFINITY,
            depart: None,
        })
    }

    /// Les trois amis de l'aperçu (maquette 66).
    pub fn exemples(r: &Reglages) -> Vec<Self> {
        use crate::exemple::{ALEXIS, NONO, ZELIE, ami};
        let amis = [(ZELIE, "Zélie", 0.8), (ALEXIS, "Alexis", 0.), (NONO, "Nono", 0.45)];
        let lignes = amis.into_iter().filter(|(.., niveau)| !r.parlants || *niveau > 0.);
        lignes
            .filter_map(|(id, nom, niveau)| {
                Some(Self {
                    id,
                    nom: nom.into(),
                    recette: ami(id)?,
                    icones: if id == NONO { vec!["screencast"] } else { Vec::new() },
                    niveau,
                    entendue: f64::NEG_INFINITY,
                    arrivee: f64::NEG_INFINITY,
                    depart: None,
                })
            })
            .collect()
    }

    /// De 0, elle parle, à 1, au repos.
    pub(super) fn repos(&self, t: f64) -> f32 {
        if self.niveau > 0. { 0. } else { lisse((t - self.entendue - SILENCE) / REPOS) }
    }

    /// De 0, absente, à 1, en place.
    pub(super) fn presence(&self, t: f64) -> f32 {
        let partie = self.depart.map_or(0., |d| lisse((t - d) / DEPART));
        lisse((t - self.arrivee) / ARRIVEE) * (1. - partie)
    }

    pub(super) fn partie(&self, t: f64) -> bool {
        self.depart.is_some_and(|d| t - d >= DEPART)
    }

    /// Faux : la redessiner donnerait la même image.
    pub(super) fn bouge(&self, t: f64) -> bool {
        self.niveau > 0.
            || t - self.entendue < SILENCE + REPOS
            || t - self.arrivee < ARRIVEE
            || self.depart.is_some()
    }

    /// Largeur à la taille normale, du bord de la tête à la fin de l'étiquette.
    fn largeur(&self, cx: &App) -> f32 {
        let texte = WindowTextSystem::new(cx.text_system().clone());
        let suite = TextRun {
            len: self.nom.len(),
            font: gpui_kit::Font { weight: FontWeight::SEMIBOLD, ..font(ressources::TEXTE) },
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let nom = texte.shape_line(self.nom.clone(), px(TEXTE), &[suite], None).width();
        let icones = self.icones.len() as f32 * (ICONE + ECART_ICONE);
        TETE + 4. * ECART + f32::from(nom).ceil() + icones
    }
}

/// Dessine les lignes à l'instant `t`. `unite` : ce que vaut un pixel de la planche.
pub(crate) fn dessiner(
    lignes: &[Ligne],
    t: f64,
    r: &Reglages,
    unite: f32,
    vue: EntityId,
    window: &Window,
    cx: &mut App,
) -> Div {
    let dessinees: Vec<_> = lignes.iter().map(|l| ligne(l, t, r, unite, vue, window, cx)).collect();
    let liste = div().flex().flex_none();
    if r.noms {
        liste.flex_col().when(r.a_droite(), |d| d.items_end()).children(dessinees)
    } else {
        liste.gap(px(ECART_TETES * unite)).children(dessinees)
    }
}

fn ligne(
    l: &Ligne,
    t: f64,
    r: &Reglages,
    u: f32,
    vue: EntityId,
    window: &Window,
    cx: &mut App,
) -> Div {
    let reduit = cx.reduce_motion();
    let (repos, discretion) = (l.repos(t), (r.discretion / 100.).clamp(0., 1.));
    let presence = if reduit { 1. } else { l.presence(t) };
    let force = l.niveau.clamp(0., 1.);
    let (saut, hausse) = if reduit { (0., 0.) } else { (0.07 * force, 2. * force) };
    let boite = TETE * u;
    let cote = boite * (1. + saut);
    // Prête pour la plus grosse tête : la réduire reste net.
    let pixels = (boite * 1.07 * window.scale_factor()).ceil() as u32;
    let image = salon::tete(l.recette, l.niveau, pixels, vue, cx);
    let opacite = 1. - (1. - discretion) * repos;
    let jaune: Rgba = rgb(JAUNE);
    let cadre = || div().absolute().size_full().rounded_full();
    let tete = div()
        .absolute()
        .left(px((boite - cote) / 2.))
        .top(px((boite - cote) / 2. - hausse * u * (1. + saut)))
        .size(px(cote))
        .when(repos < 1., |d| {
            let trait_ = Hsla::from(jaune).opacity(1. - repos);
            d.child(onde(px(cote), force * 7., 1. + (t * 3.) as f32, 5., trait_))
        })
        .when(repos > 0., |d| {
            let bord = px(1.5);
            let couleur = Hsla::from(rgba(CONTOUR)).opacity(opacite * repos);
            d.child(
                div()
                    .absolute()
                    .left(-bord)
                    .top(-bord)
                    .size(px(cote) + bord * 2.)
                    .rounded_full()
                    .border(bord)
                    .border_color(couleur),
            )
        })
        .child(match image {
            Some((image, numero)) => cadre().opacity(opacite).child(
                canvas(
                    |_, _, _| (),
                    move |boite, (), window, _| {
                        let coins = gpui_kit::Corners::all(boite.size.width / 2.);
                        // Un échec ne laisse qu'un vide.
                        let _ = window.paint_image(boite, boite, coins, image, numero, false);
                    },
                )
                .size_full(),
            ),
            None => cadre().bg(rgba(FOND)),
        });
    let clair = Rgba { a: (discretion + 0.15).min(1.), ..rgb(CLAIR) };
    let encre = melange(rgb(ENCRE), clair, repos);
    let etiquette = r.noms.then(|| {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(ECART_ICONE * u))
            .mx(px(ECART * u))
            .px(px(ECART * u))
            .h(px(ETIQUETTE * u))
            .rounded(px(8. * u))
            .bg(melange(jaune, rgba(FOND), repos))
            .text_color(encre)
            .child(l.nom.clone())
            .children(l.icones.iter().map(|nom| {
                let taille = px(ICONE * u);
                icone_pleine(nom, encre.opacity(0.85)).size(taille)
            }))
    });
    // Elle vient du bord de l'écran, et y retourne.
    let glisse = px(GLISSE * u * (1. - presence));
    // Les autres remontent pendant qu'elle s'efface.
    let hauteur = if l.depart.is_some() { presence } else { 1. };
    div()
        .relative()
        .flex()
        .flex_none()
        .items_center()
        .when(r.noms && r.a_droite(), |d| d.flex_row_reverse())
        .map(|d| if r.a_droite() { d.left(glisse) } else { d.left(-glisse) })
        .when(r.noms, |d| d.h(px(LIGNE * u * hauteur)))
        .when(!r.noms, |d| d.h(px(LIGNE * u)))
        .opacity(presence)
        .whitespace_nowrap()
        .font_family(ressources::TEXTE)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(TEXTE * u))
        .line_height(px(TEXTE * u))
        .child(div().relative().flex_none().size(px(boite)).child(tete))
        .children(etiquette)
}

/// Ceux de mon salon vocal, dans son ordre.
pub(super) fn presents(etat: &Etat) -> Vec<Ligne> {
    let presents = etat.vocal.into_iter().flat_map(|salon| etat.presents_dans(salon));
    presents.filter_map(|p| Ligne::de(etat, p)).collect()
}

/// La vue de la fenêtre.
pub(crate) struct Liste {
    debut: Instant,
    /// L'instant dessiné.
    t: f64,
    reglages: Reglages,
    lignes: Vec<Ligne>,
    /// La largeur de chaque ligne, à la taille normale.
    largeurs: Vec<f32>,
    /// Une image de plus après le dernier mouvement : celle du repos.
    bougeait: bool,
    /// Combien de fois elle a été dessinée.
    #[cfg(test)]
    pub dessins: usize,
}

impl Liste {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            debut: cx.background_executor().now(),
            t: 0.,
            reglages: Reglages::default(),
            lignes: Vec::new(),
            largeurs: Vec::new(),
            bougeait: false,
            #[cfg(test)]
            dessins: 0,
        }
    }

    /// Reprend les présents et leurs voix. Ne redessine que si l'image change.
    pub fn suivre(&mut self, voulues: Vec<Ligne>, reglages: Reglages, cx: &mut Context<Self>) {
        let maintenant = cx.background_executor().now();
        let t = maintenant.saturating_duration_since(self.debut).as_secs_f64();
        let avant = std::mem::take(&mut self.lignes);
        // La liste s'ouvre avec ceux qui sont déjà là, sans les faire arriver un par un.
        let premiere = avant.is_empty() && !reglages.parlants;
        let mut lignes: Vec<Ligne> = Vec::with_capacity(voulues.len());
        for mut voulue in voulues {
            let ancienne = avant.iter().find(|l| l.id == voulue.id);
            if let Some(l) = ancienne {
                (voulue.entendue, voulue.arrivee) = (l.entendue, l.arrivee);
                voulue.depart = l.depart.filter(|_| reglages.parlants);
            } else if !premiere {
                voulue.arrivee = t;
            }
            if voulue.niveau > 0. {
                voulue.entendue = t;
            }
            if reglages.parlants {
                let silencieuse = t - voulue.entendue >= SILENCE + REPOS;
                match (silencieuse, voulue.depart) {
                    (true, None) if ancienne.is_some() => voulue.depart = Some(t),
                    (true, None) => continue,
                    (false, Some(_)) => (voulue.depart, voulue.arrivee) = (None, t),
                    _ => {}
                }
            }
            lignes.push(voulue);
        }
        // Ceux qui sont partis s'effacent à leur place.
        for (rang, l) in avant.iter().enumerate() {
            if lignes.iter().all(|n| n.id != l.id) {
                let depart = l.depart.or(Some(t));
                lignes.insert(rang.min(lignes.len()), Ligne { depart, niveau: 0., ..l.clone() });
            }
        }
        lignes.retain(|l| !l.partie(t) && !(l.depart.is_some() && cx.reduce_motion()));
        let bouge = lignes.iter().any(|l| l.bouge(t));
        let change = reglages != self.reglages || lignes != avant;
        if change {
            let connue = |l: &Ligne| {
                let rang = avant.iter().position(|a| a.nom == l.nom && a.icones == l.icones)?;
                self.largeurs.get(rang).copied()
            };
            self.largeurs =
                lignes.iter().map(|l| connue(l).unwrap_or_else(|| l.largeur(cx))).collect();
        }
        if change || bouge || self.bougeait {
            self.t = t;
            cx.notify();
        }
        (self.lignes, self.reglages, self.bougeait) = (lignes, reglages, bouge);
    }

    pub fn vider(&mut self) {
        self.lignes.clear();
        self.largeurs.clear();
    }

    /// La taille de la fenêtre en pixels de maquette, marges comprises. Rien s'il n'y a personne.
    pub fn taille(&self) -> Option<(f32, f32)> {
        let nombre = self.lignes.len() as f32;
        if nombre == 0. {
            return None;
        }
        let (largeur, hauteur) = if self.reglages.noms {
            (self.largeurs.iter().copied().fold(0., f32::max), LIGNE * nombre)
        } else {
            (TETE * nombre + ECART_TETES * (nombre - 1.), LIGNE)
        };
        let u = unite(&self.reglages);
        Some(((largeur + 2. * MARGE) * u, (hauteur + 2. * MARGE) * u))
    }

    #[cfg(test)]
    pub fn lignes(&self) -> &[Ligne] {
        &self.lignes
    }
}

impl Render for Liste {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        {
            self.dessins += 1;
        }
        let (r, u) = (self.reglages, unite(&self.reglages));
        let vue = cx.entity_id();
        div()
            .size_full()
            .overflow_hidden()
            .p(px(MARGE * u))
            .flex()
            .map(|d| if r.a_droite() { d.justify_end() } else { d.justify_start() })
            .map(|d| match r.rangee() {
                0 => d.items_start(),
                1 => d.items_center(),
                _ => d.items_end(),
            })
            .child(dessiner(&self.lignes, self.t, &r, u, vue, window, cx))
    }
}
