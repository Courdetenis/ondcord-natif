//! En attendant le serveur, et l'application sans rien dedans. Sans maquette.

use client_reseau::Liaison;
use gpui_kit::{Context, Entity, FocusHandle, Window, div, prelude::*};
use protocole::Role;

use super::{Scene, discussion::annonce};
use crate::{
    composants::Bouton,
    etat::{Ecran, Etat, Superposition},
    exemple,
    jetons::e,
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
        div()
            .size_full()
            .track_focus(&self.focus)
            .bg(couleurs(cx).b2)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(e(6.))
            .child(annonce(dessin, titre, detail, cx).h_auto())
            .child(div().flex().gap(e(3.)).children(boutons))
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
                etat.aller(Ecran::Texte(exemple::GENERAL), cx);
            },
            clics: &[],
        },
    ]
}
