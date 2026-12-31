//! Gestes : menu de la barre d'appel (maquette 55) et touches. Un geste joue tout de suite chez
//! moi, puis part vers les autres.

use std::time::{Duration, Instant};

use gpui_kit::{
    ClickEvent, Context, KeyContext, Keystroke, SharedString, Window, base::Button, div,
    prelude::*, px, size,
};
use protocole::{
    Bouche, Couleur, Famille, Geste, IdUtilisateur, MessageClient, Recette, Signature, Yeux,
};
use salon::{Cadrage, Fond, Portrait};

use super::Vocal;
use crate::{
    bureau::{rang_du_son, signe},
    composants::{Typo, a_l_echelle, menu},
    etat::Ecran,
    exemple::{BAPTOU, INES, KIWI, ZELIE, ami},
    jetons::{self, e},
    theme::{couleurs, filet_interieur},
};

/// Un geste par seconde : le serveur ignore les suivants, on ne les joue pas non plus ici.
const ENTRE_DEUX: Duration = Duration::from_secs(1);

/// Une touche nue dans le salon vocal.
#[derive(Debug, PartialEq)]
enum Touche {
    Menu,
    Geste(Geste),
}

/// `G` ouvre le menu, `1` à `9` puis `0` lancent un geste. Jamais pendant qu'on écrit, ni avec
/// Ctrl, Alt ou la touche du système.
fn touche(t: &Keystroke, contextes: &[KeyContext]) -> Option<Touche> {
    let mods = t.modifiers;
    if mods.control || mods.alt || mods.platform || contextes.iter().any(|c| c.contains("Input")) {
        return None;
    }
    match signe(t).as_str() {
        "g" => Some(Touche::Menu),
        // « à » est le « 0 » d'un clavier français.
        "0" | "à" => Some(Touche::Geste(Geste::TOUS[9])),
        autre => rang_du_son(autre).map(|r| Touche::Geste(Geste::TOUS[r])),
    }
}

impl Vocal {
    pub(super) fn clavier(
        &mut self,
        t: &Keystroke,
        contextes: &[KeyContext],
        cx: &mut Context<Self>,
    ) {
        let etat = self.etat.read(cx);
        let ici = matches!(etat.ecran, Ecran::Vocal(s) if s == self.salon)
            && etat.vocal == Some(self.salon)
            && etat.superposition.is_none();
        if !ici {
            return;
        }
        if t.key == "escape" && self.gestes {
            self.gestes = false;
            cx.notify();
            return;
        }
        match touche(t, contextes) {
            Some(Touche::Menu) => self.gestes = !self.gestes,
            Some(Touche::Geste(geste)) => {
                self.faire_geste(geste, cx);
                self.gestes &= t.modifiers.shift;
            }
            None => return,
        }
        cx.notify();
    }

    fn faire_geste(&mut self, geste: Geste, cx: &mut Context<Self>) {
        let maintenant: Instant = cx.background_executor().now();
        if self.dernier_geste.is_some_and(|d| maintenant.duration_since(d) < ENTRE_DEUX) {
            return;
        }
        self.dernier_geste = Some(maintenant);
        let etat = self.etat.read(cx);
        let moi = etat.moi;
        if let Some(client) = &etat.client {
            client.signaler(MessageClient::Geste { geste });
        }
        self.vue.update(cx, |vue, cx| vue.geste(Some(moi), geste, cx));
    }

    pub(super) fn menu_gestes(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let tuiles: Vec<_> = Geste::TOUS
            .iter()
            .enumerate()
            .map(|(i, &geste)| {
                let chiffre: SharedString = ((i + 1) % 10).to_string().into();
                let portrait = Portrait {
                    cadrage: Cadrage::Geste,
                    fond: Fond::Transparent,
                    geste: Some(geste),
                    ..Portrait::tete(modele(geste))
                };
                Button::new(("geste", i))
                    .accessibility_label(geste.nom())
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .pb(e(2.))
                    .rounded(jetons::RAYON_IMAGE)
                    .bg(c.b1)
                    .cursor_pointer()
                    .hover(|s| s.bg(c.b4))
                    .focus_visible(|s| s.bg(c.b4).shadow(c.focus()))
                    .child(
                        div()
                            .mt(-e(1.))
                            .mb(-e(1.5))
                            .child(salon::perso(portrait, size(e(28.5), e(28.5)))),
                    )
                    .child(
                        div()
                            .taille(jetons::TEXTE_SECONDAIRE)
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(geste.nom()),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(e(2.))
                            .top(e(2.))
                            .min_w(e(5.))
                            .px(px(5.))
                            .rounded(px(5.))
                            .bg(c.texte.opacity(0.05))
                            .shadow(filet_interieur(c.filet, px(1.)))
                            .text_size(a_l_echelle(px(12.)))
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .text_color(c.secondaire)
                            .text_center()
                            .child(chiffre),
                    )
                    .on_click(cx.listener(move |v, ev: &ClickEvent, _: &mut Window, cx| {
                        v.faire_geste(geste, cx);
                        v.gestes = ev.modifiers().shift;
                        cx.notify();
                    }))
            })
            .collect();
        let mut tuiles = tuiles.into_iter();
        let mut rangee = || div().flex().gap(e(2.)).children(tuiles.by_ref().take(5));
        div()
            .id("gestes")
            .occlude()
            .flex()
            .flex_col()
            .gap(e(2.))
            .w(e(160.))
            .max_w_full()
            .px(e(4.5))
            .py(e(4.))
            .rounded(jetons::RAYON_IMAGE)
            .bg(c.fond_menu())
            .shadow(menu::ombre(&c))
            .child(
                div()
                    .flex()
                    .items_center()
                    .mb(e(1.))
                    .child(div().titre(jetons::TITRE_18).flex_1().child("Gestes"))
                    .child(
                        div()
                            .taille(jetons::TEXTE_SECONDAIRE)
                            .text_color(c.secondaire)
                            .child("Tes amis le voient en direct"),
                    ),
            )
            .child(rangee())
            .child(rangee())
    }
}

/// Qui montre chaque geste, comme sur la maquette.
fn modele(geste: Geste) -> Recette {
    let de = |id: IdUtilisateur| ami(id).unwrap_or_default();
    match geste {
        Geste::Salut | Geste::Rire | Geste::Gg => de(ZELIE),
        Geste::Danse => de(BAPTOU),
        Geste::Sursaut | Geste::Coeur => de(KIWI),
        Geste::Saut => de(INES),
        Geste::Applaudir | Geste::Etirement => {
            Recette { sig: Signature::Fee, ..Recette::de(Famille::Doudou) }
        }
        Geste::Facepalm => Recette {
            c1: Couleur::Ciel,
            c2: Couleur::Jaune,
            c3: Couleur::Rouge,
            sig: Signature::Flamme,
            yeux: Yeux::Ronds,
            bouche: Bouche::Grand,
            ..Recette::de(Famille::Farceur)
        },
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::Modifiers;

    use super::*;

    fn frappe(key: &str, modifiers: Modifiers) -> Keystroke {
        Keystroke { modifiers, key: key.into(), key_char: Some(key.into()) }
    }

    #[test]
    fn une_touche_ne_part_jamais_pendant_qu_on_ecrit() {
        let libre = [KeyContext::parse("Modale").unwrap()];
        let ecrit = [libre[0].clone(), KeyContext::parse("Input mode=editor").unwrap()];
        let nue = Modifiers::default();
        for (key, voulu) in [
            ("g", Touche::Menu),
            ("1", Touche::Geste(Geste::Salut)),
            ("&", Touche::Geste(Geste::Salut)),
            ("ç", Touche::Geste(Geste::Facepalm)),
            ("0", Touche::Geste(Geste::Etirement)),
            ("à", Touche::Geste(Geste::Etirement)),
        ] {
            assert_eq!(touche(&frappe(key, nue), &libre), Some(voulu), "{key}");
            assert_eq!(touche(&frappe(key, nue), &ecrit), None, "{key} dans un champ");
            for mods in [
                Modifiers { control: true, ..nue },
                Modifiers { alt: true, ..nue },
                Modifiers { platform: true, ..nue },
            ] {
                assert_eq!(touche(&frappe(key, mods), &libre), None, "{key} avec {mods:?}");
            }
        }
        assert_eq!(touche(&frappe("a", nue), &libre), None);
    }
}
