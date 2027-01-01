//! Panneau de profil à droite (352 px) et son menu « retirer, bloquer ».

use crate::composants::mouvement;
use gpui_kit::{
    Context, Entity, KeyDownEvent, Window, base::Button, deferred, div, img, prelude::*, px,
};
use protocole::IdUtilisateur;

use super::{
    commun::{Ton, amis_depuis, appeler, bouton, description, duree_vocal, en_commun, portrait},
    relations::retirer,
};
use crate::{
    composants::*,
    dates,
    etat::{Ecran, Etat, image_serveur},
    jetons::{self, e},
    jeu::EnCours,
    theme::{contour, couleurs},
};

/// Ce que fait « Écrire » depuis le panneau.
pub(super) type Ecrire = Box<dyn Fn(&mut Window, &mut gpui_kit::App)>;

/// Menu « … » d'un profil. La seconde pression confirme.
pub(super) struct Menu {
    etat: Entity<Etat>,
    pub qui: IdUtilisateur,
    ouvert: bool,
    /// Action en attente de confirmation : `true` pour bloquer.
    a_confirmer: Option<bool>,
}

impl Menu {
    pub fn new(etat: Entity<Etat>, qui: IdUtilisateur) -> Self {
        Self { etat, qui, ouvert: false, a_confirmer: None }
    }

    pub fn definir(&mut self, qui: IdUtilisateur) {
        if self.qui != qui {
            (self.qui, self.ouvert, self.a_confirmer) = (qui, false, None);
        }
    }

    fn fermer(&mut self, cx: &mut Context<Self>) {
        (self.ouvert, self.a_confirmer) = (false, None);
        cx.notify();
    }

    fn choisir(&mut self, bloquer: bool, cx: &mut Context<Self>) {
        if self.a_confirmer == Some(bloquer) {
            let (etat, qui) = (self.etat.clone(), self.qui);
            self.fermer(cx);
            retirer(&etat, qui, bloquer, cx);
        } else {
            self.a_confirmer = Some(bloquer);
            cx.notify();
        }
    }
}

impl Render for Menu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let ami = self.etat.read(cx).amis.contains(&self.qui);
        let halo = c.focus();
        let ligne = |bloquer: bool, texte: &'static str, cx: &mut Context<Self>| {
            let confirme = self.a_confirmer == Some(bloquer);
            let texte = match (confirme, bloquer) {
                (false, _) => texte,
                (true, false) => "Confirmer le retrait",
                (true, true) => "Confirmer le blocage",
            };
            let halo = halo.clone();
            Button::new(("action", usize::from(bloquer)))
                .accessibility_label(texte)
                .flex_none()
                .justify_start()
                .w_full()
                .h(jetons::CONTROLE)
                .px(e(3.))
                .rounded(jetons::RAYON_LIGNE)
                .cursor_pointer()
                .text_color(c.erreur)
                .when(confirme, |b| b.bg(c.danger).text_color(c.sur_danger))
                .when(!confirme, |b| b.hover(|s| s.bg(c.b3)))
                .focus_visible(|s| s.shadow(halo))
                .child(texte)
                .on_click(cx.listener(move |v, _, _, cx| v.choisir(bloquer, cx)))
        };
        let menu = self.ouvert.then(|| {
            let lignes = [
                ami.then(|| ligne(false, "Retirer des amis", cx)),
                Some(ligne(true, "Bloquer", cx)),
            ];
            div()
                .occlude()
                .on_mouse_down_out(cx.listener(|v, _, _, cx| v.fermer(cx)))
                .flex()
                .flex_col()
                .w(e(52.))
                .p(e(1.))
                .rounded(jetons::RAYON_CONTROLE)
                .bg(c.b2)
                .shadow(vec![contour(c.filet, px(1.))])
                .children(lignes.into_iter().flatten())
        });
        div()
            .relative()
            .flex_none()
            .on_key_down(cx.listener(|v, ev: &KeyDownEvent, _, cx| {
                if v.ouvert && ev.keystroke.key == "escape" {
                    v.fermer(cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                bouton("plus", "Autres actions", Ton::Neutre, jetons::CONTROLE_GRAND, c)
                    .w(jetons::CONTROLE_GRAND + e(0.5))
                    .tooltip(infobulle("Autres actions"))
                    .child(icone("dots-three", c.texte))
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.ouvert = !v.ouvert;
                        v.a_confirmer = None;
                        cx.notify();
                    })),
            )
            .children(menu.map(|menu| {
                div()
                    .absolute()
                    .top_full()
                    .right_0()
                    .pt(e(1.))
                    .child(deferred(mouvement::menu(menu)))
            }))
    }
}

/// Le panneau de droite. Le menu vit dans la vue qui l'affiche.
pub(super) fn panneau(
    etat: &Entity<Etat>,
    menu: &Entity<Menu>,
    // « Écrire » : ouvrir la conversation, ou y placer le curseur si on y est déjà.
    ecrire: Ecrire,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> impl IntoElement + use<> {
    let c = couleurs(cx);
    let qui = menu.read(cx).qui;
    let image = portrait(etat, qui, jetons::PANNEAU_PROFIL, window, cx);
    let lu = etat.read(cx);
    let nom = lu.nom(qui);
    let pseudo = protocole::limites::cle_pseudo(&nom);
    let texte = description(lu, qui);
    let ami = lu.amis.contains(&qui).then(|| amis_depuis(lu, qui));
    // Le serveur n'accepte un appel privé qu'entre amis.
    let appelable = lu.amis.contains(&qui);
    let vocal = lu
        .presents
        .iter()
        .find(|p| p.id == qui)
        .and_then(|p| lu.salon(p.salon))
        .map(|s| format!("{}, {}", s.nom, duree_vocal(lu, qui)));
    let jeu = lu.utilisateur(qui).and_then(EnCours::de);
    let communs: Vec<_> = en_commun(lu, qui)
        .iter()
        .filter_map(|id| lu.serveur(*id))
        .map(|s| {
            let premier = lu.salons_de(s.id, false).next().map(|salon| salon.id);
            (s.id, s.nom.clone(), image_serveur(&s.image, cx), premier)
        })
        .collect();
    if let Some(depuis) = jeu.as_ref().and_then(|jeu| jeu.depuis) {
        chaque_minute(depuis, window, cx);
    }
    let fond = c.b1;
    let halo = c.halo(fond, c.accent);

    let fiche = |libelle: &'static str, haut: f32| {
        div()
            .flex()
            .items_center()
            .h(e(haut))
            .child(div().flex_1().text_color(c.secondaire).child(libelle))
    };
    let appel = etat.clone();
    div()
        .id("profil")
        .flex()
        .flex_col()
        .flex_none()
        .w(jetons::PANNEAU_PROFIL)
        .h_full()
        .overflow_y_scroll()
        .bg(fond)
        .child(div().flex_none().h(e(80.)).overflow_hidden().children(
            image.map(|image| img(image).flex_none().size(jetons::PANNEAU_PROFIL).mt(-e(5.))),
        ))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .px(e(6.))
                .py(e(5.))
                .child(div().titre((jetons::TITRE_28.0, e(8.))).truncate().child(nom))
                .child(div().text_color(c.secondaire).child(format!("@{pseudo}")))
                .child(div().mt(e(4.)).mb(e(5.)).child(texte))
                .child(
                    div()
                        .flex()
                        .gap(e(2.))
                        .child(
                            bouton("ecrire", "Écrire", Ton::Accent, jetons::CONTROLE_GRAND, c)
                                .flex_1()
                                .child("Écrire")
                                .on_click(move |_, window, cx| ecrire(window, cx)),
                        )
                        .child(
                            bouton("appeler", "Appeler", Ton::Neutre, jetons::CONTROLE_GRAND, c)
                                .w(jetons::CONTROLE_GRAND + e(0.5))
                                .tooltip(infobulle("Appeler"))
                                .disabled(!appelable)
                                .when(!appelable, |b| b.opacity(0.45))
                                .child(icone("phone", c.texte))
                                .on_click(move |_, _, cx| appeler(&appel, qui, cx)),
                        )
                        .child(menu.clone()),
                )
                .child(div().h(px(1.)).w_full().mt(e(6.)).mb(e(4.)).bg(c.filet))
                .children(jeu.map(|jeu| {
                    let duree = jeu.depuis.map(|d| format!(", {}", dates::ecoule(d)));
                    let valeur = div()
                        .flex()
                        .min_w_0()
                        .child(div().min_w_0().truncate().child(jeu.nom))
                        .children(duree.map(|duree| div().flex_none().child(duree)));
                    fiche("Joue à", 9.).gap(e(4.)).child(valeur)
                }))
                .children(vocal.map(|vocal| fiche("En vocal", 9.).child(vocal)))
                .children(ami.map(|depuis| fiche("Amis depuis", 9.).child(depuis)))
                .when(!communs.is_empty(), |d| {
                    d.child(fiche("En commun", 11.).child(div().flex().gap(e(1.5)).children(
                        communs.into_iter().map(|(id, nom, image, premier)| {
                            let etat = etat.clone();
                            Button::new(("commun", id.0 as usize))
                                .accessibility_label(nom.clone())
                                .size(e(8.))
                                .rounded(jetons::RAYON_LIGNE)
                                .cursor_pointer()
                                .tooltip(infobulle(nom))
                                .focus_visible(|s| s.shadow(halo.clone()))
                                .child(img(image).size(e(8.)).rounded(jetons::RAYON_LIGNE))
                                .when_some(premier, |b, salon| {
                                    b.on_click(move |_, _, cx| {
                                        etat.update(cx, |e, cx| e.aller(Ecran::Texte(salon), cx));
                                    })
                                })
                        }),
                    )))
                }),
        )
}
