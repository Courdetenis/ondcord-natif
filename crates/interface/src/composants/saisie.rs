//! Champ d'écriture d'un salon : plusieurs lignes, Entrée envoie, Maj+Entrée va à la ligne.

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, EntityInputHandler as _, EventEmitter,
    FocusHandle, Focusable, FontWeight, ImageSource, Render, Role, SharedString, Subscription,
    Window,
    base::{
        Button,
        input::{
            Enter, Escape, IndentInline, InputAccessibility, InputEditorStyle, InputEvent,
            MoveDown, MoveUp, OutdentInline, Textarea, TextareaState,
        },
    },
    div,
    prelude::*,
    px,
};
use protocole::{
    IdUtilisateur,
    limites::{MESSAGE_MAX, cle_pseudo},
};

use super::{Avatar, BoutonIcone, Typo, icone};
use crate::{
    jetons::{self, e},
    theme::{contour, couleurs, filet_interieur},
};

/// À partir de là, le compteur de caractères s'affiche.
const COMPTEUR_DES: usize = MESSAGE_MAX - 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvenementSaisie {
    /// Texte non vide, d'au plus `MESSAGE_MAX` caractères. Le champ est déjà vidé.
    Envoyer(String),
    /// Le texte vient de changer : à signaler aux autres, sans le faire à chaque frappe.
    Ecrit,
    Joindre,
    Gif,
    Autocollant,
    Emoji,
}

/// Une personne que « @ » propose.
#[derive(Debug, Clone, PartialEq)]
pub struct Mentionnable {
    pub id: IdUtilisateur,
    pub nom: SharedString,
    pub en_ligne: bool,
}

/// Ce que l'écran pose au-dessus du texte, dans le même cadre : réponse, pièces jointes.
type Haut = Rc<dyn Fn(&mut Window, &mut App) -> Vec<AnyElement>>;

type Portrait = Rc<dyn Fn(IdUtilisateur, &mut Window, &mut App) -> Option<ImageSource>>;

/// Une ligne de la liste « Mentionner ».
#[derive(Debug, Clone, PartialEq)]
enum Proposition {
    Personne(Mentionnable),
    Tous,
    Ici,
}

impl Proposition {
    /// Ce qui s'écrit après le « @ ».
    fn cle(&self) -> String {
        match self {
            Self::Personne(p) => cle_pseudo(&p.nom),
            Self::Tous => "tous".into(),
            Self::Ici => "ici".into(),
        }
    }
}

/// Le « @mot » qui se termine au curseur : sa position et ce qui est tapé après le « @ ».
fn jeton(texte: &str, curseur: usize) -> Option<(usize, &str)> {
    let avant = texte.get(..curseur)?;
    let pseudo = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
    let debut = avant.trim_end_matches(pseudo).len().checked_sub(1)?;
    let mot = avant.get(debut..)?.strip_prefix('@')?;
    // Une adresse e-mail n'appelle personne.
    let colle = avant[..debut].chars().next_back().is_some_and(|c| pseudo(c) || c == '<');
    (!colle).then_some((debut, mot))
}

/// Ceux dont le pseudo commence par `mot`, puis ceux qui le contiennent, sans accent ni casse ;
/// puis `@tous` et `@ici`.
fn propositions(membres: &[Mentionnable], mot: &str) -> Vec<Proposition> {
    let mot = cle_pseudo(mot);
    let (mut trouves, contiennent): (Vec<_>, Vec<_>) = membres
        .iter()
        .map(|m| (cle_pseudo(&m.nom), m))
        .filter(|(cle, _)| cle.contains(&mot))
        .partition(|(cle, _)| cle.starts_with(&mot));
    trouves.extend(contiennent);
    let mut liste: Vec<_> =
        trouves.into_iter().map(|(_, m)| Proposition::Personne(m.clone())).collect();
    let groupes = [Proposition::Tous, Proposition::Ici];
    liste.extend(groupes.into_iter().filter(|g| !membres.is_empty() && g.cle().starts_with(&mot)));
    liste
}

pub struct Saisie {
    etat: Entity<TextareaState>,
    membres: Vec<Mentionnable>,
    portrait: Option<Portrait>,
    haut: Option<Haut>,
    /// Ligne en couleur de la liste.
    choix: usize,
    /// Le « @ » dont Échap a fermé la liste.
    ignore: Option<usize>,
    ecrivent: Vec<SharedString>,
    /// L'icône de l'outil dont le sélecteur est ouvert.
    ouvert: Option<&'static str>,
    /// Le serveur ne répond plus.
    coupe: bool,
    longueur: usize,
    _abonnement: Subscription,
}

impl EventEmitter<EvenementSaisie> for Saisie {}

impl Focusable for Saisie {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.etat.focus_handle(cx)
    }
}

impl Saisie {
    pub fn new(
        indication: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let indication = indication.into();
        let etat = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(indication)
                .auto_grow(1, 8)
                .submit_on_enter(true)
        });
        let _abonnement =
            cx.subscribe_in(&etat, window, |saisie, etat, evenement, window, cx| match evenement {
                InputEvent::PressEnter { shift: false, .. } => saisie.envoyer(window, cx),
                InputEvent::Change => {
                    saisie.choix = 0;
                    // Le « @ » ignoré a disparu : le prochain proposera de nouveau.
                    let texte = etat.read(cx).value();
                    if saisie.ignore.is_some_and(|i| texte.as_bytes().get(i) != Some(&b'@')) {
                        saisie.ignore = None;
                    }
                    saisie.longueur = etat.read(cx).value().chars().count();
                    if saisie.longueur > 0 {
                        cx.emit(EvenementSaisie::Ecrit);
                    }
                    cx.notify();
                }
                InputEvent::Focus | InputEvent::Blur => cx.notify(),
                InputEvent::PressEnter { .. } => {}
            });
        Self {
            etat,
            membres: Vec::new(),
            portrait: None,
            haut: None,
            choix: 0,
            ignore: None,
            ecrivent: Vec::new(),
            ouvert: None,
            coupe: false,
            longueur: 0,
            _abonnement,
        }
    }

    /// Les personnes qui voient le salon, et de quoi dessiner leur avatar.
    pub fn mentions(
        &mut self,
        membres: Vec<Mentionnable>,
        portrait: impl Fn(IdUtilisateur, &mut Window, &mut App) -> Option<ImageSource> + 'static,
        cx: &mut Context<Self>,
    ) {
        self.portrait = Some(Rc::new(portrait));
        if self.membres != membres {
            self.membres = membres;
            cx.notify();
        }
    }

    pub fn au_dessus(&mut self, haut: impl Fn(&mut Window, &mut App) -> Vec<AnyElement> + 'static) {
        self.haut = Some(Rc::new(haut));
    }

    /// Vrai quand la liste « Mentionner » est ouverte : sa position et ses lignes.
    fn liste(&self, cx: &App) -> Option<(usize, Vec<Proposition>)> {
        let etat = self.etat.read(cx);
        let texte = etat.value();
        let (debut, mot) = jeton(&texte, etat.cursor())?;
        if self.ignore == Some(debut) {
            return None;
        }
        let liste = propositions(&self.membres, mot);
        (!liste.is_empty()).then_some((debut, liste))
    }

    /// Remplace le « @mot » par la proposition de ce rang.
    fn choisir(&mut self, rang: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((debut, liste)) = self.liste(cx) else { return };
        let Some(choisie) = liste.get(rang) else { return };
        let ecrit = format!("@{} ", choisie.cle());
        self.etat.update(cx, |etat, cx| {
            let texte = etat.value();
            let utf16 = |octet: usize| texte[..octet].encode_utf16().count();
            let plage = utf16(debut)..utf16(etat.cursor());
            etat.replace_text_in_range(Some(plage), &ecrit, window, cx);
        });
        window.focus(&self.etat.focus_handle(cx), cx);
        cx.notify();
    }

    /// Flèche haut ou bas. Faux si la liste est fermée : le curseur bouge alors.
    fn deplacer(&mut self, avance: bool, cx: &mut Context<Self>) -> bool {
        let Some((_, liste)) = self.liste(cx) else { return false };
        let n = liste.len();
        self.choix = (self.choix.min(n - 1) + if avance { 1 } else { n - 1 }) % n;
        cx.notify();
        true
    }

    fn valider_choix(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let ouverte = self.liste(cx).is_some();
        if ouverte {
            self.choisir(self.choix, window, cx);
        }
        ouverte
    }

    fn liste_dessinee(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (_, liste) = self.liste(cx)?;
        let c = couleurs(cx);
        let choix = self.choix.min(liste.len() - 1);
        let tous = self.membres.len();
        let ici = self.membres.iter().filter(|m| m.en_ligne).count();
        let mut lignes = Vec::with_capacity(liste.len() + 1);
        let mut personnes = false;
        for (i, proposition) in liste.into_iter().enumerate() {
            let choisie = i == choix;
            let discret = if choisie { c.sur_accent } else { c.discret };
            let (debut, texte, detail) = match &proposition {
                Proposition::Personne(p) => {
                    let image = self.portrait.clone().and_then(|f| f(p.id, window, cx));
                    let avatar = Avatar::new(e(7.), image).into_any_element();
                    (avatar, p.nom.clone(), format!("@{}", proposition.cle()))
                }
                groupe => {
                    let (dessin, detail) = match groupe {
                        Proposition::Tous => ("megaphone", format!("{tous} personnes")),
                        _ => ("wifi-high", format!("{ici} en ligne")),
                    };
                    let couleur = if choisie { c.sur_accent } else { c.texte };
                    let dessin = div()
                        .flex()
                        .justify_center()
                        .w(e(7.))
                        .child(icone(dessin, couleur))
                        .into_any_element();
                    (dessin, format!("@{}", groupe.cle()).into(), detail)
                }
            };
            // Un filet entre les personnes et les groupes.
            let groupe = !matches!(proposition, Proposition::Personne(_));
            if !groupe {
                personnes = true;
            } else if std::mem::take(&mut personnes) {
                lignes.push(div().my(e(1.)).mx(e(1.)).h(px(1.)).bg(c.filet).into_any_element());
            }
            let vue = cx.entity();
            lignes.push(
                Button::new(("mention", i))
                    .accessibility_label(format!("Mentionner {texte}, {detail}"))
                    .flex()
                    .flex_none()
                    .justify_start()
                    .items_center()
                    .gap(e(3.))
                    .w_full()
                    .h(e(11.))
                    .px(e(2.5))
                    .rounded(jetons::RAYON_LIGNE)
                    .cursor_pointer()
                    .when(choisie, |b| b.bg(c.accent).text_color(c.sur_accent))
                    .child(debut)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(texte),
                    )
                    .child(div().taille(jetons::TEXTE_SECONDAIRE).text_color(discret).child(detail))
                    .on_hover(cx.listener(move |s, dessus: &bool, _, cx| {
                        if *dessus && s.choix != i {
                            s.choix = i;
                            cx.notify();
                        }
                    }))
                    .on_click(move |_, window, cx| {
                        vue.update(cx, |s, cx| s.choisir(i, window, cx));
                    })
                    .into_any_element(),
            );
        }
        let mut ombre = contour(c.ombre.opacity(0.5), px(0.));
        ombre.offset.y = e(2.);
        ombre.blur_radius = e(6.);
        Some(
            div()
                .id("mentions")
                .role(Role::ListBox)
                .aria_label("Mentionner")
                .occlude()
                .absolute()
                .bottom_full()
                .right(e(3.))
                // Au-dessus de la ligne écrite, par-dessus les pièces jointes.
                .mb(e(3.))
                .flex()
                .flex_col()
                .w(e(90.))
                // Panneau étroit : la liste garde les marges du champ.
                .max_w(gpui_kit::relative(0.9))
                .max_h(e(122.))
                .overflow_y_scroll()
                .p(e(1.5))
                .rounded(jetons::RAYON_CONTROLE)
                .bg(c.b1)
                .shadow(vec![ombre, contour(c.filet, px(1.))])
                .child(
                    div()
                        .px(e(2.5))
                        .py(e(1.))
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .text_color(c.discret)
                        .child("Mentionner"),
                )
                .children(lignes)
                .into_any_element(),
        )
    }

    /// Le texte en cours, pour le garder en changeant de salon.
    pub fn texte(&self, cx: &App) -> SharedString {
        self.etat.read(cx).value()
    }

    pub fn definir_texte(&mut self, texte: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.longueur = texte.chars().count();
        self.etat.update(cx, |etat, cx| etat.set_value(texte.to_string(), window, cx));
        cx.notify();
    }

    /// Au curseur, comme si c'était tapé : émoji choisi dans la liste.
    pub fn inserer(&mut self, texte: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.etat.update(cx, |etat, cx| etat.insert(texte.to_string(), window, cx));
        self.longueur = self.etat.read(cx).value().chars().count();
        cx.notify();
    }

    /// Pendant une coupure, le champ dit ce que deviennent les messages.
    pub fn coupe(&mut self, coupe: bool, cx: &mut Context<Self>) {
        if self.coupe != coupe {
            self.coupe = coupe;
            cx.notify();
        }
    }

    pub fn ouvert(&mut self, outil: Option<&'static str>, cx: &mut Context<Self>) {
        if self.ouvert != outil {
            self.ouvert = outil;
            cx.notify();
        }
    }

    /// Les personnes en train d'écrire.
    pub fn ecrivent(&mut self, noms: Vec<SharedString>, cx: &mut Context<Self>) {
        if self.ecrivent != noms {
            self.ecrivent = noms;
            cx.notify();
        }
    }

    fn envoyer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let valeur = self.etat.read(cx).value();
        // Un message trop long reste dans le champ : rien n'est coupé en silence.
        if valeur.trim().is_empty() || valeur.chars().count() > MESSAGE_MAX {
            return;
        }
        let texte = valeur.trim_start_matches('\n').trim_end().to_string();
        self.definir_texte("", window, cx);
        cx.emit(EvenementSaisie::Envoyer(texte));
    }

    fn outil(
        &self,
        icone: &'static str,
        nom: &'static str,
        evenement: EvenementSaisie,
        cx: &mut Context<Self>,
    ) -> BoutonIcone {
        let vue = cx.entity();
        BoutonIcone::new(nom, icone, nom).actif(self.ouvert == Some(icone)).on_click(
            move |_, _, cx| {
                vue.update(cx, |_, cx| cx.emit(evenement.clone()));
            },
        )
    }
}

/// « Zélie écrit », « Zélie et Nono écrivent ».
fn phrase_ecriture(noms: &[SharedString]) -> Option<String> {
    match noms {
        [] => None,
        [un] => Some(format!("{un} écrit")),
        [un, deux] => Some(format!("{un} et {deux} écrivent")),
        _ => Some("Plusieurs personnes écrivent".into()),
    }
}

impl Render for Saisie {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        self.etat.update(cx, |etat, _| {
            let vu = etat.presentation();
            etat.set_accessibility(
                InputAccessibility::new(Some(Role::MultilineTextInput))
                    .with_label(Some(vu.placeholder().clone())),
            );
            etat.set_editor_style(InputEditorStyle {
                foreground: c.texte,
                muted_foreground: c.discret,
                caret: c.accent,
                selection: c.accent.opacity(0.35),
                ..Default::default()
            });
        });
        let focus = self.etat.focus_handle(cx);
        let focalise = focus.is_focused(window);
        let trop = self.longueur > MESSAGE_MAX;

        let haut = self.haut.clone().map(|haut| haut(window, cx)).unwrap_or_default();
        // La maquette arrondit un peu plus le cadre quand il porte autre chose que le texte.
        let rayon = if haut.is_empty() { jetons::RAYON_CONTROLE } else { jetons::RAYON_IMAGE };

        let boite = div()
            .id("saisie")
            .flex()
            .flex_col()
            .w_full()
            .rounded(rayon)
            .bg(c.b3)
            .cursor_text()
            .shadow(match focalise {
                true => vec![contour(c.accent, e(0.5))],
                false => filet_interieur(c.filet, px(1.)),
            })
            .on_click(move |_, window, cx| window.focus(&focus, cx))
            // La liste « Mentionner » prend les flèches, Entrée, Tab et Échap tant qu'elle est là.
            .capture_action(cx.listener(|s, _: &MoveUp, _, cx| {
                if s.deplacer(false, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|s, _: &MoveDown, _, cx| {
                if s.deplacer(true, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|s, entree: &Enter, window, cx| {
                if !entree.shift && s.valider_choix(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|s, _: &Escape, _, cx| {
                if let Some((debut, _)) = s.liste(cx) {
                    s.ignore = Some(debut);
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            // Tab déplace le focus au lieu d'indenter : on ne reste pas coincé dans le champ.
            .capture_action(cx.listener(|s, _: &IndentInline, window, cx| {
                if !s.valider_choix(window, cx) {
                    window.focus_next(cx);
                }
                cx.stop_propagation();
            }))
            .capture_action(|_: &OutdentInline, window, cx| {
                window.focus_prev(cx);
                cx.stop_propagation();
            })
            .children(haut)
            .child(
                div()
                    .relative()
                    .flex()
                    .items_end()
                    .gap(e(1.))
                    .px(e(1.5))
                    .child(
                        div().py(e(1.5)).child(
                            self.outil("plus", "Joindre un fichier", EvenementSaisie::Joindre, cx)
                                .dans_champ(e(9.), e(5.)),
                        ),
                    )
                    .child(div().flex_1().min_w_0().py(e(3.25)).child(Textarea::new(&self.etat)))
                    .child(
                        div().flex().py(e(1.5)).children(
                            [
                                ("gif", "Envoyer un GIF", EvenementSaisie::Gif),
                                ("sticker", "Envoyer un autocollant", EvenementSaisie::Autocollant),
                                ("smiley", "Insérer un émoji", EvenementSaisie::Emoji),
                            ]
                            .map(|(icone, nom, evenement)| {
                                self.outil(icone, nom, evenement, cx)
                                    .dans_champ(e(7.5), jetons::ICONE)
                            }),
                        ),
                    )
                    .children(self.liste_dessinee(window, cx)),
            );

        div()
            // Un clic hors du champ referme la liste.
            .on_mouse_down_out(cx.listener(|s, _, _, cx| {
                if let Some((debut, _)) = s.liste(cx) {
                    s.ignore = Some(debut);
                    cx.notify();
                }
            }))
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .px(e(6.))
            .pb(e(6.))
            .child(boite)
            .child(
                // Toujours en place, pour que rien ne saute quand quelqu'un écrit.
                div()
                    .absolute()
                    .left(e(10.))
                    .right(e(6.))
                    .bottom(e(0.75))
                    .flex()
                    .justify_between()
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.discret)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(e(2.))
                            .when(!self.coupe && !self.ecrivent.is_empty(), |d| {
                                d.child(div().flex().gap(px(3.)).children([1., 0.65, 0.35].map(
                                    |force| {
                                        div()
                                            .size(px(5.))
                                            .rounded_full()
                                            .bg(c.secondaire.opacity(force))
                                    },
                                )))
                            })
                            .children(match self.coupe {
                                true => Some("Tes messages restent en attente".into()),
                                false => phrase_ecriture(&self.ecrivent),
                            }),
                    )
                    .when(self.longueur > COMPTEUR_DES, |d| {
                        d.child(
                            div()
                                .when(trop, |d| d.text_color(c.erreur))
                                .child(format!("{} / {MESSAGE_MAX}", self.longueur)),
                        )
                    }),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jeton_et_propositions() {
        assert_eq!(jeton("demande à @z", 13), Some((11, "z")));
        assert_eq!(jeton("@", 1), Some((0, "")));
        assert_eq!(jeton("@zel suite", 4), Some((0, "zel")));
        for sans in ["moi@zoe.fr", "<@2", "@z ", "rien", ""] {
            assert_eq!(jeton(sans, sans.len()), None, "{sans:?}");
        }
        let membres: Vec<_> = ["Zélie", "Baptou", "Élise"]
            .into_iter()
            .enumerate()
            .map(|(i, nom)| Mentionnable {
                id: IdUtilisateur(i as i64),
                nom: nom.into(),
                en_ligne: true,
            })
            .collect();
        let cles =
            |mot| propositions(&membres, mot).iter().map(Proposition::cle).collect::<Vec<_>>();
        assert_eq!(cles(""), ["zelie", "baptou", "elise", "tous", "ici"]);
        // Le début d'abord, sans accent ni casse.
        assert_eq!(cles("É"), ["elise", "zelie"]);
        assert_eq!(cles("to"), ["baptou", "tous"]);
        assert!(cles("xyz").is_empty());
    }

    #[test]
    fn qui_ecrit() {
        let noms = ["Zélie", "Nono", "Kiwi"].map(SharedString::from);
        assert_eq!(phrase_ecriture(&noms[..0]), None);
        assert_eq!(phrase_ecriture(&noms[..1]).as_deref(), Some("Zélie écrit"));
        assert_eq!(phrase_ecriture(&noms[..2]).as_deref(), Some("Zélie et Nono écrivent"));
        assert_eq!(phrase_ecriture(&noms).as_deref(), Some("Plusieurs personnes écrivent"));
    }
}
