//! « Aller à » (maquette 35, Ctrl+K) : salons, vocaux, serveurs et personnes.

use gpui_kit::{
    AnyElement, App, Context, Entity, Focusable as _, FontWeight, Render, SharedString,
    Subscription, Window,
    base::{
        Button,
        input::{Input, InputEvent, InputState, MoveDown, MoveUp},
    },
    div,
    prelude::*,
    px,
};
use protocole::{GenreSalon, IdSalon, IdServeur, IdUtilisateur, limites::cle_pseudo};

use super::{
    commun::{activite, avatar, ecrire_a},
    flottante::habiller,
    relations::relations,
};
use crate::{
    composants::*,
    etat::{Etat, icone_salon},
    jetons::{self, e},
    theme::{contour, couleurs, filet_interieur},
};

/// Autant de lignes que la fenêtre la plus basse en montre.
const MAX: usize = 8;

#[derive(Clone, Copy)]
enum But {
    Salon(IdSalon),
    Vocal(IdSalon),
    Serveur(IdServeur),
    Personne(IdUtilisateur),
}

impl But {
    /// Le préfixe qui n'en garde que de ce genre.
    fn prefixe(self) -> Option<char> {
        match self {
            Self::Salon(_) => Some('#'),
            Self::Vocal(_) => Some('!'),
            Self::Personne(_) => Some('@'),
            Self::Serveur(_) => None,
        }
    }
}

struct Ligne {
    but: But,
    icone: &'static str,
    nom: SharedString,
    detail: SharedString,
    lieu: SharedString,
}

/// Plus petit, mieux placé. Rien : ne correspond pas. Une lettre fausse est pardonnée.
fn note(demande: &str, nom: &str) -> Option<u8> {
    let (demande, nom) = (cle_pseudo(demande), cle_pseudo(nom));
    if demande.is_empty() || nom.starts_with(&demande) {
        return Some(0);
    }
    if nom.split([' ', '-', '_']).any(|mot| mot.starts_with(&demande)) {
        return Some(1);
    }
    if nom.contains(&demande) {
        return Some(2);
    }
    let mut lettres = nom.chars();
    if demande.chars().all(|c| lettres.any(|l| l == c)) {
        return Some(3);
    }
    // Sous trois lettres, une faute laisserait tout passer.
    let d: Vec<char> = demande.chars().collect();
    if d.len() < 3 {
        return None;
    }
    nom.split([' ', '-', '_']).any(|mot| une_faute(&d, mot)).then_some(4)
}

/// Le début de `mot` est `d` à une lettre près : changée, ajoutée, oubliée ou inversée.
fn une_faute(d: &[char], mot: &str) -> bool {
    let m: Vec<char> = mot.chars().collect();
    let egal = d.iter().zip(&m).take_while(|(a, b)| a == b).count();
    if egal == d.len() {
        return true;
    }
    let reste = |i: usize, j: usize| {
        i <= d.len() && m.len() >= j && m[j..].starts_with(&d[i..])
    };
    let inversees = egal + 1 < d.len()
        && m.get(egal + 1) == Some(&d[egal])
        && m.get(egal) == Some(&d[egal + 1])
        && reste(egal + 2, egal + 2);
    reste(egal + 1, egal + 1) || reste(egal + 1, egal) || reste(egal, egal + 1) || inversees
}

pub struct AllerA {
    etat: Entity<Etat>,
    modale: Entity<EtatModale>,
    champ: Entity<InputState>,
    choix: usize,
    _abonnements: [Subscription; 2],
}

impl AllerA {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&etat, |_, _, cx| cx.notify()).detach();
        let modale = cx.new(|cx| EtatModale::new(cx));
        let champ = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Salon, serveur ou personne")
        });
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        window.focus(&champ.focus_handle(cx), cx);
        let _abonnements = [
            cx.observe(&modale, |vue, modale, cx| {
                if !modale.read(cx).est_ouverte() {
                    vue.etat.update(cx, |etat, cx| etat.fermer(cx));
                }
            }),
            cx.subscribe(&champ, |vue, _, evenement, cx| match evenement {
                InputEvent::PressEnter { .. } => vue.ouvrir(vue.choix, cx),
                InputEvent::Change => {
                    vue.choix = 0;
                    cx.notify();
                }
                _ => cx.notify(),
            }),
        ];
        Self { etat, modale, champ, choix: 0, _abonnements }
    }

    /// Les lignes qui répondent à la saisie, les mieux placées d'abord.
    fn lignes(&self, cx: &mut Context<Self>) -> Vec<Ligne> {
        let saisi = self.champ.read(cx).value();
        let prefixe = saisi.chars().next().filter(|c| matches!(c, '@' | '#' | '!'));
        let demande = saisi[prefixe.map_or(0, char::len_utf8)..].trim().to_string();
        let prives: Vec<(IdUtilisateur, SharedString)> = relations(&self.etat, cx)
            .read(cx)
            .conversations
            .iter()
            .map(|c| (c.avec, c.apercu.clone()))
            .collect();
        let etat = self.etat.read(cx);
        let serveur = |id| {
            etat.serveurs
                .iter()
                .find(|s| s.id == id)
                .map_or_else(SharedString::default, |s| s.nom.clone().into())
        };
        let salons = etat.salons.iter().map(|s| {
            let (but, detail) = match s.genre {
                GenreSalon::Texte => (But::Salon(s.id), "Salon".into()),
                GenreSalon::Vocal { .. } => {
                    let n = etat.presents.iter().filter(|p| p.salon == s.id).count();
                    let detail = match n {
                        0 => "Vocal".into(),
                        n => format!("{n} en vocal").into(),
                    };
                    (But::Vocal(s.id), detail)
                }
            };
            let lieu = serveur(s.serveur);
            Ligne { but, icone: icone_salon(s), nom: s.nom.clone().into(), detail, lieu }
        });
        let serveurs = etat.serveurs.iter().map(|s| {
            let mentions: u32 = etat
                .salons
                .iter()
                .filter(|x| x.serveur == s.id)
                .map(|x| etat.mentions_de(x.id))
                .sum();
            let lieu = match mentions {
                0 => SharedString::default(),
                1 => "1 mention".into(),
                n => format!("{n} mentions").into(),
            };
            Ligne {
                but: But::Serveur(s.id),
                icone: "users-three",
                nom: s.nom.clone().into(),
                detail: "Serveur".into(),
                lieu,
            }
        });
        let personne = |qui, detail, lieu: &'static str| Ligne {
            but: But::Personne(qui),
            icone: "user",
            nom: etat.nom(qui),
            detail,
            lieu: lieu.into(),
        };
        let conversations = prives.iter().map(|(qui, apercu)| {
            personne(*qui, format!("Dernier message : {apercu}").into(), "Message privé")
        });
        let amis = etat
            .amis
            .iter()
            .filter(|qui| prives.iter().all(|(p, _)| p != *qui))
            .map(|qui| personne(*qui, activite(etat, *qui), "Ami"));
        let mut lignes: Vec<(u8, Ligne)> = salons
            .chain(serveurs)
            .chain(conversations)
            .chain(amis)
            .filter(|l| prefixe.is_none() || l.but.prefixe() == prefixe)
            .filter_map(|l| note(&demande, &l.nom).map(|n| (n, l)))
            .collect();
        lignes.sort_by_key(|(n, _)| *n);
        lignes.into_iter().take(MAX).map(|(_, l)| l).collect()
    }

    fn ouvrir(&mut self, rang: usize, cx: &mut Context<Self>) {
        let Some(but) = self.lignes(cx).get(rang).map(|l| l.but) else { return };
        match but {
            But::Personne(qui) => ecrire_a(&self.etat, qui, cx),
            _ => self.etat.update(cx, |etat, cx| {
                etat.fermer(cx);
                match but {
                    But::Salon(id) => etat.aller(crate::etat::Ecran::Texte(id), cx),
                    But::Vocal(id) => etat.rejoindre(id, cx),
                    But::Serveur(id) => etat.montrer_serveur(id, cx),
                    But::Personne(_) => {}
                }
            }),
        }
    }

    fn deplacer(&mut self, pas: isize, cx: &mut Context<Self>) {
        let n = self.lignes(cx).len();
        if n > 0 {
            self.choix = (self.choix + n).wrapping_add_signed(pas) % n;
            cx.notify();
        }
    }

    fn ligne(
        &self,
        rang: usize,
        ligne: Ligne,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = couleurs(cx);
        let choisie = rang == self.choix;
        let (texte, discret) =
            if choisie { (c.sur_accent, c.sur_accent) } else { (c.texte, c.discret) };
        let dessin = match ligne.but {
            But::Personne(qui) => {
                avatar(&self.etat, qui, e(7.), None, window, cx).into_any_element()
            }
            _ => div()
                .flex()
                .justify_center()
                .w(e(7.))
                .child(icone(ligne.icone, texte))
                .into_any_element(),
        };
        let halo = c.focus();
        Button::new(("aller", rang))
            .accessibility_label(format!("{}, {}, {}", ligne.nom, ligne.detail, ligne.lieu))
            .selected(choisie)
            .flex()
            .flex_none()
            .items_center()
            .gap(e(3.5))
            .w_full()
            .h(e(11.5))
            .px(e(3.))
            .rounded(jetons::RAYON_CONTROLE)
            .text_color(texte)
            .cursor_pointer()
            .when(choisie, |b| b.bg(c.accent))
            .when(!choisie, |b| b.hover(|s| s.bg(c.b3)))
            .focus_visible(|s| s.shadow(halo))
            .child(dessin)
            .child(div().flex_none().font_weight(FontWeight::BOLD).child(ligne.nom))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(discret)
                    .child(ligne.detail),
            )
            .child(
                div()
                    .flex_none()
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(discret)
                    .child(ligne.lieu),
            )
            .on_click(cx.listener(move |vue, _, _, cx| vue.ouvrir(rang, cx)))
            .into_any_element()
    }
}

fn aide(touche: &'static str, texte: &'static str, cx: &App) -> impl IntoElement + use<> {
    let c = couleurs(cx);
    div()
        .flex()
        .items_center()
        .gap(e(2.))
        .child(
            div()
                .px(e(2.))
                .rounded(jetons::RAYON_PETIT)
                .shadow(filet_interieur(c.filet, px(1.)))
                .bg(c.b3)
                .text_color(c.secondaire)
                .child(touche),
        )
        .child(texte)
}

impl Render for AllerA {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        habiller(&self.champ, cx);
        let trouvees = self.lignes(cx);
        self.choix = self.choix.min(trouvees.len().saturating_sub(1));
        let vide = trouvees.is_empty();
        let lignes: Vec<_> = trouvees
            .into_iter()
            .enumerate()
            .map(|(rang, l)| self.ligne(rang, l, window, cx))
            .collect();
        let contenu = div()
            .flex()
            .flex_col()
            .p(e(3.))
            .capture_action(cx.listener(|vue, _: &MoveUp, _, cx| {
                cx.stop_propagation();
                vue.deplacer(-1, cx);
            }))
            .capture_action(cx.listener(|vue, _: &MoveDown, _, cx| {
                cx.stop_propagation();
                vue.deplacer(1, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(e(3.))
                    .h(e(14.))
                    .px(e(4.))
                    .rounded(jetons::RAYON_CONTROLE)
                    .bg(c.b3)
                    .shadow(vec![contour(c.accent, px(2.))])
                    .child(icone("magnifying-glass", c.texte))
                    .child(div().flex_1().child(Input::new(&self.champ))),
            )
            .child(
                div()
                    .mt(e(4.))
                    .mb(e(1.5))
                    .px(e(3.))
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.discret)
                    .child(if vide { "Rien ne correspond." } else { "Aller à" }),
            )
            .children(lignes)
            .child(
                div()
                    .flex()
                    .gap(e(5.))
                    .mt(e(3.))
                    .pt(e(3.))
                    .px(e(3.))
                    .border_t_1()
                    .border_color(c.filet)
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.discret)
                    .child(aide("@", "amis", cx))
                    .child(aide("#", "salons", cx))
                    .child(aide("!", "vocaux", cx))
                    .child(div().flex_1())
                    .child(aide("Entrée", "pour ouvrir", cx)),
            );
        modale_haute(&self.modale, "Aller à", e(150.), e(37.5), contenu, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::note;

    #[test]
    fn classe_et_pardonne_une_faute() {
        assert_eq!(note("", "général"), Some(0));
        assert_eq!(note("gene", "général"), Some(0));
        assert_eq!(note("plans", "bons-plans"), Some(1));
        assert_eq!(note("nap", "Le Canapé"), Some(2));
        assert_eq!(note("lcp", "Le Canapé"), Some(3));
        for faute in ["genaral", "gneeral", "genral", "geenral"] {
            assert!(note(faute, "général").is_some(), "{faute}");
        }
        assert_eq!(note("zzz", "général"), None);
        assert_eq!(note("xy", "clips"), None);
    }
}
