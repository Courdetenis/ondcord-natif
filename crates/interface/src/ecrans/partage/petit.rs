//! Le partage en petit, au-dessus de n'importe quel écran. Sans maquette.

use gpui_kit::{Context, Entity, ObjectFit, Window, base::Button, div, img, prelude::*, px};
use protocole::{IdSalon, IdUtilisateur};
use video::GenreVideo;

use super::exemple;
use crate::{
    composants::*,
    etat::{Ecran, Etat},
    images::{VueVideo, regarder},
    jetons::{self, e},
    theme::{contour, couleurs},
};

pub(crate) struct PetitLecteur {
    etat: Entity<Etat>,
    pub partage: (IdSalon, IdUtilisateur),
    /// Absente en exemple.
    video: Option<Entity<VueVideo>>,
}

impl PetitLecteur {
    pub fn new(
        etat: Entity<Etat>,
        partage: (IdSalon, IdUtilisateur),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&etat, |vue: &mut Self, etat, cx| {
            let (salon, qui) = vue.partage;
            let fini = !etat.read(cx).presents_dans(salon).any(|p| p.id == qui && p.partage);
            // Une seule fois : prévenir encore ramènerait ici sans fin, avant le prochain dessin.
            if fini && etat.read(cx).petit == Some(vue.partage) {
                etat.update(cx, |etat, cx| {
                    etat.petit = None;
                    cx.notify();
                });
            }
        })
        .detach();
        let reel = etat.read(cx).client.is_some();
        let video = reel.then(|| regarder(&etat, (partage.1, GenreVideo::Partage), window, cx));
        Self { etat, partage, video }
    }
}

impl Render for PetitLecteur {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let (salon, qui) = self.partage;
        let nom = self.etat.read(cx).nom(qui);
        let halo = c.halo(c.sur_pad, c.accent);
        div()
            .id("petit-lecteur")
            .group("petit")
            .occlude()
            .relative()
            .w(e(80.))
            .h(e(45.))
            .rounded(jetons::RAYON_CONTROLE)
            .bg(c.sur_pad)
            .shadow(vec![contour(c.filet, px(1.))])
            .child(match &self.video {
                Some(video) => video.clone().into_any_element(),
                None => img(exemple::image_du_jeu())
                    .size_full()
                    .rounded(jetons::RAYON_CONTROLE)
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
            })
            // Toute l'image ramène au partage.
            .child(
                Button::new("agrandir")
                    .accessibility_label(format!("Agrandir le partage de {nom}"))
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .rounded(jetons::RAYON_CONTROLE)
                    .cursor_pointer()
                    .focus_visible(|s| s.shadow(halo))
                    .tooltip(infobulle(format!("Agrandir le partage de {nom}")))
                    .on_click(cx.listener(move |vue, _, _, cx| {
                        vue.etat.update(cx, |e, cx| e.aller(Ecran::Partage(salon, qui), cx));
                    })),
            )
            .child(
                div()
                    .absolute()
                    .top(e(1.5))
                    .right(e(1.5))
                    .rounded(jetons::RAYON_LIGNE)
                    .bg(c.b1)
                    .child(BoutonIcone::new("fermer-petit", "x", "Ne plus regarder").on_click(
                        cx.listener(|vue, _, _, cx| {
                            vue.etat.update(cx, |etat, cx| {
                                etat.petit = None;
                                cx.notify();
                            });
                        }),
                    )),
            )
    }
}
