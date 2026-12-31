//! Vue Grille : une tuile par personne, plus une par partage d'écran (maquette 31).

use gpui_kit::{
    AnyElement, ClickEvent, Context, MouseButton, MouseDownEvent, Pixels, Window, base::Button,
    div, prelude::*, px,
};

use video::GenreVideo;

use super::{Vocal, centre, menu_personne};
use crate::{
    composants::*,
    etat::Present,
    images::regarder,
    jetons::{self, e},
    theme::{contour, couleurs, filet_interieur},
};

/// Colonnes pour ce nombre de tuiles.
pub(super) fn colonnes(tuiles: usize) -> usize {
    match tuiles {
        0 | 1 => 1,
        2..=4 => 2,
        5..=9 => 3,
        _ => 4,
    }
}

/// Côté du bonhomme dans la bande sous un partage, et dans la grille seule. La tuile ne dépasse
/// jamais ce côté : le fond de sa famille la couvre toujours, et l'image qui parle reste petite.
fn cote(bande: bool, tuiles: usize) -> Pixels {
    match bande {
        true => e(54.5),
        // Quatre colonnes : des tuiles plus étroites, la tête doit y tenir.
        false if colonnes(tuiles) > 3 => e(68.),
        false => e(90.),
    }
}

impl Vocal {
    pub(super) fn tuiles(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let presents: Vec<Present> =
            self.etat.read(cx).presents_dans(self.salon).copied().collect();
        if self.etat.read(cx).client.is_some() {
            self.webcams.retain(|id, _| presents.iter().any(|p| p.id == *id && p.camera));
            for p in presents.iter().filter(|p| p.camera) {
                let vue = regarder(&self.etat, (p.id, GenreVideo::Webcam), window, cx);
                self.webcams.insert(p.id, vue);
            }
        }
        let affiches = self.affiches(true, cx);
        let mut tuiles: Vec<AnyElement> = Vec::new();
        for p in &presents {
            // En grand au-dessus : pas de tuile en double.
            if p.partage && !affiches.contains(&p.id) {
                tuiles.push(self.tuile_partage(p, cx).into_any_element());
            }
        }
        let bande = !affiches.is_empty();
        let cote = cote(bande, tuiles.len() + presents.len());
        for p in &presents {
            tuiles.push(self.tuile(p, bande, cote, window, cx).into_any_element());
        }
        if bande {
            return div()
                .flex()
                .flex_col()
                .gap(e(2.))
                .size_full()
                .px(e(4.5))
                .pt(e(1.))
                .pb(e(21.5))
                .child(self.ecrans_partages(&affiches, cx))
                .child(
                    div()
                        .id("bande")
                        .flex()
                        .flex_none()
                        .justify_center()
                        .gap(e(4.))
                        // La place de l'anneau de qui parle, que le défilement rognerait.
                        .p(e(1.5))
                        .h(super::partages::hauteur_bande() + e(3.))
                        .overflow_x_scroll()
                        .children(tuiles.into_iter().map(|t| {
                            div().flex().flex_1().min_w(e(36.)).max_w(cote).h_full().child(t)
                        })),
                )
                .into_any_element();
        }
        let colonnes = colonnes(tuiles.len());
        let mut rangees = Vec::new();
        let mut reste = tuiles.into_iter().peekable();
        while reste.peek().is_some() {
            let mut rangee: Vec<AnyElement> = reste.by_ref().take(colonnes).collect();
            // La dernière rangée garde la même largeur de tuile.
            rangee.resize_with(colonnes, || div().into_any_element());
            let rangee = rangee
                .into_iter()
                .map(|t| div().flex().flex_1().min_w_0().max_w(cote).h_full().child(t));
            rangees.push(
                div()
                    .flex()
                    .flex_1()
                    .justify_center()
                    .gap(e(4.))
                    .min_h(e(32.))
                    .max_h(cote)
                    .children(rangee),
            );
        }
        div()
            .id("grille")
            .flex()
            .flex_col()
            .justify_center()
            .gap(e(4.))
            .size_full()
            .overflow_y_scroll()
            .px(e(4.5))
            .pt(e(1.5))
            // La barre d'appel flotte sous les tuiles.
            .pb(e(20.))
            .children(rangees)
            .into_any_element()
    }

    fn tuile(
        &mut self,
        p: &Present,
        bande: bool,
        cote: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let id = p.id;
        let muet = crate::preferences::preferences(cx).muets.contains(&id.0);
        let parle = p.niveau > 0. && !muet;
        let webcam = self.webcams.get(&id).cloned();
        let taille = e(44.);
        let (nom, bonhomme, photo) = self.etat.update(cx, |etat, _| {
            let bonhomme = etat.utilisateur(id).map(|u| u.bonhomme).unwrap_or_default();
            (etat.nom(id), bonhomme, etat.photo(id, taille, window))
        });
        let halo = c.halo(c.b2, c.accent);
        // Une photo de profil passe avant le bonhomme.
        let visage: AnyElement = match photo {
            Some(photo) => div().child(Avatar::new(taille, Some(photo))).into_any_element(),
            // La tête en grand sur le fond de sa famille ; la bouche suit la voix. Sous un partage
            // elle est coupée en bas (maquette 31), dans la grille seule elle reste au milieu.
            None => div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .map(|d| if bande { d.items_start() } else { d.items_center() })
                .justify_center()
                .child(salon::avatar(("perso", id.0 as u64), bonhomme, parle, cote).rounded(px(0.)))
                .into_any_element(),
        };
        let mut etiquette = EtiquetteNom::new(nom.clone()).parle(parle);
        // Une seule icône : la plus utile d'abord.
        if let Some(icone) = [
            (muet, "speaker-simple-slash"),
            (p.sourdine, "headphones-slash"),
            (p.micro_coupe, "microphone-slash"),
            (p.camera, "video-camera"),
            (p.enceintes, "speaker-hifi"),
        ]
        .into_iter()
        .find_map(|(vrai, icone)| vrai.then_some(icone))
        {
            etiquette = etiquette.icone(icone);
        }
        Button::new(("tuile", id.0 as usize))
            .accessibility_label(format!("Options de {nom}"))
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(jetons::RAYON_IMAGE)
            .overflow_hidden()
            .bg(c.b0)
            .cursor_pointer()
            // L'anneau de qui parle, détaché de la tuile.
            .when(parle, |b| b.shadow(vec![contour(c.anneau, px(6.)), contour(c.b2, px(3.))]))
            .focus_visible(|s| s.shadow(halo))
            .child(visage)
            .children(webcam.map(|w| div().absolute().top_0().left_0().size_full().child(w)))
            // GPUI rogne en rectangle : on repeint les coins avec le fond de la scène.
            .child(
                div()
                    .absolute()
                    .top(-jetons::RAYON_IMAGE)
                    .bottom(-jetons::RAYON_IMAGE)
                    .left(-jetons::RAYON_IMAGE)
                    .right(-jetons::RAYON_IMAGE)
                    .border_12()
                    .rounded(jetons::RAYON_IMAGE * 2.)
                    .border_color(c.b2),
            )
            .child(div().absolute().left(e(3.)).bottom(e(3.)).child(etiquette))
            .on_click(cx.listener(move |v, ev: &ClickEvent, window, cx| {
                menu_personne(&v.etat, id, ev.position(), window, cx);
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, ev: &MouseDownEvent, window, cx| {
                    menu_personne(&v.etat, id, ev.position, window, cx);
                }),
            )
    }

    fn tuile_partage(&self, p: &Present, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let (salon, qui) = (self.salon, p.id);
        let plusieurs = super::partages::partageurs(self.etat.read(cx), salon).len() > 1;
        let etat = self.etat.read(cx);
        let moi = etat.moi == qui;
        let titre = if moi {
            "Tu partages ton écran".into()
        } else {
            format!("{} partage son écran", etat.nom(qui))
        };
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .rounded(jetons::RAYON_IMAGE)
            .bg(c.b0)
            .shadow(filet_interieur(c.filet, px(1.)))
            .child(
                centre()
                    .flex_col()
                    .gap(e(2.))
                    .px(e(3.))
                    .text_center()
                    .child(icone("screencast", c.secondaire).size(e(8.)))
                    .child(titre)
                    .when(!moi, |d| {
                        let id = qui.0 as usize;
                        d.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .justify_center()
                                .gap(e(2.))
                                .child(
                                    Bouton::new(("regarder", id), "Regarder").principal().on_click(
                                        cx.listener(move |v, _, _, cx| v.regarder_ici(qui, cx)),
                                    ),
                                )
                                .when(plusieurs, |d| {
                                    d.child(
                                        Bouton::new(("tout", id), "Tout regarder").on_click(
                                            cx.listener(|v, _, _, cx| v.tout_regarder(cx)),
                                        ),
                                    )
                                }),
                        )
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn la_grille_tient_dix_personnes_en_trois_rangees() {
        for n in 1..=11 {
            assert!(n <= super::colonnes(n) * 3, "{n}");
        }
    }
}
