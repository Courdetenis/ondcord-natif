//! Vue Grille : une tuile par personne, plus une par partage d'écran (maquette 31).

use gpui_kit::{
    AnyElement, ClickEvent, Context, Hsla, MouseButton, MouseDownEvent, ObjectFit, Window,
    base::Button, div, img, prelude::*, px, rgb,
};

use protocole::Couleur;
use video::GenreVideo;

use super::{Vocal, centre, menu_personne};
use crate::{
    composants::*,
    etat::{Ecran, Present},
    images::regarder,
    jetons::{self, e},
    theme::{couleurs, filet_interieur},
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

/// Fond vif de la maquette 31, qui tranche avec le corps.
fn fond_tuile(corps: Couleur) -> Hsla {
    use Couleur::*;
    Hsla::from(rgb(match corps {
        Jaune | Orange | Chocolat => 0xFFB48A,
        Rouge | Creme => 0x8FD3FF,
        Bleu | Ciel | Violet => 0xFFDD7E,
        Vert | Turquoise => 0xC9B0FF,
        Rose | Nuit => 0xA5EBCB,
    }))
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
        for p in &presents {
            tuiles.push(self.tuile(p, window, cx).into_any_element());
        }
        if !affiches.is_empty() {
            return div()
                .flex()
                .flex_col()
                .gap(e(2.))
                .size_full()
                .px(e(4.))
                .pb(e(20.))
                .child(self.ecrans_partages(&affiches, cx))
                .child(
                    div()
                        .id("bande")
                        .flex()
                        .flex_none()
                        .gap(e(2.))
                        .h(super::partages::hauteur_bande())
                        .overflow_x_scroll()
                        .children(
                            tuiles
                                .into_iter()
                                .map(|t| div().flex().flex_1().min_w(e(36.)).h_full().child(t)),
                        ),
                )
                .into_any_element();
        }
        let colonnes = colonnes(tuiles.len());
        let mut rangees = Vec::new();
        let mut reste = tuiles.into_iter().peekable();
        while reste.peek().is_some() {
            let mut rangee: Vec<AnyElement> = reste.by_ref().take(colonnes).collect();
            // La dernière rangée garde la même largeur de tuile.
            rangee.resize_with(colonnes, || div().flex_1().into_any_element());
            rangees.push(div().flex().flex_1().gap(e(2.)).min_h(e(32.)).children(rangee));
        }
        div()
            .id("grille")
            .flex()
            .flex_col()
            .gap(e(2.))
            .size_full()
            .overflow_y_scroll()
            .px(e(4.))
            // La barre d'appel flotte sous les tuiles.
            .pb(e(20.))
            .children(rangees)
            .into_any_element()
    }

    fn tuile(
        &mut self,
        p: &Present,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let id = p.id;
        let muet = crate::preferences::preferences(cx).muets.contains(&id.0);
        let parle = p.niveau > 0. && !muet;
        let webcam = self.webcams.get(&id).cloned();
        // En exemple, le visage en grand remplace la vidéo. Sinon il attend la première image.
        let simulee = p.camera && webcam.is_none();
        let taille = e(44.);
        let (nom, bonhomme, photo) = self.etat.update(cx, |etat, _| {
            let bonhomme = etat.utilisateur(id).map(|u| u.bonhomme).unwrap_or_default();
            (etat.nom(id), bonhomme, etat.photo(id, taille, window))
        });
        let fond = if p.camera && !simulee { c.b0 } else { fond_tuile(bonhomme.c1) };
        let halo = c.halo(c.b2, c.accent);
        let portrait = salon::Portrait {
            fond: salon::Fond::Transparent,
            parle,
            ..salon::Portrait::tete(bonhomme)
        };
        // Une photo de profil passe avant le bonhomme.
        let visage: AnyElement = match photo {
            Some(photo) => div().child(Avatar::new(taille, Some(photo))).into_any_element(),
            // Posé en bas et centré, que la tuile soit large ou haute.
            None => div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_end()
                .justify_center()
                .child(
                    div().w_full().aspect_square().max_h_full().children(
                        salon::image(&portrait, [512; 2], window.current_view(), cx)
                            .map(|image| img(image).size_full().object_fit(ObjectFit::Contain)),
                    ),
                )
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
            .bg(fond)
            .cursor_pointer()
            .focus_visible(|s| s.shadow(halo))
            .child(visage)
            .children(webcam.map(|w| div().absolute().top_0().left_0().size_full().child(w)))
            // Par-dessus l'image : une ombre intérieure resterait dessous.
            .when(parle, |b| {
                b.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .rounded(jetons::RAYON_IMAGE)
                        .border_3()
                        .border_color(c.anneau),
                )
            })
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
                                        cx.listener(move |v, _, _, cx| {
                                            v.etat.update(cx, |e, cx| {
                                                e.aller(Ecran::Partage(salon, qui), cx);
                                            });
                                        }),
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
