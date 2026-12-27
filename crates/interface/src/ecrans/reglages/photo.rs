//! Photo de profil : choisir, recadrer, envoyer, retirer.

use std::sync::Arc;

use gpui_kit::{
    AnyElement, AppContext as _, Context, DragMoveEvent, Empty, Entity, FocusHandle, KeyDownEvent,
    MouseButton, MouseDownEvent, PathPromptOptions, Pixels, Point, RenderImage, SharedString,
    Subscription, Window, base::slider::SliderState, div, img, prelude::*, px,
};
use image::RgbaImage;
use protocole::{IdFichier, limites::PIECE_JOINTE_MAX_OCTETS};

use super::Reglages;
use crate::{
    branchement::attendre_dans,
    composants::*,
    jetons::{self, e},
    photos::{self, Photo},
    theme::couleurs,
};

/// Côté du cadre à l'écran.
const CADRE: f32 = 80.;
const ZOOM_MAX: f32 = 300.;
/// Un appui sur une flèche, en part du cadre.
const PAS: f32 = 0.05;
const REFUS: &str = "Prends une image PNG, JPEG ou WebP de 25 Mo au plus.";

/// La fenêtre « Recadrer ta photo ».
pub(super) struct Recadrage {
    image: Arc<RgbaImage>,
    texture: Arc<RenderImage>,
    /// Centre du cadre, en fraction de l'image.
    centre: (f32, f32),
    /// En pourcentage, à partir de 100.
    zoom: Entity<SliderState>,
    /// Où la main a saisi la photo, et le centre à ce moment.
    saisie: Option<(Point<Pixels>, (f32, f32))>,
    focus: FocusHandle,
    modale: Entity<EtatModale>,
    envoi: bool,
    erreur: Option<SharedString>,
    _abonnements: [Subscription; 2],
}

struct Glisse;

impl Recadrage {
    #[cfg(test)]
    pub(super) fn centre(&self) -> (f32, f32) {
        self.centre
    }

    fn zoom(&self, cx: &Context<Reglages>) -> f32 {
        self.zoom.read(cx).value().end() / 100.
    }

    /// Déplace la photo de tant de points sous le cadre fixe.
    fn deplacer(&mut self, depuis: (f32, f32), (dx, dy): (f32, f32), zoom: f32) {
        let (l, h) = self.image.dimensions();
        let cote = l.min(h) as f32 / zoom;
        let echelle = f32::from(e(CADRE)) / cote;
        let voulu = (depuis.0 - dx / echelle / l as f32, depuis.1 - dy / echelle / h as f32);
        // Garde le centre réel : revenir en arrière répond tout de suite.
        let (x, y, cote) = photos::cadre((l, h), voulu, zoom);
        self.centre = ((x + cote / 2.) / l as f32, (y + cote / 2.) / h as f32);
    }
}

impl Reglages {
    pub(super) fn choisir_photo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.avis_photo = None;
        if !self.reel {
            if let Some(image) = photos::lire(super::exemple::PHOTO) {
                self.recadrer_photo(image, window, cx);
            }
            return;
        }
        let choix = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |vue, cx| {
            let chemin = match choix.await {
                Ok(Ok(Some(chemins))) => chemins.into_iter().next(),
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(_)) => None,
            };
            let lue = match chemin {
                None => Err("Le choix de fichier n'a pas pu s'ouvrir. Réessaie."),
                Some(chemin) => cx
                    .background_executor()
                    .spawn(async move {
                        let poids = std::fs::metadata(&chemin).ok()?.len();
                        let octets = (poids <= PIECE_JOINTE_MAX_OCTETS)
                            .then(|| std::fs::read(&chemin).ok())??;
                        photos::lire(&octets)
                    })
                    .await
                    .ok_or(REFUS),
            };
            // La vue peut avoir été fermée pendant le choix.
            let _ = vue.update_in(cx, |v, window, cx| {
                match lue {
                    Ok(image) => v.recadrer_photo(image, window, cx),
                    Err(raison) => v.avis_photo = Some(raison.into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn recadrer_photo(
        &mut self,
        image: RgbaImage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let zoom =
            cx.new(|_| SliderState::new().min(100.).max(ZOOM_MAX).step(1.).default_value(100.));
        let modale = cx.new(|cx| EtatModale::new(cx));
        let _abonnements = [
            cx.observe(&zoom, |v: &mut Self, _, cx| {
                if let Some(r) = &mut v.recadrage {
                    let zoom = r.zoom(cx);
                    r.deplacer(r.centre, (0., 0.), zoom);
                }
                cx.notify();
            }),
            cx.observe_in(&modale, window, |v, modale, window, cx| {
                if !modale.read(cx).est_ouverte()
                    && let Some(ancien) = v.recadrage.take()
                {
                    // Libère la grande texture tout de suite.
                    let _ = window.drop_image(ancien.texture);
                }
                cx.notify();
            }),
        ];
        let focus = cx.focus_handle().tab_stop(true);
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        window.focus(&focus, cx);
        self.recadrage = Some(Recadrage {
            texture: photos::texture(image.clone()),
            image: Arc::new(image),
            centre: (0.5, 0.5),
            zoom,
            saisie: None,
            focus,
            modale,
            envoi: false,
            erreur: None,
            _abonnements,
        });
        cx.notify();
    }

    pub(super) fn envoyer_photo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let zoom = match &self.recadrage {
            Some(r) if !r.envoi => r.zoom(cx),
            _ => return,
        };
        let Some(r) = &mut self.recadrage else { return };
        (r.envoi, r.erreur) = (true, None);
        let (image, centre) = (r.image.clone(), r.centre);
        let preparee =
            cx.background_executor().spawn(async move { photos::recadrer(&image, centre, zoom) });
        cx.spawn_in(window, async move |vue, cx| {
            let octets = preparee.await;
            let _ = vue.update_in(cx, |v, window, cx| match octets {
                Some(octets) => v.poster_photo(octets, window, cx),
                None => v.photo_refusee("Cette photo ne se laisse pas recadrer.".into(), cx),
            });
        })
        .detach();
        cx.notify();
    }

    fn poster_photo(&mut self, octets: Vec<u8>, window: &mut Window, cx: &mut Context<Self>) {
        // Déjà là : elle s'affiche dès la réponse, sans la redemander.
        let photo = Photo::lire(&octets);
        let Some(client) = self.etat.read(cx).client.clone() else {
            // Données d'exemple.
            return self.photo_posee(Some(IdFichier("exemple".into())), photo, window, cx);
        };
        attendre_dans(
            client.photo(Some(octets)),
            window,
            cx,
            |v, reponse, window, cx| match reponse {
                Ok(utilisateur) => v.photo_posee(utilisateur.photo, photo, window, cx),
                Err(raison) => v.photo_refusee(raison, cx),
            },
        );
    }

    fn photo_refusee(&mut self, raison: SharedString, cx: &mut Context<Self>) {
        match &mut self.recadrage {
            Some(r) => (r.envoi, r.erreur) = (false, Some(raison)),
            None => self.avis_photo = Some(raison),
        }
        cx.notify();
    }

    fn photo_posee(
        &mut self,
        id: Option<IdFichier>,
        photo: Option<Photo>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.etat.update(cx, |etat, cx| {
            if let (Some(id), Some(photo)) = (&id, photo) {
                etat.photos.insert(id.clone(), Some(photo));
            }
            let moi = etat.moi;
            if let Some(u) = etat.utilisateurs.iter_mut().find(|u| u.id == moi) {
                u.photo = id;
            }
            cx.notify();
        });
        if let Some(modale) = self.recadrage.as_ref().map(|r| r.modale.clone()) {
            modale.update(cx, |m, cx| m.fermer(window, cx));
        }
    }

    pub(super) fn retirer_photo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.avis_photo = None;
        let Some(client) = self.etat.read(cx).client.clone() else {
            return self.photo_posee(None, None, window, cx);
        };
        attendre_dans(client.photo(None), window, cx, |v, reponse, window, cx| match reponse {
            Ok(_) => v.photo_posee(None, None, window, cx),
            Err(raison) => v.photo_refusee(raison, cx),
        });
    }

    pub(super) fn fenetre_photo(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = couleurs(cx);
        let r = self.recadrage.as_ref()?;
        let cote_ecran = e(CADRE);
        let zoom = r.zoom(cx);
        let (l, h) = r.image.dimensions();
        let (x, y, cote) = photos::cadre((l, h), r.centre, zoom);
        let echelle = cote_ecran / cote;
        let halo = c.focus();
        let cadre = div()
            .id("cadre-photo")
            .role(gpui_kit::Role::Group)
            .aria_label("Ta photo. Glisse-la ou utilise les flèches pour la placer.")
            .track_focus(&r.focus)
            .focus_visible(|s| s.shadow(halo))
            .relative()
            .flex_none()
            .size(cote_ecran)
            .rounded(jetons::RAYON_SEGMENT)
            .overflow_hidden()
            .bg(c.b0)
            .cursor_grab()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, ev: &MouseDownEvent, _, _| {
                    if let Some(r) = &mut v.recadrage {
                        r.saisie = Some((ev.position, r.centre));
                    }
                }),
            )
            .on_drag(Glisse, |_, _, _, cx| cx.new(|_| Empty))
            .on_drag_move(cx.listener(|v, ev: &DragMoveEvent<Glisse>, _, cx| {
                if let Some(r) = &mut v.recadrage
                    && let Some((depart, centre)) = r.saisie
                {
                    let zoom = r.zoom(cx);
                    let trajet = ev.event.position - depart;
                    r.deplacer(centre, (trajet.x.into(), trajet.y.into()), zoom);
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(|v, ev: &KeyDownEvent, _, cx| {
                let pas = f32::from(e(CADRE)) * PAS;
                let trajet = match ev.keystroke.key.as_str() {
                    "left" => (pas, 0.),
                    "right" => (-pas, 0.),
                    "up" => (0., pas),
                    "down" => (0., -pas),
                    _ => return,
                };
                if let Some(r) = &mut v.recadrage {
                    let zoom = r.zoom(cx);
                    r.deplacer(r.centre, trajet, zoom);
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(
                img(r.texture.clone())
                    .absolute()
                    .left(-(echelle * x))
                    .top(-(echelle * y))
                    .w(echelle * l as f32)
                    .h(echelle * h as f32),
            )
            // Les coins, hors du rond : leur part de la diagonale dépasse de 0,21 côté.
            .child(cerne(cote_ecran / 2., px(0.), cote_ecran * 0.21, c.voile));
        let modale_etat = r.modale.clone();
        let contenu = div()
            .flex()
            .flex_col()
            .gap(e(4.))
            .p(e(6.))
            .child(div().titre(jetons::TITRE_20).child("Recadrer ta photo"))
            .child(div().flex().justify_center().child(cadre))
            .child(
                div()
                    .flex()
                    .items_center()
                    // Laisse la place à la poignée, qui dépasse du curseur.
                    .gap(e(5.))
                    .child(icone("magnifying-glass", c.secondaire))
                    .child(Curseur::new(&r.zoom, "Agrandir la photo")),
            )
            .children(r.erreur.clone().map(|raison| {
                div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.erreur).child(raison)
            }))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(e(2.))
                    .child(Bouton::new("annuler-photo", "Annuler").on_click(
                        move |_, window, cx| modale_etat.update(cx, |m, cx| m.fermer(window, cx)),
                    ))
                    .child(
                        Bouton::new("valider-photo", if r.envoi { "Envoi…" } else { "Utiliser" })
                            .principal()
                            .desactive(r.envoi)
                            .on_click(cx.listener(|v, _, window, cx| v.envoyer_photo(window, cx))),
                    ),
            );
        Some(modale(&r.modale, "Recadrer ta photo", px(420.), contenu, cx).into_any_element())
    }
}
