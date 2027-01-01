//! La fenêtre : barre de titre, rail, colonne des salons, écran courant et fenêtre superposée.

use std::{sync::Arc, time::Duration};

use crate::composants::mouvement;
use gpui_kit::{
    AnyView, App, Context, Div, Entity, KeystrokeEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PlatformInput, QuitMode, SharedString, Task, TitlebarOptions,
    Window, WindowBounds, WindowDecorations, WindowOptions, base::Button, div, point, prelude::*,
    px, rgb, size,
};

use client_reseau::{Client, Liaison, Nouvelle};
use futures::{StreamExt as _, channel::mpsc::UnboundedReceiver};

use crate::composants::bandeau_appel;
use crate::ecrans::vocal::avec_menu;
use crate::{
    Ressources,
    appel::{self, Phase},
    branchement,
    bureau::{Manque, manque},
    composants::*,
    ecrans::{self, partage::PetitLecteur},
    etat::{Ecran, Etat, PageReglages, Superposition, mot_presence, statut},
    exemple, images,
    jetons::{self, e},
    preferences,
    theme::{self, couleurs},
};

pub struct Application {
    pub etat: Entity<Etat>,
    /// Vue de l'écran courant : une seule vit à la fois.
    courante: Option<(Ecran, AnyView)>,
    superposee: Option<(Superposition, AnyView)>,
    petit: Option<Entity<PetitLecteur>>,
}

/// Fait `quoi` quand cette fenêtre se ferme. La surcouche s'ouvre et se ferme sans cesse.
fn a_la_fermeture(window: &Window, cx: &mut App, quoi: impl Fn(&mut App) + 'static) {
    let principale = window.window_handle().window_id();
    cx.on_window_closed(move |cx, fermee| {
        if fermee == principale {
            quoi(cx);
        }
    })
    .detach();
}

/// Ouvre l'application sur la session gardée, ou sur l'écran de connexion.
pub fn lancer() {
    gpui_kit::application().with_assets(Ressources).run(|cx| {
        if let Err(erreur) = crate::initialiser(cx) {
            eprintln!("démarrage impossible : {erreur}");
            return cx.quit();
        }
        // L'aperçu utilise les mêmes vues, sans ouvrir la session ni le cache du compte.
        let apercu = scene_demandee(std::env::args().skip(1));
        let session = if apercu.is_some() {
            None
        } else {
            let (config, cache) = branchement::dossiers();
            preferences::charger(config.join("reglages.json"), cx);
            ecrans::ranger_inscription(Arc::new(client_reseau::TrousseauSysteme), cx);
            match Client::demarrer(cache) {
                Ok(pret) => Some(pret),
                Err(erreur) => {
                    eprintln!("démarrage impossible : {erreur}");
                    return cx.quit();
                }
            }
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1440.), px(900.)), cx)),
            window_min_size: Some(size(px(960.), px(600.))),
            app_id: Some("fr.ondcord.OndCord".into()),
            // Une seule barre de titre : la nôtre.
            titlebar: Some(TitlebarOptions {
                title: Some("OndCord".into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_decorations: Some(WindowDecorations::Client),
            // Un partage regardé sur un second écran pendant un jeu garde ses 60 images par seconde.
            // Rien ne se dessine pour autant quand rien ne change.
            inactive_frame_interval: None,
            ..Default::default()
        };
        let fenetre = gpui_kit::open_window(options, cx, move |window, cx| {
            window.set_window_title("OndCord");
            theme::suivre_systeme(window, cx);
            if let Some((client, nouvelles)) = session {
                cx.new(|cx| Application::reelle(client, nouvelles, window, cx))
            } else {
                window.set_window_title("OndCord · Aperçu hors ligne");
                let vue = cx.new(Application::exemple);
                let etat = vue.read(cx).etat.clone();
                etat.update(cx, |etat, _| {
                    etat.fenetre_visible = true;
                    etat.fenetre_active = true;
                });
                match ecrans::scenes().into_iter().find(|s| Some(s.nom) == apercu.as_deref()) {
                    Some(scene) => montrer_scene(&etat, &scene, window, cx),
                    None => eprintln!("scène d'aperçu inconnue"),
                }
                a_la_fermeture(window, cx, |cx| cx.quit());
                vue
            }
        });
        // C'est `Application` qui quitte, une fois l'appel raccroché.
        cx.set_quit_mode(QuitMode::Explicit);
        cx.spawn(async move |cx| {
            if let Err(erreur) = fenetre.await {
                eprintln!("fenêtre impossible : {erreur:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
}

/// `--apercu <scène>` montre un écran d'exemple ; `--apercu-salon`, la maquette 02.
fn scene_demandee(mut mots: impl Iterator<Item = String>) -> Option<String> {
    while let Some(mot) = mots.next() {
        match mot.as_str() {
            "--apercu-salon" => return Some("02-vocal".into()),
            "--apercu" => return Some(mots.next().unwrap_or_default()),
            _ => {}
        }
    }
    None
}

/// Prépare une scène puis rejoue ses clics, comme l'exemple `ecrans`.
fn montrer_scene(etat: &Entity<Etat>, scene: &ecrans::Scene, window: &mut Window, cx: &mut App) {
    let mode = if scene.clair { theme::Mode::Clair } else { theme::Mode::Sombre };
    theme::choisir(protocole::Ambiance::Reglisse, mode, cx);
    etat.update(cx, scene.preparer);
    let clics = scene.clics;
    window
        .spawn(cx, async move |cx| {
            for (x, y) in clics {
                cx.background_executor().timer(Duration::from_millis(700)).await;
                // `x` négatif : clic droit. `y` négatif : survol sans clic.
                let position = point(px(x.abs()), px(y.abs()));
                let button = if *x < 0. { MouseButton::Right } else { MouseButton::Left };
                let clic = [
                    PlatformInput::MouseMove(MouseMoveEvent { position, ..Default::default() }),
                    PlatformInput::MouseDown(MouseDownEvent {
                        button,
                        position,
                        click_count: 1,
                        ..Default::default()
                    }),
                    PlatformInput::MouseUp(MouseUpEvent {
                        button,
                        position,
                        click_count: 1,
                        ..Default::default()
                    }),
                ];
                let _ = cx.update(|window, cx| {
                    for evenement in clic.into_iter().take(if *y < 0. { 1 } else { 3 }) {
                        window.dispatch_event(evenement, cx);
                    }
                });
            }
        })
        .detach();
}

impl Application {
    /// Reliée au serveur : chaque nouvelle passe par [`branchement::recevoir`].
    pub(crate) fn reelle(
        client: Client,
        mut nouvelles: UnboundedReceiver<Nouvelle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let etat = cx.new(|_| Etat::reel(client));
        // Selon le système, la fenêtre naît déjà devant et rien ne le signale ensuite.
        etat.update(cx, |etat, _| {
            etat.fenetre_active = window.is_window_active();
            etat.fenetre_visible = window.is_visible();
        });
        // Les essais donnent de faux lanceurs.
        #[cfg(not(test))]
        etat.update(cx, |etat, cx| etat.suivre_les_jeux(::jeux::Sources::du_systeme(), cx));
        crate::sons::brancher(etat.downgrade(), cx);
        ecrans::brancher_inscription(&etat, cx);
        #[cfg(not(test))]
        let surcouche = crate::surcouche::brancher(&etat, crate::surcouche::bureau, cx);
        let suivi = etat.clone();
        cx.spawn(async move |_, cx| {
            while let Some(nouvelle) = nouvelles.next().await {
                cx.update(|cx| branchement::recevoir(&suivi, nouvelle, cx));
            }
        })
        .detach();
        let suivi = etat.clone();
        a_la_fermeture(window, cx, move |cx| {
            // Plus rien ne se dessine ; le micro, la caméra et le partage s'arrêtent tout de suite.
            let fin = appel::raccrocher_et_attendre(&suivi, cx);
            // Plus d'appel : la surcouche se ferme aussi.
            #[cfg(not(test))]
            surcouche.update(cx, |gardien, cx| gardien.accorder(cx));
            let affichage = images::laisser_finir(cx);
            cx.spawn(async move |cx| {
                fin.await;
                affichage.await;
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
        let devant = |vue: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            let (active, visible) = (window.is_window_active(), window.is_visible());
            vue.etat.update(cx, |etat, cx| {
                etat.fenetre_active = active;
                etat.fenetre_visible = visible;
                etat.accorder_lecture(cx);
                etat.accorder_videos();
                // Le décor du salon suit la fenêtre.
                cx.notify();
            });
            branchement::marquer_lu(&vue.etat, cx);
        };
        cx.observe_window_activation(window, devant).detach();
        cx.observe_window_visibility(window, move |vue, _, window, cx| {
            devant(vue, window, cx);
            // Les GIF arrêtés pendant ce temps repartent au prochain dessin.
            window.refresh();
        })
        .detach();
        cx.observe_keystrokes(|vue, ev: &KeystrokeEvent, _, cx| {
            vue.etat.update(cx, |etat, cx| etat.touche_fenetre(&ev.keystroke, cx));
            // « Tout lire », annoncé par le menu du serveur.
            if ev.keystroke.key == "escape" && ev.keystroke.modifiers.shift {
                let serveur = vue.etat.read(cx).serveur;
                ecrans::serveurs::tout_lire(&vue.etat, serveur, cx);
            }
        })
        .detach();
        Self::avec(etat, cx)
    }

    /// Données d'exemple, pour les photos et les essais.
    pub fn exemple(cx: &mut Context<Self>) -> Self {
        let etat = cx.new(|_| exemple::etat());
        Self::avec(etat, cx)
    }

    fn avec(etat: Entity<Etat>, cx: &mut Context<Self>) -> Self {
        cx.observe(&etat, |_, etat, cx| {
            etat.update(cx, Etat::suivre_appel_prive);
            accorder(&etat, cx);
            cx.notify();
        })
        .detach();
        cx.observe_keystrokes(|vue, ev: &KeystrokeEvent, _, cx| {
            vue.etat.update(cx, |etat, cx| etat.raccourci_global(&ev.keystroke, cx));
        })
        .detach();
        Self { etat, courante: None, superposee: None, petit: None }
    }

    /// Crée la vue de l'écran s'il vient de changer.
    fn vue(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyView {
        let ecran = self.etat.read(cx).ecran;
        if let Some((e, vue)) = &self.courante
            && ecrans::meme_vue(*e, ecran)
        {
            return vue.clone();
        }
        let vue = ecrans::vue(ecran, &self.etat, window, cx);
        self.courante = Some((ecran, vue.clone()));
        vue
    }

    fn petit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<PetitLecteur>> {
        let voulu = self.etat.read(cx).petit;
        if self.petit.as_ref().map(|p| p.read(cx).partage) != voulu {
            let etat = self.etat.clone();
            self.petit = voulu.map(|v| cx.new(|cx| PetitLecteur::new(etat, v, window, cx)));
        }
        self.petit.clone()
    }

    fn superposition(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyView> {
        let Some(voulue) = self.etat.read(cx).superposition else {
            self.superposee = None;
            return None;
        };
        if let Some((s, vue)) = &self.superposee
            && *s == voulue
        {
            return Some(vue.clone());
        }
        let vue = ecrans::superposition(voulue, &self.etat, window, cx);
        self.superposee = Some((voulue, vue.clone()));
        Some(vue)
    }

    /// Appel en cours, si on regarde autre chose, et carte de la personne.
    pub(crate) fn pied(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        pied(&self.etat, window, cx)
    }
}

/// Donne à la fenêtre l'ambiance du serveur montré.
pub(crate) fn accorder(etat: &Entity<Etat>, cx: &mut App) {
    let etat = etat.read(cx);
    if let Some(Superposition::CreerServeur | Superposition::Rejoindre) = etat.superposition {
        return; // Cette fenêtre fait essayer les ambiances.
    }
    let serveur = match etat.ecran {
        Ecran::Texte(_) | Ecran::Vocal(_) | Ecran::Partage(..) | Ecran::Accueil => {
            Some(etat.serveur)
        }
        Ecran::ReglagesServeur(id) => Some(id),
        _ => None,
    };
    let ambiance = serveur.and_then(|id| etat.serveur(id)).map(|s| s.ambiance);
    theme::pour_serveur(ambiance, cx);
}

/// Bas de la colonne de gauche, commun aux serveurs et aux messages privés.
pub fn pied(etat: &Entity<Etat>, window: &Window, cx: &mut App) -> impl IntoElement + use<> {
    let c = couleurs(cx);
    let (nom, image, presence, appel, salon, detail, dans_le_vocal, essai) =
        etat.update(cx, |etat, cx| {
            let moi = etat.moi;
            // Coupé en plein appel : la carte dit où en est la reprise (maquette 43).
            let essai = etat.essai.filter(|_| etat.liaison == Some(Liaison::Reconnexion));
            (
                etat.nom(moi),
                etat.avatar(moi, e(8.), false, window, cx),
                etat.utilisateur(moi).map(|u| u.presence),
                etat.appel,
                etat.vocal.and_then(|id| etat.salon(id)).cloned(),
                etat.vocal.map_or_else(String::new, |id| {
                    let nombre = etat.presents_dans(id).count();
                    if let Some((essai, _)) = essai {
                        return format!("Reconnexion, essai {essai}");
                    }
                    match (etat.client.is_some(), nombre) {
                        (false, _) => format!("18 ms, {nombre} personnes"),
                        (true, _) if etat.phase() != Some(Phase::Dedans) => match etat.phase() {
                            Some(Phase::Entree) => "Connexion…".into(),
                            Some(_) => "Nouvel essai en cours…".into(),
                            None => "Connexion perdue".into(),
                        },
                        (true, 2..) => format!("{nombre} personnes"),
                        (true, _) => "Tu es seul pour l'instant".into(),
                    }
                }),
                matches!(etat.ecran, Ecran::Vocal(_) | Ecran::Partage(..)),
                essai,
            )
        });
    let agir = |f: fn(&mut Etat, &mut Context<Etat>)| {
        let etat = etat.clone();
        move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| etat.update(cx, f)
    };
    // Le bas de colonne va d'un bord à l'autre, sur son propre fond.
    let filet = || div().h(px(1.)).w_full().bg(c.filet);
    let mut avatar = Avatar::new(e(8.), image);
    if let Some(presence) = presence {
        avatar = avatar.statut(statut(presence));
    }
    div()
        .flex()
        .flex_col()
        .flex_none()
        .mx(-e(2.))
        .px(e(2.))
        .bg(theme::melanger(c.b0, c.b1, 0.60))
        .children(salon.filter(|_| !dans_le_vocal).map(|salon| {
            div().flex().flex_col().child(filet()).child(
                div()
                    .flex()
                    .items_center()
                    .gap(e(3.))
                    .h(e(15.))
                    .pl(e(3.))
                    .pr(e(2.))
                    .child(
                        icone("waveform", if essai.is_some() { c.voix } else { c.succes })
                            .size(e(5.)),
                    )
                    .child(
                        Button::new("qualite-connexion")
                            .accessibility_label("Qualité de la connexion")
                            .flex()
                            .flex_col()
                            .items_start()
                            .flex_1()
                            .min_w_0()
                            .rounded(jetons::RAYON_LIGNE)
                            .cursor_pointer()
                            .hover(|s| s.bg(c.b3))
                            .focus_visible(|s| s.shadow(c.focus()))
                            .on_click(agir(|e, cx| e.ouvrir(Superposition::Connexion, cx)))
                            .child(
                                div()
                                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(salon.nom),
                            )
                            .child(
                                div()
                                    .taille(jetons::TEXTE_SECONDAIRE)
                                    .text_color(c.discret)
                                    .truncate()
                                    .child(detail),
                            ),
                    )
                    .child(
                        Button::new("raccrocher-colonne")
                            .accessibility_label("Raccrocher")
                            .size(e(8.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(jetons::RAYON_LIGNE)
                            .cursor_pointer()
                            .hover(|s| s.bg(c.b3))
                            .tooltip(infobulle("Raccrocher"))
                            .child(icone_pleine("phone-disconnect", c.erreur))
                            .on_click(agir(Etat::raccrocher)),
                    ),
            )
        }))
        .child(filet())
        .child(
            div()
                .flex()
                .items_center()
                .gap(e(1.))
                .h(e(14.))
                .pl(e(3.))
                .child(
                    Button::new("mon-statut")
                        .accessibility_label("Mon statut")
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .rounded(jetons::RAYON_LIGNE)
                        .cursor_pointer()
                        .hover(|s| s.bg(c.b3))
                        .focus_visible(|s| s.shadow(c.focus()))
                        .child(avatar)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .pl(e(1.5))
                                .child(
                                    div()
                                        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                        .truncate()
                                        .child(nom),
                                )
                                .children(presence.map(|p| {
                                    div()
                                        .taille(jetons::TEXTE_SECONDAIRE)
                                        .text_color(c.discret)
                                        .truncate()
                                        .child(mot_presence(p))
                                })),
                        )
                        .on_click(agir(|etat, cx| etat.ouvrir(Superposition::MonStatut, cx))),
                )
                .child(avec_menu(
                    BoutonIcone::new(
                        "micro",
                        if appel.micro_coupe { "microphone-slash" } else { "microphone" },
                        if appel.micro_coupe { "Rouvrir le micro" } else { "Couper le micro" },
                    )
                    .on_click(agir(Etat::couper_micro)),
                    etat,
                    false,
                ))
                .child(avec_menu(
                    BoutonIcone::new(
                        "casque",
                        if appel.casque_coupe { "headphones-slash" } else { "headphones" },
                        if appel.casque_coupe { "Réactiver le son" } else { "Couper le son" },
                    )
                    .actif(appel.casque_coupe)
                    .on_click(agir(Etat::couper_casque)),
                    etat,
                    true,
                ))
                .child(BoutonIcone::new("reglages", "gear-six", "Réglages").on_click(agir(
                    |etat, cx| etat.aller(Ecran::Reglages(PageReglages::VoixEtSon), cx),
                ))),
        )
}

/// Coupé avec un salon écrit ouvert : le bandeau va sous son en-tête (maquette 43).
pub(crate) fn bandeau_dans_le_fil(etat: &Etat) -> bool {
    etat.liaison == Some(Liaison::Reconnexion) && matches!(etat.ecran, Ecran::Texte(_))
}

/// Redessine à la prochaine seconde pleine du décompte, et seulement tant que le bandeau est
/// dessiné : la minuterie disparaît avec lui.
fn decompter(reste: Duration, window: &mut Window, cx: &mut App) {
    let minuterie = window.use_keyed_state("decompte", cx, |_, _| None::<Task<()>>);
    minuterie.update(cx, |tache, cx| {
        if tache.is_some() {
            return;
        }
        let ms = (reste.as_millis() as u64).saturating_sub(1) % 1000 + 1;
        *tache = Some(cx.spawn(async move |tache, cx| {
            cx.background_executor().timer(Duration::from_millis(ms)).await;
            _ = tache.update(cx, |tache, cx| {
                *tache = None;
                cx.notify();
            });
        }));
    });
}

/// Ce que la personne doit savoir sur sa connexion.
pub(crate) fn bandeau(etat: &Entity<Etat>, window: &mut Window, cx: &mut App) -> Option<Div> {
    let c = couleurs(cx);
    let maintenant = cx.background_executor().now();
    let lu = etat.read(cx);
    let dehors = matches!(lu.ecran, Ecran::Connexion | Ecran::Ouverture | Ecran::Bienvenue(_));
    let mut reste = None;
    let (dessin, texte): (_, SharedString) = match (lu.liaison, &lu.avis) {
        (Some(Liaison::Reconnexion), _) if !dehors => {
            reste = lu
                .essai
                .map(|(_, quand)| quand.saturating_duration_since(maintenant))
                .filter(|r| !r.is_zero());
            let quand = match reste {
                Some(r) => format!("dans {} s.", r.as_millis().div_ceil(1000)),
                None => "en cours…".into(),
            };
            ("wifi-slash", format!("Connexion perdue. Nouvel essai {quand}").into())
        }
        (_, Some(avis)) => ("warning-circle", avis.clone()),
        _ => return None,
    };
    let fermable = lu.avis.as_ref() == Some(&texte);
    if let Some(reste) = reste {
        decompter(reste, window, cx);
    }
    let manque = manque(&texte);
    let remede = |id: &'static str, nom: &'static str, agir: fn(&mut Etat, &mut Context<Etat>)| {
        let etat = etat.clone();
        Bouton::new(id, nom).on_click(move |_, _, cx| etat.update(cx, agir))
    };
    let encore = (manque == Some(Manque::Bureau))
        .then(|| remede("reessayer-touches", "Réessayer", Etat::reessayer_touches));
    let voix = manque.map(|_| remede("a-la-voix", "Ouvrir quand je parle", Etat::passer_a_la_voix));
    let coupe = dessin == "wifi-slash";
    let relier = coupe.then(|| {
        remede("relier", "Réessayer", |etat, cx| {
            if let Some(client) = &etat.client {
                client.relier();
            }
            // L'essai part maintenant : le décompte s'arrête.
            if let Some((_, quand)) = &mut etat.essai {
                *quand = cx.background_executor().now();
                cx.notify();
            }
        })
    });
    let etat = etat.clone();
    Some(
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap(e(2.))
            .min_h(jetons::CONTROLE)
            .px(e(4.))
            .when(manque.is_some(), |d| d.py(e(1.)))
            .bg(c.b3)
            // La maquette 43 : ambre dans tous les thèmes.
            .when(coupe, |d| {
                d.min_h(e(11.))
                    .gap(e(3.))
                    .pl(e(6.))
                    .pr(e(3.))
                    .bg(rgb(0xFFC861))
                    .text_color(rgb(0x2B1025))
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
            })
            .child(match coupe {
                true => icone_pleine(dessin, rgb(0x2B1025).into()),
                false => icone(dessin, c.voix),
            })
            .child(div().min_w_0().when(coupe, |d| d.flex_1()).child(texte))
            .children(relier)
            .children(encore)
            .children(voix)
            .when(fermable, |d| {
                d.child(BoutonIcone::new("fermer-avis", "x", "Fermer").on_click(move |_, _, cx| {
                    etat.update(cx, |etat, cx| {
                        etat.avis = None;
                        cx.notify();
                    });
                }))
            }),
    )
}

/// Sans barre du système, Linux ne donne pas de bords : on les fournit.
#[cfg(target_os = "linux")]
fn bords(window: &Window) -> Vec<gpui_kit::Div> {
    use gpui_kit::{Decorations, MouseButton, ResizeEdge as Bord};
    let Decorations::Client { tiling } = window.window_decorations() else {
        return Vec::new();
    };
    if window.is_maximized() || window.is_fullscreen() {
        return Vec::new();
    }
    let (fin, coin) = (px(5.), px(12.));
    let bord = |cote: Bord, colle: bool| {
        let d = div().absolute().when(!colle, |d| {
            d.occlude().on_mouse_down(MouseButton::Left, move |_, window, _| {
                window.start_window_resize(cote);
            })
        });
        match cote {
            Bord::Top => d.top_0().left(coin).right(coin).h(fin).cursor_ns_resize(),
            Bord::Bottom => d.bottom_0().left(coin).right(coin).h(fin).cursor_ns_resize(),
            Bord::Left => d.left_0().top(coin).bottom(coin).w(fin).cursor_ew_resize(),
            Bord::Right => d.right_0().top(coin).bottom(coin).w(fin).cursor_ew_resize(),
            Bord::TopLeft => d.top_0().left_0().size(fin).cursor_nwse_resize(),
            Bord::BottomRight => d.bottom_0().right_0().size(coin).cursor_nwse_resize(),
            Bord::TopRight => d.top_0().right_0().size(fin).cursor_nesw_resize(),
            Bord::BottomLeft => d.bottom_0().left_0().size(fin).cursor_nesw_resize(),
        }
    };
    vec![
        bord(Bord::Top, tiling.top),
        bord(Bord::Bottom, tiling.bottom),
        bord(Bord::Left, tiling.left),
        bord(Bord::Right, tiling.right),
        bord(Bord::TopLeft, tiling.top || tiling.left),
        bord(Bord::TopRight, tiling.top || tiling.right),
        bord(Bord::BottomLeft, tiling.bottom || tiling.left),
        bord(Bord::BottomRight, tiling.bottom || tiling.right),
    ]
}

/// Windows et macOS gèrent leurs bords eux-mêmes.
#[cfg(not(target_os = "linux"))]
fn bords(_: &Window) -> Vec<gpui_kit::Div> {
    Vec::new()
}

impl Render for Application {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.set_rem_size(jetons::REM * theme::echelle_du_texte(cx));
        let ecran = self.etat.read(cx).ecran;
        let c = couleurs(cx);
        // La vue qui part vit jusqu'au bout : celle qui arrive reprend sa vidéo sans trou.
        let _partante = self.petit.clone();
        let petit = self.petit(window, cx);
        let vue = self.vue(window, cx);
        // Une page neuve entre en douceur ; la même, mise à jour, ne bouge pas.
        let page = ("page", vue.entity_id());
        let superposee = self.superposition(window, cx);
        let rail = ecrans::avec_rail(ecran)
            .then(|| ecrans::serveurs::rail(&self.etat, cx).into_any_element());
        let colonne = ecrans::avec_colonne(self.etat.read(cx)).then(|| {
            let pied = self.pied(window, cx).into_any_element();
            ecrans::serveurs::colonne(&self.etat, pied, window, cx).into_any_element()
        });
        // Le serveur refuse cette version : rien d'autre n'a de sens tant qu'elle reste.
        if self.etat.read(cx).liaison == Some(Liaison::VersionIncompatible) {
            return racine(cx)
                .relative()
                .size_full()
                .flex()
                .flex_col()
                .bg(c.b0)
                .child(BarreTitre)
                .child(ecrans::ecran_version(&self.etat, cx))
                .children(bords(window));
        }
        racine(cx)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(c.b0)
            .child(BarreTitre)
            .children(
                (!bandeau_dans_le_fil(self.etat.read(cx)))
                    .then(|| bandeau(&self.etat, window, cx))
                    .flatten()
                    .map(|b| mouvement::entree(b, "bandeau")),
            )
            .children(bandeau_appel(&self.etat, window, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .children(rail)
                    .children(colonne)
                    .child(mouvement::entree(div().flex_1().min_w_0().h_full().child(vue), page)),
            )
            // Au-dessus du champ d'écriture et de la barre d'appel.
            .children(petit.map(|p| {
                let p = mouvement::entree(div().child(p), "petit-lecteur");
                div().absolute().right(e(5.)).bottom(e(22.)).child(p)
            }))
            .children(superposee)
            .child(menu::Menu::de(window, cx))
            .children(bords(window))
    }
}
