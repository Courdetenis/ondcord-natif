//! Page « En jeu » : où et comment s'affiche la surcouche (maquette 66).

use std::sync::{Arc, LazyLock};

use gpui_kit::{
    AnyElement, Context, Div, FontWeight, Image, ImageFormat, ImageSource, Pixels, Window,
    base::Button, div, img, prelude::*, px, rgba,
};

use super::{
    Reglages,
    communs::{explication, ligne},
    pages::{avis, page},
};
use crate::{
    bureau::{CACHER, lisible},
    composants::*,
    jetons::e,
    preferences::{modifier, surcouche},
    surcouche::{self, Ligne},
    theme::couleurs,
};

/// L'aperçu de la maquette, en pixels. Son image ne dépend pas de la taille du texte.
const APERCU: (f32, f32) = (560., 315.);
const PLACE: (f32, f32) = (96., 72.);
/// Entre le bord de l'aperçu et une place.
const BORD: f32 = 10.;
/// La taille de la surcouche dans l'aperçu.
const REDUITE: f32 = 0.46;

const NOMS: [&str; 6] = [
    "En haut à gauche",
    "En haut à droite",
    "Au milieu à gauche",
    "Au milieu à droite",
    "En bas à gauche",
    "En bas à droite",
];

fn course() -> ImageSource {
    static IMAGE: LazyLock<Arc<Image>> = LazyLock::new(|| {
        let octets = include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/reglages/course.jpg"
        ));
        Arc::new(Image::from_bytes(ImageFormat::Jpeg, octets.to_vec()))
    });
    ImageSource::Image(IMAGE.clone())
}

impl Reglages {
    /// Change la surcouche. La page et le jeu le montrent tout de suite.
    pub(super) fn regler_surcouche(
        &mut self,
        changer: impl FnOnce(&mut surcouche::Reglages),
        cx: &mut Context<Self>,
    ) {
        modifier(cx, |p| changer(&mut p.surcouche));
        self.etat.update(cx, |etat, cx| {
            etat.accorder_touches(cx);
            cx.notify();
        });
        cx.notify();
    }

    pub(super) fn en_jeu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let titre = page("En jeu").max_w(e(240.));
        if !self.surcouche_possible {
            return titre
                .child(explication(
                    "Ton bureau ne laisse aucune application s'afficher par-dessus un jeu. Il n'y a \
                     rien à régler ici.",
                    cx,
                ))
                .into_any_element();
        }
        let r = surcouche(cx);
        let vue = cx.entity();
        let activer = Interrupteur::new("surcouche", "Voir qui parle par-dessus le jeu", r.active)
            .on_change(move |v, _, cx| {
                vue.update(cx, |p, cx| p.regler_surcouche(|r| r.active = v, cx));
            });
        let vue = cx.entity();
        let noms = Interrupteur::new("surcouche-noms", "Afficher les noms", r.noms).on_change(
            move |v, _, cx| vue.update(cx, |p, cx| p.regler_surcouche(|r| r.noms = v, cx)),
        );
        let ecoute = self.enregistre.as_ref().is_some_and(|(rang, _)| *rang == CACHER);
        let touche = match &self.raccourcis[CACHER] {
            _ if ecoute => "Appuie sur les touches…".into(),
            Some(touches) => lisible(touches),
            None => "Choisir une touche".into(),
        };
        let touche = Bouton::new("surcouche-touche", touche)
            .icone_fine("keyboard")
            .on_click(cx.listener(|p, _, _, cx| p.enregistrer(CACHER, cx)));
        let c = couleurs(cx);
        titre
            .child(
                ligne(
                    "Voir qui parle par-dessus le jeu",
                    "S'affiche toute seule quand tu joues en vocal",
                    activer,
                    cx,
                )
                .mt(-e(3.)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap(e(12.))
                    .mt(e(4.))
                    .child(self.apercu_en_jeu(&r, window, cx))
                    .child(self.choix_en_jeu(&r, cx)),
            )
            .child(div().h(px(1.)).bg(c.filet).mt(e(5.5)).mb(e(2.)))
            .child(ligne("Afficher les noms", "Sinon, juste les bonshommes", noms, cx))
            .child(ligne("Touche pour la cacher", "Marche sans quitter le jeu", touche, cx))
            .children(avis(&self.conflit.clone().map(Err), cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(e(2.5))
                    .mt(e(3.5))
                    .child(icone("info", c.secondaire).size(e(4.5)))
                    .child(explication(
                        "Rien ne s'affiche ? Dans les réglages du jeu, choisis « plein écran \
                         fenêtré » ou « sans bordure ».",
                        cx,
                    )),
            )
            .into_any_element()
    }

    /// Les six places sur l'image d'un jeu ; celle choisie montre la surcouche.
    fn apercu_en_jeu(
        &self,
        r: &surcouche::Reglages,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = couleurs(cx);
        let (largeur, hauteur) = APERCU;
        let places = (0..NOMS.len()).map(|place| {
            let choisie = place == r.place;
            let coin = surcouche::Reglages { place, ..*r };
            let haut = match coin.rangee() {
                0 => BORD,
                1 => (hauteur - PLACE.1) / 2.,
                _ => hauteur - PLACE.1 - BORD,
            };
            let gauche = if coin.a_droite() { largeur - PLACE.0 - BORD } else { BORD };
            // Le cadre de la place choisie déborde.
            let plus = if choisie { 2. } else { 0. };
            let liste = choisie.then(|| {
                let (lignes, unite) = (Ligne::exemples(r), surcouche::unite(r) * REDUITE);
                let vue = cx.entity_id();
                surcouche::dessiner(&lignes, 0.4, r, unite, vue, window, cx)
            });
            let vue = cx.entity();
            Button::new(("place", place))
                .accessibility_label(NOMS[place])
                .absolute()
                .left(px(gauche - plus))
                .top(px(haut - plus))
                .w(px(PLACE.0 + 2. * plus))
                .h(px(PLACE.1 + 2. * plus))
                .px(px(8.))
                .flex()
                .items_center()
                .map(|b| if coin.a_droite() { b.justify_end() } else { b.justify_start() })
                .rounded(px(10.))
                .cursor_pointer()
                .map(|b| match choisie {
                    true => b.bg(rgba(0x140a1566)).border(px(2.)).border_color(c.accent),
                    false => b
                        .bg(rgba(0x140a1559))
                        .border(px(1.5))
                        .border_color(rgba(0xffffff8c))
                        .hover(|s| s.bg(rgba(0x140a1580))),
                })
                .focus_visible(|s| s.shadow(c.focus()))
                .on_click(move |_, _, cx| {
                    vue.update(cx, |p, cx| p.regler_surcouche(|r| r.place = place, cx));
                })
                .children(liste)
        });
        let places: Vec<_> = places.collect();
        let coins: Pixels = px(14.);
        div()
            .flex_none()
            .child(
                div()
                    .relative()
                    .w(px(largeur))
                    .h(px(hauteur))
                    .rounded(coins)
                    .overflow_hidden()
                    .child(img(course()).absolute().size_full().rounded(coins))
                    .children(places),
            )
            .child(
                explication("Clique sur l'emplacement qui gêne le moins dans tes jeux", cx)
                    .mt(e(2.)),
            )
    }

    fn choix_en_jeu(&self, r: &surcouche::Reglages, cx: &mut Context<Self>) -> Div {
        let nom = |texte: &'static str| div().font_weight(FontWeight::SEMIBOLD).child(texte);
        let vue = cx.entity();
        let qui = Segmente::new(
            "surcouche-qui",
            ["Tout le vocal", "Ceux qui parlent"],
            usize::from(r.parlants),
        )
        .on_change(move |i, _, cx| {
            vue.update(cx, |p, cx| p.regler_surcouche(|r| r.parlants = i == 1, cx));
        });
        let vue = cx.entity();
        let tailles = ["Petite", "Normale", "Grande"];
        let taille = Segmente::new("surcouche-taille", tailles, r.taille.min(2)).on_change(
            move |i, _, cx| vue.update(cx, |p, cx| p.regler_surcouche(|r| r.taille = i, cx)),
        );
        div()
            .flex_1()
            .min_w(px(260.))
            .child(nom("Qui s'affiche").mb(e(2.)))
            .child(qui)
            .child(nom("Taille").mt(e(5.)).mb(e(2.)))
            .child(taille)
            .child(nom("Ceux qui se taisent").mt(e(5.)).mb(e(1.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(e(4.))
                    .h(e(10.))
                    .child(Curseur::new(&self.discretion, "Ceux qui se taisent"))
                    .child(
                        div()
                            .flex_none()
                            .w(e(11.))
                            .text_right()
                            .text_color(couleurs(cx).secondaire)
                            .child(format!("{} %", r.discretion.round())),
                    ),
            )
            .child(explication("Plus c'est bas, plus ils s'effacent", cx))
    }
}
