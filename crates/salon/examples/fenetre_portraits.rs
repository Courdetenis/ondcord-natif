//! Tout ce que les écrans demandent à `salon` hors de la pièce, dans une fenêtre : avatars au repos
//! et en train de parler, cartes, gestes, vignettes et aperçu du créateur.
//!
//! `fenetre_portraits [--muet] [--fige]` : personne ne parle, aperçu du créateur arrêté (pour mesurer).
//! À photographier avec `outils/photo-fenetre.ps1`.
use gpui_kit::*;
use protocole::{Decor, Famille, Geste, Recette};
use salon::{Portrait, VuePerso, avatar, fond, geste, perso, vignette_piece};
use scene3d::portrait::amis;

fn option(nom: &str) -> bool {
    std::env::args().any(|a| a == nom)
}

struct Page {
    createur: Entity<VuePerso>,
}
impl Page {
    fn new(cx: &mut Context<Self>) -> Self {
        let createur = cx.new(|cx| VuePerso::new(amis()[0], cx));
        createur.update(cx, |c, cx| c.animer(!option("--fige"), cx));
        Self { createur }
    }
}

fn rang() -> Div {
    div().flex().gap(px(8.))
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let gens = amis();
        let ronds = |parle: bool| {
            rang().children(gens.iter().enumerate().map(move |(i, r)| {
                avatar(("av", i + usize::from(parle) * 100), *r, parle, px(64.))
            }))
        };
        let carte = |f: &Famille| {
            perso(Portrait::entier(Recette::de(*f)), size(px(110.), px(98.))).rounded(px(10.))
        };
        let gestes = Geste::TOUS.iter().zip([1, 1, 3, 4, 8, 6, 4, 1, 10, 8]);
        let pieces =
            |nuit: bool| {
                rang().children(Decor::TOUS.iter().map(move |d| {
                    vignette_piece(*d, nuit, size(px(180.), px(90.))).rounded(px(10.))
                }))
            };
        let apercu = div()
            .relative()
            .w(px(300.))
            .h(px(340.))
            .child(fond(gens[0].style, size(px(300.), px(340.))))
            .child(div().absolute().top_0().left_0().size_full().child(self.createur.clone()));
        let gauche = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(rang().children(gestes.map(|(g, i)| geste(gens[i], *g, px(86.)))))
            .child(pieces(false))
            .child(pieces(true));
        div()
            .size_full()
            .bg(rgb(0x241328))
            .p(px(12.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(ronds(false))
            .child(ronds(!option("--muet")))
            .child(rang().children(Famille::TOUS.iter().map(carte)))
            .child(rang().child(gauche).child(apercu))
    }
}

fn main() {
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let taille = size(px(1300.), px(640.));
        let reglages = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, taille, cx))),
            // Ne prend pas le clavier à qui travaille.
            focus: false,
            ..Default::default()
        };
        cx.open_window(reglages, |_, cx| cx.new(Page::new)).detach_and_log_err(cx);
    });
}
