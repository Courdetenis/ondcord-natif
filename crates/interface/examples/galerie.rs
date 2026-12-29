//! Galerie des composants. Les pseudos, sons et jeux sont fictifs et ne vivent qu'ici.
//!
//! ```bash
//! ./outils/compiler.sh run -p interface --example galerie
//! ./outils/compiler.sh run -p interface --example galerie -- --capture <dossier>   # sans fenêtre
//! ./outils/compiler.sh run --release -p interface --example galerie -- --mesure
//! ```
//!
//! F1 à F3, F6 et F7 : pages. F4 : ambiance. F5 : clair, sombre, automatique.

use std::{path::PathBuf, time::Duration};

use gpui_kit::{
    Animation, AnimationExt, AnyElement, App, Context, Entity, Focusable as _, FontWeight,
    ImageSource, KeyBinding, ObjectFit, SharedString, Window, WindowBounds, WindowOptions, actions,
    base::{Button, Root, input::InputState, slider::SliderState},
    div, img,
    prelude::*,
    px, relative, rgb, size,
};
use interface::{
    Ressources,
    composants::*,
    jetons::{self, e},
    theme::{self, CouleurPad, Couleurs, Mode, couleurs},
};
use protocole::{Ambiance, CouleurCorps};

#[path = "galerie_pages/discussion.rs"]
mod discussion;

actions!(galerie, [Page1, Page2, Page3, Page4, Page5, AmbianceSuivante, ModeSuivant]);

const AMBIANCES: [(Ambiance, &str); 5] = [
    (Ambiance::Reglisse, "Réglisse"),
    (Ambiance::LaitFraise, "Lait fraise"),
    (Ambiance::Cassis, "Cassis"),
    (Ambiance::Caramel, "Caramel"),
    (Ambiance::BleuNuit, "Bleu nuit"),
];

fn choisir_carte(a: Ambiance, cx: &mut App) {
    let mode = if a == Ambiance::LaitFraise { Mode::Clair } else { Mode::Sombre };
    theme::choisir(a, mode, cx);
}

// Jetons de la planche pendant la transition depuis les thèmes de l'alpha.
fn palette_astra(a: Ambiance, clair: bool) -> Couleurs {
    let mut c = Couleurs::resoudre(a, clair);
    let [fond, echantillon, accent, texte, secondaire] = match (clair, a) {
        (true, _) => [0xffffff, 0xffdce9, 0xff6fae, 0x331329, 0x643b56],
        (_, Ambiance::Caramel) => [0x3f1f0d, 0x7b4420, 0xffb92e, 0xfdf6ee, 0xe6d2be],
        (_, Ambiance::Cassis) => [0x45143b, 0x82306f, 0xff9ecb, 0xfdf4f9, 0xe6cbdc],
        (_, Ambiance::BleuNuit) => [0x10225c, 0x2a4aa6, 0x55b4ff, 0xf1f5fb, 0xbbc9df],
        _ => [0x241225, 0x502c4d, 0xff9ecb, 0xfff1f6, 0xdcc2d1],
    };
    c.b2 = rgb(fond).into();
    c.b4 = rgb(echantillon).into();
    c.accent = rgb(accent).into();
    c.texte = rgb(texte).into();
    c.secondaire = rgb(secondaire).into();
    c.voix = rgb(0xf0c83f).into();
    if !clair {
        c.anneau = c.voix;
    }
    c
}

fn maquette(nom: &str) -> ImageSource {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../maquettes/html/r").join(nom).into()
}

fn avatar(qui: &str, parle: bool) -> ImageSource {
    maquette(&format!("av-{qui}{}.png", u8::from(parle)))
}

struct Galerie {
    page: usize,
    interrupteurs: [bool; 2],
    cases: [bool; 3],
    segment: usize,
    carte: usize,
    appel: EtatAppel,
    pad_joue: Option<usize>,
    fin_pad: Option<gpui_kit::Task<()>>,
    orateur: Option<&'static str>,
    reaction: bool,
    salon_choisi: usize,
    curseur: Entity<SliderState>,
    champs: [Entity<InputState>; 3],
    ondes: [Entity<Onde>; 2],
    modale: Entity<EtatModale>,
    saisies: [Entity<Saisie>; 2],
    listes: [Entity<ListeDeroulante>; 2],
    rendus: usize,
}

impl Galerie {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let champ = |valeur: &str, indication: &str, w: &mut Window, cx: &mut Context<Self>| {
            let (valeur, indication) = (valeur.to_string(), indication.to_string());
            cx.new(|cx| InputState::new(w, cx).placeholder(indication).default_value(valeur))
        };
        let champs = [
            champ("", "Écrire dans général", window, cx),
            champ("Soirée Raclette", "Nom du serveur", window, cx),
            champ("Al", "Pseudo", window, cx),
        ];
        let onde = |w: &mut Window, cx: &mut Context<Self>| cx.new(|cx| Onde::new(e(6.), w, cx));
        let ondes = [onde(window, cx), onde(window, cx)];
        let curseur = cx.new(|_| SliderState::new().default_value(55.));
        cx.observe(&curseur, |_, _, cx| cx.notify()).detach();
        let saisies = ["Écrire dans général", "Écrire dans clips"]
            .map(|indication| cx.new(|cx| Saisie::new(indication, window, cx)));
        saisies[0].update(cx, |s, cx| s.ecrivent(vec!["Zélie".into()], cx));
        saisies[1].update(cx, |s, cx| {
            s.definir_texte(&"une ligne\n".repeat(3), window, cx);
            s.ecrivent(vec!["Zélie".into(), "Nono".into()], cx);
        });
        let micros = ["Interface USB, entrée 1", "Micro du casque", "Webcam"];
        let listes = [
            cx.new(|cx| {
                ListeDeroulante::new("Micro", micros.map(Into::into).to_vec(), Some(0), window, cx)
            }),
            cx.new(|cx| {
                ListeDeroulante::new("Sortie", vec!["Casque USB".into()], Some(0), window, cx)
                    .icone("speaker-high")
                    .action("Tester")
            }),
        ];
        Self {
            page: 1,
            interrupteurs: [true, false],
            cases: [true, true, false],
            segment: 0,
            carte: 0,
            appel: EtatAppel { soundboard: true, ..Default::default() },
            pad_joue: Some(3),
            fin_pad: None,
            orateur: None,
            reaction: true,
            salon_choisi: 0,
            curseur,
            champs,
            ondes,
            modale: cx.new(|cx| EtatModale::new(cx)),
            saisies,
            listes,
            rendus: 0,
        }
    }

    /// Fixe le niveau des deux ondes, comme le ferait le moteur audio.
    fn parler(&self, niveaux: [f32; 2], window: &Window, cx: &mut App) {
        for (onde, niveau) in self.ondes.iter().zip(niveaux) {
            onde.update(cx, |onde, cx| onde.regler(niveau, window, cx));
        }
    }

    fn jouer(&mut self, i: usize, cx: &mut Context<Self>) {
        self.pad_joue = Some(i);
        cx.notify();
        self.fin_pad = Some(cx.spawn(async move |vue, cx| {
            cx.background_executor().timer(Duration::from_millis(900)).await;
            let _ = vue.update(cx, |g, cx| {
                g.pad_joue = None;
                cx.notify();
            });
        }));
    }

    /// Partie droite de l'image 10, avec son visuel de gauche.
    fn planche(&self, cx: &mut Context<Self>) -> AnyElement {
        let ambiance = theme::Theme::global(cx).ambiance();
        let c = palette_astra(ambiance, couleurs(cx).clair);

        let gauche = div()
            .relative()
            .flex_none()
            .w(px(660.))
            .h_full()
            .overflow_hidden()
            .child(
                img(maquette("hero.jpg"))
                    .absolute()
                    .right(px(0.))
                    .w(px(720.))
                    .h(px(900.))
                    .object_fit(ObjectFit::Cover),
            )
            .child(
                div()
                    .absolute()
                    .left(e(10.))
                    .bottom(e(7.))
                    .flex()
                    .items_center()
                    .gap(e(3.5))
                    .text_color(c.sur_bulle)
                    .child(logo(e(12.), c.voix))
                    .child(div().titre((px(44.), px(48.))).child("OndCord")),
            );

        let cartes = div().flex().gap(e(3.)).children(AMBIANCES.map(|(a, nom)| {
            let palette = palette_astra(a, a == Ambiance::LaitFraise);
            let halo = c.focus();
            let bord = if a == ambiance && c.clair { c.accent } else { c.filet };
            Button::new(nom)
                .accessibility_label(nom)
                .flex_1()
                .h(e(26.))
                .p(e(3.5))
                .rounded(jetons::RAYON_CONTROLE)
                .bg(palette.b2)
                .text_color(palette.texte)
                .font_weight(FontWeight::SEMIBOLD)
                .shadow(vec![theme::contour(bord, px(1.))])
                .cursor_pointer()
                .focus_visible(|s| s.shadow(halo))
                // `Button` centre son contenu : un seul enfant qui prend toute la place.
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .justify_between()
                        .size_full()
                        .child(div().taille(jetons::TEXTE).child(nom))
                        .child(
                            div()
                                .flex()
                                .gap(e(1.5))
                                .child(
                                    div()
                                        .h(e(7.))
                                        .flex_1()
                                        .rounded(jetons::RAYON_PETIT)
                                        .bg(palette.b4),
                                )
                                .child(
                                    div()
                                        .h(e(7.))
                                        .w(e(13.))
                                        .rounded(jetons::RAYON_PETIT)
                                        .bg(palette.accent),
                                ),
                        ),
                )
                .on_click(move |_, _, cx| {
                    choisir_carte(a, cx);
                })
        }));

        let pseudos = [
            ("Alexis", 0xff9168),
            ("Nono", 0x5cc2ff),
            ("Zélie", 0xf0c83f),
            ("Baptou", 0x3fe0a6),
            ("Kiwi", 0xff8cc6),
            ("Marlo", 0xffe9cf),
            ("Inès", 0xb8f05a),
            ("Tim", 0xff7488),
        ];
        let visages = div().flex().justify_between().children(pseudos.map(|(qui, couleur)| {
            let couleur = rgb(couleur).into();
            let couleur = if c.clair { theme::melanger(couleur, c.texte, 0.4) } else { couleur };
            let parle = self.orateur == Some(qui);
            div()
                .id(qui)
                .on_hover(cx.listener(move |g, survole: &bool, _, cx| {
                    if *survole || g.orateur == Some(qui) {
                        g.orateur = survole.then_some(qui);
                        cx.notify();
                    }
                }))
                .flex()
                .flex_col()
                .items_center()
                .child(Avatar::new(e(15.), Some(avatar(qui, parle))).anneau(anneau(
                    e(15.),
                    if parle { 3.4 } else { 0. },
                    c.anneau,
                )))
                .child(
                    div()
                        .mt(e(2.))
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(couleur)
                        .child(qui),
                )
        }));

        let ondes = div().flex().justify_between().children(
            [("Silence", 0.), ("Doucement", 1.4), ("Parle", 3.4), ("Crie", 7.)].map(
                |(nom, amplitude)| {
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .w(e(35.))
                        .child(
                            div().mt(e(3.)).mb(e(4.5)).child(
                                Avatar::new(e(23.), Some(avatar("Zélie", amplitude > 0.)))
                                    .anneau(anneau(e(23.), amplitude, c.anneau)),
                            ),
                        )
                        .child(nom)
                },
            ),
        );

        let icones = [
            "microphone",
            "headphones",
            "screencast",
            "music-notes",
            "couch",
            "hash",
            "users-three",
            "chat-circle",
            "speaker-hifi",
            "bell",
            "gear-six",
            "smiley",
        ];
        let pads = [
            ("Décollage", "airplane", 0x55B4FF),
            ("Meuh", "cow", 0xFF82BD),
            ("Victoire", "confetti", 0x25C4C1),
            ("Klaxon", "car-profile", 0x25C4C1),
        ];

        let droite = div()
            .flex()
            .flex_col()
            .flex_1()
            .justify_between()
            .h_full()
            .px(e(12.))
            .py(e(13.))
            .text_color(c.texte)
            .child(div().child(div().titre((px(56.), px(60.))).child("Bricolage Grotesque")).child(
                div().mt(e(1.)).text_color(c.secondaire).child("Titres et noms, étroit et gras"),
            ))
            .child(
                div()
                    .mt(e(5.))
                    .taille((px(26.), px(36.)))
                    .child("Figtree pour le reste, 15 px, jamais sous 12"),
            )
            // La planche a un cadre fixe de 1440 × 900. Les marges flex de GPUI
            // diffèrent du calcul CSS de la référence, notamment autour des ondes.
            .child(cartes.relative().top(px(9.)))
            .child(visages.relative().top(px(23.)))
            .child(ondes.relative().top(px(37.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(e(3.))
                    .mt(e(8.))
                    .relative()
                    .top(px(19.))
                    .child(Bouton::new("partager", "Partager").principal().grand())
                    .child(Bouton::new("annuler", "Annuler").grand())
                    .child(div().ml(e(3.)).child(self.interrupteur(0, "Exemple activé", cx)))
                    .child(self.interrupteur(1, "Exemple désactivé", cx))
                    .child(div().ml(e(3.)).child(self.segmente(cx))),
            )
            .child(div().flex().gap(e(2.)).mt(e(5.)).relative().top(px(14.)).children(
                pads.into_iter().enumerate().map(|(i, (nom, icone, couleur))| {
                    let joue = self.pad_joue == Some(i);
                    let fond = rgb(couleur).into();
                    let ombre = theme::melanger(fond, rgb(0x1a0030).into(), 0.72);
                    let encre = rgb(0x2a0f22).into();
                    let halo = if c.clair { c.texte } else { c.blanc };
                    let bouton = Button::new(nom)
                        .accessibility_label(nom)
                        .selected(joue)
                        .w(e(32.))
                        .h(e(13.))
                        .px(e(3.))
                        .justify_start()
                        .gap(e(2.5))
                        .cursor_pointer()
                        .bg(fond)
                        .rounded(jetons::RAYON_CONTROLE)
                        .text_color(encre)
                        .font_weight(FontWeight::BOLD)
                        .focus_visible(move |s| s.shadow(c.focus()))
                        .child(icone_pleine(icone, encre).size(px(21.)))
                        .child(nom)
                        .on_click(cx.listener(move |g, _, _, cx| {
                            g.jouer(i, cx);
                        }));
                    bouton.with_animation(
                        (nom, usize::from(joue)),
                        Animation::new(Duration::from_millis(240)),
                        move |b, t| {
                            let mut relief = theme::contour(ombre, px(0.)).inset();
                            let pression = if joue { (t * 3.).min(1.) } else { 0. };
                            relief.offset.y = px(7. * pression - 4.);
                            let mut ombres = vec![relief];
                            if joue {
                                ombres.push(theme::contour(halo.opacity(1. - t), px(5. + 10. * t)));
                                ombres.push(theme::contour(halo, px(5.)));
                                ombres.push(theme::contour(c.b2, px(2.)));
                            }
                            b.pb(px(4. * (1. - pression))).shadow(ombres)
                        },
                    )
                }),
            ))
            .child(
                div()
                    .flex()
                    .gap(e(6.5))
                    .mt(e(7.))
                    .children(icones.map(|nom| icone(nom, c.secondaire).size(e(6.)))),
            );

        div().flex().size_full().bg(c.b2).child(gauche).child(droite).into_any_element()
    }

    fn interrupteur(&self, i: usize, nom: &'static str, cx: &mut Context<Self>) -> Interrupteur {
        let vue = cx.entity();
        Interrupteur::new(("interrupteur", i), nom, self.interrupteurs[i]).on_change(
            move |v, _, cx| {
                vue.update(cx, |g, cx| {
                    g.interrupteurs[i] = v;
                    cx.notify();
                })
            },
        )
    }

    fn segmente(&self, cx: &mut Context<Self>) -> Segmente {
        let vue = cx.entity();
        Segmente::new("vue", ["Salon", "Grille"], self.segment).on_change(move |i, _, cx| {
            vue.update(cx, |g, cx| {
                g.segment = i;
                cx.notify();
            })
        })
    }

    fn pad(
        &self,
        i: usize,
        nom: &'static str,
        icone: &'static str,
        couleur: CouleurPad,
        cx: &mut Context<Self>,
    ) -> Pad {
        let vue = cx.entity();
        Pad::new(nom, nom, icone, couleur)
            .joue(self.pad_joue == Some(i))
            .on_click(move |_, _, cx| vue.update(cx, |g, cx| g.jouer(i, cx)))
    }

    /// Rail, colonne des salons et composants du salon vocal.
    fn vocal(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let vue = cx.entity();

        let rail = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(e(2.))
            .w(jetons::RAIL)
            .pt(e(2.))
            .bg(c.b0)
            .child(PastilleServeur::new("mp", "Messages").icone("chats-circle").non_lus(2))
            .child(div().w(e(7.)).h(px(1.)).my(e(1.)).bg(c.filet))
            .child(
                PastilleServeur::new("canapes", "Les Canapés")
                    .image(maquette("obj-couch.png"))
                    .selectionnee(true),
            )
            .child(PastilleServeur::new("feu", "Le Feu").image(maquette("obj-fire.png")).non_lus(5))
            .child(PastilleServeur::new("clap", "Ciné").image(maquette("obj-clap.png")))
            .child(PastilleServeur::new("plus", "Ajouter un serveur"));

        let ligne = |i: usize, icone, nom: &'static str| {
            let vue = vue.clone();
            LigneSalon::new(nom, icone, nom).selectionnee(self.salon_choisi == i).on_click(
                move |_, _, cx| {
                    vue.update(cx, |g, cx| {
                        g.salon_choisi = i;
                        cx.notify();
                    })
                },
            )
        };
        let membre = |qui: &'static str, parle: bool| {
            LigneMembreVocal::new(qui, qui, Some(avatar(qui, parle))).parle(if parle {
                0.45
            } else {
                0.
            })
        };
        let vivant = |qui: &'static str, i: usize| {
            div()
                .flex()
                .items_center()
                .gap(e(2.5))
                .h(e(8.))
                .pl(e(10.))
                .child(Avatar::new(e(6.), Some(avatar(qui, false))).anneau(self.ondes[i].clone()))
                .child(qui)
        };
        let titre = |texte: &'static str| {
            div()
                .px(e(3.))
                .pt(e(4.))
                .pb(e(1.5))
                .taille(jetons::TEXTE_SECONDAIRE)
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.discret)
                .child(texte)
        };
        let colonne = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(jetons::COLONNE_SALONS)
            .px(e(2.))
            .bg(c.b1)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(jetons::ENTETE)
                    .px(e(3.))
                    .child(div().titre(jetons::TITRE_18).child("Les Canapés"))
                    .child(icone("caret-down", c.discret).size(e(4.))),
            )
            .child(titre("Discussions"))
            .child(ligne(0, "hash", "général"))
            .child(ligne(1, "hash", "clips").non_lus(3))
            .child(ligne(2, "hash", "bons-plans"))
            .child(titre("Vocaux"))
            .child(ligne(3, "couch", "Le Canapé"))
            .child(membre("Zélie", true))
            .child(membre("Nono", true).etat("screencast"))
            .child(membre("Baptou", false).etat("speaker-hifi"))
            .child(membre("Kiwi", false).etat("microphone-slash"))
            .child(titre("Anneaux vivants"))
            .child(vivant("Alexis", 0))
            .child(vivant("Marlo", 1))
            .child(titre("Réglages"))
            .child(
                LigneSalon::new("profil", "user-circle", "Profil")
                    .tuile(CouleurPad::Ciel.couleur()),
            )
            .child(
                LigneSalon::new("son", "microphone", "Voix et son")
                    .tuile(CouleurPad::Soleil.couleur())
                    .selectionnee(true),
            );

        let section = |titre: &'static str, contenu: AnyElement| {
            div()
                .flex()
                .flex_col()
                .gap(e(3.))
                .child(div().titre(jetons::TITRE_16).child(titre))
                .child(contenu)
        };

        let decor = div()
            .flex()
            .items_center()
            .gap(e(5.))
            .p(e(6.))
            .rounded(jetons::RAYON_CONTROLE)
            .bg(c.b3)
            .child(EtiquetteNom::new("Zélie").parle(true))
            .child(EtiquetteNom::new("Alexis"))
            .child(EtiquetteNom::new("Baptou").icone("speaker-hifi"))
            .child(EtiquetteNom::new("Kiwi").icone("microphone-slash"));

        let etat = self.appel;
        let barre = {
            let vue = vue.clone();
            BarreAppel::new(etat, move |action, _, cx| {
                vue.update(cx, |g, cx| {
                    let a = &mut g.appel;
                    match action {
                        ActionAppel::Micro => a.micro_coupe = !a.micro_coupe,
                        ActionAppel::Casque => a.casque_coupe = !a.casque_coupe,
                        ActionAppel::Camera => a.camera = !a.camera,
                        ActionAppel::Partage => a.partage = !a.partage,
                        ActionAppel::Soundboard => a.soundboard = !a.soundboard,
                        ActionAppel::Raccrocher => *a = EtatAppel::default(),
                    }
                    cx.notify();
                })
            })
        };
        let barres = div().flex().gap(e(6.)).child(barre).child(BarreAppel::new(
            EtatAppel { micro_coupe: true, casque_coupe: true, ..Default::default() },
            |_, _, _| {},
        ));

        let pads = [
            ("Décollage", "airplane", CouleurPad::Ciel),
            ("Ding", "bell", CouleurPad::Lavande),
            ("Meuh", "cow", CouleurPad::Saumon),
            ("Victoire", "confetti", CouleurPad::Menthe),
            ("Fail", "skull", CouleurPad::Rose),
            ("Alerte", "siren", CouleurPad::Soleil),
        ];
        let grille = div().grid().grid_cols(6).gap(e(2.)).children(
            pads.into_iter()
                .enumerate()
                .map(|(i, (nom, ic, couleur))| self.pad(i, nom, ic, couleur, cx)),
        );

        let vue_reaction = cx.entity();
        let reactions = div()
            .flex()
            .gap(e(1.5))
            .child(Reaction::new("feu", "fire", 4, self.reaction).on_change(move |v, _, cx| {
                vue_reaction.update(cx, |g, cx| {
                    g.reaction = v;
                    cx.notify();
                })
            }))
            .child(Reaction::new("coupe", "trophy", 2, false))
            .child(Reaction::new("canape", "couch", 3, true));

        let valeur = self.curseur.read(cx).value().end();
        let volume = div()
            .flex()
            .items_center()
            .gap(e(3.))
            .w(e(100.))
            .child(icone("speaker-high", c.secondaire))
            .child(Curseur::new(&self.curseur, "Volume de la soundboard"))
            .child(
                div()
                    .w(e(11.))
                    .text_right()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{valeur:.0} %")),
            );

        let onde_audio = |retour: bool| {
            let barres = (0..155)
                .map(|i| {
                    let bloc = i % 78;
                    // Enveloppe d'une prise de parole de 30 barres.
                    let fort = |debut: usize| {
                        ((i as f32 * 1.7).sin().abs() * 0.6 + 0.4)
                            * (std::f32::consts::PI * ((bloc - debut) as f32 / 30.)).sin()
                    };
                    let (niveau, couleur) = match bloc {
                        4..34 => (fort(4), c.voix),
                        44..74 if retour => (fort(44) * 0.7, CouleurPad::Ciel.couleur()),
                        _ => (0., c.discret.opacity(0.6)),
                    };
                    Barre { niveau, couleur }
                })
                .collect();
            CourbeAudio::new(barres, e(22.))
        };
        let courbes = div()
            .flex()
            .flex_col()
            .gap(e(3.))
            .p(e(6.))
            .rounded(jetons::RAYON_CONTROLE)
            .bg(c.b0)
            .child(onde_audio(true))
            .child(onde_audio(false));

        let contenu = div()
            .flex()
            .flex_col()
            .flex_1()
            .gap(e(6.))
            .p(e(8.))
            .bg(c.b2)
            .child(section("Étiquettes de nom", decor.into_any_element()))
            .child(section("Barre d'appel", barres.into_any_element()))
            .child(section("Pads", grille.into_any_element()))
            .child(section("Réactions", reactions.into_any_element()))
            .child(section("Curseur", volume.into_any_element()))
            .child(section("Courbe audio", courbes.into_any_element()));

        div().flex().size_full().child(rail).child(colonne).child(contenu).into_any_element()
    }

    /// Formulaires, parcours et fenêtre modale.
    fn formulaires(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let vue = cx.entity();
        let section = |titre: &'static str| {
            div().flex().flex_col().gap(e(3.)).child(div().titre(jetons::TITRE_16).child(titre))
        };
        let rangee = || div().flex().items_center().flex_wrap().gap(e(3.));

        let boutons = rangee()
            .child(Bouton::new("p", "Créer le serveur").principal())
            .child(Bouton::new("s", "Arrêter le test").icone("stop"))
            .child(Bouton::new("d", "Supprimer").danger())
            .child(Bouton::new("off", "Partager").principal().desactive(true))
            .child(Bouton::new("off2", "Annuler").desactive(true))
            .child(BoutonIcone::new("i1", "push-pin", "Messages épinglés"))
            .child(BoutonIcone::new("i2", "magnifying-glass", "Rechercher"))
            .child(BoutonIcone::new("i3", "users-three", "Membres").actif(true));

        let interrupteurs = rangee()
            .child(self.interrupteur(0, "Activé", cx))
            .child(self.interrupteur(1, "Désactivé", cx))
            .child(Interrupteur::new("gris", "Indisponible", false).desactive(true))
            .child(self.segmente(cx));

        let cases = div().flex().flex_col().w_full().children(
            ["Nono", "Zélie", "Baptou"].into_iter().enumerate().map(|(i, qui)| {
                let vue = vue.clone();
                Case::new(qui, qui, self.cases[i])
                    .ligne(
                        div()
                            .flex()
                            .items_center()
                            .gap(e(3.))
                            .child(Avatar::new(e(8.), Some(avatar(qui, false))))
                            .child(qui),
                    )
                    .on_change(move |v, _, cx| {
                        vue.update(cx, |g, cx| {
                            g.cases[i] = v;
                            cx.notify();
                        })
                    })
            }),
        );

        let statuts = rangee()
            .gap(e(5.))
            .child(
                Avatar::new(e(8.), Some(avatar("Zélie", false))).statut(Statut::EnLigne).sur(c.b2),
            )
            .child(Avatar::new(e(8.), Some(avatar("Kiwi", false))).statut(Statut::Absent).sur(c.b2))
            .child(
                Avatar::new(e(8.), Some(avatar("Tim", false))).statut(Statut::HorsLigne).sur(c.b2),
            )
            .child(Avatar::new(e(8.), None));

        let cartes = {
            let vue = vue.clone();
            let noms = ["Corail", "Soleil", "Ciel", "Menthe"];
            let cartes = noms
                .iter()
                .enumerate()
                .map(|(i, nom)| (SharedString::from(*nom), maquette(&format!("co-{i}.png"))))
                .collect();
            CartesOption::new("corps", cartes, self.carte, e(26.)).on_change(move |i, _, cx| {
                vue.update(cx, |g, cx| {
                    g.carte = i;
                    cx.notify();
                })
            })
        };

        let ouvrir = {
            let modale = self.modale.clone();
            Bouton::new("ouvrir", "Ouvrir la fenêtre")
                .on_click(move |_, window, cx| modale.update(cx, |m, cx| m.ouvrir(window, cx)))
        };
        let fermer = |id: &'static str, texte: &'static str| {
            let modale = self.modale.clone();
            Bouton::new(id, texte)
                .grand()
                .on_click(move |_, window, cx| modale.update(cx, |m, cx| m.fermer(window, cx)))
        };
        let contenu_modale = div()
            .flex()
            .flex_col()
            .gap(e(4.))
            .p(e(8.))
            .child(div().titre(jetons::TITRE_28).child("Nouveau serveur"))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Nom"))
            .child(Champ::new(&self.champs[1]))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(e(2.))
                    .child(fermer("m-annuler", "Annuler"))
                    .child(fermer("m-creer", "Créer le serveur").principal()),
            );

        let gauche = div()
            .flex()
            .flex_col()
            .gap(e(6.))
            .w(relative(0.5))
            .child(section("Boutons").child(boutons))
            .child(
                section("Champ : vide, rempli, erreur")
                    .child(Champ::new(&self.champs[0]).icone("plus"))
                    .child(Champ::new(&self.champs[1]))
                    .child(Champ::new(&self.champs[2]).erreur(Some(
                        "Ce pseudo est trop court. Mets au moins 3 caractères.".into(),
                    ))),
            )
            .child(section("Interrupteurs et sélecteur").child(interrupteurs))
            .child(section("Cases à cocher").child(cases));
        let droite = div()
            .flex()
            .flex_col()
            .gap(e(6.))
            .flex_1()
            .child(
                section("Étapes du parcours")
                    .child(Etapes::new(["Bonhomme", "Micro", "Webcam", "Prêt"], 1)),
            )
            .child(section("Cartes d'option").child(cartes))
            .child(section("Avatars : en ligne, absent, hors ligne, sans image").child(statuts))
            .child(section("Fenêtre modale").child(rangee().child(ouvrir)));

        div()
            .flex()
            .size_full()
            .gap(e(12.))
            .p(e(10.))
            .bg(c.b2)
            .child(gauche)
            .child(droite)
            .child(modale(&self.modale, "Nouveau serveur", px(560.), contenu_modale, cx))
            .into_any_element()
    }
}

impl Render for Galerie {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.rendus += 1;
        let page = match self.page {
            2 => self.vocal(cx),
            3 => self.formulaires(cx),
            4 => self.discussion(cx),
            5 => self.etats(cx),
            _ => self.planche(cx),
        };
        let aller = |page: usize| {
            move |g: &mut Self, cx: &mut Context<Self>| {
                g.page = page;
                cx.notify();
            }
        };
        let (un, deux, trois, quatre, cinq) = (aller(1), aller(2), aller(3), aller(4), aller(5));
        racine(cx)
            .size_full()
            .on_action(cx.listener(move |g, _: &Page1, _, cx| un(g, cx)))
            .on_action(cx.listener(move |g, _: &Page2, _, cx| deux(g, cx)))
            .on_action(cx.listener(move |g, _: &Page3, _, cx| trois(g, cx)))
            .on_action(cx.listener(move |g, _: &Page4, _, cx| quatre(g, cx)))
            .on_action(cx.listener(move |g, _: &Page5, _, cx| cinq(g, cx)))
            .child(page)
    }
}

fn preparer(cx: &mut App) {
    if let Err(erreur) = interface::initialiser(cx) {
        eprintln!("démarrage impossible : {erreur}");
        std::process::exit(1);
    }
    choisir_carte(Ambiance::Reglisse, cx);
    cx.bind_keys([
        KeyBinding::new("f1", Page1, None),
        KeyBinding::new("f2", Page2, None),
        KeyBinding::new("f3", Page3, None),
        KeyBinding::new("f4", AmbianceSuivante, None),
        KeyBinding::new("f5", ModeSuivant, None),
        KeyBinding::new("f6", Page4, None),
        KeyBinding::new("f7", Page5, None),
    ]);
    cx.on_action(|_: &AmbianceSuivante, cx| {
        let t = *theme::Theme::global(cx);
        let i = AMBIANCES.iter().position(|(a, _)| *a == t.ambiance()).unwrap_or(0);
        choisir_carte(AMBIANCES[(i + 1) % AMBIANCES.len()].0, cx);
    });
    cx.on_action(|_: &ModeSuivant, cx| {
        let t = *theme::Theme::global(cx);
        let mode = match t.mode() {
            Mode::Sombre => Mode::Clair,
            Mode::Clair => Mode::Automatique,
            Mode::Automatique => Mode::Sombre,
        };
        theme::choisir(t.ambiance(), mode, cx);
    });
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--capture", dossier] => {
            if let Err(erreur) = capturer(PathBuf::from(dossier)) {
                eprintln!("capture impossible : {erreur}");
                std::process::exit(1);
            }
        }
        ["--mesure"] => ouvrir(true),
        _ => ouvrir(false),
    }
}

fn ouvrir(mesure: bool) {
    gpui_kit::application().with_assets(Ressources).run(move |cx| {
        preparer(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1440.), px(900.)), cx)),
            ..Default::default()
        };
        let fenetre = gpui_kit::open_window(options, cx, |window, cx| {
            theme::suivre_systeme(window, cx);
            cx.new(|cx| Galerie::new(window, cx))
        });
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.spawn(async move |cx| {
            let Ok((fenetre, galerie)) = fenetre.await else {
                eprintln!("ouverture de la fenêtre impossible");
                return cx.update(|cx| cx.quit());
            };
            if mesure {
                mesurer(fenetre, galerie, cx).await;
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}

/// Compte les rendus au repos, puis pendant que deux voix bougent à 100 valeurs par seconde.
async fn mesurer(
    fenetre: gpui_kit::AnyWindowHandle,
    galerie: Entity<Galerie>,
    cx: &mut gpui_kit::AsyncApp,
) {
    let attendre = async |cx: &gpui_kit::AsyncApp, ms| {
        cx.background_executor().timer(Duration::from_millis(ms)).await;
    };
    let releve = |cx: &mut gpui_kit::AsyncApp| {
        cx.update(|cx| {
            let g = galerie.read(cx);
            (g.rendus, g.ondes.iter().map(|o| o.read(cx).rendus()).sum::<usize>())
        })
    };
    let _ = fenetre.update(cx, |_, _, cx| {
        galerie.update(cx, |g, cx| {
            g.page = 2;
            cx.notify();
        })
    });
    attendre(cx, 3000).await;

    let avant = releve(cx);
    attendre(cx, 5000).await;
    let apres = releve(cx);
    println!(
        "repos, 5 s : {} rendus de la vue, {} rendus d'onde",
        apres.0 - avant.0,
        apres.1 - avant.1
    );

    let debut = std::time::Instant::now();
    let avant = releve(cx);
    let mut i = 0.;
    while debut.elapsed() < Duration::from_secs(5) {
        i += 1.;
        let niveaux = [0.5 + 0.4 * f32::sin(i * 0.3), 0.5 + 0.4 * f32::cos(i * 0.2)];
        let _ = fenetre
            .update(cx, |_, window, cx| galerie.update(cx, |g, cx| g.parler(niveaux, window, cx)));
        attendre(cx, 10).await;
    }
    let apres = releve(cx);
    let secondes = debut.elapsed().as_secs_f32();
    println!(
        "deux voix, {i} niveaux en {secondes:.1} s : {:.1} rendus de vue par s, {:.1} par onde et par s",
        (apres.0 - avant.0) as f32 / secondes,
        (apres.1 - avant.1) as f32 / secondes / 2.,
    );

    // Deux voix à niveau constant : aucun rendu attendu.
    let _ = fenetre
        .update(cx, |_, window, cx| galerie.update(cx, |g, cx| g.parler([0.4, 0.4], window, cx)));
    attendre(cx, 500).await;
    let avant = releve(cx);
    attendre(cx, 3000).await;
    let apres = releve(cx);
    println!(
        "niveau constant, 3 s : {} rendus de la vue, {} rendus d'onde",
        apres.0 - avant.0,
        apres.1 - avant.1
    );

    // La page de discussion, avec ses images, puis avec le curseur dans le champ d'écriture.
    let _ = fenetre.update(cx, |_, _, cx| {
        galerie.update(cx, |g, cx| {
            g.page = 4;
            cx.notify();
        })
    });
    attendre(cx, 2000).await;
    for (etat, viser) in [("sans focus", false), ("champ d'écriture visé", true)] {
        if viser {
            let _ = fenetre.update(cx, |_, window, cx| {
                let focus = galerie.read(cx).saisies[0].focus_handle(cx);
                window.focus(&focus, cx);
            });
            attendre(cx, 500).await;
        }
        let avant = releve(cx);
        attendre(cx, 5000).await;
        let active = fenetre.update(cx, |_, window, _| window.is_window_active()).unwrap_or(false);
        println!(
            "discussion {etat}, 5 s : {} rendus de la vue (fenêtre active : {active})",
            releve(cx).0 - avant.0
        );
    }
}

/// Rend les pages hors écran, sans ouvrir de fenêtre. Linux seulement.
fn capturer(dossier: PathBuf) -> Result<(), Box<dyn std::error::Error>> {
    use gpui_kit::HeadlessAppContext;

    std::fs::create_dir_all(&dossier)?;
    let texte = gpui_kit::platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        texte,
        std::sync::Arc::new(Ressources),
        gpui_kit::platform::current_headless_renderer,
    );
    cx.update(preparer);

    let vues = [
        ("planche-reglisse", 1, Ambiance::Reglisse, Mode::Sombre, false, 0),
        ("planche-cassis", 1, Ambiance::Cassis, Mode::Sombre, false, 0),
        ("planche-clair", 1, Ambiance::LaitFraise, Mode::Clair, false, 0),
        ("planche-caramel", 1, Ambiance::Caramel, Mode::Sombre, false, 0),
        ("planche-bleu-nuit", 1, Ambiance::BleuNuit, Mode::Sombre, false, 0),
        ("vocal-sombre", 2, Ambiance::Cassis, Mode::Sombre, false, 0),
        ("vocal-clair", 2, Ambiance::Cassis, Mode::Clair, false, 0),
        ("formulaires-sombre", 3, Ambiance::Cassis, Mode::Sombre, false, 0),
        ("formulaires-clair", 3, Ambiance::Cassis, Mode::Clair, false, 0),
        ("modale", 3, Ambiance::Caramel, Mode::Sombre, true, 0),
        ("focus-clavier", 3, Ambiance::Cassis, Mode::Sombre, false, 2),
        ("focus-rail", 2, Ambiance::Cassis, Mode::Sombre, false, 2),
        ("discussion", 4, Ambiance::Cassis, Mode::Sombre, false, 0),
        ("discussion-clair", 4, Ambiance::Cassis, Mode::Clair, false, 0),
        ("etats", 5, Ambiance::Cassis, Mode::Sombre, false, 0),
        ("etats-clair", 5, Ambiance::Cassis, Mode::Clair, false, 0),
    ];
    for (nom, page, ambiance, mode, avec_modale, tabulations) in vues {
        cx.update(|cx| theme::choisir(ambiance, mode, cx));
        let mut galerie = None;
        let fenetre = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
            let vue = cx.new(|cx| Galerie::new(window, cx));
            vue.update(cx, |g, _| g.page = page);
            galerie = Some(vue.clone());
            cx.new(|cx| Root::new(vue, window, cx))
        })?;
        let fenetre = fenetre.into();
        cx.update_window(fenetre, |_, window, cx| {
            if let Some(galerie) = &galerie {
                galerie.update(cx, |g, cx| {
                    g.parler([0.45, 1.], window, cx);
                    if avec_modale {
                        g.modale.update(cx, |m, cx| m.ouvrir(window, cx));
                    }
                });
            }
        })?;
        for _ in 0..tabulations {
            cx.update_window(fenetre, |_, window, cx| {
                window.draw(cx).clear(cx);
                window
                    .dispatch_keystroke(gpui_kit::Keystroke::parse("tab").unwrap_or_default(), cx);
            })?;
        }
        if nom.starts_with("etats") {
            cx.update_window(fenetre, |_, window, cx| {
                window.draw(cx).clear(cx);
                if let Some(galerie) = &galerie {
                    let liste = galerie.read(cx).listes[0].clone();
                    window.focus(&liste.focus_handle(cx), cx);
                }
                window.draw(cx).clear(cx);
                for touche in ["enter", "down"] {
                    window.dispatch_keystroke(
                        gpui_kit::Keystroke::parse(touche).unwrap_or_default(),
                        cx,
                    );
                    window.draw(cx).clear(cx);
                }
            })?;
        }
        // Les images se chargent en tâche de fond.
        for _ in 0..3 {
            cx.run_until_parked();
            cx.advance_clock(Duration::from_millis(100));
            cx.update_window(fenetre, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })?;
        }
        let chemin = dossier.join(format!("{nom}.png"));
        cx.capture_screenshot(fenetre)?.save(&chemin)?;
        println!("{}", chemin.display());
    }
    Ok(())
}
