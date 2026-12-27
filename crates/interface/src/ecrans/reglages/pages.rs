//! Les pages sans maquette.

use gpui_kit::{
    AnyElement, Context, Div, FontWeight, KeystrokeEvent, Modifiers, PathPromptOptions,
    SharedString, Window, div, img, prelude::*,
};
use protocole::{
    ChangementMotDePasse, EtatRelation, ModificationProfil, Presence, Secret,
    limites::{
        DESCRIPTION_MAX, MOT_DE_PASSE_MIN, PIECE_JOINTE_MAX_OCTETS, PSEUDO_MAX, PSEUDO_MIN,
        SONS_PAR_SERVEUR, mot_de_passe_valide, pseudo_valide,
    },
};

use super::{
    Reglages,
    communs::{explication, libelle, ligne, titre_page, titre_section, volume},
    exemple,
};
use crate::{
    branchement::{agir, attendre, attendre_dans},
    composants::*,
    etat::{Ecran, Superposition},
    jetons::{self, e},
    theme::couleurs,
};

const PRESENCES: [(Presence, &str); 4] = [
    (Presence::EnLigne, "En ligne"),
    (Presence::Absent, "Absent"),
    (Presence::NePasDeranger, "Ne pas déranger"),
    (Presence::Invisible, "Invisible"),
];

/// Une page : titre puis contenu, sur une colonne étroite.
fn page(titre: &'static str) -> Div {
    div().flex().flex_col().max_w(e(160.)).child(div().flex().mb(e(6.)).child(titre_page(titre)))
}

/// Retour d'un formulaire : ce qui s'est passé, et quoi faire si c'est une erreur.
fn avis(avis: &Option<Result<SharedString, SharedString>>, cx: &Context<Reglages>) -> Option<Div> {
    let c = couleurs(cx);
    avis.as_ref().map(|a| {
        let (couleur, texte) = match a {
            Ok(texte) => (c.succes, texte),
            Err(texte) => (c.danger, texte),
        };
        div().taille(jetons::TEXTE_SECONDAIRE).text_color(couleur).mt(e(2.)).child(texte.clone())
    })
}

/// « Ctrl+Maj+M ».
fn combinaison(mods: Modifiers, touche: &str) -> SharedString {
    let touche = match touche {
        "space" => "Espace".to_string(),
        "enter" => "Entrée".to_string(),
        "tab" => "Tab".to_string(),
        "up" => "Haut".to_string(),
        "down" => "Bas".to_string(),
        "left" => "Gauche".to_string(),
        "right" => "Droite".to_string(),
        autre => autre.to_uppercase(),
    };
    [
        (mods.control, "Ctrl"),
        (mods.alt, "Alt"),
        (mods.shift, "Maj"),
        (mods.platform, if cfg!(windows) { "Win" } else { "Super" }),
    ]
    .into_iter()
    .filter_map(|(actif, nom)| actif.then_some(nom))
    .chain([touche.as_str()])
    .collect::<Vec<_>>()
    .join("+")
    .into()
}

/// L'action qui utilise déjà ces touches, hors la ligne `rang`.
fn conflit<'a>(
    raccourcis: &[(&'a str, Option<SharedString>)],
    rang: usize,
    touches: &str,
) -> Option<&'a str> {
    raccourcis
        .iter()
        .enumerate()
        .find(|(i, (_, t))| *i != rang && t.as_ref().is_some_and(|t| t.as_ref() == touches))
        .map(|(_, (nom, _))| *nom)
}

impl Reglages {
    pub(super) fn indisponible(&self, titre: &'static str, cx: &Context<Self>) -> AnyElement {
        page(titre).child(explication(INDISPONIBLE, cx)).into_any_element()
    }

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

    fn choisir_photo(&mut self, cx: &mut Context<Self>) {
        let choix = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |vue, cx| {
            let chemin = match choix.await {
                Ok(Ok(Some(chemins))) => chemins.into_iter().next(),
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(_)) => None,
            };
            // La vue peut avoir été fermée pendant le choix.
            let _ = vue.update(cx, |v, cx| {
                v.avis_photo = match chemin {
                    None => Some("Le choix de fichier n'a pas pu s'ouvrir. Réessaie.".into()),
                    Some(chemin) => {
                        let image = chemin.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                            ["png", "jpg", "jpeg", "webp"].contains(&e.to_lowercase().as_str())
                        });
                        let poids = std::fs::metadata(&chemin).map(|m| m.len());
                        if image && poids.is_ok_and(|p| p <= PIECE_JOINTE_MAX_OCTETS) {
                            v.photo = Some(chemin);
                            None
                        } else {
                            Some("Prends une image PNG, JPEG ou WebP de 25 Mo au plus.".into())
                        }
                    }
                };
                cx.notify();
            });
        })
        .detach();
    }

    /// Mon avatar, ou la photo choisie.
    fn portrait(&self, cote: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        match &self.photo {
            Some(chemin) => img(chemin.clone())
                .size(e(cote))
                .flex_none()
                .rounded_full()
                .object_fit(gpui_kit::ObjectFit::Cover)
                .into_any_element(),
            None => {
                let image =
                    self.etat.update(cx, |etat, _| etat.avatar(etat.moi, e(cote), false, window));
                Avatar::new(e(cote), image).into_any_element()
            }
        }
    }

    pub(super) fn profil(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let portrait = self.portrait(24., window, cx);
        let vue = cx.entity();
        let presence = {
            let etat = self.etat.read(cx);
            etat.utilisateur(etat.moi).map(|u| u.presence)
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
                    .child(
                        bouton("photo", "Choisir une photo", |v, _, cx| v.choisir_photo(cx))
                            .desactive(self.reel),
                    )
                    .when(self.reel, |d| d.child(explication(INDISPONIBLE, cx)))
                    .when(self.photo.is_some(), |d| {
                        d.child(bouton("bonhomme", "Reprendre le bonhomme", |v, _, cx| {
                            v.photo = None;
                            cx.notify();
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
                    .mt(e(1.))
                    .when(longueur > DESCRIPTION_MAX, |d| d.text_color(c.danger)),
            )
            .child(
                div().flex().mt(e(3.)).child(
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
                Bouton::new("deconnexion", "Se déconnecter").danger().on_click(move |_, _, cx| {
                    etat.update(cx, |etat, cx| match etat.client {
                        Some(_) => etat.deconnecter(cx),
                        None => etat.aller(Ecran::Connexion, cx),
                    });
                }),
            ))
            .into_any_element()
    }

    pub(super) fn bonhomme(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let image = self.etat.update(cx, |etat, _| etat.avatar(etat.moi, e(44.), false, window));
        page("Mon bonhomme")
            .child(
                div()
                    .flex()
                    .justify_center()
                    .py(e(6.))
                    .mb(e(6.))
                    .rounded(jetons::RAYON_MODALE)
                    .bg(couleurs(cx).b1)
                    .child(Avatar::new(e(44.), image)),
            )
            .child(self.choix.clone())
            .into_any_element()
    }

    pub(super) fn webcam(&self, cx: &Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let vue = cx.entity();
        let apercu = self.apercu;
        page("Webcam")
            .child(libelle("Caméra"))
            .child(self.camera.clone())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(e(3.))
                    .h(e(60.))
                    .mt(e(4.))
                    .rounded(jetons::RAYON_MODALE)
                    .bg(c.b0)
                    .child(icone("video-camera", c.discret).size(e(10.)))
                    .child(explication(
                        if apercu {
                            "Pas d'image : la webcam arrivera avec la partie vidéo."
                        } else {
                            "Aperçu éteint. Personne ne te voit."
                        },
                        cx,
                    ))
                    .child(
                        Bouton::new(
                            "apercu",
                            if apercu { "Fermer l'aperçu" } else { "Voir l'aperçu" },
                        )
                        .on_click(move |_, _, cx| {
                            vue.update(cx, |v, cx| {
                                v.apercu = !v.apercu;
                                cx.notify();
                            });
                        }),
                    ),
            )
            .child(div().h(e(4.)))
            .child(self.bascule(
                "Caméra coupée en arrivant",
                "Personne ne te voit sans ton accord",
                |v| &mut v.camera_coupee,
                self.camera_coupee,
                cx,
            ))
            .child(self.bascule(
                "Flouter l'arrière-plan",
                "Utilise un peu la carte graphique",
                |v| &mut v.flou,
                self.flou,
                cx,
            ))
            .into_any_element()
    }

    pub(super) fn partage(&self, cx: &Context<Self>) -> AnyElement {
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
            .child(self.segmente(
                "encodeur",
                ["Automatique", "Carte graphique", "Processeur"],
                |v| &mut v.encodeur,
                self.encodeur,
                cx,
            ))
            .child(
                explication("Automatique prend la carte graphique si elle sait le faire", cx)
                    .mt(e(2.)),
            )
            .child(div().h(e(5.)))
            .child(self.bascule(
                "Son du jeu",
                "Part avec l'image",
                |v| &mut v.son_du_jeu,
                self.son_du_jeu,
                cx,
            ))
            .child(self.bascule(
                "Sans vos voix",
                "Personne ne s'entend en double",
                |v| &mut v.sans_voix,
                self.sans_voix,
                cx,
            ))
            .into_any_element()
    }

    pub(super) fn soundboard(&self, cx: &Context<Self>) -> AnyElement {
        let etat = self.etat.clone();
        page("Soundboard")
            .child(volume("Volume des sons", &self.volumes[2], cx))
            .child(
                ligne(
                    format!("{} sons sur {SONS_PAR_SERVEUR}", exemple::SONS),
                    "Alt+1 à Alt+9 jouent les neuf premiers",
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
    fn enregistrer(&mut self, rang: usize, cx: &mut Context<Self>) {
        let vue = cx.weak_entity();
        let ecoute = cx.intercept_keystrokes(move |ev: &KeystrokeEvent, _, cx| {
            cx.stop_propagation();
            let touche = ev.keystroke.clone();
            // La vue a pu disparaître : il n'y a alors rien à enregistrer.
            let _ = vue.update(cx, |v, cx| v.saisir(touche.modifiers, &touche.key, cx));
        });
        self.enregistre = Some((rang, ecoute));
        self.conflit = None;
        cx.notify();
    }

    fn saisir(&mut self, mods: Modifiers, touche: &str, cx: &mut Context<Self>) {
        let Some((rang, _)) = self.enregistre.take() else { return };
        if touche != "escape" {
            let touches = combinaison(mods, touche);
            match conflit(&self.raccourcis, rang, &touches) {
                Some(autre) => {
                    self.conflit = Some(
                        format!("{touches} sert déjà à « {autre} ». Choisis d'autres touches.")
                            .into(),
                    );
                }
                None => self.raccourcis[rang].1 = Some(touches),
            }
        }
        cx.notify();
    }

    pub(super) fn raccourcis(&self, cx: &Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let en_cours = self.enregistre.as_ref().map(|(rang, _)| *rang);
        let lignes = self.raccourcis.iter().enumerate().map(|(i, (nom, touches))| {
            let (vue, effacer) = (cx.entity(), cx.entity());
            let texte = match touches {
                _ if en_cours == Some(i) => "Appuie sur les touches…".into(),
                Some(touches) => touches.clone(),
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
                .child(BoutonIcone::new(("effacer", i), "x", format!("Effacer : {nom}")).on_click(
                    move |_, _, cx| {
                        effacer.update(cx, |v, cx| {
                            v.raccourcis[i].1 = None;
                            (v.enregistre, v.conflit) = (None, None);
                            cx.notify();
                        });
                    },
                ))
        });
        page("Raccourcis")
            .children(lignes)
            .child(explication("Échap annule l'enregistrement", cx).mt(e(3.)))
            .children(avis(&self.conflit.clone().map(Err), cx))
            .into_any_element()
    }

    pub(super) fn notifications(&self, cx: &Context<Self>) -> AnyElement {
        page("Notifications")
            .child(self.bascule(
                "Messages privés",
                "Une notification à chaque message reçu",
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
            .child(self.bascule(
                "Sons de l'application",
                "Arrivées, départs et messages",
                |v| &mut v.sons,
                self.sons,
                cx,
            ))
            .into_any_element()
    }

    pub(super) fn performances(&self, cx: &Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        page("Performances")
            .children(exemple::MESURES.map(|(nom, valeur)| {
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .h(e(11.))
                    .border_b_1()
                    .border_color(c.filet)
                    .child(nom)
                    .child(div().text_color(c.secondaire).child(valeur))
            }))
            .child(
                explication("Valeurs d'exemple tant que la vidéo n'est pas branchée", cx).mt(e(3.)),
            )
            .child(
                ligne(
                    "Codec",
                    "Le même pour tout le monde, lisible partout",
                    div().font_weight(FontWeight::SEMIBOLD).child("H.264"),
                    cx,
                )
                .mt(e(4.)),
            )
            .into_any_element()
    }

    pub(super) fn confidentialite(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = couleurs(cx);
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
                let (nom, image) = self
                    .etat
                    .update(cx, |etat, _| (etat.nom(id), etat.avatar(id, e(8.), false, window)));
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
        page("Confidentialité")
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
    fn raccourcis_libelles_et_conflits() {
        let mods = Modifiers { control: true, shift: true, ..Default::default() };
        assert_eq!(combinaison(mods, "m").as_ref(), "Ctrl+Maj+M");
        assert_eq!(combinaison(Modifiers::default(), "space").as_ref(), "Espace");
        let liste = [("a", Some("Alt+1".into())), ("b", None)];
        assert_eq!(conflit(&liste, 1, "Alt+1"), Some("a"));
        assert_eq!(conflit(&liste, 0, "Alt+1"), None);
        assert_eq!(conflit(&liste, 1, "Alt+2"), None);
    }
}
