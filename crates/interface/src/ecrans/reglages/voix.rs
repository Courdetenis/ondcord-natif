//! Voix et son (maquette 07).

use gpui_kit::{AnyElement, Context, Hsla, bounds, canvas, div, fill, point, prelude::*, size};

use super::{
    Reglages,
    communs::{explication, libelle, titre_page, titre_section, volume},
    exemple,
};
use crate::{
    bureau::{PARLER, lisible},
    composants::*,
    jetons::{self, e},
    theme::{CouleurPad, couleurs},
};

/// Barres de 3 px tous les 5 px, comme la maquette. Dessine celles qui tiennent.
fn courbe(barre: impl Fn(usize) -> (f32, Hsla) + 'static) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |boite, _, window, _| {
            let (pas, large) = (e(1.25), e(0.75));
            let tiennent = (f32::from(boite.size.width + e(0.5)) / f32::from(pas)) as usize;
            for i in 0..tiennent.min(exemple::BARRES) {
                let (part, couleur) = barre(i);
                let haut = (boite.size.height * part).max(e(0.5));
                let origine = point(
                    boite.origin.x + pas * i as f32,
                    boite.origin.y + (boite.size.height - haut) / 2.,
                );
                let barre = bounds(origine, size(large, haut));
                window.paint_quad(fill(barre, couleur).corner_radii(large / 2.));
            }
        },
    )
    .flex_1()
    .min_w_0()
    .h(e(26.))
}

impl Reglages {
    fn anti_echo(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let (voix, retour) = (c.anneau, CouleurPad::Ciel.couleur());
        let silence = if c.clair { c.b4 } else { c.blanc.opacity(0.22) };
        let actif = self.test;
        let mesures: Option<Vec<_>> = self.reel.then(|| self.mesures.iter().copied().collect());
        let entendues = mesures.clone();
        let vue = cx.entity();
        let bouton = if actif {
            Bouton::new("test", "Arrêter le test").icone("stop")
        } else {
            Bouton::new("test", "Tester le micro").icone("play").principal()
        };
        let rangee = |nom: &'static str, detail: &'static str, courbe: AnyElement| {
            div()
                .flex()
                .items_center()
                .gap(e(7.))
                .child(
                    div()
                        .flex_none()
                        .w(e(35.))
                        .child(div().font_weight(gpui_kit::FontWeight::SEMIBOLD).child(nom))
                        .child(explication(detail, cx)),
                )
                .child(courbe)
        };
        let legende = |couleur: Hsla, texte: &'static str| {
            div()
                .flex()
                .items_center()
                .gap(e(2.))
                .child(div().size(e(2.5)).rounded(e(0.75)).bg(couleur))
                .child(texte)
        };
        div()
            .mt(e(6.))
            .px(e(7.))
            .pt(e(6.))
            .pb(e(5.))
            .rounded(jetons::RAYON_CONTROLE)
            .bg(c.b0)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(e(4.))
                    .mb(e(3.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().titre(jetons::TITRE_18).child("Anti-écho"))
                            .child(div().text_color(c.secondaire).child(match &self.refus_essai {
                                _ if actif => {
                                    "Ce que ton micro capte, et ce que tes amis entendent".into()
                                }
                                Some(raison) => raison.clone(),
                                None => {
                                    "Lance le test et parle pour comparer les deux courbes".into()
                                }
                            })),
                    )
                    .child(div().debug_selector(|| "essai-micro".into()).child(bouton.on_click(
                        move |_, _, cx| {
                            vue.update(cx, |v, cx| {
                                v.test = !actif;
                                v.refus_essai = None;
                                v.mesures.clear();
                                cx.notify();
                            });
                        },
                    ))),
            )
            .child(rangee(
                "Ton micro",
                "Ta voix et tes enceintes",
                courbe(move |i| match &mesures {
                    Some(m) => m
                        .get(i)
                        .filter(|_| actif)
                        .map_or((0., silence), |n| (n.capte, if n.parle { voix } else { retour })),
                    None => match exemple::micro(i) {
                        _ if !actif => (0., silence),
                        (h, true) => (h, retour),
                        (h, false) => (h, voix),
                    },
                })
                .into_any_element(),
            ))
            .child(div().h(e(4.)))
            .child(rangee(
                "Tes amis",
                "Ta voix seule",
                courbe(move |i| match &entendues {
                    Some(m) => m
                        .get(i)
                        .filter(|n| actif && n.parle)
                        .map_or((0., silence), |n| (n.envoye, voix)),
                    None => match exemple::amis(i) {
                        (h, true) if actif => (h, voix),
                        _ => (0., silence),
                    },
                })
                .into_any_element(),
            ))
            .child(
                div()
                    .flex()
                    .gap(e(5.))
                    .mt(e(4.))
                    .ml(e(42.))
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.secondaire)
                    .child(legende(voix, "Ta voix"))
                    .child(legende(retour, "Retour des enceintes")),
            )
    }

    pub(super) fn voix_et_son(&self, cx: &Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let aide_bruit = [
            "Ta voix part telle quelle, bruits compris",
            "Douce retire le ventilateur et garde le grain de la voix",
            "Forte retire aussi le clavier, la voix change un peu",
        ][self.bruit];
        let micro = div()
            .flex_1()
            .min_w(e(90.))
            .child(titre_section("Micro").mb(e(3.)))
            .child(self.micro.clone())
            .child(div().mt(e(2.)).child(volume("Niveau d'entrée", &self.volumes[0], cx)))
            .child(libelle("Réduction de bruit").mt(e(3.)))
            .child(self.segmente(
                "bruit",
                ["Aucune", "Douce", "Forte"],
                |v| &mut v.bruit,
                self.bruit,
                cx,
            ))
            .child(explication(aide_bruit, cx).mt(e(2.)))
            .child(libelle("Ton micro s'ouvre").mt(e(6.)))
            .child(self.segmente(
                "ouverture",
                ["Quand tu parles", "Avec une touche"],
                |v| &mut v.ouverture,
                self.ouverture,
                cx,
            ))
            .when(self.ouverture == 1, |d| {
                let refus = self.etat.read(cx).touches.refus.is_some();
                let texte = match &self.raccourcis[PARLER] {
                    _ if !self.reel => "La touche se choisit dans Raccourcis".into(),
                    _ if refus => {
                        "Ton bureau refuse la touche : ton micro s'ouvre quand tu parles".into()
                    }
                    Some(touche) => {
                        format!("Maintiens {}. Elle se change dans Raccourcis", lisible(touche))
                    }
                    None => "Choisis d'abord ta touche dans Raccourcis : en attendant, ton micro \
                             s'ouvre quand tu parles"
                        .into(),
                };
                d.child(explication(texte, cx).mt(e(2.)))
            });
        let ecoute = div()
            .flex_1()
            .min_w(e(90.))
            .child(titre_section("Ce que tu entends"))
            .child(volume("Voix des amis", &self.volumes[1], cx))
            .child(volume("Soundboard", &self.volumes[2], cx))
            .child(volume("Partages d'écran", &self.volumes[3], cx))
            .child(div().h_px().bg(c.filet).mt(e(3.)).mb(e(2.)))
            .child(self.bascule(
                "Gain automatique",
                "Garde ta voix au même niveau",
                |v| &mut v.gain_auto,
                self.gain_auto,
                cx,
            ))
            .child(libelle("Sortie").mt(e(4.)))
            .child(self.sortie.clone());
        div()
            .flex()
            .flex_col()
            .child(div().flex().items_center().child(titre_page("Voix et son")).child(
                div().w(e(80.)).child(self.segmente(
                    "ecoute",
                    ["Casque", "Enceintes"],
                    |v| &mut v.enceintes,
                    self.enceintes,
                    cx,
                )),
            ))
            .child(self.anti_echo(cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_x(e(16.))
                    .gap_y(e(8.))
                    .mt(e(7.))
                    .child(micro)
                    .child(ecoute),
            )
            .into_any_element()
    }
}
