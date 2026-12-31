//! Choix de la pièce d'un salon vocal (maquette 53). La pièce change pour tout le monde ; les
//! réglages d'affichage restent chez moi.

use gpui_kit::{
    Context, Entity, FontWeight, SharedString, Subscription, Window, base::Button, div, prelude::*,
    px, size,
};
use protocole::{Decor, GenreSalon, IdSalon, ModificationSalon};

use crate::{
    branchement::attendre,
    composants::*,
    etat::Etat,
    jetons::{self, e},
    preferences::{Preferences, modifier, preferences},
    theme::couleurs,
};

/// Nom et description de chaque pièce.
pub(crate) fn decrire(decor: Decor) -> (&'static str, &'static str) {
    match decor {
        Decor::Salon => ("Le salon", "Lampe à lave, borne et poisson rouge"),
        Decor::Campement => ("Le campement", "Feu, lucioles et étoiles filantes"),
        Decor::Toit => ("Le toit", "Néons, train aérien et pétales"),
        Decor::Station => ("La station", "Apesanteur et planètes"),
        Decor::Lagon => ("Le lagon", "Méduses, poissons et trésor"),
    }
}

pub struct ChoixPiece {
    etat: Entity<Etat>,
    salon: IdSalon,
    modale: Entity<EtatModale>,
    decor: Decor,
    erreur: Option<SharedString>,
    occupe: bool,
    _fermeture: Subscription,
}

impl ChoixPiece {
    pub fn new(
        etat: Entity<Etat>,
        salon: IdSalon,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let decor = match etat.read(cx).salon(salon).map(|s| s.genre) {
            Some(GenreSalon::Vocal { decor }) => decor,
            _ => Decor::Salon,
        };
        let modale = cx.new(|cx| EtatModale::new(cx));
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        let _fermeture = cx.observe(&modale, |vue: &mut Self, modale, cx| {
            if !modale.read(cx).est_ouverte() {
                vue.etat.update(cx, |etat, cx| etat.fermer(cx));
            }
        });
        Self { etat, salon, modale, decor, erreur: None, occupe: false, _fermeture }
    }

    fn valider(&mut self, cx: &mut Context<Self>) {
        let (salon, decor) = (self.salon, self.decor);
        let Some(client) = self.etat.read(cx).client.clone() else {
            return self.etat.update(cx, |etat, cx| {
                if let Some(s) = etat.salons.iter_mut().find(|s| s.id == salon) {
                    s.genre = GenreSalon::Vocal { decor };
                }
                etat.fermer(cx);
            });
        };
        if std::mem::replace(&mut self.occupe, true) {
            return;
        }
        self.erreur = None;
        let demande = ModificationSalon { decor: Some(decor), ..Default::default() };
        attendre(client.modifier_salon(salon, demande), cx, |vue, reponse, cx| match reponse {
            Ok(()) => vue.etat.update(cx, |etat, cx| etat.fermer(cx)),
            Err(erreur) => (vue.occupe, vue.erreur) = (false, Some(erreur)),
        });
    }

    fn carte(&self, decor: Decor, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let choisi = self.decor == decor;
        let (nom, detail) = decrire(decor);
        let halo = c.halo(c.b2, c.accent);
        let rayon = e(3.5);
        Button::new(("piece", decor as usize))
            .accessibility_label(nom)
            .selected(choisi)
            .flex()
            .flex_col()
            .flex_none()
            .items_stretch()
            .w(e(75.))
            .rounded(rayon)
            .bg(c.b1)
            .cursor_pointer()
            .when(choisi, |b| b.shadow(c.halo(c.b2, c.accent)))
            .focus_visible(|s| s.shadow(halo))
            .child(salon::vignette_piece(decor, !c.clair, size(e(75.), e(37.5))).rounded_t(rayon))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(e(2.))
                    .px(e(3.5))
                    .pt(e(2.5))
                    .pb(e(3.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_left()
                            .child(div().titre(jetons::TITRE_18).child(nom))
                            .child(
                                div()
                                    .taille(jetons::TEXTE_SECONDAIRE)
                                    .text_color(c.secondaire)
                                    .truncate()
                                    .child(detail),
                            ),
                    )
                    .when(choisi, |d| {
                        d.child(icone_pleine("check-circle", c.accent).size(px(22.)))
                    }),
            )
            .on_click(cx.listener(move |v, _, _, cx| {
                v.decor = decor;
                cx.notify();
            }))
    }

    /// Les trois réglages d'affichage, appliqués tout de suite.
    fn reglages(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let choix = preferences(cx);
        let ligne = |id: &'static str,
                     nom: &'static str,
                     detail: &'static str,
                     actif: bool,
                     poser: fn(&mut Preferences, bool)| {
            let vue = cx.entity();
            div()
                .flex()
                .items_center()
                .gap(e(4.))
                .min_h(e(15.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(nom))
                        .child(
                            div()
                                .taille(jetons::TEXTE_SECONDAIRE)
                                .text_color(c.secondaire)
                                .child(detail),
                        ),
                )
                .child(Interrupteur::new(id, nom, actif).on_change(move |actif, _, cx| {
                    modifier(cx, |p| poser(p, actif));
                    // La vue Salon suit l'état : elle relit les réglages.
                    vue.update(cx, |v, cx| {
                        v.etat.update(cx, |_, cx| cx.notify());
                        cx.notify();
                    });
                }))
        };
        div()
            .flex()
            .flex_col()
            .justify_center()
            .w(e(75.))
            .px(e(4.))
            .py(e(3.5))
            .rounded(e(3.5))
            .bg(c.b1)
            .child(ligne(
                "jour-nuit",
                "Jour et nuit",
                "Suit le thème de chacun",
                choix.piece_suit_theme,
                |p, v| p.piece_suit_theme = v,
            ))
            .child(ligne(
                "particules",
                "Particules",
                "Bulles, braises, pétales",
                choix.particules,
                |p, v| p.particules = v,
            ))
            .child(ligne(
                "objets-animes",
                "Objets animés",
                "Train, robot, poissons",
                choix.objets_animes,
                |p, v| p.objets_animes = v,
            ))
    }
}

impl Render for ChoixPiece {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let nom = self.etat.read(cx).salon(self.salon).map(|s| s.nom.clone());
        let nom = nom.unwrap_or_else(|| "ce salon".into());
        let annuler = self.modale.clone();
        let croix = self.modale.clone();
        let [salon, campement, toit, station, lagon] =
            [Decor::Salon, Decor::Campement, Decor::Toit, Decor::Station, Decor::Lagon]
                .map(|d| self.carte(d, cx));
        let rangee = || div().flex().flex_none().gap(e(4.5));
        let contenu = div()
            .id("piece-contenu")
            .flex()
            .flex_col()
            .max_h(window.viewport_size().height - e(10.))
            .overflow_y_scroll()
            .px(e(8.))
            .pt(e(7.))
            .pb(e(6.5))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .child(
                        div()
                            .flex_1()
                            .child(div().titre(jetons::TITRE_28).child("Décor du salon"))
                            .child(div().text_color(c.secondaire).child(format!(
                                "Tout le monde dans {nom} change de pièce en même temps."
                            ))),
                    )
                    .child(BoutonIcone::new("fermer", "x", "Fermer").on_click(
                        move |_, window, cx| croix.update(cx, |m, cx| m.fermer(window, cx)),
                    )),
            )
            .child(rangee().mt(e(5.)).child(salon).child(campement).child(toit))
            .child(rangee().mt(e(4.5)).child(station).child(lagon).child(self.reglages(cx)))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_end()
                    .gap(e(2.))
                    .mt(e(5.5))
                    .children(
                        self.erreur
                            .clone()
                            .map(|erreur| div().flex_1().text_color(c.erreur).child(erreur)),
                    )
                    .child(Bouton::new("annuler", "Annuler").grand().on_click(
                        move |_, window, cx| annuler.update(cx, |m, cx| m.fermer(window, cx)),
                    ))
                    .child(
                        Bouton::new("changer", "Changer de pièce")
                            .principal()
                            .grand()
                            .desactive(self.occupe)
                            .on_click(cx.listener(|v, _, _, cx| v.valider(cx))),
                    ),
            );
        modale(&self.modale, "Décor du salon", px(1000.), contenu, cx)
    }
}
