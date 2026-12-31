//! Ligne de message et séparateur de date.

use std::{ops::Range, rc::Rc};

use gpui_kit::{
    AnyElement, App, ClipboardItem, ElementId, FontStyle, FontWeight, HighlightStyle, Hsla,
    ImageSource, InteractiveElement as _, InteractiveText, ObjectFit, Pixels, Role, SharedString,
    StyledText, UnderlineStyle, Window, base::Button, div, prelude::*, px,
};
use protocole::IdUtilisateur;

use super::{Avatar, BoutonIcone, Changement, ImageAnimee, Typo, icone, icone_pleine, infobulle};
use crate::{
    jetons::{self, e},
    markdown::{Bloc, Mention, Texte, lien_sur},
    ressources::police_code,
    theme::{Couleurs, couleurs},
};

/// Taille maximale d'une image ou d'une vidéo dans la discussion.
const PIECE_MAX: (f32, f32) = (500., 281.);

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
    /// Partira tout seul au retour du réseau.
    Attente,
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
    /// Montrer le texte caché.
    Reveler,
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
    reactions: Vec<AnyElement>,
    envoi: Envoi,
    refus: Option<SharedString>,
    modifie: bool,
    modifie_le: Option<SharedString>,
    groupe: bool,
    revele: bool,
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
            modifie_le: None,
            groupe: false,
            revele: false,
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

    /// Une [`Reaction`](super::Reaction), ou une pastille à soi.
    pub fn reaction(mut self, reaction: impl IntoElement) -> Self {
        self.reactions.push(reaction.into_any_element());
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

    /// Quand, pour l'infobulle de « (modifié) ».
    pub fn modifie_le(mut self, quand: impl Into<SharedString>) -> Self {
        self.modifie_le = Some(quand.into());
        self
    }

    /// Suite d'un message de la même personne : ni avatar ni nom, l'heure au survol.
    pub fn groupe(mut self, groupe: bool) -> Self {
        self.groupe = groupe;
        self
    }

    /// Le texte caché a été demandé.
    pub fn revele(mut self, revele: bool) -> Self {
        self.revele = revele;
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

        let heure: SharedString = match self.envoi {
            Envoi::EnCours => "Envoi en cours".into(),
            _ => self.heure.clone(),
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

        // « (modifié) » termine le dernier paragraphe, sinon prend sa ligne.
        let modifie = self
            .modifie
            .then(|| self.modifie_le.clone().unwrap_or_else(|| "Message modifié".into()));
        let en_ligne = matches!(self.corps.last(), Some(Bloc::Paragraphe(_)));
        let dernier = self.corps.len().saturating_sub(1);
        let lecture = Lecture { moi: self.moi, revele: self.revele, c };
        let mut corps = self
            .corps
            .iter()
            .enumerate()
            .map(|(i, bloc)| {
                let suite = modifie.clone().filter(|_| en_ligne && i == dernier);
                dessiner_bloc(i, bloc, suite, lecture, cx)
            })
            .collect::<Vec<_>>();
        if let Some(quand) = modifie.filter(|_| !en_ligne) {
            corps.push(
                div()
                    .id("modifie")
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.discret)
                    .tooltip(infobulle(quand))
                    .child("(modifié)")
                    .into_any_element(),
            );
        }
        if !self.revele && self.corps.iter().any(masque) {
            corps.push(
                div()
                    .flex()
                    .child({
                        let (halo, texte) = (c.focus(), c.texte);
                        Button::new("reveler")
                            .accessibility_label("Révéler")
                            .cursor_pointer()
                            .rounded(jetons::RAYON_PETIT)
                            .taille(jetons::TEXTE_SECONDAIRE)
                            .text_color(c.discret)
                            .hover(move |s| s.text_color(texte))
                            .focus_visible(move |s| s.shadow(halo))
                            .child("Révéler")
                            .on_click(demander(ActionMessage::Reveler))
                    })
                    .into_any_element(),
            );
        }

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

        let attente = (self.envoi == Envoi::Attente).then(|| {
            div()
                .flex()
                .items_center()
                .gap(e(2.))
                .mt(e(1.))
                .taille(jetons::TEXTE_SECONDAIRE)
                .text_color(c.discret)
                .child(icone("clock", c.discret).size(e(3.75)))
                .child("Partira tout seul au retour du réseau")
        });
        let echec = (self.envoi == Envoi::Echec).then(|| {
            // Deux liens soulignés à la suite de la raison (maquette 26).
            let halo = c.focus();
            let lien = |id: &'static str, texte: &'static str, action: ActionMessage| {
                let demander = demander(action);
                Button::new(id)
                    .accessibility_label(texte)
                    .cursor_pointer()
                    .rounded(jetons::RAYON_PETIT)
                    .font_weight(FontWeight::BOLD)
                    .underline()
                    .focus_visible({
                        let halo = halo.clone();
                        move |s| s.shadow(halo)
                    })
                    .child(texte)
                    .on_click(demander)
            };
            div()
                .flex()
                .flex_wrap()
                .min_w_0()
                .max_w_full()
                .items_center()
                .gap(e(2.))
                .mt(e(1.))
                .taille(jetons::TEXTE_SECONDAIRE)
                .text_color(c.erreur)
                .child(icone_pleine("warning-circle", c.erreur).size(e(4.)))
                .child(
                    div()
                        .min_w_0()
                        .max_w_full()
                        .child(self.refus.unwrap_or_else(|| "Pas envoyé.".into())),
                )
                .child(lien("reessayer", "Réessayer", ActionMessage::Reessayer))
                .child(lien("abandonner", "Supprimer", ActionMessage::Abandonner))
        });

        const SURVOL: &str = "message";
        let groupe = self.groupe;
        let marge = if groupe {
            // La colonne de l'avatar : l'heure n'apparaît qu'au survol.
            div()
                .flex()
                .flex_none()
                .justify_center()
                .w(e(10.))
                .taille(jetons::TEXTE_PASTILLE)
                .text_color(c.discret)
                .invisible()
                .group_hover(SURVOL, |s| s.visible())
                .child(self.heure)
                .into_any_element()
        } else {
            Avatar::new(e(10.), self.auteur.image).into_any_element()
        };

        div()
            .id(self.id)
            .group(SURVOL)
            .relative()
            .flex()
            .flex_none()
            .items_start()
            .gap(e(4.))
            .w_full()
            .px(e(6.))
            .map(|d| match (mentionne, groupe) {
                (true, _) => d
                    .mt(e(if groupe { 0.5 } else { 3. }))
                    .py(e(2.5))
                    .bg(c.fond_mention)
                    .child(div().absolute().left_0().top_0().bottom_0().w(px(3.)).bg(c.anneau)),
                (false, true) => d.mt(e(1.)),
                (false, false) => d.mt(e(5.)),
            })
            .child(marge)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .flex_1()
                    .min_w_0()
                    .children(reponse)
                    .children((!groupe).then_some(entete))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(e(1.))
                            .w_full()
                            .when(matches!(self.envoi, Envoi::EnCours | Envoi::Attente), |d| {
                                d.opacity(0.55)
                            })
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
                    .children(attente)
                    .children(echec),
            )
    }
}

/// Le texte d'un message hors du fil : boîte de réception.
pub fn corps(blocs: &[Bloc], moi: Option<IdUtilisateur>, cx: &App) -> impl IntoElement + use<> {
    let lecture = Lecture { moi, revele: false, c: couleurs(cx) };
    div()
        .flex()
        .flex_col()
        .children(blocs.iter().enumerate().map(|(i, b)| dessiner_bloc(i, b, None, lecture, cx)))
}

/// Comment lire le texte d'un message.
#[derive(Clone, Copy)]
struct Lecture {
    moi: Option<IdUtilisateur>,
    revele: bool,
    c: Couleurs,
}

fn masque(bloc: &Bloc) -> bool {
    match bloc {
        Bloc::Paragraphe(t) | Bloc::Citation(t) | Bloc::Element { texte: t, .. } => {
            t.marques.iter().any(|(_, m)| m.masque)
        }
        Bloc::Code(_) => false,
    }
}

fn dessiner_bloc(
    i: usize,
    bloc: &Bloc,
    suite: Option<SharedString>,
    lecture: Lecture,
    cx: &App,
) -> AnyElement {
    let c = lecture.c;
    match bloc {
        Bloc::Paragraphe(texte) => {
            div().w_full().child(dessiner_texte(i, texte, suite, lecture, cx)).into_any_element()
        }
        Bloc::Citation(texte) => div()
            .w_full()
            .pl(e(3.))
            .border_l_2()
            .border_color(c.b4)
            .text_color(c.secondaire)
            .child(dessiner_texte(i, texte, None, lecture, cx))
            .into_any_element(),
        Bloc::Element { niveau, puce, texte } => div()
            .flex()
            .gap(e(2.))
            .w_full()
            .pl(e(5. * f32::from(*niveau)))
            .child(div().flex_none().min_w(e(4.)).text_color(c.discret).child(puce.clone()))
            .child(div().flex_1().min_w_0().child(dessiner_texte(i, texte, None, lecture, cx)))
            .into_any_element(),
        Bloc::Code(code) => div()
            .relative()
            .w_full()
            .min_h(e(10.))
            .pl(e(3.))
            .pr(e(12.))
            .py(e(2.))
            .rounded(jetons::RAYON_LIGNE)
            .bg(c.b1)
            .font_family(police_code(cx))
            .taille(jetons::TEXTE_SECONDAIRE)
            .child(code.clone())
            .child(div().absolute().top(e(1.)).right(e(1.)).child({
                let code = code.clone();
                BoutonIcone::new(("copier", i), "copy", "Copier le code").on_click(
                    move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(code.clone())),
                )
            }))
            .into_any_element(),
    }
}

/// Texte stylé. Les liens s'ouvrent au clic, après une seconde vérification de l'adresse, et
/// l'infobulle montre où ils mènent vraiment.
fn dessiner_texte(
    i: usize,
    texte: &Texte,
    modifie: Option<SharedString>,
    Lecture { moi, revele, c }: Lecture,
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
        if marque.masque {
            style.background_color = Some(c.b1);
            // Caché : l'encre a la couleur du fond.
            if !revele {
                style.color = Some(c.b1);
            }
        }
        styles.push((plage.clone(), style));
    }
    let mut contenu = texte.contenu.clone();
    let mut bulles: Vec<(Range<usize>, SharedString)> =
        liens.iter().map(|(plage, url)| (plage.clone(), url.clone().into())).collect();
    if let Some(quand) = modifie {
        let debut = contenu.len();
        contenu.push_str(" (modifié)");
        let style = HighlightStyle { color: Some(c.discret), ..Default::default() };
        styles.push((debut..contenu.len(), style));
        bulles.push((debut..contenu.len(), quand));
    }
    let styled =
        StyledText::new(contenu).with_highlights(styles).with_font_family_overrides(polices);
    if bulles.is_empty() {
        return styled.into_any_element();
    }
    // shortcut: les liens s'ouvrent à la souris seulement ; au clavier, il faudra les proposer
    // dans les actions du message quand les écrans auront une sélection de message.
    let plages = liens.iter().map(|(plage, _)| plage.clone()).collect();
    let cibles = liens;
    InteractiveText::new(("texte", i), styled)
        .on_click(plages, move |rang, _, cx| {
            if let Some((_, url)) = cibles.get(rang).filter(|(_, url)| lien_sur(url)) {
                cx.open_url(url);
            }
        })
        .tooltip(move |position, window, cx| {
            let (_, texte) = bulles.iter().find(|(plage, _)| plage.contains(&position))?;
            Some(infobulle(texte.clone())(window, cx))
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
        assert_eq!(cadre(1920, 1080), (px(500.), px(281.)));
        assert_eq!(cadre(1080, 1920), (px(158.), px(281.)));
        assert_eq!(cadre(200, 100), (px(200.), px(100.)));
        assert_eq!(cadre(0, 0), (px(500.), px(281.)));
    }
}
