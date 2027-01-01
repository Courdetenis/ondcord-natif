//! « Manette, nom du jeu, durée » : la même ligne partout (maquette 64).

use std::time::{Duration, Instant};

use gpui_kit::{App, ElementId, FontWeight, SharedString, Task, Window, div, prelude::*, px};

use super::{Typo as _, a_l_echelle, icone, icone_pleine, mouvement};
use crate::{
    dates,
    jetons::{self, e},
    jeu::EnCours,
    theme::{CouleurPad, couleurs},
};

const ICONE: gpui_kit::Pixels = px(15.);

/// Seul un nom trop long se coupe ; la durée reste entière.
#[derive(IntoElement)]
pub(crate) struct LigneJeu(pub EnCours);

impl RenderOnce for LigneJeu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let EnCours { nom, depuis } = self.0;
        let duree = depuis.map(|depuis| {
            chaque_minute(depuis, window, cx);
            div().flex_none().ml(px(2.)).text_color(c.discret).child(dates::ecoule(depuis))
        });
        div()
            .flex()
            .items_center()
            .min_w_0()
            .gap(px(5.))
            .taille(jetons::TEXTE_SECONDAIRE)
            .text_color(c.texte)
            .child(icone_pleine("game-controller", c.secondaire).size(ICONE))
            .child(div().min_w_0().truncate().child(nom))
            .children(duree)
    }
}

/// Redessine la vue quand la durée affichée change. Hors de l'écran, la minuterie disparaît avec la
/// ligne.
pub(crate) fn chaque_minute(depuis: i64, window: &mut Window, cx: &mut App) {
    let minuterie = window.use_keyed_state("minute", cx, |_, _| (0_i64, None::<Task<()>>));
    let ecoule = (dates::maintenant() - depuis).max(0);
    let prochaine = depuis + (ecoule / 60_000 + 1) * 60_000;
    minuterie.update(cx, |minuterie, cx| {
        if minuterie.0 == prochaine {
            return;
        }
        let attente = Duration::from_millis((prochaine - dates::maintenant()).max(0) as u64 + 20);
        let tache = cx.spawn(async move |minuterie, cx| {
            cx.background_executor().timer(attente).await;
            // Reposée au prochain dessin, même si l'horloge a reculé entre-temps.
            let _ = minuterie.update(cx, |minuterie, cx| {
                minuterie.0 = 0;
                cx.notify();
            });
        });
        *minuterie = (prochaine, Some(tache));
    });
}

/// Ce que quelqu'un fait, sous son nom.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Activite {
    /// Avec, à sa droite, une icône et ce qu'il fait en vocal.
    Jeu(EnCours, Option<(&'static str, SharedString)>),
    Texte(SharedString),
}

impl Activite {
    /// La durée et le vocal changent sans mouvement.
    fn meme(&self, autre: &Self) -> bool {
        match (self, autre) {
            (Self::Jeu(a, _), Self::Jeu(b, _)) => a.nom == b.nom,
            (Self::Texte(a), Self::Texte(b)) => a == b,
            _ => false,
        }
    }

    pub fn en_texte(&self) -> SharedString {
        match self {
            Self::Jeu(jeu, None) => format!("Joue à {}", jeu.en_texte()).into(),
            Self::Jeu(jeu, Some((_, vocal))) => {
                format!("Joue à {}, {vocal}", jeu.en_texte()).into()
            }
            Self::Texte(texte) => texte.clone(),
        }
    }
}

struct Passage {
    courante: Option<Activite>,
    avant: Option<Activite>,
    fois: u64,
    debut: Instant,
}

/// La ligne sous un nom, avec le passage d'une activité à l'autre. Sa hauteur est celle d'un texte
/// secondaire, qu'il y ait un jeu ou non.
#[derive(IntoElement)]
pub(crate) struct LigneActivite {
    id: ElementId,
    activite: Option<Activite>,
}

impl LigneActivite {
    pub fn new(id: impl Into<ElementId>, activite: Option<Activite>) -> Self {
        Self { id: id.into(), activite }
    }
}

fn contenu(activite: Activite, cx: &App) -> gpui_kit::Div {
    let c = couleurs(cx);
    let ligne = div().w_full().min_w_0().taille(jetons::TEXTE_SECONDAIRE).text_color(c.secondaire);
    match activite {
        Activite::Texte(texte) => ligne.truncate().child(texte),
        Activite::Jeu(jeu, vocal) => {
            ligne.flex().gap(e(4.)).child(LigneJeu(jeu)).children(vocal.map(|(image, texte)| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(5.))
                    .child(icone(image, c.secondaire).size(ICONE))
                    .child(texte)
            }))
        }
    }
}

impl RenderOnce for LigneActivite {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let maintenant = cx.background_executor().now();
        let activite = self.activite;
        let passage = window.use_keyed_state((self.id, "activite"), cx, |_, _| Passage {
            courante: activite.clone(),
            avant: None,
            fois: 0,
            debut: maintenant,
        });
        let (avant, fois, debut) = passage.update(cx, |p, _| {
            let meme = match (&p.courante, &activite) {
                (Some(a), Some(b)) => a.meme(b),
                (None, None) => true,
                _ => false,
            };
            let ancienne = std::mem::replace(&mut p.courante, activite.clone());
            if !meme {
                (p.avant, p.debut) = (ancienne, maintenant);
                p.fois += 1;
            }
            (p.avant.clone(), p.fois, p.debut)
        });
        let hauteur = a_l_echelle(jetons::TEXTE_SECONDAIRE.1);
        let cadre = div().relative().w_full();
        // Un jeu qui s'arrête repart d'où il est venu, plus vite.
        let arret = matches!(avant, Some(Activite::Jeu(..)))
            && !matches!(activite, Some(Activite::Jeu(..)));
        let duree = if arret { mouvement::FERMETURE } else { mouvement::ARRIVEE };
        let bouge =
            fois > 0 && !cx.reduce_motion() && maintenant.saturating_duration_since(debut) < duree;
        if !bouge {
            let posee = activite.map(|a| contenu(a, cx));
            return cadre
                .when(posee.is_some(), |d| d.h(hauteur))
                .children(posee)
                .into_any_element();
        }
        let (seule, apparait) = (avant.is_none() || activite.is_none(), activite.is_some());
        let ecart = if arret { -6. } else { 6. };
        let cadre = cadre
            .h(hauteur)
            .children(avant.map(|a| {
                let ligne = contenu(a, cx).absolute().top_0().left_0();
                mouvement::passage(ligne, ("part", fois), duree, move |t| (1. - t, -ecart * t))
            }))
            .children(activite.map(|a| {
                let ligne = contenu(a, cx).absolute().top_0().left_0();
                mouvement::passage(ligne, ("arrive", fois), duree, move |t| (t, ecart * (1. - t)))
            }));
        if !seule {
            return cadre.into_any_element();
        }
        // Rien avant ou rien après : le nom glisse vers sa place au lieu d'y sauter.
        mouvement::hauteur(cadre, ("hauteur", fois), duree, hauteur, apparait).into_any_element()
    }
}

/// Une couleur des pads, toujours la même pour un même nom.
fn couleur(nom: &str) -> CouleurPad {
    use CouleurPad::*;
    // FNV-1a. La graine donne aux jeux des maquettes leurs couleurs.
    let brouille =
        nom.bytes().fold(2493_u32, |h, octet| (h ^ u32::from(octet)).wrapping_mul(0x0100_0193));
    [Ciel, Soleil, Rose, Menthe, Saumon, Lavande][(brouille >> 16) as usize % 6]
}

/// L'icône d'un jeu : 44 px au profil, 40 px dans les réglages.
pub(crate) fn pastille_jeu(nom: &str, taille: gpui_kit::Pixels, cx: &App) -> gpui_kit::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(taille)
        .rounded(taille / 4.)
        .bg(couleur(nom).couleur())
        .child(icone_pleine("game-controller", couleurs(cx).sur_pad).size(taille * 0.56))
}

/// Le bloc du jeu sur la carte de profil.
pub(crate) fn bloc_jeu(jeu: EnCours, window: &mut Window, cx: &mut App) -> gpui_kit::Div {
    let c = couleurs(cx);
    let detail = match jeu.depuis {
        Some(depuis) => {
            chaque_minute(depuis, window, cx);
            format!("Joue depuis {}", dates::duree(depuis))
        }
        None => "Joue en ce moment".into(),
    };
    div()
        .flex()
        .items_center()
        .gap(e(3.))
        .p(e(2.5))
        .rounded(jetons::RAYON_CONTROLE)
        .bg(c.b3)
        .child(pastille_jeu(&jeu.nom, e(11.), cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().font_weight(FontWeight::SEMIBOLD).truncate().child(jeu.nom))
                .child(
                    div()
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .text_color(c.secondaire)
                        .truncate()
                        .child(detail),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn couleurs_des_maquettes() {
        use CouleurPad::*;
        for (nom, voulue) in [
            ("Turbo Colline", Saumon),
            ("Donjon et Fromage, le retour", Lavande),
            ("Petite Ferme", Menthe),
            ("Mots fléchés du dimanche", Ciel),
        ] {
            assert_eq!(couleur(nom), voulue, "{nom}");
        }
    }
}
