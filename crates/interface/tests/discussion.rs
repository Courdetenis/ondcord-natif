//! Champ d'écriture, liste déroulante et actions d'un message, au clavier.
//!
//! Les fonctions d'aide ne sont pas des `#[test]` : `expect` y est permis explicitement.
#![allow(clippy::expect_used)]

use std::{cell::RefCell, rc::Rc};

use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, IntoElement, Modifiers, ParentElement as _,
    Render, Styled as _, TestAppContext, VisualTestContext, Window, base::Root, div, point, px,
    test::TestWindowExt as _,
};
use interface::{composants::*, markdown::analyser, theme::couleurs};
use protocole::{CouleurCorps, limites::MESSAGE_MAX};

#[derive(Default)]
struct Releve {
    envoyes: Vec<String>,
    choix: Vec<usize>,
    actions: Vec<ActionMessage>,
    essais: usize,
}

struct Banc {
    saisie: Entity<Saisie>,
    liste: Entity<ListeDeroulante>,
    releve: Rc<RefCell<Releve>>,
}

impl Render for Banc {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let releve = self.releve.clone();
        let auteur = Auteur {
            nom: "Nono".into(),
            couleur: couleurs(cx).pseudo(CouleurCorps::Ciel),
            image: None,
        };
        racine(cx)
            .flex()
            .flex_col()
            .size_full()
            .child(
                LigneMessage::new("m", auteur, "20:00", analyser("https://a.fr", |_| None))
                    .envoi(Envoi::Echec)
                    .on_action(move |action, _, _| releve.borrow_mut().actions.push(action)),
            )
            .child(div().w_full().child(self.liste.clone()))
            .child(self.saisie.clone())
    }
}

fn banc(cx: &mut TestAppContext) -> (Entity<Banc>, Rc<RefCell<Releve>>, &mut VisualTestContext) {
    cx.update(|cx| interface::initialiser(cx).expect("initialisation"));
    let releve = Rc::new(RefCell::new(Releve::default()));
    let mut vue = None;
    let partage = releve.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let banc = cx.new(|cx| {
            let saisie = cx.new(|cx| Saisie::new("Écrire", window, cx));
            let liste = cx.new(|cx| {
                let options = ["Micro", "Casque", "Webcam"].map(Into::into).to_vec();
                ListeDeroulante::new("Micro", options, Some(0), window, cx).action("Tester")
            });
            let r = partage.clone();
            cx.subscribe(&saisie, move |_, _, ev: &EvenementSaisie, _| {
                if let EvenementSaisie::Envoyer(texte) = ev {
                    r.borrow_mut().envoyes.push(texte.clone());
                }
            })
            .detach();
            let r = partage.clone();
            cx.subscribe(&liste, move |_, _, ev: &EvenementListe, _| match ev {
                EvenementListe::Choix(i) => r.borrow_mut().choix.push(*i),
                EvenementListe::Action => r.borrow_mut().essais += 1,
            })
            .detach();
            Banc { saisie, liste, releve: partage.clone() }
        });
        vue = Some(banc.clone());
        Root::new(banc, window, cx)
    });
    // GPUI ne signale les changements de focus qu'à une fenêtre active.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (vue.expect("vue créée"), releve, cx)
}

fn touche(cx: &mut VisualTestContext, touche: &str) {
    cx.update(|window, cx| window.press(touche, cx));
    cx.run_until_parked();
}

fn viser_saisie(vue: &Entity<Banc>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let focus = vue.read(cx).saisie.focus_handle(cx);
        window.focus(&focus, cx);
    });
    cx.run_until_parked();
}

fn texte(vue: &Entity<Banc>, cx: &mut VisualTestContext) -> String {
    vue.read_with(cx, |b, cx| b.saisie.read(cx).texte(cx).to_string())
}

#[gpui_kit::test]
fn entree_envoie_et_maj_entree_va_a_la_ligne(cx: &mut TestAppContext) {
    let (vue, releve, cx) = banc(cx);
    viser_saisie(&vue, cx);

    touche(cx, "enter");
    assert!(releve.borrow().envoyes.is_empty(), "rien à envoyer");

    cx.simulate_input("un");
    touche(cx, "shift-enter");
    cx.simulate_input("deux");
    assert_eq!(texte(&vue, cx), "un\ndeux");
    touche(cx, "enter");
    assert_eq!(releve.borrow().envoyes, ["un\ndeux"]);
    assert_eq!(texte(&vue, cx), "");

    // Des blancs seuls ne partent pas.
    cx.simulate_input("   ");
    touche(cx, "enter");
    assert_eq!(releve.borrow().envoyes.len(), 1);
}

#[gpui_kit::test]
fn un_message_trop_long_reste_dans_le_champ(cx: &mut TestAppContext) {
    let (vue, releve, cx) = banc(cx);
    viser_saisie(&vue, cx);
    let definir = |cx: &mut VisualTestContext, longueur: usize| {
        cx.update(|window, cx| {
            let saisie = vue.read(cx).saisie.clone();
            saisie.update(cx, |s, cx| s.definir_texte(&"é".repeat(longueur), window, cx));
        });
        cx.run_until_parked();
    };

    definir(cx, MESSAGE_MAX + 1);
    touche(cx, "enter");
    assert!(releve.borrow().envoyes.is_empty());
    assert_eq!(texte(&vue, cx).chars().count(), MESSAGE_MAX + 1, "rien n'est coupé");

    definir(cx, MESSAGE_MAX);
    touche(cx, "enter");
    assert_eq!(releve.borrow().envoyes[0].chars().count(), MESSAGE_MAX);
}

#[gpui_kit::test]
fn tab_sort_du_champ_d_ecriture(cx: &mut TestAppContext) {
    let (vue, _, cx) = banc(cx);
    viser_saisie(&vue, cx);
    cx.simulate_input("a");
    for sens in ["tab", "shift-tab"] {
        viser_saisie(&vue, cx);
        touche(cx, sens);
        cx.update(|window, cx| {
            assert!(!vue.read(cx).saisie.focus_handle(cx).is_focused(window), "{sens}");
        });
        assert_eq!(texte(&vue, cx), "a", "pas de tabulation insérée");
    }
}

#[gpui_kit::test]
fn liste_deroulante_au_clavier(cx: &mut TestAppContext) {
    let (vue, releve, cx) = banc(cx);
    let ouverte =
        |cx: &mut VisualTestContext| vue.read_with(cx, |b, cx| b.liste.read(cx).est_ouverte());
    let champ_vise = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| vue.read(cx).liste.focus_handle(cx).is_focused(window))
    };
    cx.update(|window, cx| {
        let focus = vue.read(cx).liste.focus_handle(cx);
        window.focus(&focus, cx);
    });
    cx.run_until_parked();

    touche(cx, "enter");
    assert!(ouverte(cx));
    touche(cx, "down");
    touche(cx, "enter");
    assert!(!ouverte(cx));
    assert!(champ_vise(cx), "le focus revient au champ");
    assert_eq!(releve.borrow().choix, [1]);

    // Échap referme sans rien choisir ; Fin et Début vont aux bouts, sans dépasser.
    touche(cx, "down");
    assert!(ouverte(cx));
    touche(cx, "end");
    touche(cx, "down");
    touche(cx, "escape");
    assert!(!ouverte(cx));
    assert_eq!(releve.borrow().choix, [1]);

    touche(cx, "space");
    touche(cx, "end");
    touche(cx, "down");
    touche(cx, "enter");
    touche(cx, "enter");
    touche(cx, "home");
    touche(cx, "up");
    touche(cx, "enter");
    assert_eq!(releve.borrow().choix, [1, 2, 0]);

    // Le bouton dans le champ garde ses touches.
    touche(cx, "tab");
    touche(cx, "enter");
    touche(cx, "space");
    assert_eq!(releve.borrow().essais, 2);
    assert!(!ouverte(cx));
    touche(cx, "shift-tab");

    // Tab quitte la liste et la referme.
    touche(cx, "enter");
    touche(cx, "tab");
    assert!(!ouverte(cx));
}

#[gpui_kit::test]
fn un_envoi_rate_se_reprend_au_clavier(cx: &mut TestAppContext) {
    let (_, releve, cx) = banc(cx);
    touche(cx, "tab");
    touche(cx, "enter");
    touche(cx, "tab");
    touche(cx, "space");
    assert_eq!(releve.borrow().actions, [ActionMessage::Reessayer, ActionMessage::Abandonner]);
}

#[gpui_kit::test]
fn un_lien_s_ouvre_au_clic(cx: &mut TestAppContext) {
    let (_, _, cx) = banc(cx);
    assert_eq!(cx.cx.opened_url(), None);
    // La ligne de texte commence après l'avatar, sous le pseudo.
    cx.simulate_click(point(px(90.), px(53.)), Modifiers::default());
    assert_eq!(cx.cx.opened_url().as_deref(), Some("https://a.fr"));
}
