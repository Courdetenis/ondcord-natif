//! Créateur de bonhomme (maquettes 12 à 14).

mod calques;
mod choix;
mod exemple;

use std::{
    hash::{BuildHasher as _, RandomState},
    sync::{Arc, LazyLock},
};

use gpui_kit::{
    Context, ElementId, Entity, FontWeight, Image, ImageFormat, ImageSource, ObjectFit, Pixels,
    Window, base::Button, div, img, prelude::*, px, relative,
};
use protocole::{Accessoire, Bonhomme, CouleurAccessoire, CouleurCorps, CouleurJoues, Regard};

pub use choix::Choix;

use crate::{
    composants::{Etapes, Typo as _, icone},
    ecrans::Scene,
    etat::{Ecran, Etape, Etat},
    jetons::{self, e},
    theme::{couleurs, filet_interieur},
};

/// Largeur sur hauteur du décor.
const FORMAT: f32 = 864. / 1080.;

/// `etat::png!` ne marche pas depuis un sous-dossier : le décor est intégré ici.
fn fond() -> Arc<Image> {
    static FOND: LazyLock<Arc<Image>> = LazyLock::new(|| {
        let octets = include_bytes!("../../../../../assets/createur/fond.png");
        Arc::new(Image::from_bytes(ImageFormat::Png, octets.to_vec()))
    });
    FOND.clone()
}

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
        hauteur: Pixels,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let b = choix::bonhomme(self.etat.read(cx));
        let etat = self.etat.clone();
        let pixels = (f32::from(largeur) * 2. / 3.) as u32;
        let halo = c.halo(c.b0, c.accent);
        div()
            .relative()
            .flex_none()
            .w(largeur)
            .h_full()
            .child(
                img(ImageSource::Image(fond()))
                    .size_full()
                    .object_fit(ObjectFit::Fill)
                    .rounded_tr(e(6.)),
            )
            .map(|d| match calques::portrait(&b, false, pixels) {
                Some(image) => {
                    let cote = largeur * (461. / 691.);
                    // Un pixel rogné : sinon l'atlas de GPUI laisse un trait au bord.
                    let rogne = px(1.);
                    d.child(
                        div()
                            .absolute()
                            .overflow_hidden()
                            .left(largeur * (115. / 691.) + rogne)
                            .top(hauteur * (144. / 864.) + rogne)
                            .size(cote - rogne * 2.)
                            .child(
                                img(ImageSource::Render(image))
                                    .absolute()
                                    .left(-rogne)
                                    .top(-rogne)
                                    .size(cote),
                            ),
                    )
                }
                None => d.child(
                    div()
                        .absolute()
                        .top(relative(0.5))
                        .w_full()
                        .text_center()
                        .text_color(c.sur_bulle)
                        .child("Impossible de dessiner ton bonhomme. Relance OndCord."),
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
                        .shadow(vec![crate::theme::contour(c.blanc, px(2.5))])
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
            .child(
                bouton("retour", "Retour")
                    .child(icone("arrow-left", c.texte))
                    .child("Retour")
                    .on_click(aller(avant)),
            )
            .child(
                bouton("continuer", "Continuer")
                    .px(e(7.))
                    .bg(c.accent)
                    .text_color(c.sur_accent)
                    .taille(jetons::TITRE_16)
                    .shadow(filet_interieur(c.blanc.opacity(0.5), px(1.5)))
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

/// Tire un bonhomme de la graine `de`. La bouche reste comme la personne l'a réglée.
fn au_hasard(actuel: Bonhomme, mut de: u64) -> Bonhomme {
    let mut tirer = |n: usize| {
        let i = (de % n as u64) as usize;
        de /= n as u64;
        i
    };
    Bonhomme {
        corps: CouleurCorps::TOUS[tirer(CouleurCorps::TOUS.len())],
        joues: CouleurJoues::TOUS[tirer(CouleurJoues::TOUS.len())],
        regard: Regard::TOUS[tirer(Regard::TOUS.len())],
        accessoire: Accessoire::TOUS.get(tirer(Accessoire::TOUS.len() + 1)).copied(),
        couleur_accessoire: CouleurAccessoire::TOUS
            .get(tirer(CouleurAccessoire::TOUS.len() + 1))
            .copied(),
        ..actuel
    }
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
        let scene = self.scene(art, hauteur, cx);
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
                    .child(Etapes::new(["Bonhomme", "Micro", "Webcam", "Prêt"], 0))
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

fn montrer(etat: &mut Etat, etape: Etape, accessoire: Option<Accessoire>, cx: &mut Context<Etat>) {
    let moi = etat.moi;
    if let Some(u) = etat.utilisateurs.iter_mut().find(|u| u.id == moi) {
        u.bonhomme = Bonhomme { accessoire, ..Bonhomme::default() };
    }
    etat.aller(Ecran::Bienvenue(etape), cx);
}

pub fn scenes() -> Vec<Scene> {
    vec![
        Scene {
            nom: "12-couleur",
            clair: false,
            preparer: |etat, cx| montrer(etat, Etape::Couleur, None, cx),
            clics: &[],
        },
        Scene {
            nom: "12-couleur-clair",
            clair: true,
            preparer: |etat, cx| montrer(etat, Etape::Couleur, None, cx),
            clics: &[],
        },
        Scene {
            nom: "12-couleur-choisie",
            clair: false,
            preparer: |etat, cx| montrer(etat, Etape::Couleur, None, cx),
            // Carte Ciel, puis pastille des joues Mauve.
            clics: &[(1140., 370.), (1001., 701.)],
        },
        Scene {
            nom: "13-visage",
            clair: false,
            preparer: |etat, cx| montrer(etat, Etape::Visage, None, cx),
            clics: &[],
        },
        Scene {
            nom: "13-visage-clair",
            clair: true,
            preparer: |etat, cx| montrer(etat, Etape::Visage, None, cx),
            clics: &[],
        },
        Scene {
            nom: "14-accessoires",
            clair: false,
            preparer: |etat, cx| montrer(etat, Etape::Accessoires, Some(Accessoire::Casquette), cx),
            clics: &[],
        },
        Scene {
            nom: "14-accessoires-clair",
            clair: true,
            preparer: |etat, cx| montrer(etat, Etape::Accessoires, Some(Accessoire::Antennes), cx),
            clics: &[],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn au_hasard_atteint_tous_les_choix_sans_toucher_la_bouche() {
        let muet = Bonhomme { bouche_animee: false, ..Bonhomme::default() };
        let tires: Vec<Bonhomme> = (0..20_000).map(|de| au_hasard(muet, de)).collect();
        assert!(tires.iter().all(|b| !b.bouche_animee));
        assert!(tires.iter().any(|b| b.accessoire.is_none()));
        assert!(tires.iter().any(|b| b.accessoire == Some(Accessoire::Bonnet)));
        assert!(tires.iter().any(|b| b.couleur_accessoire == Some(CouleurAccessoire::Blanc)));
    }
}
