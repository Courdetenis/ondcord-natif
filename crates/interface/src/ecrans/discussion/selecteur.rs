//! Le sélecteur sous le champ : onglets, émojis et stickers fournis.

use std::sync::Arc;

use gpui_kit::{
    AnyElement, App, AssetSource as _, Context, FontWeight, Image, ImageFormat, ImageSource,
    ObjectFit, SharedString, Window, base::Button, div, img, prelude::*, rgb,
};
use protocole::Couleur;

use super::{
    Discussion,
    emojis::{self, Emoji},
    fil::{Genre, Piece},
    panneaux::Panneau,
};
use crate::{
    Ressources,
    composants::*,
    etat::image_serveur,
    jetons::{self, e},
    preferences::{modifier, preferences},
    theme::couleurs,
};

/// Récents gardés : une rangée.
const RECENTS: usize = 9;

/// Les stickers fournis avec l'application : fichier, nom, couleur de fond.
const STICKERS: [(&str, &str, u32); 9] = [
    ("gg", "GG", Couleur::Orange.rvb()),
    ("rage", "Rage", Couleur::Rose.rvb()),
    ("dodo", "Dodo", Couleur::Violet.rvb()),
    ("miaou", "Miaou", Couleur::Jaune.rvb()),
    ("chut", "Chut", Couleur::Turquoise.rvb()),
    ("bzz", "Bzz", Couleur::Ciel.rvb()),
    ("pousse", "Frais", jetons::STICKER_CITRON),
    ("intello", "En fait", Couleur::Creme.rvb()),
    ("chic", "Chic", Couleur::Rose.rvb()),
];

/// Le sticker comme une image à envoyer. Rien s'il manque au binaire.
fn sticker(fichier: &str, nom: &str) -> Option<Piece> {
    let octets = Ressources.load(&format!("stickers/{fichier}.png")).ok()??;
    // Largeur et hauteur d'un PNG : à leur place dans son en-tête.
    let cote = |debut: usize| {
        octets.get(debut..debut + 4).and_then(|o| o.try_into().ok()).map(u32::from_be_bytes)
    };
    let (largeur, hauteur) = (cote(16)?, cote(20)?);
    let image = Arc::new(Image::from_bytes(ImageFormat::Png, octets.to_vec()));
    Some(Piece {
        nom: format!("{nom}.png").into(),
        genre: Genre::Image,
        source: Some(ImageSource::Image(image.clone())),
        chemin: None,
        octets: image.bytes.len() as u64,
        image: Some(image),
        fichier: None,
        largeur,
        hauteur,
        duree_ms: 0,
    })
}

/// Retient ce choix en tête des récents.
pub(super) fn retenir(car: &str, cx: &mut App) {
    modifier(cx, |p| {
        p.emojis_recents.retain(|r| r != car);
        p.emojis_recents.insert(0, car.to_string());
        p.emojis_recents.truncate(RECENTS);
    });
}

/// Les derniers choisis, complétés par les plus courants.
pub(super) fn recents(combien: usize, cx: &App) -> Vec<&'static Emoji> {
    let gardes = preferences(cx).emojis_recents;
    let mut liste: Vec<&'static Emoji> = Vec::with_capacity(combien);
    for car in gardes.iter().map(String::as_str).chain(emojis::RAPIDES) {
        if liste.len() < combien
            && !liste.iter().any(|e| e.car == car)
            && let Some(emoji) = emojis::EMOJIS.iter().find(|e| e.car == car)
        {
            liste.push(emoji);
        }
    }
    liste
}

impl Discussion {
    /// GIF, Stickers, Émojis en haut du sélecteur.
    pub(super) fn onglets(&self, actif: Panneau, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let onglets = [
            ("onglet-gif", "GIF", Panneau::Gif),
            ("onglet-stickers", "Stickers", Panneau::Autocollant),
            ("onglet-emojis", "Émojis", Panneau::Emoji),
        ];
        div()
            .flex()
            .flex_none()
            .gap(e(1.))
            .children(onglets.map(|(id, nom, panneau)| {
                let halo = c.focus();
                let vue = cx.entity();
                Button::new(id)
                    .accessibility_label(nom)
                    .flex()
                    .items_center()
                    .h(jetons::CONTROLE)
                    .px(e(3.5))
                    .rounded(jetons::RAYON_LIGNE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .hover(|s| s.bg(c.b3))
                    .focus_visible(|s| s.shadow(halo))
                    .when(panneau == actif, |b| b.bg(c.b3))
                    .when(panneau != actif, |b| b.text_color(c.secondaire))
                    .child(nom)
                    .on_click(move |_, window, cx| {
                        vue.update(cx, |vue, cx| vue.ouvrir_onglet(panneau, window, cx));
                    })
            }))
            .into_any_element()
    }

    pub(super) fn ouvrir_onglet(
        &mut self,
        panneau: Panneau,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cible = self.reagir;
        self.fermer_panneau(cx);
        self.panneau = Some(panneau);
        // Seuls les émojis servent à réagir.
        self.reagir = cible.filter(|_| panneau == Panneau::Emoji);
        let invite = match panneau {
            Panneau::Autocollant => "Chercher un sticker",
            _ => "Chercher un émoji",
        };
        match panneau {
            Panneau::Gif => self.ouvrir_gifs(window, cx),
            Panneau::Emoji | Panneau::Autocollant => {
                self.filtre.update(cx, |champ, cx| {
                    champ.set_placeholder(invite, window, cx);
                    champ.set_value("", window, cx);
                    champ.focus(window, cx);
                });
            }
            Panneau::Plus => {}
        }
        cx.notify();
    }

    /// Réagit au message visé, sinon écrit l'émoji dans le champ.
    pub(super) fn choisir_emoji(
        &mut self,
        car: &'static str,
        garder: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        retenir(car, cx);
        match self.reagir {
            Some(id) => self.reagir_a(id, car, cx),
            None => self.saisie.update(cx, |s, cx| s.inserer(car, window, cx)),
        }
        // Maj : le sélecteur reste ouvert pour en mettre plusieurs.
        if !garder {
            self.fermer_panneau(cx);
            window.focus(&gpui_kit::Focusable::focus_handle(&self.saisie, cx), cx);
        }
        cx.notify();
    }

    pub(super) fn emojis(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = couleurs(cx);
        let mot = self.filtre.read(cx).value().trim().to_string();
        let titre = |texte: &'static str| {
            div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.discret).child(texte)
        };
        let case = |id: (&'static str, usize), emoji: &'static Emoji, cx: &mut Context<Self>| {
            let halo = c.focus();
            let vue = cx.entity();
            Button::new(id)
                .accessibility_label(format!(":{}:", emoji.nom))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(e(11.5))
                .rounded(jetons::RAYON_LIGNE)
                .cursor_pointer()
                .hover(|s| s.bg(c.b3))
                .focus_visible(|s| s.shadow(halo))
                .child(img(emoji.image).size(e(7.)))
                .on_hover(cx.listener(move |vue, dessus: &bool, _, cx| {
                    if *dessus {
                        vue.vise = Some(emoji);
                        cx.notify();
                    }
                }))
                .on_click(move |_, window, cx| {
                    let garder = window.modifiers().shift;
                    vue.update(cx, |vue, cx| vue.choisir_emoji(emoji.car, garder, window, cx));
                })
        };
        // Les sections : la liste de chacune défile à son titre.
        let mut sections: Vec<(&'static str, &'static str, Vec<&'static Emoji>)> = Vec::new();
        if mot.is_empty() {
            sections.push(("Récents", "clock-counter-clockwise", recents(RECENTS, cx)));
            for emoji in emojis::EMOJIS {
                match sections.last_mut() {
                    Some(s) if s.0 == emoji.categorie => s.2.push(emoji),
                    _ => {
                        let icone = match emoji.categorie {
                            "Visages" => "smiley",
                            "Gestes" => "hand-waving",
                            "Animaux et nature" => "cat",
                            "Nourriture" => "pizza",
                            _ => "trophy",
                        };
                        sections.push((emoji.categorie, icone, vec![emoji]));
                    }
                }
            }
        } else {
            sections.push(("Résultats", "magnifying-glass", emojis::chercher(&mot)));
        }
        let rail: Vec<_> = sections
            .iter()
            .enumerate()
            .map(|(i, (nom, icone, _))| {
                let defile = self.defile.clone();
                let vue = cx.entity();
                BoutonIcone::new(("categorie", i), icone, *nom).on_click(move |_, _, cx| {
                    defile.scroll_to_top_of_item(i);
                    vue.update(cx, |_, cx| cx.notify());
                })
            })
            .collect();
        let vide = sections.iter().all(|s| s.2.is_empty());
        let blocs: Vec<_> = sections
            .into_iter()
            .enumerate()
            .map(|(s, (nom, _, liste))| {
                let cases: Vec<_> = liste
                    .into_iter()
                    .enumerate()
                    .map(|(i, emoji)| case(("emoji", s * 100 + i), emoji, cx))
                    .collect();
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .child(titre(nom))
                    .child(div().flex().flex_wrap().children(cases))
            })
            .collect();
        let apercu =
            self.vise.map(|emoji| {
                div().flex().items_center().gap(e(2.)).child(img(emoji.image).size(e(7.))).child(
                    div().font_weight(FontWeight::SEMIBOLD).child(format!(":{}:", emoji.nom)),
                )
            });
        vec![
            div()
                .flex_none()
                .child(Champ::new(&self.filtre).icone("magnifying-glass"))
                .into_any_element(),
            div()
                .flex()
                .gap(e(2.))
                .h(e(90.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_none()
                        .gap(e(1.))
                        .pr(e(1.5))
                        .border_r_1()
                        .border_color(c.filet)
                        .children(rail),
                )
                .child(
                    div()
                        .id("emojis")
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(e(2.))
                        .overflow_y_scroll()
                        .track_scroll(&self.defile)
                        .children(blocs)
                        .when(vide, |d| {
                            d.text_color(c.secondaire).child("Aucun émoji. Essaie un autre mot.")
                        }),
                )
                .into_any_element(),
            // Le pied va d'un bord à l'autre du sélecteur.
            div()
                .flex()
                .flex_none()
                .items_center()
                .mx(-e(3.))
                .mb(-e(3.))
                .px(e(4.))
                .h(e(13.))
                .bg(c.b1)
                .child(div().flex_1().children(apercu))
                .child(
                    div()
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .text_color(c.discret)
                        .child("Maj pour en mettre plusieurs"),
                )
                .into_any_element(),
        ]
    }

    /// Les neuf fournis, envoyés comme des images.
    pub(super) fn stickers(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let c = couleurs(cx);
        let mot = protocole::limites::cle_pseudo(self.filtre.read(cx).value().trim());
        let cartes: Vec<_> = STICKERS
            .iter()
            .enumerate()
            .filter(|(_, (_, nom, _))| protocole::limites::cle_pseudo(nom).contains(&mot))
            .filter_map(|(i, (fichier, nom, couleur))| {
                let piece = sticker(fichier, nom)?;
                let source = piece.source.clone()?;
                let halo = c.halo(c.b1, c.accent);
                let vue = cx.entity();
                let nom: SharedString = (*nom).into();
                Some(
                    Button::new(("sticker", i))
                        .accessibility_label(format!("Envoyer le sticker {nom}"))
                        .relative()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .w(e(36.))
                        .h(e(31.))
                        .rounded(jetons::RAYON_IMAGE)
                        .bg(rgb(*couleur))
                        .cursor_pointer()
                        .focus_visible(|s| s.shadow(halo.clone()))
                        .hover(|s| s.shadow(halo.clone()))
                        .child(img(source).size(e(30.)).object_fit(ObjectFit::Contain))
                        .child(
                            div()
                                .absolute()
                                .top(e(1.5))
                                .left(e(2.))
                                .taille(jetons::TEXTE_SECONDAIRE)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c.sur_accent)
                                .child(nom),
                        )
                        .on_click(move |_, _, cx| {
                            vue.update(cx, |vue, cx| {
                                vue.fermer_panneau(cx);
                                vue.envoyer("", vec![piece.clone()], cx);
                            });
                        }),
                )
            })
            .collect();
        let vide = cartes.is_empty();
        let etat = self.etat.read(cx);
        let serveur = etat.salon(self.salon).map(|s| s.serveur);
        // Après ceux du serveur, ils ne portent plus son nom.
        let siens =
            etat.client.is_some() && etat.autocollants.iter().any(|a| Some(a.serveur) == serveur);
        let serveur = etat.serveurs.iter().find(|s| Some(s.id) == serveur && !siens);
        let nom = serveur.map_or("Fournis", |s| s.nom.as_ref());
        let lieu = format!("{nom}, {} stickers", cartes.len());
        let image = serveur
            .map(|s| img(image_serveur(&s.image, cx)).size(e(4.5)).rounded(jetons::RAYON_PETIT));
        let entete = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(e(2.))
            .taille(jetons::TEXTE_SECONDAIRE)
            .text_color(c.discret)
            .children(image)
            .child(lieu);
        vec![
            div()
                .flex_none()
                .child(Champ::new(&self.filtre).icone("magnifying-glass"))
                .into_any_element(),
            entete.into_any_element(),
            div()
                .flex()
                .flex_wrap()
                .flex_none()
                .gap(e(2.))
                .children(cartes)
                .when(vide, |d| d.text_color(c.secondaire).child("Aucun sticker de ce nom."))
                .into_any_element(),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_neuf_stickers_sont_dans_le_binaire() {
        for (fichier, nom, _) in STICKERS {
            let piece = sticker(fichier, nom).expect(fichier);
            assert!(piece.largeur > 0 && piece.hauteur > 0, "{fichier}");
        }
    }
}
