//! « Ta place est prête » (maquette 17).

use gpui_kit::{Context, FontWeight, SharedString, Window, div, img, prelude::*, px};

use super::{Bienvenue, choisir, choix, commun::*};
use crate::{
    bureau::{PARLER, lisible},
    composants::{Typo, icone_pleine},
    etat::Ecran,
    jetons::{self, e},
    preferences::{modifier, preferences},
    theme::couleurs,
};

/// Format du décor (1720 × 1280).
const FORMAT: f32 = 1720. / 1280.;
const TITRE_34: (gpui_kit::Pixels, gpui_kit::Pixels) = (px(34.), px(40.));

/// « Zélie, Nono et Kiwi sont déjà dans Le Canapé. »
fn qui_attend(noms: &[SharedString], salon: &str) -> String {
    match noms {
        [] => format!("Tu arrives en premier dans {salon}."),
        [un] => format!("{un} est déjà dans {salon}."),
        [debut @ .., fin] => format!("{} et {fin} sont déjà dans {salon}.", debut.join(", ")),
    }
}

impl Bienvenue {
    pub(super) fn pret(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let reel = self.reel;
        let etat = self.etat.read(cx);
        let salon = etat.salons_de(etat.serveur, true).next();
        let id = salon.map(|s| s.id);
        let noms: Vec<SharedString> = id
            .into_iter()
            .flat_map(|id| etat.presents_dans(id))
            .filter(|p| p.id != etat.moi)
            .map(|p| etat.nom(p.id))
            .collect();
        let phrase = salon.map_or_else(
            || match etat.serveurs.is_empty() {
                true => "Ensuite, crée un serveur pour tes amis, ou rejoins le leur avec un code."
                    .to_string(),
                false => "Il n'y a pas encore de salon vocal.".to_string(),
            },
            |s| qui_attend(&noms, &s.nom),
        );
        let titre = format!("Ta place est prête, {}", etat.nom(etat.moi));
        let decor = if noms.is_empty() {
            image!("decors/salon-nuit.png")
        } else {
            image!("bienvenue/room.png")
        };
        // Le décor couvre la zone et son bas dépasse de 18 px, comme sur la maquette.
        let fenetre = window.viewport_size();
        let zone = fenetre.height - jetons::BARRE_TITRE;
        let largeur = fenetre.width.max((zone + e(4.5)) * FORMAT);
        let image = img(decor)
            .absolute()
            .left((fenetre.width - largeur) / 2.)
            .bottom(-e(4.5))
            .w(largeur)
            .h(largeur / FORMAT);

        let salut = div()
            .w(px(520.))
            .flex_none()
            .child(self.avancement(3))
            .child(div().mt(-e(3.)).titre(TITRE_34).child(titre))
            .child(div().mt(e(1.5)).taille(TEXTE_17).text_color(c.secondaire).child(phrase));
        let micro = div()
            .flex_1()
            .min_w(px(320.))
            .child(etiquette("Ton micro s'ouvre"))
            .child(deux_choix(
                "ouverture",
                ["Quand tu parles", "Avec une touche"],
                if reel { preferences(cx).touche_parler } else { choix(cx).touche },
                c.b2,
                move |v, cx| match reel {
                    true => {
                        modifier(cx, |p| p.touche_parler = v);
                        cx.refresh_windows();
                    }
                    false => choisir(cx, |c| c.touche = v),
                },
                cx,
            ))
            .when(reel && preferences(cx).touche_parler, |d| {
                let touche = preferences(cx).raccourcis[PARLER].as_deref().map(lisible);
                let touche = touche.unwrap_or_else(|| "aucune pour l'instant".into());
                d.child(
                    div()
                        .mt(e(2.))
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .text_color(c.secondaire)
                        .child(format!("Ta touche : {touche}. Elle se change dans les réglages")),
                )
            });
        let etat = self.etat.clone();
        let texte = if reel && id.is_none() { "Entrer" } else { "Rejoindre le salon" };
        let entrer = grand_bouton("rejoindre", texte, Genre::Principal, BOUTON_HAUT, cx)
            .taille(TEXTE_17)
            .font_weight(FontWeight::SEMIBOLD)
            .child(icone_pleine("couch", c.sur_accent))
            .child(texte)
            .on_click(move |_, window, cx| {
                window.blur(cx);
                etat.update(cx, |etat, cx| match id {
                    Some(id) => etat.rejoindre(id, cx),
                    None if reel => etat.aller(etat.accueil(), cx),
                    None => etat.aller(Ecran::Amis, cx),
                });
            });

        div().relative().size_full().overflow_hidden().child(image).child(
            div()
                .id("panneau")
                .absolute()
                .left_0()
                .bottom_0()
                .w_full()
                .max_h_full()
                .overflow_y_scroll()
                .flex()
                .flex_wrap()
                .items_end()
                .gap_x(e(16.))
                .gap_y(e(6.))
                .pt(e(7.))
                .px(e(14.))
                .pb(e(9.))
                .rounded_t(e(7.))
                .bg(c.b0)
                .child(salut)
                .child(micro)
                .child(div().flex_none().child(entrer)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_phrase_compte_les_presents() {
        let noms = ["Zélie", "Nono", "Kiwi"].map(SharedString::from);
        assert_eq!(qui_attend(&[], "Le Canapé"), "Tu arrives en premier dans Le Canapé.");
        assert_eq!(qui_attend(&noms[..1], "Le Canapé"), "Zélie est déjà dans Le Canapé.");
        assert_eq!(qui_attend(&noms, "A"), "Zélie, Nono et Kiwi sont déjà dans A.");
    }
}
