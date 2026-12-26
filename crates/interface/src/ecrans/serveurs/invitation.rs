//! Inviter des amis : code, durée, nombre d'utilisations.

use gpui_kit::{
    ClipboardItem, Context, Entity, FontWeight, SharedString, Subscription, Window, div,
    prelude::*, px,
};
use protocole::{IdServeur, IdUtilisateur, Role};

use super::{
    exemple::{Invitation, donnees},
    operations::nouveau_code,
};
use crate::{
    composants::*,
    etat::Etat,
    jetons::{self, e},
    theme::couleurs,
};

const DUREES: [(&str, &str); 4] = [
    ("30 min", "expire dans 30 minutes"),
    ("1 jour", "expire dans 1 jour"),
    ("7 jours", "expire dans 7 jours"),
    ("Jamais", "n'expire pas"),
];
const UTILISATIONS: [(&str, Option<u32>); 3] =
    [("1", Some(1)), ("10", Some(10)), ("Sans limite", None)];

pub struct Inviter {
    etat: Entity<Etat>,
    serveur: IdServeur,
    modale: Entity<EtatModale>,
    code: SharedString,
    duree: usize,
    utilisations: usize,
    copie: bool,
    _abonnement: Subscription,
}

impl Inviter {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let modale = cx.new(|cx| EtatModale::new(cx));
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        let _abonnement = cx.observe(&modale, |vue: &mut Self, modale, cx| {
            if !modale.read(cx).est_ouverte() {
                vue.etat.update(cx, |etat, cx| etat.fermer(cx));
            }
        });
        let serveur = etat.read(cx).serveur;
        let mut vue = Self {
            etat,
            serveur,
            modale,
            code: SharedString::default(),
            duree: 2,
            utilisations: 1,
            copie: false,
            _abonnement,
        };
        vue.generer(cx);
        vue
    }

    fn generer(&mut self, cx: &mut Context<Self>) {
        (self.code, self.copie) = (nouveau_code().into(), false);
        cx.notify();
    }

    /// Le code ne devient une invitation active qu'une fois copié : ouvrir la fenêtre ou
    /// changer un réglage n'en laisse pas traîner.
    fn copier(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(self.code.to_string()));
        if !self.copie {
            let par = self.etat.read(cx).moi;
            donnees(self.serveur, cx).invitations.push(Invitation {
                code: self.code.clone(),
                par,
                duree: DUREES[self.duree].1.into(),
                utilisations: UTILISATIONS[self.utilisations].1,
            });
            self.copie = true;
        }
        cx.notify();
    }

    fn ami(
        &self,
        id: IdUtilisateur,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (nom, avatar) =
            self.etat.update(cx, |etat, _| (etat.nom(id), etat.avatar(id, e(8.), false, window)));
        let membre = donnees(self.serveur, cx).membres.iter().any(|(m, _)| *m == id);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(e(3.))
            .h(jetons::CHAMP)
            .px(px(2.))
            .child(Avatar::new(e(8.), avatar))
            .child(div().flex_1().min_w_0().truncate().child(nom))
            .child(
                Bouton::new(("inviter", id.0 as usize), if membre { "Membre" } else { "Inviter" })
                    .desactive(membre)
                    .on_click(cx.listener(move |vue, _, _, cx| {
                        donnees(vue.serveur, cx).membres.push((id, Role::Membre));
                        cx.notify();
                    })),
            )
    }
}

impl Render for Inviter {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let nom =
            self.etat.read(cx).serveur(self.serveur).map(|s| s.nom.clone()).unwrap_or_default();
        let libelle = |texte: &'static str| {
            div().mt(e(5.)).mb(e(2.)).font_weight(FontWeight::SEMIBOLD).child(texte)
        };
        let amis = self.etat.read(cx).amis.clone();
        let lignes: Vec<_> = amis.iter().map(|id| self.ami(*id, window, cx)).collect();
        let fermer = self.modale.clone();
        let (vue_duree, vue_nombre) = (cx.entity(), cx.entity());
        let haut = window.viewport_size().height - e(10.);
        let contenu = div()
            .id("inviter")
            .flex()
            .flex_col()
            .max_h(haut)
            .overflow_y_scroll()
            .p(e(6.))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(e(3.))
                    .child(
                        div()
                            .titre(jetons::TITRE_20)
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(format!("Inviter dans {nom}")),
                    )
                    .child(BoutonIcone::new("fermer", "x", "Fermer").on_click(
                        move |_, window, cx| fermer.update(cx, |m, cx| m.fermer(window, cx)),
                    )),
            )
            .child(libelle("Code d'invitation"))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(e(3.))
                    .h(jetons::CHAMP + e(2.))
                    .pl(e(3.5))
                    .pr(e(1.5))
                    .rounded(jetons::RAYON_CONTROLE)
                    .bg(c.b3)
                    .child(div().titre(jetons::TITRE_20).flex_1().child(self.code.clone()))
                    .child(
                        Bouton::new("copier", if self.copie { "Copié" } else { "Copier" })
                            .principal()
                            .on_click(cx.listener(|vue, _, _, cx| vue.copier(cx))),
                    ),
            )
            .child(libelle("Durée"))
            .child(Segmente::new("duree", DUREES.map(|d| d.0), self.duree).on_change(
                move |i, _, cx| {
                    vue_duree.update(cx, |vue, cx| {
                        vue.duree = i;
                        vue.generer(cx);
                    });
                },
            ))
            .child(libelle("Nombre d'utilisations"))
            .child(Segmente::new("nombre", UTILISATIONS.map(|u| u.0), self.utilisations).on_change(
                move |i, _, cx| {
                    vue_nombre.update(cx, |vue, cx| {
                        vue.utilisations = i;
                        vue.generer(cx);
                    });
                },
            ))
            .child(libelle("Tes amis"))
            .child(if lignes.is_empty() {
                div()
                    .text_color(c.discret)
                    .child("Pas encore d'amis. Envoie-leur le code.")
                    .into_any_element()
            } else {
                div()
                    .id("amis-invites")
                    .flex()
                    .flex_col()
                    .flex_none()
                    .max_h(jetons::CHAMP * 4.)
                    .overflow_y_scroll()
                    .children(lignes)
                    .into_any_element()
            });
        modale(&self.modale, "Inviter des amis", px(480.), contenu, cx)
    }
}
