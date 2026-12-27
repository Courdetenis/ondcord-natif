//! Créer un salon texte ou vocal.

use gpui_kit::{
    Context, Entity, FontWeight, ImageSource, SharedString, Subscription, Window,
    base::{
        Button,
        input::{InputEvent, InputState},
    },
    div, img,
    prelude::*,
    px,
};
use protocole::{CreationSalon, Decor, GenreSalon};

use super::{
    choix::{champ_texte, image},
    operations::{ajouter_salon, nom_valide},
};
use crate::{
    branchement::attendre,
    composants::*,
    etat::{Ecran, Etat},
    jetons::{self, e},
    theme::couleurs,
};

pub struct CreerSalon {
    etat: Entity<Etat>,
    modale: Entity<EtatModale>,
    nom: Entity<InputState>,
    vocal: bool,
    decor: Decor,
    erreur: Option<SharedString>,
    occupe: bool,
    _abonnements: [Subscription; 2],
}

impl CreerSalon {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let modale = cx.new(|cx| EtatModale::new(cx));
        let nom = champ_texte("Nom du salon", window, cx);
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        window.focus(&gpui_kit::Focusable::focus_handle(&nom, cx), cx);
        let _abonnements = [
            cx.observe(&modale, |vue, modale, cx| {
                if !modale.read(cx).est_ouverte() {
                    vue.etat.update(cx, |etat, cx| etat.fermer(cx));
                }
            }),
            cx.subscribe(&nom, |vue, _, evenement, cx| {
                match evenement {
                    InputEvent::PressEnter { .. } => vue.creer(cx),
                    InputEvent::Change => vue.erreur = None,
                    _ => {}
                }
                cx.notify();
            }),
        ];
        Self {
            etat,
            modale,
            nom,
            vocal: false,
            decor: Decor::Salon,
            erreur: None,
            occupe: false,
            _abonnements,
        }
    }

    fn creer(&mut self, cx: &mut Context<Self>) {
        let nom = match nom_valide(&self.nom.read(cx).value()) {
            Ok(nom) => nom,
            Err(erreur) => {
                self.erreur = Some(erreur.into());
                return cx.notify();
            }
        };
        let genre =
            if self.vocal { GenreSalon::Vocal { decor: self.decor } } else { GenreSalon::Texte };
        let (client, serveur) = {
            let etat = self.etat.read(cx);
            (etat.client.clone(), etat.serveur)
        };
        if let Some(client) = client {
            if std::mem::replace(&mut self.occupe, true) {
                return;
            }
            self.erreur = None;
            let demande = client.creer_salon(
                serveur,
                CreationSalon { nom, genre, categorie: None, reserve_a: None, places: None },
            );
            return attendre(demande, cx, |vue, reponse, cx| match reponse {
                Ok(salon) => vue.etat.update(cx, |etat, cx| {
                    let (id, texte) = (salon.id, salon.genre == GenreSalon::Texte);
                    etat.ajouter_salon(salon);
                    match texte {
                        true => etat.aller(Ecran::Texte(id), cx),
                        false => etat.fermer(cx),
                    }
                }),
                Err(erreur) => (vue.occupe, vue.erreur) = (false, Some(erreur)),
            });
        }
        self.etat.update(cx, |etat, cx| {
            let id = ajouter_salon(etat, etat.serveur, nom, genre);
            if matches!(genre, GenreSalon::Texte) {
                etat.aller(Ecran::Texte(id), cx);
            } else {
                // Créer un vocal n'y fait pas entrer : le micro ne s'ouvre pas sans le demander.
                etat.fermer(cx);
            }
        });
    }

    fn carte(
        &self,
        decor: Decor,
        nom: &'static str,
        image: ImageSource,
        cx: &mut Context<Self>,
    ) -> Button {
        let c = couleurs(cx);
        let choisi = self.decor == decor;
        Button::new(nom)
            .accessibility_label(nom)
            .selected(choisi)
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .rounded(jetons::RAYON_IMAGE)
            .bg(c.b1)
            .cursor_pointer()
            .when(choisi, |b| {
                b.child(cerne(jetons::RAYON_IMAGE, px(3.), px(3.), c.accent))
                    .font_weight(FontWeight::SEMIBOLD)
            })
            .when(!choisi, |b| b.text_color(c.secondaire))
            .focus_visible(|s| s.shadow(c.focus()))
            // 198 × 148 : le format de la vignette, sans recadrage.
            .child(img(image).w(px(198.)).h(px(148.)).rounded_t(jetons::RAYON_IMAGE))
            .child(div().py(e(1.75)).child(nom))
            .on_click(cx.listener(move |vue, _, _, cx| {
                vue.decor = decor;
                cx.notify();
            }))
    }
}

impl Render for CreerSalon {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let libelle = |texte: &'static str| {
            div().mt(e(5.)).mb(e(2.)).font_weight(FontWeight::SEMIBOLD).child(texte)
        };
        let vue = cx.entity();
        let fermer = self.modale.clone();
        let decors = self.vocal.then(|| {
            div().flex().flex_col().child(libelle("Décor")).child(
                div()
                    .flex()
                    .gap(e(5.))
                    .justify_center()
                    .child(self.carte(Decor::Salon, "Salon", image!("decor-salon"), cx))
                    .child(self.carte(
                        Decor::Campement,
                        "Campement",
                        image!("decor-campement"),
                        cx,
                    )),
            )
        });
        let contenu = div()
            .flex()
            .flex_col()
            .p(e(6.))
            .child(div().titre(jetons::TITRE_20).mb(e(4.)).child("Nouveau salon"))
            .child(Segmente::new("genre", ["Texte", "Vocal"], usize::from(self.vocal)).on_change(
                move |i, _, cx| {
                    vue.update(cx, |vue, cx| {
                        vue.vocal = i == 1;
                        cx.notify();
                    });
                },
            ))
            .child(libelle("Nom"))
            .child(
                Champ::new(&self.nom)
                    .icone(if self.vocal { "speaker-high" } else { "hash" })
                    .erreur(self.erreur.clone()),
            )
            .children(decors)
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(e(2.))
                    .mt(e(6.))
                    .child(Bouton::new("annuler", "Annuler").grand().on_click(
                        move |_, window, cx| fermer.update(cx, |m, cx| m.fermer(window, cx)),
                    ))
                    .child(
                        Bouton::new("creer", "Créer le salon")
                            .principal()
                            .grand()
                            .desactive(self.occupe)
                            .on_click(cx.listener(|vue, _, _, cx| vue.creer(cx))),
                    ),
            );
        modale(&self.modale, "Nouveau salon", px(480.), contenu, cx)
    }
}
