//! Ligne de message et séparateur de date.

use std::{ops::Range, rc::Rc};

use gpui_kit::{
    AnyElement, App, ElementId, FontStyle, FontWeight, HighlightStyle, Hsla, ImageSource,
    InteractiveElement as _, InteractiveText, ObjectFit, Pixels, Role, SharedString, StyledText,
    UnderlineStyle, Window, base::Button, div, prelude::*, px,
};
use protocole::IdUtilisateur;

use super::{Avatar, Bouton, Changement, ImageAnimee, Reaction, Typo, icone_pleine, infobulle};
use crate::{
    jetons::{self, e},
    markdown::{Bloc, Mention, Texte, lien_sur},
    ressources::police_code,
    theme::{Couleurs, couleurs},
};

/// Taille maximale d'une image ou d'une vidéo dans la discussion.
const PIECE_MAX: (f32, f32) = (576., 324.);

/// Trait de part et d'autre d'une date : « Aujourd'hui ».
#[derive(IntoElement)]
pub struct SeparateurDate(SharedString);

impl SeparateurDate {
    pub fn new(texte: impl Into<SharedString>) -> Self {
        Self(texte.into())
    }
}

impl RenderOnce for SeparateurDate {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let filet = || div().flex_1().h(px(1.)).bg(c.filet);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(e(4.))
            .w_full()
            .px(e(6.))
            .taille(jetons::TEXTE_SECONDAIRE)
            .text_color(c.discret)
            .child(filet())
            .child(self.0)
            .child(filet())
    }
}

pub struct Auteur {
    pub nom: SharedString,
    /// Voir [`Couleurs::pseudo`].
    pub couleur: Hsla,
    pub image: Option<ImageSource>,
}

/// Pièce jointe. `largeur` et `hauteur` sont celles de `protocole::PieceJointe`, 0 si inconnues.
pub enum Piece {
    Image {
        source: ImageSource,
        nom: SharedString,
        largeur: u32,
        hauteur: u32,
    },
    Video {
        vignette: ImageSource,
        largeur: u32,
        hauteur: u32,
        duree_ms: u32,
    },
    /// GIF de KLIPY : il ne s'ouvre pas et ne se télécharge pas.
    Gif {
        image: Result<Option<ImageSource>, SharedString>,
        nom: SharedString,
        taille: (u32, u32),
    },
    /// Posé dans le fil, sans cadre : il ne s'ouvre pas non plus.
    Autocollant {
        image: Result<Option<ImageSource>, SharedString>,
        nom: SharedString,
        taille: (u32, u32),
    },
}

/// Où en est un message que l'on vient d'écrire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Envoi {
    #[default]
    Recu,
    /// Affiché avant la réponse du serveur.
    EnCours,
    Echec,
}

/// Ce que la personne demande sur un message. Les réactions ont leur propre rappel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionMessage {
    /// Ouvrir ou lire la pièce jointe de ce rang.
    Piece(usize),
    /// Aller au message auquel celui-ci répond.
    Reponse,
    Reessayer,
    Abandonner,
}

/// Un message. Le corps vient de [`crate::markdown::analyser`], appelé une fois à la réception.
#[derive(IntoElement)]
pub struct LigneMessage {
    id: ElementId,
    auteur: Auteur,
    heure: SharedString,
    corps: Rc<[Bloc]>,
    moi: Option<IdUtilisateur>,
    reponse: Option<(SharedString, Hsla, SharedString)>,
    pieces: Vec<Piece>,
    reactions: Vec<Reaction>,
    envoi: Envoi,
    refus: Option<SharedString>,
    modifie: bool,
    cite: bool,
    action: Option<Changement<ActionMessage>>,
}

impl LigneMessage {
    pub fn new(
        id: impl Into<ElementId>,
        auteur: Auteur,
        heure: impl Into<SharedString>,
        corps: impl Into<Rc<[Bloc]>>,
    ) -> Self {
        Self {
            id: id.into(),
            auteur,
            heure: heure.into(),
            corps: corps.into(),
            moi: None,
            reponse: None,
            pieces: Vec::new(),
            reactions: Vec::new(),
            envoi: Envoi::Recu,
            refus: None,
            modifie: false,
            cite: false,
            action: None,
        }
    }

    /// La personne connectée : ses mentions surlignent le message.
    pub fn moi(mut self, id: IdUtilisateur) -> Self {
        self.moi = Some(id);
        self
    }

    /// Le message cité : pseudo, couleur du pseudo, début du texte.
    pub fn reponse(
        mut self,
        nom: impl Into<SharedString>,
        couleur: Hsla,
        extrait: impl Into<SharedString>,
    ) -> Self {
        self.reponse = Some((nom.into(), couleur, extrait.into()));
        self
    }

    pub fn piece(mut self, piece: Piece) -> Self {
        self.pieces.push(piece);
        self
    }

    pub fn reaction(mut self, reaction: Reaction) -> Self {
        self.reactions.push(reaction);
        self
    }

    pub fn envoi(mut self, envoi: Envoi) -> Self {
        self.envoi = envoi;
        self
    }

    /// Pourquoi l'envoi a échoué, à la place de la phrase habituelle.
    pub fn refus(mut self, refus: Option<SharedString>) -> Self {
        self.refus = refus;
        self
    }

    pub fn modifie(mut self, modifie: bool) -> Self {
        self.modifie = modifie;
        self
    }

    /// Le serveur me compte parmi les personnes appelées, `@ici` compris.
    pub fn cite(mut self, cite: bool) -> Self {
        self.cite = cite;
        self
    }

    pub fn on_action(mut self, f: impl Fn(ActionMessage, &mut Window, &mut App) + 'static) -> Self {
        self.action = Some(Rc::new(f));
        self
    }

    fn me_mentionne(&self) -> bool {
        let textes = self.corps.iter().filter_map(|bloc| match bloc {
            Bloc::Paragraphe(t) | Bloc::Citation(t) | Bloc::Element { texte: t, .. } => Some(t),
            Bloc::Code(_) => None,
        });
        self.cite
            || textes
                .flat_map(|t| &t.marques)
                .any(|(_, m)| m.mention.is_some_and(|m| vise(m, self.moi)))
    }
}

/// `@ici` dépend de qui était connecté : seul le serveur le sait, voir [`LigneMessage::cite`].
fn vise(mention: Mention, moi: Option<IdUtilisateur>) -> bool {
    moi.is_some_and(|moi| mention == Mention::Personne(moi) || mention == Mention::Tous)
}

/// Sa place est réservée d'avance : rien ne bouge quand l'image arrive, ou n'arrive pas.
fn fixe(
    rang: usize,
    image: Result<Option<ImageSource>, SharedString>,
    nom: SharedString,
    taille: (u32, u32),
    fond: bool,
    cx: &App,
) -> impl IntoElement {
    let c = couleurs(cx);
    let (largeur, hauteur) = cadre(taille.0, taille.1);
    let (rayon, pose) = match fond {
        true => (jetons::RAYON_CONTROLE, ObjectFit::Cover),
        false => (px(0.), ObjectFit::Contain),
    };
    div()
        .id(("fixe", rang))
        .role(Role::Image)
        .aria_label(nom)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .mt(e(2.5))
        .w(largeur)
        .h(hauteur)
        .rounded(jetons::RAYON_CONTROLE)
        .when(fond || image.is_err(), |d| d.bg(c.b3))
        .overflow_hidden()
        .map(|d| match image {
            Ok(None) => d,
            Ok(Some(image)) => d.child(ImageAnimee::new(image, rayon, pose)),
            Err(raison) => d
                .p(e(3.))
                .text_center()
                .taille(jetons::TEXTE_SECONDAIRE)
                .text_color(c.secondaire)
                .child(div().w_full().child(raison)),
        })
}

impl RenderOnce for LigneMessage {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = couleurs(cx);
        let mentionne = self.me_mentionne();
        let halo = c.focus();
        let action = self.action;
        let demander = move |demande: ActionMessage| {
            let action = action.clone();
            move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| {
                if let Some(action) = &action {
                    action(demande, window, cx);
                }
            }
        };

        let reponse = self.reponse.map(|(nom, couleur, extrait)| {
            Button::new("reponse")
                .accessibility_label(format!("En réponse à {nom} : {extrait}"))
                .flex_none()
                .justify_start()
                .gap(e(1.5))
                .max_w_full()
                .pr(e(1.))
                .rounded(jetons::RAYON_LIGNE)
                .taille(jetons::TEXTE_SECONDAIRE)
                .text_color(c.discret)
                .cursor_pointer()
                .focus_visible(|s| s.shadow(halo.clone()))
                .child(div().flex_none().w(px(2.)).h(e(3.5)).bg(c.b4))
                .child(
                    div()
                        .flex_none()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(couleur)
                        .child(nom),
                )
                .child(div().min_w_0().truncate().child(extrait))
                .on_click(demander(ActionMessage::Reponse))
        });

        let heure = match self.envoi {
            Envoi::EnCours => "Envoi en cours".into(),
            _ if self.modifie => format!("{}, modifié", self.heure).into(),
            _ => self.heure,
        };
        let entete = div()
            .flex()
            .items_end()
            .gap(e(2.))
            .child(
                div().titre(jetons::TEXTE).text_color(self.auteur.couleur).child(self.auteur.nom),
            )
            .child(
                div()
                    .pb(px(1.))
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.discret)
                    .child(heure),
            );

        let corps = self
            .corps
            .iter()
            .enumerate()
            .map(|(i, bloc)| dessiner_bloc(i, bloc, self.moi, c, cx))
            .collect::<Vec<_>>();

        let pieces = self.pieces.into_iter().enumerate().map(|(i, piece)| {
            let (source, nom, (largeur, hauteur), duree_ms) = match piece {
                Piece::Image { source, nom, largeur, hauteur } => {
                    (source, format!("Ouvrir l'image {nom}"), cadre(largeur, hauteur), None)
                }
                Piece::Video { vignette, largeur, hauteur, duree_ms } => (
                    vignette,
                    format!("Lire la vidéo, {}", duree(duree_ms)),
                    cadre(largeur, hauteur),
                    Some(duree_ms),
                ),
                Piece::Gif { image, nom, taille } => {
                    return fixe(i, image, nom, taille, true, cx).into_any_element();
                }
                Piece::Autocollant { image, nom, taille } => {
                    return fixe(i, image, nom, taille, false, cx).into_any_element();
                }
            };
            Button::new(("piece", i))
                .accessibility_label(nom)
                .relative()
                .flex_none()
                .mt(e(2.5))
                .w(largeur)
                .h(hauteur)
                .rounded(jetons::RAYON_CONTROLE)
                .cursor_pointer()
                .focus_visible(|s| s.shadow(halo.clone()))
                .child(ImageAnimee::new(source, jetons::RAYON_CONTROLE, ObjectFit::Cover))
                .when_some(duree_ms, |b, ms| {
                    b.child(
                        div()
                            .absolute()
                            .left(e(3.))
                            .bottom(e(3.))
                            .flex()
                            .items_center()
                            .gap(e(2.))
                            .h(jetons::CONTROLE)
                            .pl(e(2.5))
                            .pr(e(3.5))
                            .rounded(jetons::RAYON_LIGNE)
                            .bg(c.sur_pad)
                            .text_color(c.sur_bulle)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(icone_pleine("play", c.sur_bulle))
                            .child(duree(ms)),
                    )
                })
                .on_click(demander(ActionMessage::Piece(i)))
                .into_any_element()
        });
        let pieces = pieces.collect::<Vec<_>>();

        let echec = (self.envoi == Envoi::Echec).then(|| {
            div()
                .flex()
                .items_center()
                .gap(e(2.))
                .mt(e(2.))
                .taille(jetons::TEXTE_SECONDAIRE)
                .text_color(c.erreur)
                .child(self.refus.unwrap_or_else(|| {
                    "Message non envoyé. Vérifie ta connexion, puis réessaie.".into()
                }))
                .child(
                    Bouton::new("reessayer", "Réessayer")
                        .on_click(demander(ActionMessage::Reessayer)),
                )
                .child(
                    Bouton::new("abandonner", "Supprimer")
                        .on_click(demander(ActionMessage::Abandonner)),
                )
        });

        div()
            .id(self.id)
            .flex()
            .flex_none()
            .items_start()
            .gap(e(4.))
            .w_full()
            .px(e(6.))
            .map(
                |d| {
                    if mentionne { d.mt(e(3.)).py(e(2.5)).bg(c.fond_mention) } else { d.mt(e(5.)) }
                },
            )
            .child(Avatar::new(e(10.), self.auteur.image))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .flex_1()
                    .min_w_0()
                    .children(reponse)
                    .child(entete)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(e(1.))
                            .w_full()
                            .when(self.envoi == Envoi::EnCours, |d| d.opacity(0.55))
                            .children(corps),
                    )
                    .children(pieces)
                    .when(!self.reactions.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(e(1.5))
                                .mt(e(2.5))
                                .children(self.reactions),
                        )
                    })
                    .children(echec),
            )
    }
}

fn dessiner_bloc(
    i: usize,
    bloc: &Bloc,
    moi: Option<IdUtilisateur>,
    c: Couleurs,
    cx: &App,
) -> AnyElement {
    match bloc {
        Bloc::Paragraphe(texte) => {
            div().w_full().child(dessiner_texte(i, texte, moi, c, cx)).into_any_element()
        }
        Bloc::Citation(texte) => div()
            .w_full()
            .pl(e(3.))
            .border_l_2()
            .border_color(c.b4)
            .text_color(c.secondaire)
            .child(dessiner_texte(i, texte, moi, c, cx))
            .into_any_element(),
        Bloc::Element { niveau, puce, texte } => div()
            .flex()
            .gap(e(2.))
            .w_full()
            .pl(e(5. * f32::from(*niveau)))
            .child(div().flex_none().min_w(e(4.)).text_color(c.discret).child(puce.clone()))
            .child(div().flex_1().min_w_0().child(dessiner_texte(i, texte, moi, c, cx)))
            .into_any_element(),
        Bloc::Code(code) => div()
            .w_full()
            .px(e(3.))
            .py(e(2.))
            .rounded(jetons::RAYON_LIGNE)
            .bg(c.b1)
            .font_family(police_code(cx))
            .taille(jetons::TEXTE_SECONDAIRE)
            .child(code.clone())
            .into_any_element(),
    }
}

/// Texte stylé. Les liens s'ouvrent au clic, après une seconde vérification de l'adresse, et
/// l'infobulle montre où ils mènent vraiment.
fn dessiner_texte(
    i: usize,
    texte: &Texte,
    moi: Option<IdUtilisateur>,
    c: Couleurs,
    cx: &App,
) -> AnyElement {
    let mut styles = Vec::with_capacity(texte.marques.len());
    let mut polices = Vec::new();
    let mut liens: Vec<(Range<usize>, String)> = Vec::new();
    for (plage, marque) in &texte.marques {
        let mut style = HighlightStyle::default();
        if marque.gras || marque.mention.is_some() {
            style.font_weight = Some(FontWeight::SEMIBOLD);
        }
        if marque.italique {
            style.font_style = Some(FontStyle::Italic);
        }
        if marque.code {
            style.background_color = Some(c.b1);
            polices.push((plage.clone(), police_code(cx)));
        }
        // La pastille : jaune si elle m'appelle, couleur d'accent sinon.
        if let Some(mention) = marque.mention {
            style.background_color = Some(if vise(mention, moi) {
                c.voix.opacity(0.24)
            } else {
                c.accent.opacity(0.24)
            });
        }
        if let Some(url) = &marque.lien {
            // En clair, l'accent est trop pâle pour du texte.
            let couleur = if c.clair { c.accent_fort() } else { c.accent };
            style.color = Some(couleur);
            style.underline =
                Some(UnderlineStyle { color: Some(couleur), thickness: px(1.), wavy: false });
            liens.push((plage.clone(), url.clone()));
        }
        styles.push((plage.clone(), style));
    }
    let styled = StyledText::new(texte.contenu.clone())
        .with_highlights(styles)
        .with_font_family_overrides(polices);
    if liens.is_empty() {
        return styled.into_any_element();
    }
    // shortcut: les liens s'ouvrent à la souris seulement ; au clavier, il faudra les proposer
    // dans les actions du message quand les écrans auront une sélection de message.
    let plages = liens.iter().map(|(plage, _)| plage.clone()).collect();
    let adresses: Rc<[(Range<usize>, String)]> = liens.into();
    let cibles = adresses.clone();
    InteractiveText::new(("texte", i), styled)
        .on_click(plages, move |rang, _, cx| {
            if let Some((_, url)) = cibles.get(rang).filter(|(_, url)| lien_sur(url)) {
                cx.open_url(url);
            }
        })
        .tooltip(move |position, window, cx| {
            let (_, url) = adresses.iter().find(|(plage, _)| plage.contains(&position))?;
            Some(infobulle(url.clone())(window, cx))
        })
        .into_any_element()
}

/// Réduit une image à la place disponible sans la déformer ni l'agrandir.
fn cadre(largeur: u32, hauteur: u32) -> (Pixels, Pixels) {
    let (max_l, max_h) = PIECE_MAX;
    if largeur == 0 || hauteur == 0 {
        return (px(max_l), px(max_h));
    }
    let (l, h) = (largeur as f32, hauteur as f32);
    let echelle = (max_l / l).min(max_h / h).min(1.);
    (px((l * echelle).round()), px((h * echelle).round()))
}

/// `0:14`, `12:05`, `1:02:03`.
pub fn duree(ms: u32) -> String {
    let s = ms / 1000;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durees_et_cadres() {
        assert_eq!(duree(14_400), "0:14");
        assert_eq!(duree(725_000), "12:05");
        assert_eq!(duree(3_723_000), "1:02:03");
        assert_eq!(cadre(1920, 1080), (px(576.), px(324.)));
        assert_eq!(cadre(1080, 1920), (px(182.), px(324.)));
        assert_eq!(cadre(200, 100), (px(200.), px(100.)));
        assert_eq!(cadre(0, 0), (px(576.), px(324.)));
    }
}
