//! Créateur de bonhomme (maquettes 12 à 14, 49, 54 et 57).

mod apercu;
mod cartes;
mod choix;
mod options;

use gpui_kit::{
    ClickEvent, Context, ElementId, Entity, FontWeight, Window, base::Button, div, prelude::*, px,
};
use protocole::{Chapeau, Couleur, Effet, Famille, Nez, Oreilles, Recette, Tenue, Yeux};

pub use apercu::Apercu;
pub use choix::Choix;

use crate::{
    composants::{Typo as _, icone},
    ecrans::{Scene, bienvenue::etapes},
    etat::{Ecran, Etape, Etat},
    jetons::{self, e},
    theme::{couleurs, tranche},
};

/// Largeur sur hauteur du grand aperçu.
const FORMAT: f32 = 864. / 1080.;

pub struct Createur {
    etat: Entity<Etat>,
    choix: Entity<Choix>,
    apercu: Entity<Apercu>,
}

impl Createur {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&etat, |_, _, cx| cx.notify()).detach();
        let choix = cx.new(|cx| Choix::new(etat.clone(), window, cx));
        choix.update(cx, |choix, _| choix.defile = true);
        let apercu = cx.new(|cx| Apercu::new(etat.clone(), choix.clone(), cx));
        Self { etat, choix, apercu }
    }

    fn pied(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let halo = c.halo(c.b0, c.texte);
        let reel = self.etat.read(cx).client.is_some();
        let aller = |vers: Etape| {
            let etat = self.etat.clone();
            move |_: &ClickEvent, _: &mut Window, cx: &mut gpui_kit::App| {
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
            .pt(e(3.))
            // Le compte existe déjà : on ne revient pas à sa création.
            .child(div().when(!reel, |d| {
                d.child(
                    bouton("retour", "Retour")
                        .child(icone("arrow-left", c.texte))
                        .child("Retour")
                        .on_click(aller(Etape::Compte)),
                )
            }))
            .child(
                bouton("continuer", "Continuer")
                    .px(e(7.))
                    .bg(c.accent)
                    .shadow(vec![tranche(c.accent, px(-3.))])
                    .text_color(c.sur_accent)
                    .font_weight(FontWeight::BOLD)
                    .taille(jetons::TITRE_16)
                    .child("Continuer")
                    .on_click(aller(Etape::Micro)),
            )
    }
}

impl Render for Createur {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let fenetre = window.viewport_size();
        let hauteur = fenetre.height - jetons::BARRE_TITRE;
        // L'aperçu garde son format, sans prendre plus de 48 % de la largeur.
        let art = (hauteur * FORMAT).min(fenetre.width * 0.48);
        let libre = fenetre.width - art;
        let gauche = e(if libre < px(720.) { 8. } else { 16. });
        let droite = e(if libre < px(720.) { 8. } else { 18. });
        let largeur = (libre - gauche - droite).min(choix::LARGEUR);
        self.choix.update(cx, |choix, _| choix.largeur = largeur);
        let pied = self.pied(cx);
        div()
            .flex()
            .size_full()
            .child(div().flex_none().w(art).h_full().child(self.apercu.clone()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pt(e(8.))
                    .pb(e(10.))
                    .pl(gauche)
                    .pr(droite)
                    .child(etapes(0))
                    .child(
                        div()
                            .mt(e(7.))
                            .mb(e(4.))
                            .titre_etroit(jetons::TITRE_44)
                            .text_color(c.texte)
                            .child("Fabrique ton bonhomme"),
                    )
                    .child(div().flex_1().min_h_0().child(self.choix.clone()))
                    .child(pied),
            )
    }
}

/// Le bonhomme d'exemple des maquettes 12 à 14 : celui d'Alexis (`reference/gens.js`).
fn alexis() -> Recette {
    Recette {
        c1: Couleur::Orange,
        c2: Couleur::Creme,
        c3: Couleur::Bleu,
        oreilles: Oreilles::Pointues,
        motif: protocole::Motif::Clair,
        yeux: Yeux::Iris,
        nez: Nez::Truffe,
        chapeau: Chapeau::Casquette,
        ..Recette::de(Famille::Poils)
    }
}

fn montrer(etat: &mut Etat, recette: Recette, cx: &mut Context<Etat>) {
    let moi = etat.moi;
    if let Some(u) = etat.utilisateurs.iter_mut().find(|u| u.id == moi) {
        u.bonhomme = recette;
    }
    etat.aller(Ecran::Bienvenue(Etape::Couleur), cx);
}

/// Les onglets en haut du formulaire, à 1440 × 900.
const COULEURS: &[(f32, f32)] = &[(868., 226.)];
const YEUX: &[(f32, f32)] = &[(1023., 226.)];
const CHAPEAU: &[(f32, f32)] = &[(1178., 226.)];
const TENUE: &[(f32, f32)] = &[(1255., 226.)];
const EFFETS: &[(f32, f32)] = &[(1333., 226.)];

pub fn scenes() -> Vec<Scene> {
    macro_rules! scene {
        ($nom:literal, $clair:literal, $recette:expr, $clics:expr) => {
            Scene {
                nom: $nom,
                clair: $clair,
                preparer: |etat, cx| montrer(etat, $recette, cx),
                clics: $clics,
            }
        };
    }
    let mut scenes = vec![
        scene!("12-famille", false, alexis(), &[]),
        scene!(
            "13-visage",
            false,
            Recette { yeux: Yeux::Etoiles, chapeau: Chapeau::Rien, ..alexis() },
            YEUX
        ),
        scene!("14-chapeau", false, Recette { chapeau: Chapeau::Couronne, ..alexis() }, CHAPEAU),
        scene!(
            "49-couleurs",
            false,
            Recette {
                c1: Couleur::Violet,
                c2: Couleur::Ciel,
                c3: Couleur::Jaune,
                chapeau: Chapeau::Rien,
                ..alexis()
            },
            COULEURS
        ),
        scene!(
            "54-effets",
            false,
            Recette { effet: Effet::Braises, c3: Couleur::Rouge, ..Recette::de(Famille::Farceur) },
            EFFETS
        ),
        scene!(
            "57-tenue",
            false,
            Recette { tenue: Tenue::Echarpe, c3: Couleur::Rouge, ..Recette::de(Famille::Laine) },
            TENUE
        ),
    ];
    // Les mêmes en clair.
    let clairs: Vec<_> = scenes
        .iter()
        .map(|s| Scene {
            nom: match s.nom {
                "12-famille" => "12-famille-clair",
                "13-visage" => "13-visage-clair",
                "14-chapeau" => "14-chapeau-clair",
                "49-couleurs" => "49-couleurs-clair",
                "54-effets" => "54-effets-clair",
                _ => "57-tenue-clair",
            },
            clair: true,
            preparer: s.preparer,
            clics: s.clics,
        })
        .collect();
    scenes.extend(clairs);
    scenes
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, Modifiers, base::Root, point, px, size};

    // Pas de `super::*` : `gpui_kit::test` masquerait `#[test]`.
    use super::{Createur, alexis, choix, jetons, montrer};
    use crate::application::Application;

    #[gpui_kit::test]
    fn ouvrir_et_changer_d_onglet_ne_touche_pas_au_bonhomme(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let mut vues = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let etat = cx.new(Application::exemple).read(cx).etat.clone();
            etat.update(cx, |etat, cx| montrer(etat, alexis(), cx));
            let createur = cx.new(|cx| Createur::new(etat.clone(), window, cx));
            vues = Some((etat, createur.clone()));
            Root::new(createur, window, cx)
        });
        let (etat, createur) = vues.unwrap();
        cx.simulate_resize(size(px(1440.), px(900.)));
        cx.run_until_parked();
        let mut ouverts = std::collections::BTreeSet::new();
        for i in 0..8 {
            let onglet = point(px(790. + 77.5 * i as f32), px(226.) - jetons::BARRE_TITRE);
            cx.simulate_click(onglet, Modifiers::none());
            cx.run_until_parked();
            ouverts.insert(createur.read_with(cx, |c, cx| c.choix.read(cx).onglet));
            assert_eq!(etat.read_with(cx, |e, _| choix::bonhomme(e)), alexis());
        }
        assert_eq!(ouverts.len(), 8, "chaque onglet a été ouvert");

        let apercu = createur.read_with(cx, |c, _| c.apercu.clone());
        let reagi = |cx: &mut gpui_kit::VisualTestContext| {
            apercu.read_with(cx, |a, _| a.reaction.is_some())
        };
        etat.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert!(!reagi(cx), "rien n'a été choisi");
        let choix = createur.read_with(cx, |c, _| c.choix.clone());
        choix.update(cx, |choix, cx| choix.changer(cx, |r| r.chapeau = protocole::Chapeau::Rien));
        cx.run_until_parked();
        assert!(reagi(cx), "le bonhomme réagit au choix");
    }
}
