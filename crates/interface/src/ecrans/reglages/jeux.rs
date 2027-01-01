//! « Jeux », dans Confidentialité : l'interrupteur, ce que voient les amis, les jeux reconnus
//! (maquette 62), et les fenêtres pour en ajouter ou en renommer un (maquette 63).

use std::time::Duration;

use ::jeux::{Origine, nom_propre};
use gpui_kit::{
    AnyElement, Context, Entity, FontWeight, PathPromptOptions, SharedString, Subscription, Task,
    Window,
    base::{
        Button,
        input::{InputEvent, InputState},
    },
    div,
    prelude::*,
    px,
};

use super::{
    Reglages,
    communs::{explication, ligne, titre_section},
};
use crate::{
    composants::{
        menu::{self, Entree},
        *,
    },
    dates,
    etat::{Etat, Superposition, statut},
    jetons::{self, e},
    jeu::{self, Candidat, JeuVu},
    preferences::preferences,
    theme::{couleurs, filet_interieur},
};

/// « Lance-le, puis choisis-le ici » : la liste suit les programmes qui s'ouvrent.
const RELECTURE: Duration = Duration::from_secs(2);

/// « Steam, en ce moment », « Epic Games, hier », « GOG, masqué pour tes amis ».
fn detail(jeu: &JeuVu, ouvert: bool) -> String {
    let quand = match ouvert {
        _ if jeu.masque => "masqué pour tes amis".to_owned(),
        true => "en ce moment".into(),
        false => dates::recemment(jeu.vu_le),
    };
    let lanceur = match jeu.origine {
        Origine::Ajoute => "Ajouté à la main",
        Origine::Steam => "Steam",
        Origine::Epic => "Epic Games",
        Origine::Gog => "GOG",
        Origine::Connu | Origine::Windows => {
            let (debut, fin) = quand.split_at(1);
            return format!("{}{fin}", debut.to_uppercase());
        }
    };
    format!("{lanceur}, {quand}")
}

impl Reglages {
    pub(super) fn jeux(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let p = preferences(cx);
        let etat = self.etat.clone();
        let (moi, nom, presence, image, activite) = etat.update(cx, |etat, cx| {
            let moi = etat.moi;
            let personne = etat.utilisateur(moi).cloned();
            let activite = match etat.mon_jeu(cx) {
                Some(jeu) => Some(Activite::Jeu(jeu, None)),
                None => personne.as_ref().and_then(|u| {
                    etat.activite(&protocole::Utilisateur { activite: None, ..u.clone() })
                }),
            };
            let presence = personne.map(|u| u.presence);
            (moi, etat.nom(moi), presence, etat.avatar(moi, e(8.), false, window, cx), activite)
        });
        let interrupteur = {
            let etat = self.etat.clone();
            let titre = "Montrer à quoi je joue";
            Interrupteur::new(titre, titre, p.montrer_jeux).on_change(move |v, _, cx| {
                etat.update(cx, |etat, cx| etat.regler_jeux(|p| p.montrer_jeux = v, cx));
            })
        };
        let apercu = div()
            .flex()
            .items_center()
            .gap(e(6.))
            .mt(px(14.))
            .mb(px(18.))
            .px(px(18.))
            .py(px(6.))
            .rounded(px(14.))
            .bg(c.b1)
            .child(explication("Ce que voient tes amis", cx).flex_none().w(px(150.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(e(3.))
                    .w(px(270.))
                    .min_w_0()
                    .h(e(12.))
                    .child(
                        Avatar::new(e(8.), image)
                            .when_some(presence, |a, p| a.statut(statut(p)).sur(c.b1)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .line_height(a_l_echelle(e(5.)))
                                    .truncate()
                                    .child(nom),
                            )
                            .child(LigneActivite::new(("apercu", moi.0 as usize), activite)),
                    ),
            );

        let mut connus: Vec<_> = {
            let ouverts = &self.etat.read(cx).jeux;
            let vus = p.jeux.iter().enumerate().filter(|(_, j)| !j.retire);
            vus.map(|(rang, j)| (rang, j.clone(), ouverts.est_ouvert(&j.id))).collect()
        };
        connus.sort_by_key(|(_, j, ouvert)| std::cmp::Reverse((*ouvert, j.vu_le)));
        let compte = match connus.len() {
            0 => "Aucun jeu reconnu".into(),
            1 => "1 jeu reconnu".into(),
            n => format!("{n} jeux reconnus"),
        };
        let ajout = self.etat.clone();
        let entete = div()
            .flex()
            .items_center()
            .mb(px(6.))
            .child(div().flex_1().titre((px(15.), px(22.))).child(compte))
            .child(Bouton::new("ajouter-un-jeu", "Ajouter un jeu").icone_fine("plus").on_click(
                move |_, _, cx| {
                    ajout.update(cx, |etat, cx| etat.ouvrir(Superposition::AjouterJeu, cx));
                },
            ));
        let aucun = connus.is_empty();
        if !menu::est_ouvert(window, cx) {
            self.menu_jeu = None;
        }
        let lignes: Vec<_> =
            connus.into_iter().map(|(rang, j, o)| self.ligne_jeu(rang, j, o, cx)).collect();
        div()
            .mb(e(8.))
            .child(titre_section("Jeux").mb(e(1.)))
            .child(ligne(
                "Montrer à quoi je joue",
                "La détection reste sur ton PC. Seul le nom du jeu est envoyé.",
                interrupteur,
                cx,
            ))
            .child(apercu)
            .child(entete)
            .children(lignes)
            .when(aucun, |d| d.child(explication("Lance un jeu : il apparaîtra ici.", cx)))
            .into_any_element()
    }

    fn ligne_jeu(
        &self,
        rang: usize,
        jeu: JeuVu,
        ouvert: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = couleurs(cx);
        let nom: SharedString = jeu.nom().to_owned().into();
        let (masque, deplie) = (jeu.masque, self.menu_jeu == Some(rang));
        let basculer = {
            let (etat, id) = (self.etat.clone(), jeu.id.clone());
            move |cx: &mut gpui_kit::App| {
                let id = id.clone();
                etat.update(cx, |etat, cx| {
                    etat.regler_jeux(
                        |p| {
                            for j in p.jeux.iter_mut().filter(|j| j.id == id) {
                                j.masque = !masque;
                            }
                        },
                        cx,
                    );
                });
            }
        };
        let (image, dit) = match masque {
            true => ("eye-slash", "Montrer à mes amis"),
            false => ("eye", "Masquer pour mes amis"),
        };
        let oeil = basculer.clone();
        let (renommer, retirer, id) = (self.etat.clone(), self.etat.clone(), jeu.id.clone());
        let entrees = vec![
            Entree::action("Renommer", move |_, cx| {
                renommer.update(cx, |e, cx| e.ouvrir(Superposition::RenommerJeu(rang), cx));
            })
            .icone("pencil-simple"),
            Entree::action(dit, move |_, cx| basculer(cx)).icone(if masque {
                "eye"
            } else {
                "eye-slash"
            }),
            Entree::filet(),
            Entree::action("Retirer de la liste", move |_, cx| {
                retirer.update(cx, |e, cx| e.regler_jeux(|p| jeu::retirer(p, &id), cx));
            })
            .icone("trash")
            .danger(),
        ];
        div()
            .id(("jeu", rang))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(14.))
            .h(e(16.))
            .mx(-e(3.))
            .px(e(3.))
            .rounded(jetons::RAYON_IMAGE)
            .hover(|s| s.bg(c.b3))
            .when(deplie, |d| d.bg(c.b3))
            .child(pastille_jeu(&nom, e(10.), cx).when(masque, |d| d.opacity(0.5)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .when(masque, |d| d.text_color(c.secondaire))
                            .truncate()
                            .child(nom.clone()),
                    )
                    .child(explication(detail(&jeu, ouvert), cx).truncate()),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(6.))
                    .child(
                        BoutonIcone::new(("oeil", rang), image, format!("{dit} : {nom}"))
                            .on_click(move |_, _, cx| oeil(cx)),
                    )
                    .child(
                        div().rounded(jetons::RAYON_LIGNE).when(deplie, |d| d.bg(c.b4)).child(
                            BoutonIcone::new(("plus", rang), "dots-three", format!("Plus : {nom}"))
                                .on_click(cx.listener(move |vue, ev, window, cx| {
                                    vue.menu_jeu = Some(rang);
                                    // Sous la ligne, pour qu'elle reste lisible.
                                    let place = gpui_kit::ClickEvent::position(ev)
                                        + gpui_kit::point(px(-123.), px(45.));
                                    let large = px(232.);
                                    menu::ouvrir_large(place, large, entrees.clone(), window, cx);
                                    cx.notify();
                                })),
                        ),
                    ),
            )
            .into_any_element()
    }
}

/// Le pied d'une fenêtre : « Annuler » et l'action.
fn pied<V: 'static>(
    modale: &Entity<EtatModale>,
    action: &'static str,
    inerte: bool,
    valider: fn(&mut V, &mut Context<V>),
    cx: &Context<V>,
) -> gpui_kit::Div {
    let fermer = modale.clone();
    div()
        .flex()
        .justify_end()
        .gap(e(2.))
        .mt(e(5.))
        .child(
            Bouton::new("annuler", "Annuler")
                .en_fenetre()
                .on_click(move |_, window, cx| fermer.update(cx, |m, cx| m.fermer(window, cx))),
        )
        .child(
            Bouton::new("valider", action)
                .principal()
                .desactive(inerte)
                .on_click(cx.listener(move |vue, _, _, cx| valider(vue, cx))),
        )
}

/// Ferme l'écran posé devant quand la fenêtre a fini de partir.
fn suivre_modale<V: 'static>(
    etat: &Entity<Etat>,
    modale: &Entity<EtatModale>,
    cx: &mut Context<V>,
) -> Subscription {
    let etat = etat.clone();
    cx.observe(modale, move |_, modale, cx| {
        if !modale.read(cx).est_ouverte() {
            etat.update(cx, |etat, cx| etat.fermer(cx));
        }
    })
}

pub struct AjouterJeu {
    etat: Entity<Etat>,
    modale: Entity<EtatModale>,
    programmes: Vec<Candidat>,
    /// Désigné par son fichier : il reste en haut.
    fichier: Option<Candidat>,
    /// Chemin du programme choisi.
    choisi: Option<String>,
    nom: Entity<InputState>,
    _relecture: Option<Task<()>>,
    _abonnements: [Subscription; 2],
}

impl AjouterJeu {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let modale = cx.new(|cx| EtatModale::new(cx));
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        let nom = cx.new(|cx| InputState::new(window, cx).placeholder("Nom du jeu"));
        let _abonnements = [
            suivre_modale(&etat, &modale, cx),
            cx.subscribe(&nom, |vue, _, ev, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    vue.valider(cx);
                }
                cx.notify();
            }),
        ];
        let reel = etat.read(cx).client.is_some();
        let mut vue = Self {
            etat,
            modale,
            programmes: Vec::new(),
            fichier: None,
            choisi: None,
            nom,
            _relecture: reel.then(|| Self::relire(cx)),
            _abonnements,
        };
        if !reel {
            vue.programmes = super::exemple::programmes();
            let premier = vue.programmes[0].clone();
            vue.choisir(&premier, window, cx);
            window.focus(&gpui_kit::Focusable::focus_handle(&vue.nom, cx), cx);
        }
        vue
    }

    fn relire(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |vue, cx| {
            loop {
                let p = cx.update(|cx| preferences(cx));
                let presents = p.jeux.into_iter().filter(|j| !j.retire);
                let ajoutes: Vec<_> = presents.filter_map(|j| j.programme).collect();
                let lecture = async move { jeu::candidats(&ajoutes) };
                let trouves = cx.background_executor().spawn(lecture).await;
                let suite = vue.update(cx, |vue: &mut Self, cx| {
                    if vue.programmes != trouves {
                        vue.programmes = trouves;
                        cx.notify();
                    }
                });
                if suite.is_err() {
                    return;
                }
                cx.background_executor().timer(RELECTURE).await;
            }
        })
    }

    fn choisir(&mut self, candidat: &Candidat, window: &mut Window, cx: &mut Context<Self>) {
        self.choisi = Some(candidat.chemin.clone());
        let nom = candidat.nom.clone();
        self.nom.update(cx, |champ, cx| champ.set_value(nom, window, cx));
        cx.notify();
    }

    fn designer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choix = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choisir".into()),
        });
        cx.spawn_in(window, async move |vue, cx| {
            let Ok(Ok(Some(chemins))) = choix.await else { return };
            let Some(chemin) = chemins.into_iter().next() else { return };
            let lecture = async move { jeu::candidat_du_fichier(&chemin) };
            let trouve = cx.background_executor().spawn(lecture).await;
            let _ = vue.update_in(cx, |vue, window, cx| {
                vue.fichier = Some(trouve.clone());
                vue.choisir(&trouve, window, cx);
            });
        })
        .detach();
    }

    fn nom_choisi(&self, cx: &Context<Self>) -> Option<String> {
        Some(nom_propre(&self.nom.read(cx).value())).filter(|nom| !nom.is_empty())
    }

    fn valider(&mut self, cx: &mut Context<Self>) {
        let (Some(chemin), Some(nom)) = (self.choisi.clone(), self.nom_choisi(cx)) else { return };
        self.etat.update(cx, |etat, cx| {
            etat.regler_jeux(|p| jeu::ajouter(p, chemin, nom), cx);
            etat.fermer(cx);
        });
    }
}

impl Render for AjouterJeu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let halo = c.focus();
        let fichier = self.fichier.iter();
        let suite = self
            .programmes
            .iter()
            .filter(|p| self.fichier.as_ref().is_none_or(|f| f.chemin != p.chemin));
        let montres: Vec<_> = fichier.chain(suite).cloned().collect();
        let vide = montres.is_empty();
        let lignes = montres.into_iter().enumerate().map(|(rang, p)| {
            let choisie = self.choisi.as_ref() == Some(&p.chemin);
            let (fond, filet) =
                if choisie { (c.b3, (c.accent, px(2.))) } else { (c.b2, (c.filet, px(1.))) };
            let rond = div().flex_none().size(e(5.)).rounded_full().map(|d| match choisie {
                true => d.bg(c.sur_accent).border(px(6.)).border_color(c.accent),
                false => d.border(px(1.5)).border_color(c.discret),
            });
            Button::new(("programme", rang))
                .accessibility_label(format!("{}, {}", p.nom, p.detail))
                .selected(choisie)
                .flex()
                .flex_none()
                .justify_start()
                .items_center()
                .gap(px(14.))
                .w_full()
                .min_h(e(16.))
                .px(px(18.))
                .rounded(jetons::RAYON_IMAGE)
                .bg(fond)
                .shadow(filet_interieur(filet.0, filet.1))
                .taille(jetons::TEXTE)
                .cursor_pointer()
                .focus_visible(|s| s.shadow(halo.clone()))
                .child(rond)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div().font_weight(FontWeight::SEMIBOLD).truncate().child(p.nom.clone()),
                        )
                        .child(
                            div()
                                .taille(jetons::TEXTE_SECONDAIRE)
                                .text_color(c.secondaire)
                                .truncate()
                                .child(p.detail.clone()),
                        ),
                )
                .on_click(cx.listener(move |vue, _, window, cx| vue.choisir(&p, window, cx)))
        });
        // Quatre lignes, moins si la fenêtre est basse ; le reste défile.
        let haut = (window.viewport_size().height - px(380.)).clamp(px(136.), px(280.));
        let fermer = self.modale.clone();
        let inerte = self.choisi.is_none() || self.nom_choisi(cx).is_none();
        let contenu = div()
            .flex()
            .flex_col()
            .p(e(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(div().flex_1().titre((px(22.), px(28.))).child("Ajouter un jeu"))
                    .child(div().my(-e(1.)).mx(-e(2.)).child(
                        BoutonIcone::new("fermer", "x", "Fermer").on_click(move |_, window, cx| {
                            fermer.update(cx, |m, cx| m.fermer(window, cx));
                        }),
                    )),
            )
            .child(
                div()
                    .mt(e(1.))
                    .mb(e(4.))
                    .text_color(c.secondaire)
                    .child("Lance-le, puis choisis-le ici."),
            )
            .child(
                div()
                    .id("programmes")
                    .flex()
                    .flex_col()
                    .gap(e(2.))
                    .max_h(haut)
                    .overflow_y_scroll()
                    .children(lignes)
                    .when(vide, |d| {
                        d.child(div().text_color(c.discret).child("Aucun programme ouvert."))
                    }),
            )
            .child(
                div().flex().mt(e(2.)).mb(e(4.)).child(
                    Bouton::new("fichier", "Choisir un fichier")
                        .icone_fine("folder-open")
                        .en_fenetre()
                        .on_click(cx.listener(|vue, _, window, cx| vue.designer(window, cx))),
                ),
            )
            .child(
                div().font_weight(FontWeight::SEMIBOLD).mb(px(6.)).child("Nom montré à tes amis"),
            )
            .child(Champ::new(&self.nom))
            .child(pied(&self.modale, "Ajouter", inerte, Self::valider, cx));
        modale(&self.modale, "Ajouter un jeu", px(560.), contenu, cx)
    }
}

pub struct RenommerJeu {
    etat: Entity<Etat>,
    /// Sa place dans [`crate::preferences::Preferences::jeux`].
    id: String,
    modale: Entity<EtatModale>,
    nom: Entity<InputState>,
    _abonnements: [Subscription; 2],
}

impl RenommerJeu {
    pub fn new(
        etat: Entity<Etat>,
        rang: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let modale = cx.new(|cx| EtatModale::new(cx));
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        let jeu = preferences(cx).jeux.get(rang).cloned();
        let (id, actuel, origine) =
            jeu.map(|j| (j.id.clone(), j.nom().to_owned(), j.nom)).unwrap_or_default();
        // Vide : il reprend son vrai nom.
        let nom =
            cx.new(|cx| InputState::new(window, cx).placeholder(origine).default_value(actuel));
        window.focus(&gpui_kit::Focusable::focus_handle(&nom, cx), cx);
        let _abonnements = [
            suivre_modale(&etat, &modale, cx),
            cx.subscribe(&nom, |vue, _, ev, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    vue.valider(cx);
                }
            }),
        ];
        Self { etat, id, modale, nom, _abonnements }
    }

    fn valider(&mut self, cx: &mut Context<Self>) {
        let nom = nom_propre(&self.nom.read(cx).value());
        let id = self.id.clone();
        self.etat.update(cx, |etat, cx| {
            etat.regler_jeux(
                |p| {
                    for j in p.jeux.iter_mut().filter(|j| j.id == id) {
                        j.surnom = Some(nom.clone()).filter(|nom| !nom.is_empty() && *nom != j.nom);
                    }
                },
                cx,
            );
            etat.fermer(cx);
        });
    }
}

impl Render for RenommerJeu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let contenu = div()
            .flex()
            .flex_col()
            .p(e(6.))
            .child(div().titre(jetons::TITRE_20).mb(e(4.)).child("Renommer le jeu"))
            .child(
                div().font_weight(FontWeight::SEMIBOLD).mb(px(6.)).child("Nom montré à tes amis"),
            )
            .child(Champ::new(&self.nom))
            .child(pied(&self.modale, "Renommer", false, Self::valider, cx));
        modale(&self.modale, "Renommer le jeu", px(440.), contenu, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_de_la_liste() {
        let [turbo, .., mots] = &super::super::exemple::jeux()[..] else { panic!() };
        assert_eq!(detail(turbo, true), "Steam, en ce moment");
        assert_eq!(detail(turbo, false), "Steam, aujourd'hui");
        assert_eq!(detail(mots, true), "Steam, masqué pour tes amis");
        let connu = JeuVu { origine: Origine::Connu, ..turbo.clone() };
        assert_eq!(detail(&connu, true), "En ce moment");
    }
}
