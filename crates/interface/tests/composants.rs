//! Comportement des composants : clic, clavier, curseur, sélecteur, modale, onde.
//!
//! Les fonctions d'aide ne sont pas des `#[test]` : `expect` y est permis explicitement.
#![allow(clippy::expect_used)]

use std::time::Duration;

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, WindowVisibility,
    base::{Root, input::InputState, slider::SliderState},
    div, px,
    test::TestWindowExt as _,
};
use interface::{composants::*, jetons::e, theme};
use protocole::Ambiance;

struct Banc {
    clics: usize,
    actif: bool,
    cochee: bool,
    segment: usize,
    curseur: Entity<SliderState>,
    champ: Entity<InputState>,
    modale: Entity<EtatModale>,
    onde: Entity<Onde>,
}

impl Render for Banc {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vue = cx.entity();
        let changer = |f: fn(&mut Banc, usize)| {
            let vue = vue.clone();
            move |valeur: usize, cx: &mut gpui_kit::App| {
                vue.update(cx, |b, cx| {
                    f(b, valeur);
                    cx.notify();
                })
            }
        };
        let clic = changer(|b, _| b.clics += 1);
        let bascule = changer(|b, v| b.actif = v == 1);
        let coche = changer(|b, v| b.cochee = v == 1);
        let segment = changer(|b, v| b.segment = v);
        let modale_ = self.modale.clone();
        let fermer = self.modale.clone();

        racine(cx)
            .flex()
            .flex_col()
            .gap(e(2.))
            .size_full()
            .child(Bouton::new("bouton", "Agir").on_click(move |_, _, cx| clic(0, cx)))
            .child(
                Bouton::new("inerte", "Inerte")
                    .desactive(true)
                    .on_click(|_, _, _| panic!("un bouton désactivé ne s'active pas")),
            )
            .child(
                Interrupteur::new("interrupteur", "Gain automatique", self.actif)
                    .on_change(move |v, _, cx| bascule(usize::from(v), cx)),
            )
            .child(
                Case::new("case", "Inviter", self.cochee)
                    .on_change(move |v, _, cx| coche(usize::from(v), cx)),
            )
            .child(
                Segmente::new("vue", ["Salon", "Grille"], self.segment)
                    .on_change(move |v, _, cx| segment(v, cx)),
            )
            .child(div().flex().w(px(200.)).child(Curseur::new(&self.curseur, "Volume")))
            .child(Champ::new(&self.champ))
            .child(
                Bouton::new("ouvrir", "Ouvrir").on_click(move |_, window, cx| {
                    modale_.update(cx, |m, cx| m.ouvrir(window, cx))
                }),
            )
            .child(Avatar::new(e(6.), None).anneau(self.onde.clone()))
            .child(modale(
                &self.modale,
                "Fenêtre",
                px(400.),
                Bouton::new("fermer", "Annuler")
                    .on_click(move |_, window, cx| fermer.update(cx, |m, cx| m.fermer(window, cx))),
                cx,
            ))
    }
}

fn banc(cx: &mut TestAppContext) -> (Entity<Banc>, &mut VisualTestContext) {
    cx.update(|cx| interface::initialiser(cx).expect("initialisation"));
    let mut vue = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let banc = cx.new(|cx| Banc {
            clics: 0,
            actif: false,
            cochee: false,
            segment: 0,
            curseur: cx.new(|_| SliderState::new().default_value(50.)),
            champ: cx.new(|cx| InputState::new(window, cx)),
            modale: cx.new(|cx| EtatModale::new(cx)),
            onde: cx.new(|cx| Onde::new(e(6.), window, cx)),
        });
        vue = Some(banc.clone());
        Root::new(banc, window, cx)
    });
    cx.run_until_parked();
    (vue.expect("vue créée"), cx)
}

fn touche(cx: &mut VisualTestContext, touche: &str) {
    cx.update(|window, cx| window.press(touche, cx));
    cx.run_until_parked();
}

fn cliquer(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, cx| window.click(id, cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn clic_puis_clavier(cx: &mut TestAppContext) {
    let (vue, cx) = banc(cx);
    cliquer(cx, "bouton");
    cliquer(cx, "inerte");
    cliquer(cx, "interrupteur");
    cliquer(cx, "case");
    vue.read_with(cx, |b, _| assert_eq!((b.clics, b.actif, b.cochee), (1, true, true)));

    // Le clic a laissé le focus sur la case : espace la décoche, Maj+Tab remonte.
    touche(cx, "space");
    touche(cx, "shift-tab");
    touche(cx, "space");
    vue.read_with(cx, |b, _| assert_eq!((b.actif, b.cochee), (false, false)));
    // Le bouton désactivé est sauté.
    touche(cx, "shift-tab");
    touche(cx, "enter");
    touche(cx, "space");
    vue.read_with(cx, |b, _| assert_eq!(b.clics, 3));
}

#[gpui_kit::test]
fn selecteur_et_curseur_au_clavier(cx: &mut TestAppContext) {
    let (vue, cx) = banc(cx);
    // Bouton, interrupteur, case, sélecteur (un seul arrêt de tabulation).
    for _ in 0..4 {
        touche(cx, "tab");
    }
    touche(cx, "right");
    vue.read_with(cx, |b, _| assert_eq!(b.segment, 1));
    touche(cx, "left");
    vue.read_with(cx, |b, _| assert_eq!(b.segment, 0));

    touche(cx, "tab");
    let valeur =
        |cx: &mut VisualTestContext| vue.read_with(cx, |b, cx| b.curseur.read(cx).value().end());
    touche(cx, "right");
    assert_eq!(valeur(cx), 51.);
    touche(cx, "pagedown");
    assert_eq!(valeur(cx), 41.);
    touche(cx, "end");
    assert_eq!(valeur(cx), 100.);
    touche(cx, "home");
    assert_eq!(valeur(cx), 0.);

    // Le champ suit dans l'ordre de tabulation et reçoit la frappe.
    touche(cx, "tab");
    cx.simulate_input("Raclette");
    vue.read_with(cx, |b, cx| assert_eq!(b.champ.read(cx).value(), "Raclette"));
}

#[gpui_kit::test]
fn la_modale_retient_le_focus_et_le_rend(cx: &mut TestAppContext) {
    let (vue, cx) = banc(cx);
    let ouverte = |cx: &mut VisualTestContext| {
        // Le temps que la fenêtre s'efface.
        cx.executor().advance_clock(std::time::Duration::from_millis(200));
        cx.run_until_parked();
        vue.read_with(cx, |b, cx| b.modale.read(cx).est_ouverte())
    };
    cliquer(cx, "ouvrir");
    assert!(ouverte(cx));
    // Tabuler plusieurs fois ne sort pas : Entrée tombe toujours sur « Annuler ».
    for _ in 0..3 {
        touche(cx, "tab");
    }
    touche(cx, "enter");
    assert!(!ouverte(cx));
    vue.read_with(cx, |b, _| assert_eq!(b.clics, 0));

    // Le focus est revenu sur « Ouvrir » ; Échap ferme.
    touche(cx, "enter");
    assert!(ouverte(cx));
    touche(cx, "escape");
    assert!(!ouverte(cx));
}

fn parler(vue: &Entity<Banc>, niveau: f32, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let onde = vue.read(cx).onde.clone();
        onde.update(cx, |onde, cx| onde.regler(niveau, window, cx));
    });
}

fn rendus(vue: &Entity<Banc>, cx: &mut VisualTestContext) -> usize {
    vue.read_with(cx, |b, cx| b.onde.read(cx).rendus())
}

/// Une seconde de voix, un niveau différent toutes les 10 ms.
fn une_seconde_de_voix(vue: &Entity<Banc>, cx: &mut VisualTestContext) -> usize {
    let avant = rendus(vue, cx);
    for i in 0..100 {
        parler(vue, 0.2 + (i % 7) as f32 * 0.1, cx);
        cx.executor().advance_clock(Duration::from_millis(10));
        cx.run_until_parked();
    }
    rendus(vue, cx) - avant
}

#[gpui_kit::test]
fn l_onde_ne_redessine_que_quand_il_faut(cx: &mut TestAppContext) {
    let (vue, cx) = banc(cx);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    let au_repos = rendus(&vue, cx);
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();
    assert_eq!(rendus(&vue, cx), au_repos, "rien ne change, rien ne se redessine");

    let par_seconde = une_seconde_de_voix(&vue, cx);
    assert!((10..=30).contains(&par_seconde), "{par_seconde} rendus par seconde");

    // Niveau constant : un rendu au plus, puis plus rien.
    cx.executor().advance_clock(Duration::from_secs(1));
    parler(&vue, 0.5, cx);
    cx.run_until_parked();
    let stable = rendus(&vue, cx);
    for _ in 0..50 {
        parler(&vue, 0.5, cx);
        cx.executor().advance_clock(Duration::from_millis(20));
        cx.run_until_parked();
    }
    assert_eq!(rendus(&vue, cx), stable);

    cx.simulate_visibility_change(WindowVisibility::Hidden);
    assert_eq!(une_seconde_de_voix(&vue, cx), 0, "fenêtre masquée");
    cx.simulate_visibility_change(WindowVisibility::Visible);
    cx.run_until_parked();
    assert!(rendus(&vue, cx) > stable);
    parler(&vue, 0.3, cx);
    cx.deactivate_window();
    cx.run_until_parked();
    let derriere = une_seconde_de_voix(&vue, cx);
    assert!((10..=30).contains(&derriere), "derrière un jeu, l'onde vit : {derriere} rendus");
}

#[gpui_kit::test]
fn changer_de_theme_sans_redemarrer(cx: &mut TestAppContext) {
    let (_, cx) = banc(cx);
    cx.update(|_, cx| {
        let avant = theme::couleurs(cx);
        theme::choisir(Ambiance::BleuNuit, theme::Mode::Sombre, cx);
        let nuit = theme::couleurs(cx);
        assert_ne!(avant.b0, nuit.b0);
        theme::choisir(Ambiance::BleuNuit, theme::Mode::Clair, cx);
        assert!(theme::couleurs(cx).clair);
        // La fenêtre de test est claire.
        theme::choisir(Ambiance::BleuNuit, theme::Mode::Automatique, cx);
    });
    cx.update(|window, cx| {
        theme::suivre_systeme(window, cx);
        assert!(theme::couleurs(cx).clair);
    });
}
