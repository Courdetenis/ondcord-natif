//! Ce que la création et les réglages partagent : image, ambiance, champs de texte.

use std::sync::Arc;

use gpui_kit::{
    App, Context, ElementId, Entity, Image, ImageSource, PathPromptOptions, SharedString, Window,
    base::{Button, input::InputState},
    div, img,
    prelude::*,
    px,
};
use protocole::{Ambiance, IdFichier, ImageServeur};

use super::operations::lire_image;
use crate::{
    composants::{icone, icone_pleine, infobulle},
    etat::image_serveur,
    jetons::{self, e},
    theme::{Couleurs, contour, couleurs},
};

/// Image de `assets/serveurs`. `etat::png!` ne résout ses chemins que depuis `src/`.
macro_rules! image {
    ($nom:literal) => {{
        static IMAGE: std::sync::LazyLock<std::sync::Arc<gpui_kit::Image>> =
            std::sync::LazyLock::new(|| {
                std::sync::Arc::new(gpui_kit::Image::from_bytes(
                    gpui_kit::ImageFormat::Png,
                    include_bytes!(concat!(
                        env!("CARGO_MANIFEST_DIR"),
                        "/../../assets/serveurs/",
                        $nom,
                        ".png"
                    ))
                    .to_vec(),
                ))
            });
        gpui_kit::ImageSource::Image(IMAGE.clone())
    }};
}
pub(super) use image;

pub(super) fn champ_texte<V: 'static>(
    indication: &'static str,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).placeholder(indication))
}

/// Demande un fichier, le lit hors du fil d'affichage et rend le résultat à la vue.
pub(super) fn choisir_fichier<V: 'static, T: Send + 'static>(
    lire: fn(&std::path::Path) -> T,
    recevoir: impl FnOnce(&mut V, T, SharedString, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) {
    let choix = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("Choisir".into()),
    });
    cx.spawn(async move |vue, cx| {
        // Fenêtre fermée sans choisir : rien à faire.
        let Ok(Ok(Some(chemins))) = choix.await else { return };
        let Some(chemin) = chemins.into_iter().next() else { return };
        let nom: SharedString =
            chemin.file_stem().unwrap_or_default().to_string_lossy().into_owned().into();
        let lu = cx.background_executor().spawn(async move { lire(&chemin) }).await;
        // La vue a pu être fermée entre-temps.
        let _ = vue.update(cx, |vue, cx| {
            recevoir(vue, lu, nom, cx);
            cx.notify();
        });
    })
    .detach();
}

/// L'image choisie, et l'envoi personnel tant que la fenêtre vit.
pub(super) struct ImageChoisie {
    pub image: ImageServeur,
    pub envoyee: Option<Arc<Image>>,
    pub erreur: Option<SharedString>,
}

impl ImageChoisie {
    pub fn new(image: ImageServeur) -> Self {
        Self { image, envoyee: None, erreur: None }
    }

    pub fn source(&self, cx: &App) -> ImageSource {
        match (&self.image, &self.envoyee) {
            (ImageServeur::Envoyee(_), Some(image)) => ImageSource::Image(image.clone()),
            _ => image_serveur(&self.image, cx),
        }
    }
}

const IMAGES: [(ImageServeur, &str); 4] = [
    (ImageServeur::Fromage, "Fromage"),
    (ImageServeur::Canape, "Canapé"),
    (ImageServeur::Feu, "Feu de camp"),
    (ImageServeur::Clap, "Clap de cinéma"),
];

/// Anneau de sélection de 2 px, détaché de 3 px. Une ombre étalée garderait le rayon de
/// l'élément : un cercle aurait un anneau carré.
fn anneau_choix(rayon: gpui_kit::Pixels, c: Couleurs) -> gpui_kit::Div {
    div()
        .absolute()
        .top(-px(5.))
        .left(-px(5.))
        .right(-px(5.))
        .bottom(-px(5.))
        .rounded(rayon + px(5.))
        .border_2()
        .border_color(c.accent)
}

/// Les quatre images fournies et l'envoi personnel.
pub(super) fn images<V: 'static>(
    choix: &ImageChoisie,
    changer: fn(&mut V, ImageChoisie, &mut Context<V>),
    cx: &mut Context<V>,
) -> impl IntoElement {
    let c = couleurs(cx);
    let vignette = |id: ElementId, nom: &'static str, choisie: bool| {
        Button::new(id)
            .accessibility_label(nom)
            .selected(choisie)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(e(18.))
            .rounded(jetons::RAYON_IMAGE)
            .cursor_pointer()
            .tooltip(infobulle(nom))
            .relative()
            .when(choisie, |b| b.child(anneau_choix(jetons::RAYON_IMAGE, c)))
            .focus_visible(|s| s.shadow(c.focus()))
    };
    let mut rangee = div().flex().flex_none().gap(e(3.));
    for (i, (image, nom)) in IMAGES.into_iter().enumerate() {
        let source = image_serveur(&image, cx);
        rangee = rangee.child(
            vignette(("image", i).into(), nom, choix.image == image)
                .child(img(source).size(e(18.)).rounded(jetons::RAYON_IMAGE))
                .on_click(cx.listener(move |vue, _, _, cx| {
                    changer(vue, ImageChoisie::new(image.clone()), cx);
                })),
        );
    }
    let envoyee = matches!(choix.image, ImageServeur::Envoyee(_));
    let dedans = match &choix.envoyee {
        Some(image) if envoyee => img(ImageSource::Image(image.clone()))
            .size(e(18.))
            .rounded(jetons::RAYON_IMAGE)
            .into_any_element(),
        _ => icone("upload-simple", c.secondaire).size(e(5.5)).into_any_element(),
    };
    rangee.child(
        vignette("envoyer".into(), "Envoyer ton image", envoyee).bg(c.b3).child(dedans).on_click(
            cx.listener(move |_, _, _, cx| {
                choisir_fichier(
                    lire_image,
                    move |vue, lu, nom, cx| {
                        let choix = match lu {
                            Ok(image) => ImageChoisie {
                                // Le serveur donnera le vrai identifiant à l'envoi.
                                image: ImageServeur::Envoyee(IdFichier(nom.to_string())),
                                envoyee: Some(image),
                                erreur: None,
                            },
                            Err(erreur) => ImageChoisie {
                                erreur: Some(erreur.into()),
                                ..ImageChoisie::new(ImageServeur::Fromage)
                            },
                        };
                        changer(vue, choix, cx);
                    },
                    cx,
                );
            }),
        ),
    )
}

const AMBIANCES: [(Ambiance, &str); 4] = [
    (Ambiance::Caramel, "Caramel"),
    (Ambiance::Cassis, "Cassis"),
    (Ambiance::BleuNuit, "Bleu nuit"),
    (Ambiance::LaitFraise, "Lait fraise"),
];

/// Les quatre ambiances, chacune dans ses couleurs.
pub(super) fn ambiances<V: 'static>(
    choisie: Ambiance,
    changer: fn(&mut V, Ambiance, &mut Window, &mut Context<V>),
    cx: &mut Context<V>,
) -> impl IntoElement {
    let c = couleurs(cx);
    let mut rangee = div().flex().flex_none().gap(e(4.)).pl(e(1.));
    for (i, (ambiance, nom)) in AMBIANCES.into_iter().enumerate() {
        let teintes = Couleurs::resoudre(ambiance, ambiance == Ambiance::LaitFraise);
        let choisi = ambiance == choisie;
        rangee = rangee.child(
            Button::new(("ambiance", i))
                .accessibility_label(nom)
                .selected(choisi)
                .relative()
                .flex_none()
                .size(e(11.))
                .rounded_full()
                .bg(teintes.b2)
                .when(!choisi, |b| b.shadow(vec![contour(c.filet, px(1.))]))
                .when(choisi, |b| b.child(anneau_choix(e(5.5), c)))
                .cursor_pointer()
                .tooltip(infobulle(nom))
                .focus_visible(|s| s.shadow(c.focus()))
                .child(icone_pleine("vague", teintes.accent).size(e(11.)))
                .on_click(cx.listener(move |vue, _, window, cx| {
                    changer(vue, ambiance, window, cx);
                })),
        );
    }
    rangee
}
