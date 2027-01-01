//! Les pages sans maquette.

use gpui_kit::{
    AnyElement, Context, Div, FontWeight, Keystroke, KeystrokeEvent, SharedString, Window, div,
    prelude::*,
};
use protocole::{
    ChangementMotDePasse, EtatRelation, ModificationProfil, Presence, Secret,
    limites::{
        DESCRIPTION_MAX, MOT_DE_PASSE_MIN, PSEUDO_MAX, PSEUDO_MIN, SONS_PAR_SERVEUR,
        mot_de_passe_valide, pseudo_valide,
    },
};

use super::{
    Reglages, VueCamera,
    communs::{explication, libelle, ligne, titre_page, titre_section, volume},
    exemple,
};
use crate::{
    branchement::{agir, attendre, attendre_dans},
    bureau::{ACTIONS, SONS, ecriture, lisible},
    composants::*,
    ecrans::{createur::Apercu, partage::texte_du_son},
    etat::{Ecran, Etat, Superposition},
    jetons::{self, e},
    sons::FAMILLES,
    theme::couleurs,
};

const PRESENCES: [(Presence, &str); 4] = [
    (Presence::EnLigne, "En ligne"),
    (Presence::Absent, "Absent"),
    (Presence::NePasDeranger, "Ne pas déranger"),
    (Presence::Invisible, "Invisible"),
];

/// Une page : titre puis contenu, sur une colonne étroite.
pub(super) fn page(titre: &'static str) -> Div {
    div().flex().flex_col().max_w(e(160.)).child(div().flex().mb(e(6.)).child(titre_page(titre)))
}

/// Retour d'un formulaire : ce qui s'est passé, et quoi faire si c'est une erreur.
pub(super) fn avis(
    avis: &Option<Result<SharedString, SharedString>>,
    cx: &Context<Reglages>,
) -> Option<Div> {
    let c = couleurs(cx);
    avis.as_ref().map(|a| {
        let (couleur, texte) = match a {
            Ok(texte) => (c.succes, texte),
            Err(texte) => (c.erreur, texte),
        };
        div().taille(jetons::TEXTE_SECONDAIRE).text_color(couleur).mt(e(2.)).child(texte.clone())
    })
}

/// L'action qui utilise déjà ces touches, hors la ligne `rang`.
fn conflit(raccourcis: &[Option<String>], rang: usize, touches: &str) -> Option<&'static str> {
    let deja = |(i, t): (usize, &Option<String>)| i != rang && t.as_deref() == Some(touches);
    raccourcis.iter().enumerate().position(deja).map(|i| ACTIONS[i].1)
}

impl Reglages {
    fn enregistrer_profil(&mut self, cx: &mut Context<Self>) {
        let pseudo = self.pseudo.read(cx).value().trim().to_string();
        let description = self.description.read(cx).value().to_string();
        self.avis_profil = Some(if !pseudo_valide(&pseudo) {
            Err(format!(
                "Pseudo refusé. Garde {PSEUDO_MIN} à {PSEUDO_MAX} lettres, chiffres, « _ », « - » \
                 ou « . »."
            )
            .into())
        } else if description.chars().count() > DESCRIPTION_MAX {
            Err(format!("Description trop longue. Reste sous {DESCRIPTION_MAX} caractères.").into())
        } else if let Some(client) = self.etat.read(cx).client.clone() {
            let demande = client.modifier_profil(ModificationProfil {
                pseudo: Some(pseudo),
                description: Some(description),
                ..Default::default()
            });
            attendre(demande, cx, |vue, reponse, cx| {
                vue.avis_profil = Some(reponse.map(|utilisateur| {
                    vue.etat.update(cx, |etat, cx| {
                        etat.recevoir_utilisateur(utilisateur);
                        cx.notify();
                    });
                    "Profil enregistré.".into()
                }));
            });
            self.avis_profil = None;
            return cx.notify();
        } else {
            self.etat.update(cx, |etat, cx| {
                let moi = etat.moi;
                if let Some(u) = etat.utilisateurs.iter_mut().find(|u| u.id == moi) {
                    (u.pseudo, u.description) = (pseudo, description);
                    cx.notify();
                }
            });
            Ok("Profil enregistré.".into())
        });
        cx.notify();
    }

    fn changer_mot_de_passe(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let [actuel, nouveau] = self.mots_de_passe.clone();
        if self.envoi_mot_de_passe {
            return;
        }
        self.avis_mot_de_passe = Some(if actuel.read(cx).value().is_empty() {
            Err("Entre ton mot de passe actuel.".into())
        } else if !mot_de_passe_valide(&nouveau.read(cx).value()) {
            Err(format!("Trop court. Prends au moins {MOT_DE_PASSE_MIN} caractères.").into())
        } else if let Some(client) = self.etat.read(cx).client.clone() {
            let secret = |champ: &gpui_kit::Entity<_>, cx: &Context<Self>| {
                let champ: &gpui_kit::base::input::InputState = champ.read(cx);
                Secret(champ.value().to_string())
            };
            let demande = client.changer_mot_de_passe(ChangementMotDePasse {
                ancien: secret(&actuel, cx),
                nouveau: secret(&nouveau, cx),
            });
            attendre_dans(demande, window, cx, |vue, reponse, window, cx| {
                vue.envoi_mot_de_passe = false;
                if reponse.is_ok() {
                    for champ in &vue.mots_de_passe {
                        champ.update(cx, |champ, cx| champ.set_value("", window, cx));
                    }
                }
                vue.avis_mot_de_passe = Some(reponse.map(|()| "Mot de passe changé.".into()));
            });
            (self.envoi_mot_de_passe, self.avis_mot_de_passe) = (true, None);
            return cx.notify();
        } else {
            for champ in [actuel, nouveau] {
                champ.update(cx, |champ, cx| champ.set_value("", window, cx));
            }
            Ok("Mot de passe changé.".into())
        });
        cx.notify();
    }

    /// Mon avatar : la photo, sinon le bonhomme.
    fn portrait(&self, cote: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let image =
            self.etat.update(cx, |etat, cx| etat.avatar(etat.moi, e(cote), false, window, cx));
        Avatar::new(e(cote), image).into_any_element()
    }

    pub(super) fn profil(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let portrait = self.portrait(24., window, cx);
        let vue = cx.entity();
        let (presence, photo) = {
            let etat = self.etat.read(cx);
            let moi = etat.utilisateur(etat.moi);
            (moi.map(|u| u.presence), moi.is_some_and(|u| u.photo.is_some()))
        };
        let rang = PRESENCES.iter().position(|(p, _)| Some(*p) == presence).unwrap_or(0);
        let longueur = self.description.read(cx).value().chars().count();
        let bouton = |id: &'static str,
                      texte: &'static str,
                      f: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let vue = vue.clone();
            Bouton::new(id, texte)
                .on_click(move |_, window, cx| vue.update(cx, |v, cx| f(v, window, cx)))
        };
        let etat = self.etat.clone();
        let presences = self.etat.clone();
        let c = couleurs(cx);

        page("Profil")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(e(4.))
                    .child(portrait)
                    .child(bouton("photo", "Choisir une photo", |v, window, cx| {
                        v.choisir_photo(window, cx);
                    }))
                    .when(photo, |d| {
                        d.child(bouton("bonhomme", "Reprendre le bonhomme", |v, window, cx| {
                            v.retirer_photo(window, cx);
                        }))
                    }),
            )
            .children(avis(&self.avis_photo.clone().map(Err), cx))
            .child(libelle("Pseudo").mt(e(6.)))
            .child(Champ::new(&self.pseudo))
            .child(libelle("Description").mt(e(4.)))
            .child(Champ::new(&self.description))
            .child(
                explication(format!("{longueur} / {DESCRIPTION_MAX}"), cx)
                    .mt(e(2.))
                    .when(longueur > DESCRIPTION_MAX, |d| d.text_color(c.erreur)),
            )
            .child(
                div().flex().mt(e(5.)).child(
                    bouton("enregistrer", "Enregistrer", |v, _, cx| v.enregistrer_profil(cx))
                        .principal(),
                ),
            )
            .children(avis(&self.avis_profil, cx))
            .child(libelle("Présence").mt(e(8.)))
            .child(Segmente::new("presence", PRESENCES.map(|(_, nom)| nom), rang).on_change(
                move |i, _, cx| {
                    if let Some(client) = presences.read(cx).client.clone() {
                        let presence = Some(PRESENCES[i].0);
                        let demande = client
                            .modifier_profil(ModificationProfil { presence, ..Default::default() });
                        return agir(&presences, demande, cx, |etat, utilisateur, _| {
                            etat.recevoir_utilisateur(utilisateur);
                        });
                    }
                    presences.update(cx, |etat, cx| {
                        let moi = etat.moi;
                        if let Some(u) = etat.utilisateurs.iter_mut().find(|u| u.id == moi) {
                            u.presence = PRESENCES[i].0;
                            cx.notify();
                        }
                    });
                },
            ))
            .child(titre_section("Mot de passe").mt(e(8.)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(e(2.))
                    .child(Champ::new(&self.mots_de_passe[0]))
                    .child(Champ::new(&self.mots_de_passe[1])),
            )
            .child(
                div().flex().mt(e(3.)).child(
                    bouton("mot-de-passe", "Changer le mot de passe", |v, window, cx| {
                        v.changer_mot_de_passe(window, cx)
                    })
                    .desactive(self.envoi_mot_de_passe),
                ),
            )
            .children(avis(&self.avis_mot_de_passe, cx))
            .child(div().flex().mt(e(8.)).child(
                Bouton::new("deconnexion", "Se déconnecter").sortie().on_click(move |_, _, cx| {
                    etat.update(cx, |etat, cx| match etat.client {
                        Some(_) => etat.deconnecter(cx),
                        None => etat.aller(Ecran::Connexion, cx),
                    });
                }),
            ))
            .children(self.fenetre_photo(cx))
            .into_any_element()
    }

    pub(super) fn bonhomme(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // Le rail, la colonne et les marges de la page.
        let autour = jetons::RAIL + jetons::COLONNE_SALONS + e(30.);
        let largeur = window.viewport_size().width - autour;
        self.choix.update(cx, |choix, _| choix.tenir_dans(largeur));
        let (etat, choix) = (self.etat.clone(), self.choix.clone());
        // Gardé tant que la page est affichée : en partir libère la scène 3D.
        let apercu = window.use_keyed_state("apercu-bonhomme", cx, |_, cx| {
            let mut apercu = Apercu::new(etat, choix, cx);
            apercu.carte = true;
            apercu
        });
        page("Mon bonhomme")
            // Au format du parcours, pour que le perso soit cadré pareil.
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_center()
                    .w(largeur.min(e(153.25)))
                    .mb(e(5.))
                    .child(div().w(e(104.)).h(e(130.)).child(apercu)),
            )
            .child(self.choix.clone())
            .into_any_element()
    }

    pub(super) fn webcam(&mut self, _: &Window, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let vue = cx.entity();
        let apercu = self.apercu;
        let absente = self.reel && self.cameras.is_empty() && !self.etat.read(cx).appel.camera;
        let bouton =
            Bouton::new("apercu", if apercu { "Fermer l'aperçu" } else { "Voir l'aperçu" })
                .desactive(absente)
                .on_click(move |_, _, cx| {
                    vue.update(cx, |v, cx| {
                        v.apercu = !v.apercu;
                        cx.notify();
                    });
                });
        let cadre = div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(e(3.))
            .h(e(60.))
            .mt(e(4.))
            .rounded(jetons::RAYON_MODALE)
            .bg(c.b0);
        let cadre = match &self.vue_camera {
            Some(camera) => cadre.h(e(100.)).p(e(3.)).child(match camera {
                VueCamera::Appel(vue) => div().flex_1().min_h_0().w_full().child(vue.clone()),
                VueCamera::Essai(vue) => div().flex_1().min_h_0().w_full().child(vue.clone()),
            }),
            None => cadre.child(icone("video-camera", c.discret).size(e(10.))).child(explication(
                match (absente, apercu) {
                    (true, _) => "Branche une caméra pour te voir ici.",
                    (_, true) => "Pas d'image : la webcam arrivera avec la partie vidéo.",
                    _ => "Aperçu éteint. Personne ne te voit.",
                },
                cx,
            )),
        };
        page("Webcam")
            .child(libelle("Caméra"))
            .child(self.camera.clone())
            .child(cadre.child(bouton))
            .child(div().h(e(4.)))
            .child(self.bascule(
                "Caméra coupée en arrivant",
                "Personne ne te voit sans ton accord",
                |v| &mut v.camera_coupee,
                self.camera_coupee,
                cx,
            ))
            // Pas encore fait : la ligne ne paraît que sur les photos d'exemple.
            .when(!self.reel, |d| {
                d.child(self.bascule(
                    "Flouter l'arrière-plan",
                    "Utilise un peu la carte graphique",
                    |v| &mut v.flou,
                    self.flou,
                    cx,
                ))
            })
            .into_any_element()
    }

    pub(super) fn partage(&self, cx: &Context<Self>) -> AnyElement {
        let (nom_son, detail_son) = texte_du_son(self.son_du_pc);
        page("Partage d'écran")
            .child(libelle("Définition"))
            .child(self.segmente(
                "definition",
                ["720p", "1080p"],
                |v| &mut v.definition,
                self.definition,
                cx,
            ))
            .child(libelle("Images par seconde").mt(e(5.)))
            .child(self.segmente("cadence", ["30", "60"], |v| &mut v.cadence, self.cadence, cx))
            .child(libelle("Encodeur").mt(e(5.)))
            // La carte graphique passe toujours devant : rien à choisir pour de vrai.
            .when(!self.reel, |d| {
                d.child(self.segmente(
                    "encodeur",
                    ["Automatique", "Carte graphique", "Processeur"],
                    |v| &mut v.encodeur,
                    self.encodeur,
                    cx,
                ))
            })
            .child(match self.reel {
                true => {
                    explication("La carte graphique si elle sait le faire, sinon le processeur", cx)
                }
                false => {
                    explication("Automatique prend la carte graphique si elle sait le faire", cx)
                        .mt(e(2.))
                }
            })
            .child(div().h(e(5.)))
            .child(self.bascule(
                nom_son,
                detail_son,
                |v| &mut v.son_du_partage,
                self.son_du_partage,
                cx,
            ))
            .child(match self.reel {
                // Les voix ne partent jamais dans un partage.
                true => ligne(
                    "Sans vos voix",
                    "Personne ne s'entend en double",
                    Interrupteur::new("Sans vos voix", "Sans vos voix", true).desactive(true),
                    cx,
                ),
                false => self.bascule(
                    "Sans vos voix",
                    "Personne ne s'entend en double",
                    |v| &mut v.sans_voix,
                    self.sans_voix,
                    cx,
                ),
            })
            .into_any_element()
    }

    pub(super) fn soundboard(&self, cx: &Context<Self>) -> AnyElement {
        let etat = self.etat.clone();
        let lu = self.etat.read(cx);
        let serveur = lu.serveur(lu.serveur_des_sons());
        let nombre = match serveur.filter(|_| self.reel) {
            Some(s) => {
                let nombre = lu.sons_de(s.id).count();
                let pluriel = if nombre > 1 { "s" } else { "" };
                format!("{}, {nombre} son{pluriel} sur {SONS_PAR_SERVEUR}", s.nom)
            }
            None => format!("{} sons sur {SONS_PAR_SERVEUR}", exemple::SONS),
        };
        let page = page("Soundboard").child(volume("Volume des sons", &self.volumes[2], cx));
        if self.reel && serveur.is_none() {
            return page
                .child(explication(
                    "Les sons s'ajoutent dans un serveur. Rejoins-en un d'abord.",
                    cx,
                ))
                .into_any_element();
        }
        page.child(
            ligne(
                nombre,
                match &self.raccourcis[SONS] {
                    Some(t) if t.ends_with("-1") => {
                        let t = lisible(t);
                        format!("{t} à {}9 jouent les neuf premiers", t.trim_end_matches('1'))
                    }
                    Some(t) => format!("{} joue le premier", lisible(t)),
                    None => "Leur touche se choisit dans Raccourcis".into(),
                },
                Bouton::new("ajouter-son", "Ajouter un son").principal().on_click(
                    move |_, _, cx| {
                        etat.update(cx, |e, cx| e.ouvrir(Superposition::AjoutSon, cx));
                    },
                ),
                cx,
            )
            .mt(e(4.)),
        )
        .into_any_element()
    }

    /// Écoute la prochaine combinaison, avant tout autre raccourci. Échap annule.
    pub(super) fn enregistrer(&mut self, rang: usize, cx: &mut Context<Self>) {
        let vue = cx.weak_entity();
        let ecoute = cx.intercept_keystrokes(move |ev: &KeystrokeEvent, _, cx| {
            cx.stop_propagation();
            let touche = ev.keystroke.clone();
            // La vue a pu disparaître : il n'y a alors rien à enregistrer.
            let _ = vue.update(cx, |v, cx| v.saisir(&touche, cx));
        });
        self.enregistre = Some((rang, ecoute));
        self.conflit = None;
        cx.notify();
    }

    fn saisir(&mut self, touche: &Keystroke, cx: &mut Context<Self>) {
        let Some((rang, _)) = self.enregistre.take() else { return };
        if touche.key != "escape" {
            let touches = ecriture(touche);
            match conflit(&self.raccourcis, rang, &touches) {
                Some(autre) => {
                    let touches = lisible(&touches);
                    self.conflit = Some(
                        format!("{touches} sert déjà à « {autre} ». Choisis d'autres touches.")
                            .into(),
                    );
                }
                None => {
                    self.raccourcis[rang] = Some(touches);
                    self.garder(cx);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn raccourcis(&self, cx: &Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let en_cours = self.enregistre.as_ref().map(|(rang, _)| *rang);
        let lignes =
            ACTIONS.iter().zip(&self.raccourcis).enumerate().map(|(i, ((_, nom), touches))| {
                let (vue, effacer) = (cx.entity(), cx.entity());
                let texte = match touches {
                    _ if en_cours == Some(i) => "Appuie sur les touches…".into(),
                    Some(touches) => lisible(touches),
                    None => "Aucun".into(),
                };
                div()
                    .flex()
                    .items_center()
                    .gap(e(2.))
                    .h(e(13.))
                    .border_b_1()
                    .border_color(c.filet)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(*nom),
                    )
                    .child(Bouton::new(("raccourci", i), texte).on_click(move |_, _, cx| {
                        vue.update(cx, |v, cx| v.enregistrer(i, cx));
                    }))
                    .child(
                        BoutonIcone::new(("effacer", i), "x", format!("Effacer : {nom}")).on_click(
                            move |_, _, cx| {
                                effacer.update(cx, |v, cx| {
                                    v.raccourcis[i] = None;
                                    (v.enregistre, v.conflit) = (None, None);
                                    v.garder(cx);
                                    cx.notify();
                                });
                            },
                        ),
                    )
            });
        page("Raccourcis")
            .children(lignes)
            .when(en_cours.is_some(), |d| {
                d.child(explication("Échap annule l'enregistrement", cx).mt(e(3.)))
            })
            .children(avis(&self.conflit.clone().map(Err), cx))
            .children(self.reel.then(|| self.aide_raccourcis(cx)))
            .into_any_element()
    }

    /// Qui écoute le clavier, et ce qui marche encore quand le bureau refuse.
    fn aide_raccourcis(&self, cx: &Context<Self>) -> Div {
        let texte = match &self.etat.read(cx).touches.refus {
            Some(raison) => format!(
                "Ton bureau n'écoute pas ces touches : {raison}. Elles marchent quand OndCord est \
                 devant, sauf celle pour parler."
            ),
            None if cfg!(windows) => {
                "Elles marchent aussi derrière un jeu, à partir de ton premier appel.".into()
            }
            None if cfg!(target_os = "macos") => {
                "Elles marchent aussi derrière un jeu. Au premier appel, macOS demande ton accord \
                 pour la surveillance de l'entrée."
                    .into()
            }
            None => "Elles marchent aussi derrière un jeu. Au premier appel, ton bureau demande \
                     ton accord ; ensuite, une touche changée ici se change aussi dans ses \
                     réglages."
                .into(),
        };
        let refus = self.etat.read(cx).touches.refus.is_some();
        let etat = self.etat.clone();
        div().child(explication(texte, cx).mt(e(3.))).when(refus, |d| {
            d.child(
                div().flex().mt(e(3.)).child(
                    Bouton::new("reessayer-touches", "Réessayer")
                        .on_click(move |_, _, cx| etat.update(cx, Etat::reessayer_touches)),
                ),
            )
        })
    }

    pub(super) fn notifications(&self, cx: &Context<Self>) -> AnyElement {
        let familles = FAMILLES.iter().enumerate().map(|(i, (nom, detail))| {
            let vue = cx.entity();
            let controle = Interrupteur::new(("son", i), *nom, self.sons_familles[i]).on_change(
                move |v, _, cx| {
                    vue.update(cx, |this, cx| {
                        this.sons_familles[i] = v;
                        this.garder(cx);
                        cx.notify();
                    });
                },
            );
            ligne(*nom, *detail, controle, cx)
        });
        let silence = "Rien ne s'affiche en « ne pas déranger », ni pour le salon que tu lis. Un \
                       clic droit sur un serveur ou un salon règle ce qui prévient";
        page("Notifications")
            .child(self.bascule(
                "Messages",
                "En privé et dans tes serveurs",
                |v| &mut v.notifier_messages,
                self.notifier_messages,
                cx,
            ))
            .child(self.bascule(
                "Mentions",
                "Quand quelqu'un écrit ton pseudo",
                |v| &mut v.notifier_mentions,
                self.notifier_mentions,
                cx,
            ))
            .child(self.bascule(
                "Arrivées en vocal",
                "Quand un ami rejoint un salon",
                |v| &mut v.notifier_arrivees,
                self.notifier_arrivees,
                cx,
            ))
            .child(explication(silence, cx).mt(e(3.)))
            .child(titre_section("Sons de l'application").mt(e(8.)))
            .child(self.bascule(
                "Jouer les sons",
                "De petites notes pour ce qui se passe autour de toi",
                |v| &mut v.sons,
                self.sons,
                cx,
            ))
            .when(self.sons, |d| {
                d.child(volume("Volume des sons", &self.volume_application, cx)).children(familles)
            })
            .into_any_element()
    }

    pub(super) fn confidentialite(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = couleurs(cx);
        let jeux = self.jeux(window, cx);
        let lu = self.etat.read(cx);
        let bloques: Vec<_> = match self.reel {
            true => {
                let bloques = lu.relations.iter().filter(|r| r.etat == EtatRelation::Bloque);
                bloques.map(|r| r.avec).collect()
            }
            false => self.bloques.clone(),
        };
        let personnes: Vec<_> = bloques
            .into_iter()
            .map(|id| {
                let (nom, image) = self.etat.update(cx, |etat, cx| {
                    (etat.nom(id), etat.avatar(id, e(8.), false, window, cx))
                });
                (id, nom, image)
            })
            .collect();
        let vide = personnes.is_empty();
        let lignes = personnes.into_iter().map(|(id, nom, image)| {
            let vue = cx.entity();
            div()
                .flex()
                .items_center()
                .gap(e(3.))
                .h(e(13.))
                .child(Avatar::new(e(8.), image))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(nom),
                )
                .child(Bouton::new(("debloquer", id.0 as usize), "Débloquer").on_click(
                    move |_, _, cx| {
                        vue.update(cx, |v, cx| {
                            if let Some(client) = v.etat.read(cx).client.clone() {
                                return agir(&v.etat, client.bloquer(id, false), cx, |_, (), _| {});
                            }
                            v.bloques.retain(|b| *b != id);
                            cx.notify();
                        });
                    },
                ))
        });
        let lignes: Vec<_> = lignes.collect();
        // La largeur de la maquette 62.
        page("Confidentialité")
            .max_w(e(190.))
            .child(jeux)
            .child(
                div()
                    .flex()
                    .gap(e(4.))
                    .p(e(5.))
                    .rounded(jetons::RAYON_CONTROLE)
                    .bg(c.b0)
                    .child(icone("lock", c.voix).size(e(6.)))
                    .child(div().flex_1().min_w_0().child(
                        "L'administrateur du serveur peut lire tes messages privés. Ils ne sont \
                         pas chiffrés de bout en bout : n'y écris rien qu'il ne doive pas voir.",
                    )),
            )
            .child(titre_section("Personnes bloquées").mt(e(8.)))
            .children(lignes)
            .when(vide, |d| d.child(explication("Tu n'as bloqué personne.", cx)))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_touche_ne_sert_qu_une_fois() {
        let liste = [Some("alt-1".into()), None];
        assert_eq!(conflit(&liste, 1, "alt-1"), Some("Couper le micro"));
        assert_eq!(conflit(&liste, 0, "alt-1"), None);
        assert_eq!(conflit(&liste, 1, "alt-2"), None);
    }
}
