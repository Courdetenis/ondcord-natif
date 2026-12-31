//! La moitié gauche du créateur : le grand perso vivant, qu'on tourne à la souris, le nom de sa
//! famille et les trois boutons.

use std::time::{Duration, Instant};

use gpui_kit::{
    AnyElement, App, Context, Entity, FontWeight, SharedString, Subscription, Task, Window,
    base::Button, container_query, div, prelude::*,
};
use protocole::Geste;
use salon::VuePerso;

use super::choix::{Choix, bonhomme};
use crate::{
    composants::{Typo as _, icone_pleine},
    essai_micro::{EssaiMicro, SignalEssai},
    etat::Etat,
    jetons::{self, e},
    preferences::preferences,
    theme::couleurs,
};

/// Durée de « Faire parler » sans micro, comme la démo de référence.
const PAROLE: Duration = Duration::from_secs(3);
/// Durée pendant laquelle le vrai micro reste ouvert.
const ECOUTE: Duration = Duration::from_secs(5);
/// Un curseur qu'on fait glisser ne fait pas sauter à chaque cran.
const ENTRE_REACTIONS: Duration = Duration::from_secs(1);

pub struct Apercu {
    etat: Entity<Etat>,
    choix: Entity<Choix>,
    perso: Entity<VuePerso>,
    parole: Option<Task<()>>,
    /// Le vrai micro, ouvert le temps de « Faire parler ».
    micro: Option<(Entity<EssaiMicro>, Subscription)>,
    refus: Option<SharedString>,
    pub(super) reaction: Option<Instant>,
    /// Dans les réglages, l'aperçu est une carte : ses quatre coins sont arrondis. Dans le
    /// parcours, il touche la fenêtre et seul le coin haut droit l'est.
    pub(crate) carte: bool,
}

/// La parole simulée de la référence : syllabes et pauses.
fn syllabes(t: f64) -> f32 {
    let onde = 0.52 + 0.38 * (t * 11.).sin() * (t * 4.3).sin() + 0.18 * (t * 23.).sin();
    if (t * 1.9).sin() > -0.86 { onde.clamp(0., 1.) as f32 } else { 0. }
}

impl Apercu {
    pub fn new(etat: Entity<Etat>, choix: Entity<Choix>, cx: &mut Context<Self>) -> Self {
        let recette = bonhomme(etat.read(cx));
        let perso = cx.new(|cx| VuePerso::new(recette, cx));
        cx.observe(&etat, |vue: &mut Self, etat, cx| {
            let recette = bonhomme(etat.read(cx));
            if vue.perso.read(cx).recette() != recette {
                vue.perso.update(cx, |perso, cx| perso.set_recette(recette, cx));
                vue.reagir(cx);
            }
            cx.notify();
        })
        .detach();
        // « Annuler » s'allume dès la première modification.
        cx.observe(&choix, |_, _, cx| cx.notify()).detach();
        let (parole, micro, refus, reaction) = (None, None, None, None);
        Self { etat, choix, perso, parole, micro, refus, reaction, carte: false }
    }

    /// Le bonhomme réagit à chaque choix d'un petit saut (docs/09).
    fn reagir(&mut self, cx: &mut Context<Self>) {
        let trop_tot = self.reaction.is_some_and(|t| t.elapsed() < ENTRE_REACTIONS);
        if cx.reduce_motion() || trop_tot {
            return;
        }
        self.reaction = Some(Instant::now());
        self.perso.update(cx, |perso, cx| perso.joue(Geste::Saut, cx));
    }

    fn niveau(&mut self, niveau: f32, cx: &mut Context<Self>) {
        self.perso.update(cx, |perso, cx| perso.niveau(niveau, cx));
    }

    fn se_taire(&mut self, cx: &mut Context<Self>) {
        self.micro = None;
        self.niveau(0., cx);
    }

    /// Avec un serveur, la bouche suit le vrai micro, jamais rejoué. Sans serveur, des syllabes.
    fn faire_parler(&mut self, cx: &mut Context<Self>) {
        self.refus = None;
        if self.etat.read(cx).client.is_some() {
            return self.ecouter(cx);
        }
        let debut = Instant::now();
        self.parole = Some(cx.spawn(async move |vue, cx| {
            while debut.elapsed() < PAROLE {
                let niveau = syllabes(debut.elapsed().as_secs_f64());
                let dit = vue.update(cx, |vue, cx| vue.niveau(niveau, cx));
                if dit.is_err() {
                    return;
                }
                cx.background_executor().timer(Duration::from_millis(33)).await;
            }
            let _ = vue.update(cx, |vue, cx| vue.se_taire(cx));
        }));
    }

    fn ecouter(&mut self, cx: &mut Context<Self>) {
        let reglages = preferences(cx).audio();
        let micro = cx.new(|cx| EssaiMicro::new(reglages, cx));
        let suivi = cx.subscribe(&micro, |vue, _, signal: &SignalEssai, cx| match signal {
            SignalEssai::Niveaux(lus) => vue.niveau(lus.capte, cx),
            SignalEssai::Echec(raison) => {
                vue.refus = Some(raison.clone());
                vue.se_taire(cx);
                cx.notify();
            }
        });
        self.micro = Some((micro, suivi));
        self.parole = Some(cx.spawn(async move |vue, cx| {
            cx.background_executor().timer(ECOUTE).await;
            // La vue peut avoir disparu : le micro s'est alors fermé avec elle.
            let _ = vue.update(cx, |vue, cx| vue.se_taire(cx));
        }));
    }
}

fn coins<T: Styled>(element: T, carte: bool) -> T {
    if carte {
        element.rounded(jetons::RAYON_MODALE)
    } else {
        element.rounded_tr(jetons::RAYON_MODALE)
    }
}

/// Bouton sombre posé sur l'image (`.bt.fl`).
fn bouton(
    id: &'static str,
    icone: &'static str,
    nom: &'static str,
    actif: bool,
    cx: &App,
    faire: impl Fn(&mut App) + 'static,
) -> AnyElement {
    let c = couleurs(cx);
    let halo = c.halo(c.bulle, c.accent);
    Button::new(id)
        .accessibility_label(nom)
        .disabled(!actif)
        .flex()
        .items_center()
        .gap(e(2.))
        .h(jetons::CHAMP)
        .px(e(4.))
        .rounded(jetons::RAYON_CONTROLE)
        .bg(c.bulle)
        .text_color(c.sur_bulle)
        .font_weight(FontWeight::SEMIBOLD)
        .when(actif, |b| b.cursor_pointer().hover(|s| s.opacity(0.92)))
        .when(!actif, |b| b.opacity(0.45))
        .focus_visible(|s| s.shadow(halo))
        .child(icone_pleine(icone, c.sur_bulle))
        .child(nom)
        .on_click(move |_, _, cx| faire(cx))
        .into_any_element()
}

impl Render for Apercu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let famille = bonhomme(self.etat.read(cx)).style;
        let reduit = cx.reduce_motion();
        self.perso.update(cx, |perso, cx| perso.animer(!reduit, cx));
        let annulable = self.choix.read(cx).peut_annuler();
        let (choix, annule, moi) = (self.choix.clone(), self.choix.clone(), cx.entity());
        let carte = self.carte;
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .map(|d| coins(d, carte))
            // Le temps que le fond de la famille se peigne.
            .bg(c.b1)
            .child(div().absolute().inset_0().child(container_query(move |taille, _, _| {
                coins(salon::fond(famille, taille), carte)
            })))
            .child(div().absolute().inset_0().child(self.perso.clone()))
            .child(
                div().absolute().top(e(7.)).left_0().right_0().flex().justify_center().child(
                    div()
                        .px(e(5.5))
                        .pb(e(1.))
                        .rounded(e(3.5))
                        .bg(c.voix)
                        .text_color(c.sur_accent)
                        .titre_etroit(jetons::TITRE_48)
                        .child(famille.nom()),
                ),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(e(7.))
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(e(2.5))
                    .child(bouton("hasard", "shuffle", "Au hasard", true, cx, move |cx| {
                        choix.update(cx, |choix, cx| choix.au_hasard(cx));
                    }))
                    .child(bouton("parler", "microphone", "Faire parler", true, cx, move |cx| {
                        moi.update(cx, |vue, cx| vue.faire_parler(cx));
                    }))
                    .child(bouton(
                        "annuler",
                        "arrow-counter-clockwise",
                        "Annuler",
                        annulable,
                        cx,
                        move |cx| annule.update(cx, |choix, cx| choix.annuler(cx)),
                    ))
                    .children(self.refus.clone().map(|raison| {
                        div()
                            .w_full()
                            .mx(e(5.))
                            .p(e(3.))
                            .rounded(jetons::RAYON_CONTROLE)
                            .bg(c.bulle)
                            .text_color(c.sur_bulle)
                            .text_center()
                            .child(raison)
                    })),
            )
    }
}
