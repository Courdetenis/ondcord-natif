//! La fenêtre : barre de titre, rail, colonne des salons, écran courant et fenêtre superposée.

use std::sync::Arc;

use crate::composants::mouvement;
use gpui_kit::{
    AnyView, App, Context, Div, Entity, KeystrokeEvent, QuitMode, SharedString, TitlebarOptions,
    Window, WindowBounds, WindowDecorations, WindowOptions, base::Button, div, prelude::*, px,
    size,
};
use protocole::{GenreSalon, IdSalon};

use client_reseau::{Client, Liaison, Nouvelle};
use futures::{StreamExt as _, channel::mpsc::UnboundedReceiver};

use crate::{
    Ressources,
    appel::{self, Phase},
    branchement,
    bureau::{Manque, manque},
    composants::*,
    ecrans::{self, partage::PetitLecteur},
    etat::{Ecran, Etat, PageReglages, Superposition, icone_salon, image_serveur, statut},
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

/// Ouvre l'application sur la session gardée, ou sur l'écran de connexion.
pub fn lancer() {
    gpui_kit::application().with_assets(Ressources).run(|cx| {
        if let Err(erreur) = crate::initialiser(cx) {
            eprintln!("démarrage impossible : {erreur}");
            return cx.quit();
        }
        let (config, cache) = branchement::dossiers();
        preferences::charger(config.join("reglages.json"), cx);
        ecrans::ranger_inscription(Arc::new(client_reseau::TrousseauSysteme), cx);
        let (client, nouvelles) = match Client::demarrer(cache) {
            Ok(pret) => pret,
            Err(erreur) => {
                eprintln!("démarrage impossible : {erreur}");
                return cx.quit();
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
        let fenetre = gpui_kit::open_window(options, cx, |window, cx| {
            window.set_window_title("OndCord");
            theme::suivre_systeme(window, cx);
            cx.new(|cx| Application::reelle(client, nouvelles, window, cx))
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
        crate::sons::brancher(etat.downgrade(), cx);
        ecrans::brancher_inscription(&etat, cx);
        let suivi = etat.clone();
        cx.spawn(async move |_, cx| {
            while let Some(nouvelle) = nouvelles.next().await {
                cx.update(|cx| branchement::recevoir(&suivi, nouvelle, cx));
            }
        })
        .detach();
        let suivi = etat.clone();
        cx.on_window_closed(move |cx, _| {
            // Plus rien ne se dessine ; le micro, la caméra et le partage s'arrêtent tout de suite.
            let fin = appel::raccrocher_et_attendre(&suivi, cx);
            let affichage = images::laisser_finir(cx);
            cx.spawn(async move |cx| {
                fin.await;
                affichage.await;
                cx.update(|cx| cx.quit());
            })
            .detach();
        })
        .detach();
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
            accorder(&etat, cx);
            cx.notify();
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

    fn aller(
        &self,
        ecran: Ecran,
    ) -> impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static {
        let etat = self.etat.clone();
        move |_, _, cx| etat.update(cx, |etat, cx| etat.aller(ecran, cx))
    }

    fn rail(&self, cx: &App) -> impl IntoElement {
        let etat = self.etat.read(cx);
        let prive = matches!(etat.ecran, Ecran::Amis | Ecran::Prive(_));
        let ajout = self.etat.clone();
        let en_attente = etat.prives_en_attente();
        RailServeurs::default()
            .child(
                PastilleServeur::new("prives", "Messages privés")
                    .icone("chats-circle")
                    .selectionnee(prive)
                    .non_lus(en_attente)
                    .on_click(self.aller(Ecran::Amis)),
            )
            .child(separateur_rail(cx))
            .children(etat.serveurs.iter().map(|s| {
                let non_lus = etat.salons_de(s.id, false).map(|salon| etat.non_lus(salon.id)).sum();
                let actif = !prive && etat.serveur == s.id;
                let (montrer, id) = (self.etat.clone(), s.id);
                PastilleServeur::new(("serveur", s.id.0 as usize), s.nom.clone())
                    .image(image_serveur(&s.image, cx))
                    .selectionnee(actif)
                    .non_lus(if actif { 0 } else { non_lus })
                    .on_click(move |_, _, cx| {
                        montrer.update(cx, |etat, cx| etat.montrer_serveur(id, cx));
                    })
            }))
            .child(
                PastilleServeur::new("ajouter", "Créer ou rejoindre un serveur")
                    .icone("plus")
                    .on_click(move |_, _, cx| {
                        ajout.update(cx, |e, cx| e.ouvrir(Superposition::CreerServeur, cx));
                    }),
            )
    }

    fn colonne(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (ecran, serveur) = {
            let etat = self.etat.read(cx);
            (etat.ecran, etat.serveur)
        };
        let nom: SharedString =
            self.etat.read(cx).serveur(serveur).map(|s| s.nom.clone()).unwrap_or_default().into();
        let salons = |vocaux, cx: &App| -> Vec<_> {
            self.etat.read(cx).salons_de(serveur, vocaux).cloned().collect()
        };
        let choisi = |id: IdSalon| match ecran {
            Ecran::Texte(e) | Ecran::Vocal(e) | Ecran::Partage(e, _) => e == id,
            _ => false,
        };
        let mut lignes = vec![TitreSection::new("Discussions").premier().into_any_element()];
        for salon in salons(false, cx) {
            lignes.push(
                LigneSalon::new(("salon", salon.id.0 as usize), "hash", salon.nom.clone())
                    .selectionnee(choisi(salon.id))
                    .non_lus(self.etat.read(cx).non_lus(salon.id))
                    .on_click(self.aller(Ecran::Texte(salon.id)))
                    .into_any_element(),
            );
        }
        lignes.push(TitreSection::new("Vocaux").into_any_element());
        for salon in salons(true, cx) {
            let presents: Vec<_> = self.etat.read(cx).presents_dans(salon.id).copied().collect();
            let vide = presents.is_empty();
            let etat = self.etat.clone();
            let id = salon.id;
            lignes.push(
                LigneSalon::new(("salon", id.0 as usize), icone_vocal(&salon), salon.nom.clone())
                    .selectionnee(choisi(id))
                    .vive(!vide)
                    .on_click(move |_, _, cx| etat.update(cx, |e, cx| e.rejoindre(id, cx)))
                    .into_any_element(),
            );
            for p in presents {
                let (nom, image) = self.etat.update(cx, |etat, _| {
                    (etat.nom(p.id), etat.avatar(p.id, e(6.), p.niveau > 0., window))
                });
                let etat = self.etat.clone();
                lignes.push(
                    LigneMembreVocal::new(("present", p.id.0 as usize), nom, image)
                        .parle(p.niveau)
                        .when(p.partage, |l| l.etat("screencast"))
                        .when(p.camera, |l| l.etat("video-camera"))
                        .when(p.enceintes, |l| l.etat("speaker-hifi"))
                        .when(p.micro_coupe, |l| l.etat("microphone-slash"))
                        .on_click(move |_, _, cx| {
                            etat.update(cx, |e, cx| e.ouvrir(Superposition::Profil(p.id), cx));
                        })
                        .into_any_element(),
                );
            }
            if !vide {
                lignes.push(div().h(e(1.5)).flex_none().into_any_element());
            }
        }
        ColonneSalons::new(nom)
            .menu(self.aller(Ecran::ReglagesServeur(serveur)))
            .children(lignes)
            .pied(self.pied(window, cx))
    }

    /// Appel en cours, si on regarde autre chose, et carte de la personne.
    pub(crate) fn pied(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        pied(&self.etat, window, cx)
    }
}

fn icone_vocal(salon: &protocole::Salon) -> &'static str {
    // Les noms usuels ont leur icône dans la maquette 01.
    match (salon.nom.as_str(), salon.genre) {
        ("Ranked", _) => "trophy",
        ("AFK", _) => "moon",
        (_, GenreSalon::Vocal { .. } | GenreSalon::Texte) => icone_salon(salon),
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
    let (nom, image, presence, appel, salon, detail, dans_le_vocal) = etat.update(cx, |etat, _| {
        let moi = etat.moi;
        (
            etat.nom(moi),
            etat.avatar(moi, e(8.), false, window),
            etat.utilisateur(moi).map(|u| u.presence),
            etat.appel,
            etat.vocal.and_then(|id| etat.salon(id)).cloned(),
            etat.vocal.map_or_else(String::new, |id| {
                let nombre = etat.presents_dans(id).count();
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
        )
    });
    let agir = |f: fn(&mut Etat, &mut Context<Etat>)| {
        let etat = etat.clone();
        move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| etat.update(cx, f)
    };
    let filet = || div().h(px(1.)).w_full().bg(c.filet);
    let mut avatar = Avatar::new(e(8.), image);
    if let Some(presence) = presence {
        avatar = avatar.statut(statut(presence));
    }
    div()
        .flex()
        .flex_col()
        .flex_none()
        .children(salon.filter(|_| !dans_le_vocal).map(|salon| {
            div().flex().flex_col().child(filet()).child(
                div()
                    .flex()
                    .items_center()
                    .gap(e(3.))
                    .h(e(15.))
                    .pl(e(3.))
                    .pr(e(2.))
                    .child(icone("waveform", c.succes).size(e(5.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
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
                            .child(icone_pleine("phone-disconnect", c.danger))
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
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .truncate()
                                .child(nom),
                        )
                        .on_click(agir(|etat, cx| etat.ouvrir(Superposition::MonStatut, cx))),
                )
                .child(
                    BoutonIcone::new(
                        "micro",
                        if appel.micro_coupe { "microphone-slash" } else { "microphone" },
                        if appel.micro_coupe { "Rouvrir le micro" } else { "Couper le micro" },
                    )
                    .on_click(agir(Etat::couper_micro)),
                )
                .child(
                    BoutonIcone::new(
                        "casque",
                        "headphones",
                        if appel.casque_coupe { "Réactiver le son" } else { "Couper le son" },
                    )
                    .actif(appel.casque_coupe)
                    .on_click(agir(Etat::couper_casque)),
                )
                .child(BoutonIcone::new("reglages", "gear-six", "Réglages").on_click(agir(
                    |etat, cx| etat.aller(Ecran::Reglages(PageReglages::VoixEtSon), cx),
                ))),
        )
}

/// Ce que la personne doit savoir sur sa connexion, sous la barre de titre.
fn bandeau(etat: &Entity<Etat>, cx: &App) -> Option<Div> {
    let c = couleurs(cx);
    let lu = etat.read(cx);
    let dehors = matches!(lu.ecran, Ecran::Connexion | Ecran::Ouverture | Ecran::Bienvenue(_));
    let (dessin, texte): (_, SharedString) = match (lu.liaison, &lu.avis) {
        (Some(Liaison::VersionIncompatible), _) => (
            "warning-circle",
            "OndCord et ton serveur n'ont pas la même version. Installe la dernière.".into(),
        ),
        (Some(Liaison::Reconnexion), _) if !dehors => {
            ("wifi-slash", "Connexion perdue. Nouvel essai en cours…".into())
        }
        (_, Some(avis)) => ("warning-circle", avis.clone()),
        _ => return None,
    };
    let fermable = lu.avis.as_ref() == Some(&texte);
    let manque = manque(&texte);
    let remede = |id: &'static str, nom: &'static str, agir: fn(&mut Etat, &mut Context<Etat>)| {
        let etat = etat.clone();
        Bouton::new(id, nom).on_click(move |_, _, cx| etat.update(cx, agir))
    };
    let encore = (manque == Some(Manque::Bureau))
        .then(|| remede("reessayer-touches", "Réessayer", Etat::reessayer_touches));
    let voix = manque.map(|_| remede("a-la-voix", "Ouvrir quand je parle", Etat::passer_a_la_voix));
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
            .child(icone(dessin, c.voix))
            .child(div().min_w_0().child(texte))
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

/// Windows gère ses bords lui-même.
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
        let rail = ecrans::avec_rail(ecran).then(|| self.rail(cx).into_any_element());
        let colonne = ecrans::avec_colonne(self.etat.read(cx))
            .then(|| self.colonne(window, cx).into_any_element());
        racine(cx)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(c.b0)
            .child(BarreTitre)
            .children(bandeau(&self.etat, cx).map(|b| mouvement::entree(b, "bandeau")))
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
