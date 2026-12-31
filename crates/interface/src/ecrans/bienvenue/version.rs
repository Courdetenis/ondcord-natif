//! « Nouvelle version nécessaire » : le serveur refuse le protocole de cette application.

use client_reseau::{Liaison, PAGE_TELECHARGEMENT};
use gpui_kit::{AnyElement, App, Entity, div, prelude::*};
use protocole::CodeErreur;

use crate::{
    composants::*,
    etat::Etat,
    jetons::{self, e},
    theme::couleurs,
};

/// Un refus de version à la connexion ou à l'inscription mène au même écran que la liaison.
pub(super) fn noter(etat: &Entity<Etat>, code: Option<CodeErreur>, cx: &mut App) {
    if code == Some(CodeErreur::VersionIncompatible) {
        etat.update(cx, |etat, cx| {
            etat.liaison = Some(Liaison::VersionIncompatible);
            cx.notify();
        });
    }
}

/// Remplace tout sous la barre de titre tant que le serveur refuse. La session et le cache
/// restent ; la liaison se retente aussi toute seule.
pub(crate) fn ecran_version(etat: &Entity<Etat>, cx: &App) -> AnyElement {
    let c = couleurs(cx);
    // Le client sait lequel des deux est en retard ; à la connexion, pas toujours.
    let raison = etat.read(cx).version_refusee.clone().unwrap_or_else(|| {
        "Cette application et ton serveur n'ont pas la même version. Installe la dernière : \
         ton compte, tes serveurs et tes messages t'attendent."
            .into()
    });
    let etat = etat.clone();
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .items_center()
        .justify_center()
        .gap(e(3.))
        .px(e(8.))
        .text_center()
        .child(logo(e(14.), c.accent))
        .child(div().mt(e(3.)).titre(jetons::TITRE_36).child("Il faut mettre OndCord à jour"))
        .child(div().max_w(e(120.)).text_color(c.secondaire).child(raison))
        .child(
            div()
                .flex()
                .gap(e(3.))
                .mt(e(5.))
                .child(Bouton::new("reessayer-version", "Réessayer").on_click(move |_, _, cx| {
                    etat.update(cx, |etat, cx| {
                        etat.liaison = None;
                        if let Some(client) = &etat.client {
                            client.relier();
                        }
                        cx.notify();
                    });
                }))
                .child(
                    Bouton::new("telecharger", "Télécharger la mise à jour")
                        .principal()
                        .on_click(|_, _, cx| cx.open_url(PAGE_TELECHARGEMENT)),
                ),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;
    use protocole::{IdServeur, IdUtilisateur};

    // Pas de `super::*` : `gpui_kit::test` masquerait `#[test]`.
    use super::{CodeErreur, Etat, Liaison, noter};

    #[gpui_kit::test]
    fn seul_le_refus_de_version_ferme_l_application(cx: &mut TestAppContext) {
        cx.update(|cx| {
            use gpui_kit::AppContext as _;
            let etat = cx.new(|_| Etat::new(IdUtilisateur(1), IdServeur(0)));
            noter(&etat, Some(CodeErreur::IdentifiantsRefuses), cx);
            assert_eq!(etat.read(cx).liaison, None);
            noter(&etat, Some(CodeErreur::VersionIncompatible), cx);
            assert_eq!(etat.read(cx).liaison, Some(Liaison::VersionIncompatible));
        });
    }
}
