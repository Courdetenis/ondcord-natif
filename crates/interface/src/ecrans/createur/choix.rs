//! Le choix de la famille. Sert au parcours et à la page Recette des réglages.

use gpui_kit::{
    AnyElement, Context, Entity, ImageSource, Pixels, SharedString, Window, div, prelude::*, px,
};
use protocole::{Famille, Recette};

use crate::{
    composants::CartesOption,
    etat::{Etape, Etat},
    jetons::e,
};

/// Largeur de la colonne de la maquette.
pub(super) const LARGEUR: Pixels = px(613.);

/// Le bonhomme de la personne.
pub(super) fn bonhomme(etat: &Etat) -> Recette {
    etat.utilisateur(etat.moi).map_or_else(Recette::default, |u| u.bonhomme)
}

/// Écrit le choix dans l'utilisateur : les avatars de toute l'application suivent.
pub(super) fn modifier(etat: &Entity<Etat>, cx: &mut gpui_kit::App, f: impl FnOnce(&mut Recette)) {
    etat.update(cx, |etat, cx| {
        let moi = etat.moi;
        if let Some(u) = etat.utilisateurs.iter_mut().find(|u| u.id == moi) {
            f(&mut u.bonhomme);
            etat.envoyer_bonhomme(cx);
            cx.notify();
        }
    });
}

pub struct Choix {
    etat: Entity<Etat>,
    /// `Couleur`, `Visage` ou `Accessoires`.
    pub(super) onglet: Etape,
    pub(super) largeur: Pixels,
}

impl Choix {
    pub fn new(etat: Entity<Etat>, _: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&etat, |_, _, cx| cx.notify()).detach();
        Self { etat, onglet: Etape::Couleur, largeur: LARGEUR }
    }

    pub(crate) fn tenir_dans(&mut self, largeur: Pixels) {
        self.largeur = largeur.min(LARGEUR);
    }

    /// Cartes d'image, quatre par ligne.
    fn cartes<T: Copy + 'static>(
        &self,
        id: &'static str,
        valeurs: Vec<(T, &'static str, Recette)>,
        choisie: usize,
        appliquer: fn(&mut Recette, T),
        window: &Window,
        cx: &mut gpui_kit::App,
    ) -> AnyElement {
        // L’écart est celui de `CartesOption`. Au demi-point inférieur : la mise en page arrondit,
        // et un quart de point de trop renvoie la dernière carte à la ligne.
        let n = 4.;
        let largeur =
            px((f32::from((self.largeur - e(3.5) * (n - 1.)) / n) * 2. - 0.2).floor() / 2.);
        let choix: Vec<T> = valeurs.iter().map(|(v, ..)| *v).collect();
        let images: Option<Vec<(SharedString, ImageSource)>> = valeurs
            .into_iter()
            .map(|(_, nom, b)| {
                Some((
                    nom.into(),
                    ImageSource::Render(salon::image(
                        &salon::Portrait::tete(b),
                        [220; 2],
                        window.current_view(),
                        cx,
                    )?),
                ))
            })
            .collect();
        let Some(images) = images else {
            return div().child("Les bonshommes arrivent…").into_any_element();
        };
        let etat = self.etat.clone();
        CartesOption::new(id, images, choisie, largeur)
            .on_change(move |i, _, cx| {
                if let Some(&v) = choix.get(i) {
                    modifier(&etat, cx, |b| appliquer(b, v));
                }
            })
            .into_any_element()
    }
}

impl Render for Choix {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let b = bonhomme(self.etat.read(cx));
        let valeurs = Famille::TOUS.iter().map(|&f| (f, f.nom(), Recette::de(f))).collect();
        let choisie = Famille::TOUS.iter().position(|&f| f == b.style).unwrap_or(0);
        let cartes =
            self.cartes("famille", valeurs, choisie, |b, f| *b = b.avec_famille(f), window, cx);
        div().flex().flex_col().flex_none().w(self.largeur).child(cartes)
    }
}
