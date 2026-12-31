//! En attendant le serveur, et l'application sans rien dedans. Sans maquette.

use client_reseau::Liaison;
use gpui_kit::{Context, Entity, FocusHandle, Window, div, prelude::*, size};
use protocole::{Geste, Role};
use salon::Portrait;

use super::{
    Scene,
    discussion::{actions, annonce},
};
use crate::{
    composants::{Bouton, Typo},
    etat::{Ecran, Etat, Superposition},
    exemple,
    jetons::{self, e},
    theme::couleurs,
};

pub struct Accueil {
    etat: Entity<Etat>,
    focus: FocusHandle,
}

impl Accueil {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&etat, |_, _, cx| cx.notify()).detach();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self { etat, focus }
    }

    fn bouton(
        &self,
        id: &'static str,
        texte: &'static str,
        action: fn(&mut Etat, &mut Context<Etat>),
    ) -> Bouton {
        let etat = self.etat.clone();
        Bouton::new(id, texte).grand().on_click(move |_, _, cx| etat.update(cx, action))
    }
}

impl Render for Accueil {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let etat = self.etat.read(cx);
        let attente = etat.ecran == Ecran::Ouverture;
        let role = etat.role(etat.serveur, etat.moi);
        let (dessin, titre, detail): (_, _, gpui_kit::SharedString) =
            match etat.serveur(etat.serveur) {
                _ if attente && etat.liaison == Some(Liaison::Reconnexion) => (
                    "wifi-slash",
                    "Serveur injoignable",
                    "Vérifie ta connexion. OndCord réessaie tout seul.".into(),
                ),
                _ if attente => ("plugs", "Connexion au serveur…", "Un instant.".into()),
                None => (
                    "couch",
                    "Ton canapé est vide",
                    "Crée un serveur pour tes amis, ou rejoins le leur avec un code.".into(),
                ),
                Some(s) if role >= Some(Role::Administrateur) => (
                    "hash",
                    "Pas encore de salon écrit",
                    format!("Ajoute le premier salon de {}.", s.nom).into(),
                ),
                Some(s) => (
                    "hash",
                    "Pas encore de salon écrit",
                    format!("Un administrateur de {} doit en créer un.", s.nom).into(),
                ),
            };
        let boutons = match etat.serveur(etat.serveur) {
            _ if attente => {
                vec![self.bouton("compte", "Changer de compte", Etat::deconnecter)]
            }
            None => vec![
                self.bouton("creer", "Créer un serveur", |etat, cx| {
                    etat.ouvrir(Superposition::CreerServeur, cx);
                })
                .principal(),
                self.bouton("rejoindre", "J'ai un code", |etat, cx| {
                    etat.ouvrir(Superposition::Rejoindre, cx);
                }),
            ],
            Some(_) if role >= Some(Role::Administrateur) => vec![
                self.bouton("salon", "Créer un salon", |etat, cx| {
                    etat.ouvrir(Superposition::CreerSalon, cx);
                })
                .principal(),
            ],
            Some(_) => Vec::new(),
        };
        // Un bonhomme pour le vide, l'attente et la panne (`docs/09-animation.md`) : le mien, dès
        // que le serveur me l'a rendu ; l'icône avant.
        let annonce = match etat.utilisateur(etat.moi).map(|u| u.bonhomme) {
            Some(recette) => {
                let geste = match dessin {
                    "wifi-slash" => Geste::Facepalm,
                    "plugs" => Geste::Etirement,
                    _ => Geste::Salut,
                };
                let c = couleurs(cx);
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(e(2.))
                    .size_full()
                    .px(e(6.))
                    .text_center()
                    .child(salon::perso(Portrait::geste(recette, geste), size(e(40.), e(40.))))
                    .child(div().titre(jetons::TITRE_20).child(titre))
                    .child(div().text_color(c.secondaire).child(detail))
            }
            None => annonce(dessin, titre, detail, cx),
        };
        div()
            .size_full()
            .track_focus(&self.focus)
            .bg(couleurs(cx).b2)
            .child(annonce.when(!boutons.is_empty(), |d| d.child(actions(boutons))))
    }
}

pub fn scenes() -> Vec<Scene> {
    fn neuf(etat: &mut Etat, ecran: Ecran, cx: &mut Context<Etat>) {
        etat.serveurs.clear();
        etat.salons.clear();
        etat.non_lus.clear();
        (etat.ecran, etat.vocal) = (ecran, None);
        cx.notify();
    }
    vec![
        Scene {
            nom: "accueil-vide",
            clair: false,
            preparer: |etat, cx| neuf(etat, Ecran::Accueil, cx),
            clics: &[],
        },
        Scene {
            nom: "accueil-vide-clair",
            clair: true,
            preparer: |etat, cx| neuf(etat, Ecran::Accueil, cx),
            clics: &[],
        },
        Scene {
            nom: "accueil-sans-salon",
            clair: false,
            preparer: |etat, cx| {
                etat.salons.retain(|s| s.serveur != exemple::CANAPES);
                (etat.ecran, etat.vocal) = (Ecran::Accueil, None);
                cx.notify();
            },
            clics: &[],
        },
        Scene {
            nom: "ouverture",
            clair: false,
            preparer: |etat, cx| neuf(etat, Ecran::Ouverture, cx),
            clics: &[],
        },
        Scene {
            nom: "ouverture-injoignable",
            clair: false,
            preparer: |etat, cx| {
                etat.liaison = Some(Liaison::Reconnexion);
                neuf(etat, Ecran::Ouverture, cx);
            },
            clics: &[],
        },
        Scene {
            nom: "bandeau-reconnexion",
            clair: false,
            preparer: |etat, cx| {
                etat.liaison = Some(Liaison::Reconnexion);
                let dans = std::time::Duration::from_secs(12);
                etat.essai = Some((2, cx.background_executor().now() + dans));
                etat.aller(Ecran::Texte(exemple::GENERAL), cx);
            },
            clics: &[],
        },
    ]
}
