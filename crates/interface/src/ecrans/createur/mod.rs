//! Créateur de bonhomme (maquettes 12 à 14).

mod choix;

use std::hash::{BuildHasher as _, RandomState};

use gpui_kit::{
    Context, ElementId, Entity, FontWeight, ImageSource, ObjectFit, Pixels, Window, base::Button,
    div, img, prelude::*, px, relative,
};
use protocole::{Chapeau, Couleur, Famille, Recette, Yeux};
use salon::{Cadrage, Portrait};

pub use choix::Choix;

use crate::{
    composants::{Typo as _, cerne, icone},
    ecrans::{Scene, bienvenue::etapes},
    etat::{Ecran, Etape, Etat},
    jetons::{self, e},
    theme::couleurs,
};

/// Largeur sur hauteur du grand aperçu.
const FORMAT: f32 = 864. / 1080.;

pub struct Createur {
    etat: Entity<Etat>,
    choix: Entity<Choix>,
}

impl Createur {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&etat, |_, _, cx| cx.notify()).detach();
        let choix = cx.new(|cx| Choix::new(etat.clone(), window, cx));
        Self { etat, choix }
    }

    fn scene(
        &self,
        largeur: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let b = choix::bonhomme(self.etat.read(cx));
        let etat = self.etat.clone();
        let halo = c.halo(c.b0, c.accent);
        let portrait = Portrait { cadrage: Cadrage::Entier, ..Portrait::tete(b) };
        div()
            .relative()
            .flex_none()
            .w(largeur)
            .h_full()
            .map(|d| match salon::image(&portrait, [864, 1080], window.current_view(), cx) {
                Some(image) => d.child(
                    img(ImageSource::Render(image))
                        .size_full()
                        .object_fit(ObjectFit::Fill)
                        .rounded_tr(e(6.)),
                ),
                None => d.child(
                    div()
                        .absolute()
                        .top(relative(0.5))
                        .w_full()
                        .text_center()
                        .text_color(c.sur_bulle)
                        .child("Ton bonhomme arrive…"),
                ),
            })
            .child(
                div().absolute().left_0().right_0().bottom(e(7.)).flex().justify_center().child(
                    Button::new("hasard")
                        .accessibility_label("Au hasard")
                        .flex()
                        .items_center()
                        .gap(e(2.))
                        .h(px(42.))
                        .px(e(4.))
                        .rounded(jetons::RAYON_CONTROLE)
                        .bg(c.bulle)
                        .text_color(c.sur_bulle)
                        .font_weight(FontWeight::SEMIBOLD)
                        .relative()
                        .child(cerne(jetons::RAYON_CONTROLE, px(0.), px(1.), c.blanc.opacity(0.15)))
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.92))
                        .focus_visible(|s| s.shadow(halo))
                        .child(icone("shuffle", c.sur_bulle))
                        .child("Au hasard")
                        .on_click(move |_, _, cx| {
                            let de = RandomState::new().hash_one(0);
                            choix::modifier(&etat, cx, |b| *b = au_hasard(*b, de));
                        }),
                ),
            )
    }

    fn pied(&self, etape: Etape, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let halo = c.halo(c.b0, c.accent);
        let (avant, apres) = voisines(etape);
        let reel = self.etat.read(cx).client.is_some();
        let aller = |vers: Etape| {
            let etat = self.etat.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut gpui_kit::App| {
                etat.update(cx, |etat, cx| etat.aller(Ecran::Bienvenue(vers), cx));
            }
        };
        let bouton = |id: &'static str, nom: &'static str| {
            let halo = halo.clone();
            Button::new(ElementId::from(id))
                .accessibility_label(nom)
                .flex()
                .items_center()
                .gap(e(2.))
                .h(e(12.))
                .rounded(jetons::RAYON_CONTROLE)
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(|s| s.opacity(0.92))
                .focus_visible(|s| s.shadow(halo))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .mt_auto()
            .pt(e(4.))
            // Le compte existe déjà : on ne revient pas à sa création.
            .child(div().when(!(reel && avant == Etape::Compte), |d| {
                d.child(
                    bouton("retour", "Retour")
                        .child(icone("arrow-left", c.texte))
                        .child("Retour")
                        .on_click(aller(avant)),
                )
            }))
            .child(
                bouton("continuer", "Continuer")
                    .px(e(7.))
                    .bg(c.accent)
                    .text_color(c.sur_accent)
                    .taille(jetons::TITRE_16)
                    .child("Continuer")
                    .on_click(aller(apres)),
            )
    }
}

/// Écrans de Retour et de Continuer.
fn voisines(etape: Etape) -> (Etape, Etape) {
    match etape {
        Etape::Visage => (Etape::Couleur, Etape::Accessoires),
        Etape::Accessoires => (Etape::Visage, Etape::Micro),
        _ => (Etape::Compte, Etape::Visage),
    }
}

/// Tire un bonhomme de la graine `de`.
fn au_hasard(actuel: Recette, mut de: u64) -> Recette {
    let mut tirer = |n: usize| {
        let i = (de % n as u64) as usize;
        de /= n as u64;
        i
    };
    let famille = Famille::TOUS[tirer(Famille::TOUS.len())];
    Recette {
        c1: Couleur::TOUS[tirer(Couleur::TOUS.len())],
        c2: Couleur::TOUS[tirer(Couleur::TOUS.len())],
        c3: Couleur::TOUS[tirer(Couleur::TOUS.len())],
        yeux: Yeux::TOUS[tirer(Yeux::TOUS.len())],
        chapeau: Chapeau::TOUS[tirer(Chapeau::TOUS.len())],
        ..actuel
    }
    .avec_famille(famille)
}

impl Render for Createur {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let etape = match self.etat.read(cx).ecran {
            Ecran::Bienvenue(etape) => etape,
            _ => Etape::Couleur,
        };
        let fenetre = window.viewport_size();
        let hauteur = fenetre.height - jetons::BARRE_TITRE;
        // Le décor garde son format, sans prendre plus de 48 % de la largeur.
        let art = (hauteur * FORMAT).min(fenetre.width * 0.48);
        let libre = fenetre.width - art;
        let gauche = e(if libre < px(720.) { 8. } else { 16. });
        let droite = e(if libre < px(720.) { 8. } else { 18. });
        let largeur = (libre - gauche - droite).min(choix::LARGEUR);
        self.choix.update(cx, |choix, _| (choix.onglet, choix.largeur) = (etape, largeur));
        let scene = self.scene(art, window, cx);
        let pied = self.pied(etape, cx);
        div().flex().size_full().child(scene).child(
            div().id("createur-formulaire").flex_1().min_w_0().h_full().overflow_y_scroll().child(
                div()
                    .flex()
                    .flex_col()
                    .min_h(hauteur)
                    .pt(e(8.))
                    .pb(e(10.))
                    .pl(gauche)
                    .pr(droite)
                    .child(etapes(0))
                    .child(
                        div()
                            .mt(e(10.))
                            .titre(jetons::TITRE_36)
                            .text_color(c.texte)
                            .child("Fabrique ton bonhomme"),
                    )
                    .child(
                        div()
                            .mt(e(1.5))
                            .mb(e(5.))
                            .text_color(c.secondaire)
                            .child("C'est lui qui s'assoit dans les salons vocaux."),
                    )
                    .child(self.choix.clone())
                    .child(pied),
            ),
        )
    }
}

fn montrer(etat: &mut Etat, etape: Etape, chapeau: Chapeau, cx: &mut Context<Etat>) {
    let moi = etat.moi;
    if let Some(u) = etat.utilisateurs.iter_mut().find(|u| u.id == moi) {
        u.bonhomme = Recette { chapeau, ..Recette::default() };
    }
    etat.aller(Ecran::Bienvenue(etape), cx);
}

pub fn scenes() -> Vec<Scene> {
    vec![
        Scene {
            nom: "12-couleur",
            clair: false,
            preparer: |etat, cx| montrer(etat, Etape::Couleur, Chapeau::Rien, cx),
            clics: &[],
        },
        Scene {
            nom: "12-couleur-clair",
            clair: true,
            preparer: |etat, cx| montrer(etat, Etape::Couleur, Chapeau::Rien, cx),
            clics: &[],
        },
        Scene {
            nom: "12-couleur-choisie",
            clair: false,
            preparer: |etat, cx| montrer(etat, Etape::Couleur, Chapeau::Rien, cx),
            // Carte Ciel, puis pastille des joues Mauve.
            clics: &[(1140., 370.), (1001., 701.)],
        },
        Scene {
            nom: "13-visage",
            clair: false,
            preparer: |etat, cx| montrer(etat, Etape::Visage, Chapeau::Rien, cx),
            clics: &[],
        },
        Scene {
            nom: "13-visage-clair",
            clair: true,
            preparer: |etat, cx| montrer(etat, Etape::Visage, Chapeau::Rien, cx),
            clics: &[],
        },
        Scene {
            nom: "14-accessoires",
            clair: false,
            preparer: |etat, cx| montrer(etat, Etape::Accessoires, Chapeau::Casquette, cx),
            clics: &[],
        },
        Scene {
            nom: "14-accessoires-clair",
            clair: true,
            preparer: |etat, cx| montrer(etat, Etape::Accessoires, Chapeau::Couronne, cx),
            clics: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn au_hasard_donne_toujours_une_recette_valide() {
        let tires: Vec<_> = (0..20_000).map(|de| au_hasard(Recette::default(), de)).collect();
        assert!(tires.iter().all(|r| r.est_valide()));
        assert!(Famille::TOUS.iter().all(|f| tires.iter().any(|r| r.style == *f)));
    }
}
