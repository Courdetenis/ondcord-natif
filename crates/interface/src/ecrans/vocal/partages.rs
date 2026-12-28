//! Regarder tous les partages en même temps (maquette 31), et la carte de la vue Salon.

use std::collections::HashSet;

use gpui_kit::{
    AnyElement, Context, Entity, Pixels, Window, base::slider::SliderState, div, prelude::*,
};
use protocole::IdUtilisateur;
use video::GenreVideo;

use super::{Vocal, centre};
use crate::{
    composants::*,
    ecrans::partage::qualite,
    etat::{Ecran, Etat},
    images::regarder,
    jetons::{self, e},
    preferences,
    theme::couleurs,
};

/// Ceux dont je peux regarder le partage : tous sauf moi.
pub(super) fn partageurs(etat: &Etat, salon: protocole::IdSalon) -> Vec<IdUtilisateur> {
    etat.presents_dans(salon).filter(|p| p.partage && p.id != etat.moi).map(|p| p.id).collect()
}

impl Vocal {
    /// Les partages montrés en grand, et donc décodés. Rien hors de ce mode.
    pub(super) fn affiches(&self, grille: bool, cx: &gpui_kit::App) -> Vec<IdUtilisateur> {
        if !(self.tous && grille) {
            return Vec::new();
        }
        visibles(partageurs(self.etat.read(cx), self.salon), &self.fermes)
    }

    /// Abonne les partages montrés, lâche les autres : leur décodage s'arrête avec la vue.
    pub(super) fn accorder_partages(
        &mut self,
        affiches: &[IdUtilisateur],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.partages.retain(|id, _| affiches.contains(id));
        self.volumes.retain(|id, _| affiches.contains(id));
        for &qui in affiches {
            if !self.volumes.contains_key(&qui) {
                let curseur = self.curseur_partage(qui, cx);
                self.volumes.insert(qui, curseur);
            }
        }
        if self.etat.read(cx).client.is_none() {
            return;
        }
        for &qui in affiches {
            let vue = regarder(&self.etat, (qui, GenreVideo::Partage), window, cx);
            self.partages.insert(qui, vue);
        }
    }

    pub(super) fn tout_regarder(&mut self, cx: &mut Context<Self>) {
        (self.grille, self.tous) = (true, true);
        self.fermes.clear();
        cx.notify();
    }

    fn voir(&mut self, qui: IdUtilisateur, cx: &mut Context<Self>) {
        let salon = self.salon;
        self.etat.update(cx, |e, cx| e.aller(Ecran::Partage(salon, qui), cx));
    }

    /// Vue Salon : le partage se rejoint d'ici, sans passer par la Grille.
    pub(super) fn carte_partages(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let etat = self.etat.read(cx);
        let qui = partageurs(etat, self.salon);
        let premier = *qui.first()?;
        let c = couleurs(cx);
        let titre = match qui.len() {
            1 => format!("{} partage son écran", etat.nom(premier)),
            n => format!("{n} personnes partagent leur écran"),
        };
        let boutons: Vec<AnyElement> = match qui.len() {
            1 => vec![
                Bouton::new("regarder-direct", "Regarder")
                    .principal()
                    .on_click(cx.listener(move |v, _, _, cx| v.voir(premier, cx)))
                    .into_any_element(),
            ],
            _ => vec![
                Bouton::new("regarder-tous", "Tout regarder")
                    .principal()
                    .on_click(cx.listener(|v, _, _, cx| v.tout_regarder(cx)))
                    .into_any_element(),
            ],
        };
        Some(
            div()
                .flex()
                .items_center()
                .gap(e(3.))
                .pl(e(4.))
                .pr(e(2.))
                .py(e(2.))
                .rounded(jetons::RAYON_MODALE)
                .bg(c.b1)
                .child(
                    div()
                        .px(e(2.))
                        .rounded(jetons::RAYON_LIGNE)
                        .bg(c.danger)
                        .text_color(c.sur_danger)
                        .taille(jetons::TEXTE_PASTILLE)
                        .child("Direct"),
                )
                .child(titre)
                .children(boutons)
                .into_any_element(),
        )
    }

    /// Les partages en grand, chacun avec sa coupure.
    pub(super) fn ecrans_partages(
        &self,
        affiches: &[IdUtilisateur],
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let colonnes = super::grille::colonnes(affiches.len());
        let mut cadres =
            affiches.iter().map(|&qui| self.ecran_partage(qui, cx)).collect::<Vec<_>>().into_iter();
        let mut rangees = Vec::new();
        while cadres.len() > 0 {
            let mut rangee: Vec<AnyElement> = cadres.by_ref().take(colonnes).collect();
            rangee.resize_with(colonnes, || div().flex_1().into_any_element());
            rangees.push(div().flex().flex_1().min_h_0().gap(e(2.)).children(rangee));
        }
        div().flex().flex_col().flex_1().min_h_0().gap(e(2.)).children(rangees)
    }

    fn ecran_partage(&self, qui: IdUtilisateur, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let etat = self.etat.read(cx);
        let nom = etat.nom(qui);
        let muet = etat.partages_muets.contains(&qui);
        let id = qui.0 as usize;
        let pastille = || {
            div()
                .absolute()
                .flex()
                .items_center()
                .gap(e(2.))
                .h(e(9.))
                .px(e(3.))
                .rounded(jetons::RAYON_LIGNE)
                .bg(c.sur_pad)
                .text_color(c.sur_bulle)
        };
        let son = if muet { "Remettre le son de" } else { "Couper le son de" };
        let commandes = pastille()
            .bottom(e(3.))
            .right(e(3.))
            .h(e(12.))
            .px(e(1.5))
            .bg(c.b1)
            .text_color(c.texte)
            .child(
                BoutonIcone::new(
                    ("muet-partage", id),
                    if muet { "speaker-slash" } else { "speaker-high" },
                    format!("{son} {nom}"),
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.etat.update(cx, |e, cx| e.couper_partage(qui, !muet, cx));
                })),
            )
            .children(self.volumes.get(&qui).map(|volume| {
                let nom = format!("Volume du partage de {nom}");
                div().flex().w(e(24.)).child(Curseur::new(volume, nom))
            }))
            .child(
                BoutonIcone::new(("plein-partage", id), "corners-out", format!("Agrandir {nom}"))
                    .on_click(cx.listener(move |v, _, _, cx| v.voir(qui, cx))),
            )
            .child(
                BoutonIcone::new(("fermer-partage", id), "x", format!("Ne plus regarder {nom}"))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.fermes.insert(qui);
                        v.tous = !v.affiches(true, cx).is_empty();
                        cx.notify();
                    })),
            );
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .rounded(jetons::RAYON_IMAGE)
            .overflow_hidden()
            .bg(c.b0)
            .child(match self.partages.get(&qui) {
                Some(video) => video.clone().into_any_element(),
                None => {
                    centre().child(icone("screencast", c.secondaire).size(e(8.))).into_any_element()
                }
            })
            .child(
                pastille().top(e(3.)).left(e(3.)).child(icone("broadcast", c.sur_bulle)).child(nom),
            )
            // La définition reçue, quand on la connaît.
            .children(qualite(etat, qui).map(|q| pastille().top(e(3.)).right(e(3.)).child(q)))
            .child(commandes)
            .into_any_element()
    }

    /// Le volume de ce partage, pour moi seul. Le bouger remet le son.
    fn curseur_partage(&self, qui: IdUtilisateur, cx: &mut Context<Self>) -> Entity<SliderState> {
        let depart = preferences::preferences(cx).volume_du_partage(qui.0);
        let curseur =
            cx.new(|_| SliderState::new().min(0.).max(100.).step(5.).default_value(depart));
        cx.observe(&curseur, move |v: &mut Self, curseur, cx| {
            let valeur = curseur.read(cx).value().end();
            preferences::modifier(cx, |p| {
                p.partages.insert(qui.0, valeur);
            });
            v.etat.update(cx, |e, cx| {
                e.regler_volumes(cx);
                e.couper_partage(qui, false, cx);
            });
        })
        .detach();
        curseur
    }
}

/// Hauteur des tuiles sous les partages.
pub(super) fn hauteur_bande() -> Pixels {
    e(36.)
}

fn visibles(tous: Vec<IdUtilisateur>, fermes: &HashSet<IdUtilisateur>) -> Vec<IdUtilisateur> {
    tous.into_iter().filter(|id| !fermes.contains(id)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_partage_ferme_ne_se_decode_plus() {
        let (a, b) = (IdUtilisateur(1), IdUtilisateur(2));
        assert_eq!(visibles(vec![a, b], &HashSet::from([a])), vec![b]);
        assert!(visibles(vec![a], &HashSet::from([a])).is_empty());
    }
}
