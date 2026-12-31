//! « Ta place est prête » (maquette 17).

use gpui_kit::{Context, FontWeight, SharedString, Window, div, prelude::*, px};
use protocole::{Decor, GenreSalon};
use salon::{Personne, VueSalon};

use super::{Bienvenue, choisir, choix, commun::*};
use crate::{
    bureau::{PARLER, lisible},
    composants::{Typo, icone_pleine},
    etat::Ecran,
    jetons::{self, e},
    preferences::{modifier, preferences},
    theme::couleurs,
};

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
        let decor = match salon.map(|s| s.genre) {
            Some(GenreSalon::Vocal { decor }) => decor,
            _ => Decor::Salon,
        };
        let autres: Vec<Personne> = id
            .into_iter()
            .flat_map(|id| etat.presents_dans(id))
            .filter(|p| p.id != etat.moi)
            .filter_map(|p| {
                Some(Personne {
                    id: p.id,
                    nom: etat.nom(p.id),
                    recette: etat.utilisateur(p.id)?.bonhomme,
                    micro_coupe: p.micro_coupe,
                    sourdine: p.sourdine,
                    enceinte: p.enceintes,
                    absent: false,
                    ecrit: false,
                    partage: p.partage,
                })
            })
            .collect();
        let noms: Vec<SharedString> = autres.iter().map(|p| p.nom.clone()).collect();
        let anime = {
            let choix = preferences(cx);
            choix.decors_animes
                && etat.fenetre_visible
                && (etat.fenetre_active || !choix.decors_en_pause)
        };
        let phrase = salon.map_or_else(
            || match etat.serveurs.is_empty() {
                true => "Ensuite, crée un serveur pour tes amis, ou rejoins le leur avec un code."
                    .to_string(),
                false => "Il n'y a pas encore de salon vocal.".to_string(),
            },
            |s| qui_attend(&noms, &s.nom),
        );
        let titre = format!("Ta place est prête, {}", etat.nom(etat.moi));
        // La pièce où l'on va entrer, avec ceux qui y sont déjà. Ma place m'attend.
        let piece =
            window.use_keyed_state("piece-prete", cx, |_, cx| VueSalon::new(decor, !c.clair, cx));
        piece.update(cx, |vue, cx| {
            vue.set_decor(decor, !c.clair, cx);
            vue.set_personnes(autres, cx);
            vue.animer(anime, cx);
        });
        let salut = div()
            .w(px(520.))
            .flex_none()
            .child(self.avancement(3))
            // La marge des étapes, moins 24 : sur la maquette, les deux marges se fondent.
            .child(div().mt(-e(6.)).titre(TITRE_34).child(titre))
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

        div()
            .relative()
            .size_full()
            .overflow_hidden()
            // Le haut de la pièce dépasse, comme sur la maquette.
            .child(div().absolute().top(-e(15.)).bottom_0().left_0().right_0().child(piece))
            .child(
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
