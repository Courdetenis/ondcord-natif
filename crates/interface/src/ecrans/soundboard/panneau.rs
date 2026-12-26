//! Le panneau sous le salon vocal : pads, volume, menu d'un son.

use std::time::Duration;

use gpui_kit::{
    AnyElement, App, Context, Entity, FocusHandle, FontWeight, KeyDownEvent, KeystrokeEvent,
    MouseButton, MouseDownEvent, Pixels, Point, SharedString, Subscription, Task, Window, anchored,
    base::{
        Button,
        input::{InputEvent, InputState},
        slider::{SliderEvent, SliderState},
    },
    canvas, deferred, div, point,
    prelude::*,
    px,
};
use protocole::limites::{SON_INTERVALLE_MS, SONS_PAR_SERVEUR};

use super::{Banque, COULEURS, Chargement, ICONES, Son, ajout, banque, exemple};
use crate::{
    composants::*,
    etat::{Etat, Superposition},
    exemple::KIWI,
    jetons::{self, e},
    theme::{contour, couleurs, filet_interieur},
};

/// Temps pendant lequel un pad reste allumé.
const ALLUME: Duration = Duration::from_millis(1500);
/// Largeur minimale d'un pad : 8 colonnes à 1440 points.
const PAD_MIN: f32 = 120.;

pub struct Soundboard {
    etat: Entity<Etat>,
    banque: Entity<Banque>,
    volume: Entity<SliderState>,
    /// Qui joue quoi.
    joue: Option<(SharedString, u32)>,
    fin: Option<Task<()>>,
    dernier: Option<std::time::Instant>,
    trop_vite: bool,
    focus_menu: FocusHandle,
    /// Élément à qui rendre le focus en fermant le menu.
    avant_menu: Option<FocusHandle>,
    largeur: Pixels,
    modifie: Option<Modification>,
    modale: Entity<EtatModale>,
    _abonnements: Vec<Subscription>,
}

/// Fenêtre ouverte depuis le menu d'un son.
struct Modification {
    id: u32,
    supprimer: bool,
    nom: Entity<InputState>,
    icone: &'static str,
    couleur: crate::theme::CouleurPad,
    _abonnement: Subscription,
}

/// Rang du pad visé par une touche, chiffres du haut d'un clavier AZERTY compris.
fn rang(touche: &str) -> Option<usize> {
    let azerty = ["&", "é", "\"", "'", "(", "-", "è", "_", "ç"];
    match touche.parse::<usize>() {
        Ok(n @ 1..=9) => Some(n - 1),
        _ => azerty.iter().position(|t| *t == touche),
    }
}

fn colonnes(largeur: Pixels) -> u16 {
    ((f32::from(largeur) + 8.) / (PAD_MIN + 8.)).floor().max(1.) as u16
}

impl Soundboard {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let banque = banque(etat.entity_id(), cx);
        let depart = banque.read(cx).volume;
        let volume = cx.new(|_| SliderState::new().max(100.).default_value(depart));
        let modale = cx.new(|cx| EtatModale::new(cx));
        let touches = cx.observe_keystrokes(|v, ev: &KeystrokeEvent, _, cx| {
            let k = &ev.keystroke;
            if k.modifiers.alt
                && !k.modifiers.control
                && let Some(n) = rang(&k.key)
                && let Some(id) = v.banque.read(cx).sons.get(n).map(|s| s.id)
            {
                v.jouer(id, cx);
            }
        });
        let _abonnements = vec![
            touches,
            cx.observe(&banque, |_, _, cx| cx.notify()),
            cx.observe(&etat, |_, _, cx| cx.notify()),
            cx.subscribe(&volume, |v, _, ev: &SliderEvent, cx| {
                let (SliderEvent::Change(valeur) | SliderEvent::Release(valeur)) = ev;
                let valeur = valeur.end();
                v.banque.update(cx, |b, cx| {
                    b.volume = valeur;
                    cx.notify();
                });
            }),
            cx.observe_in(&modale, window, |v, modale, _, cx| {
                if !modale.read(cx).est_ouverte() {
                    v.modifie = None;
                }
                cx.notify();
            }),
        ];
        let mut vue = Self {
            etat,
            banque,
            volume,
            joue: None,
            fin: None,
            dernier: None,
            trop_vite: false,
            focus_menu: cx.focus_handle(),
            avant_menu: None,
            // La largeur réelle est mesurée au premier dessin.
            largeur: px(1072.),
            modifie: None,
            modale,
            _abonnements,
        };
        // La maquette montre Kiwi en train de jouer Klaxon.
        let klaxon = vue.banque.read(cx).sons.iter().find(|s| s.nom == "Klaxon").map(|s| s.id);
        if let Some(id) = klaxon {
            let nom = vue.etat.read(cx).nom(KIWI);
            vue.allumer(nom, id, cx);
        }
        vue
    }

    fn allumer(&mut self, qui: SharedString, id: u32, cx: &mut Context<Self>) {
        self.joue = Some((qui, id));
        // Remplacer la tâche annule la précédente.
        self.fin = Some(cx.spawn(async move |vue, cx| {
            cx.background_executor().timer(ALLUME).await;
            let _ = vue.update(cx, |v, cx| {
                v.joue = None;
                v.trop_vite = false;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn jouer(&mut self, id: u32, cx: &mut Context<Self>) {
        let maintenant = cx.background_executor().now();
        let intervalle = Duration::from_millis(SON_INTERVALLE_MS);
        if self.dernier.is_some_and(|d| maintenant.duration_since(d) < intervalle) {
            self.trop_vite = true;
            cx.notify();
            return;
        }
        self.dernier = Some(maintenant);
        self.trop_vite = false;
        let etat = self.etat.read(cx);
        let moi = etat.nom(etat.moi);
        self.allumer(moi, id, cx);
    }

    fn ouvrir_menu(
        &mut self,
        id: u32,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.avant_menu = window.focused(cx);
        window.focus(&self.focus_menu, cx);
        self.banque.update(cx, |b, cx| {
            b.menu = Some((id, position.x.into(), position.y.into()));
            cx.notify();
        });
    }

    fn fermer_menu(&mut self, cx: &mut Context<Self>) {
        self.banque.update(cx, |b, cx| {
            b.menu = None;
            cx.notify();
        });
    }

    fn modifier(&mut self, id: u32, supprimer: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.fermer_menu(cx);
        let Some(son) = self.banque.read(cx).son(id).cloned() else { return };
        let nom = cx.new(|cx| InputState::new(window, cx).placeholder("Nom du son"));
        nom.update(cx, |n, cx| n.set_value(son.nom.clone(), window, cx));
        let _abonnement = cx.subscribe_in(&nom, window, |v, _, ev, window, cx| match ev {
            InputEvent::PressEnter { .. } => v.enregistrer(window, cx),
            _ => cx.notify(),
        });
        self.modale.update(cx, |m, cx| m.ouvrir(window, cx));
        if !supprimer {
            nom.update(cx, |n, cx| n.focus(window, cx));
        }
        self.modifie = Some(Modification {
            id,
            supprimer,
            nom,
            icone: son.icone,
            couleur: son.couleur,
            _abonnement,
        });
        cx.notify();
    }

    fn enregistrer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = &self.modifie else { return };
        let nom = m.nom.read(cx).value().trim().to_string();
        let (id, supprimer, icone, couleur) = (m.id, m.supprimer, m.icone, m.couleur);
        if !supprimer && !ajout::nom_valide(&nom) {
            return;
        }
        self.banque.update(cx, |b, cx| {
            if supprimer {
                b.sons.retain(|s| s.id != id);
            } else if let Some(son) = b.sons.iter_mut().find(|s| s.id == id) {
                (son.nom, son.icone, son.couleur) = (nom, icone, couleur);
            }
            cx.notify();
        });
        self.modale.update(cx, |m, cx| m.fermer(window, cx));
    }

    fn entete(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let banque = self.banque.read(cx);
        let petit = || div().taille(jetons::TEXTE_SECONDAIRE).flex_none();
        div()
            .flex()
            .flex_wrap()
            .flex_none()
            .items_center()
            .gap_x(e(3.))
            .min_h(e(14.))
            .child(div().flex_none().titre(jetons::TITRE_18).child("Soundboard"))
            .child(
                petit()
                    .text_color(c.discret)
                    .child(format!("{} sur {SONS_PAR_SERVEUR}", banque.sons.len())),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(e(3.))
                    .child(icone("speaker-high", c.secondaire))
                    .child(petit().text_color(c.secondaire).child("Pour toi seul"))
                    .child(
                        div().w(e(40.)).child(Curseur::new(&self.volume, "Volume pour toi seul")),
                    )
                    .child(
                        div()
                            .w(e(11.))
                            .flex()
                            .justify_end()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("{} %", banque.volume.round())),
                    ),
            )
    }

    fn pad(&self, son: &Son, max: usize, cx: &mut Context<Self>) -> AnyElement {
        let id = son.id;
        // `Pad` ne coupe pas un nom trop long.
        let court: SharedString = if son.nom.chars().count() > max {
            format!("{}…", son.nom.chars().take(max - 1).collect::<String>()).into()
        } else {
            son.nom.clone().into()
        };
        let complet: SharedString = son.nom.clone().into();
        let coupe = court != complet;
        let vue = cx.entity();
        div()
            .id(("son", id as usize))
            .flex()
            .flex_col()
            .min_w_0()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, ev: &MouseDownEvent, window, cx| {
                    v.ouvrir_menu(id, ev.position, window, cx);
                }),
            )
            // Au clavier : la touche Menu ou Maj+F10 sur le pad qui a le focus.
            .on_key_down(cx.listener(move |v, ev: &KeyDownEvent, window, cx| {
                let k = &ev.keystroke;
                if k.key == "menu" || (k.key == "f10" && k.modifiers.shift) {
                    let centre = window.viewport_size();
                    v.ouvrir_menu(id, point(centre.width / 2., centre.height / 2.), window, cx);
                }
            }))
            .when(coupe, |d| d.tooltip(infobulle(complet)))
            .child(
                Pad::new(("pad", id as usize), court, son.icone, son.couleur)
                    .joue(self.joue.as_ref().is_some_and(|(_, j)| *j == id))
                    .on_click(move |_, _, cx| vue.update(cx, |v, cx| v.jouer(id, cx))),
            )
            .into_any_element()
    }

    fn grille(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let (chargement, sons, pleine) = {
            let b = self.banque.read(cx);
            (b.chargement, b.sons.clone(), b.pleine())
        };
        let n = colonnes(self.largeur);
        let grille = || div().grid().grid_cols(n).gap(e(2.));
        match chargement {
            Chargement::EnCours => {
                return grille()
                    .children((0..n * 3).map(|_| {
                        div().h(e(13.)).rounded(jetons::RAYON_LIGNE).bg(c.b3.opacity(0.5))
                    }))
                    .into_any_element();
            }
            Chargement::Echec => {
                let banque = self.banque.clone();
                return message(
                    "warning-circle",
                    "Les sons n'ont pas pu être chargés. Vérifie ta connexion.",
                    cx,
                )
                .child(Bouton::new("reessayer", "Réessayer").on_click(move |_, _, cx| {
                    banque.update(cx, |b, cx| {
                        b.chargement = Chargement::Pret;
                        cx.notify();
                    });
                }))
                .into_any_element();
            }
            Chargement::Pret => {}
        }
        let etat = self.etat.clone();
        let ajouter = move |cx: &mut App| {
            etat.update(cx, |e, cx| e.ouvrir(Superposition::AjoutSon, cx));
        };
        if sons.is_empty() {
            return message("music-notes", "Aucun son pour l'instant. Ajoute le premier.", cx)
                .child(
                    Bouton::new("premier-son", "Ajouter un son")
                        .principal()
                        .on_click(move |_, _, cx| ajouter(cx)),
                )
                .into_any_element();
        }
        // Place pour le texte : largeur du pad moins l'icône et les marges.
        let pad = (f32::from(self.largeur) + 8.) / f32::from(n) - 8.;
        let max = (((pad - 43.) / 7.) as usize).max(4);
        let halo = c.focus();
        grille()
            .children(sons.iter().map(|son| self.pad(son, max, cx)))
            .child(
                Button::new("ajouter-son")
                    .accessibility_label("Ajouter un son")
                    .disabled(pleine)
                    .justify_start()
                    .gap(e(2.5))
                    .h(e(13.))
                    .px(e(3.))
                    .rounded(jetons::RAYON_LIGNE)
                    .text_color(if pleine { c.discret } else { c.secondaire })
                    .font_weight(FontWeight::MEDIUM)
                    .focus_visible(|s| s.shadow(halo))
                    .when(!pleine, |b| {
                        b.cursor_pointer()
                            .hover(|s| s.bg(c.b3))
                            .on_click(move |_, _, cx| ajouter(cx))
                    })
                    .when(!pleine, |b| b.child(icone("plus", c.secondaire).size(px(21.))))
                    .child(if pleine { "Pleine" } else { "Ajouter" }),
            )
            .into_any_element()
    }

    fn pied(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let joue = self.joue.as_ref().and_then(|(qui, id)| {
            let banque = self.banque.read(cx);
            if banque.chargement != Chargement::Pret {
                return None;
            }
            let son = banque.son(*id)?.nom.clone();
            Some((qui.clone(), son))
        });
        let avatar = joue.as_ref().map(|(qui, _)| {
            self.etat.update(cx, |etat, _| {
                let id = etat.utilisateurs.iter().find(|u| u.pseudo == qui.as_ref()).map(|u| u.id);
                id.and_then(|id| etat.avatar(id, e(6.), false, window))
            })
        });
        let touche = |t: &'static str| {
            div()
                .px(px(5.))
                .rounded(e(1.))
                .bg(c.b2)
                .shadow(filet_interieur(c.filet, px(1.)))
                .text_size(px(12.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c.discret)
                .child(t)
        };
        let ligne = || div().flex().flex_none().items_center().gap(e(2.5));
        let gauche = if self.trop_vite {
            ligne()
                .child(icone("warning", c.voix).size(e(4.)))
                .child("Un son par seconde au plus. Attends un instant.")
        } else if let Some((qui, son)) = joue {
            let barres = exemple::COURBE_JOUE
                .map(|n| Barre { niveau: f32::from(n) / 100., couleur: c.accent });
            ligne()
                .child(Avatar::new(e(6.), avatar.flatten()))
                .child(format!("{qui} joue {son}"))
                .child(CourbeAudio::new(barres.to_vec(), e(3.5)))
        } else {
            ligne()
        };
        div()
            .flex()
            .flex_wrap()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(e(2.5))
            .mt(e(4.))
            .min_h(e(6.))
            .taille(jetons::TEXTE_SECONDAIRE)
            .text_color(c.secondaire)
            .child(gauche)
            .child(
                ligne()
                    .child(touche("Alt"))
                    .child(touche("1"))
                    .child("à")
                    .child(touche("9"))
                    .child("pour jouer les neuf premiers"),
            )
    }

    fn menu(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let c = couleurs(cx);
        let (id, x, y) = self.banque.read(cx).menu?;
        let halo = c.focus();
        let ligne = |cle: &'static str, texte: &'static str, dessin, couleur, supprimer| {
            let vue = cx.entity();
            Button::new(cle)
                .justify_start()
                .gap(e(2.5))
                .h(jetons::CONTROLE)
                .px(e(3.))
                .rounded(jetons::RAYON_LIGNE)
                .text_color(couleur)
                .cursor_pointer()
                .hover(|s| s.bg(c.b4))
                .focus_visible(|s| s.shadow(halo.clone()))
                .child(icone(dessin, couleur))
                .child(texte)
                .on_click(move |_, window, cx| {
                    vue.update(cx, |v, cx| v.modifier(id, supprimer, window, cx));
                })
        };
        let menu = div()
            .id("menu-son")
            .occlude()
            .track_focus(&self.focus_menu)
            .flex()
            .flex_col()
            .w(e(60.))
            .p(e(1.))
            .rounded(jetons::RAYON_CONTROLE)
            .bg(c.b3)
            .shadow(vec![contour(c.filet, px(1.))])
            .on_mouse_down_out(cx.listener(|v, _, _, cx| v.fermer_menu(cx)))
            .on_key_down(cx.listener(|v, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
                    if let Some(avant) = v.avant_menu.take() {
                        window.focus(&avant, cx);
                    }
                    v.fermer_menu(cx);
                }
            }))
            .child(ligne("renommer", "Renommer", "pencil-simple", c.texte, false))
            .child(ligne("apparence", "Icône et couleur", "palette", c.texte, false))
            .child(ligne("supprimer", "Supprimer", "trash", c.danger, true));
        Some(deferred(
            anchored()
                .position(point(px(x), px(y)))
                .snap_to_window_with_margin(e(2.))
                .child(racine(cx).child(menu)),
        ))
    }

    fn fenetre(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let c = couleurs(cx);
        let m = self.modifie.as_ref()?;
        let (supprimer, nom, icone_choisie, couleur) =
            (m.supprimer, m.nom.clone(), m.icone, m.couleur);
        let actuel = self.banque.read(cx).son(m.id).map(|s| s.nom.clone()).unwrap_or_default();
        let titre: SharedString = if supprimer {
            format!("Supprimer « {actuel} » ?").into()
        } else {
            "Modifier le son".into()
        };
        let valide = supprimer || ajout::nom_valide(nom.read(cx).value().trim());
        let vue = cx.entity();
        let modale_etat = self.modale.clone();
        let mut contenu = div()
            .flex()
            .flex_col()
            .gap(e(4.))
            .p(e(6.))
            .child(div().titre(jetons::TITRE_20).child(titre.clone()));
        contenu = if supprimer {
            contenu.child(
                div()
                    .text_color(c.secondaire)
                    .child("Il disparaît pour tout le monde sur ce serveur."),
            )
        } else {
            let v = vue.clone();
            let w = vue.clone();
            contenu.child(Champ::new(&nom)).child(ajout::choix_apparence(
                icone_choisie,
                couleur,
                move |i, cx| {
                    v.update(cx, |v, cx| {
                        if let Some(m) = &mut v.modifie {
                            m.icone = ICONES[i].0;
                        }
                        cx.notify();
                    });
                },
                move |i, cx| {
                    w.update(cx, |v, cx| {
                        if let Some(m) = &mut v.modifie {
                            m.couleur = COULEURS[i].0;
                        }
                        cx.notify();
                    });
                },
                cx,
            ))
        };
        let ok = Bouton::new("valider", if supprimer { "Supprimer" } else { "Enregistrer" })
            .grand()
            .desactive(!valide)
            .on_click(move |_, window, cx| vue.update(cx, |v, cx| v.enregistrer(window, cx)));
        let ok = if supprimer { ok.danger() } else { ok.principal() };
        let contenu = contenu.child(
            div()
                .flex()
                .justify_end()
                .gap(e(2.))
                .mt(e(2.))
                .child(Bouton::new("annuler-modification", "Annuler").grand().on_click({
                    let etat = modale_etat.clone();
                    move |_, window, cx| etat.update(cx, |m, cx| m.fermer(window, cx))
                }))
                .child(ok),
        );
        Some(modale(&modale_etat, titre, px(480.), contenu, cx).into_any_element())
    }
}

/// État vide ou erreur, à la place de la grille.
fn message(dessin: &'static str, texte: &'static str, cx: &App) -> gpui_kit::Div {
    let c = couleurs(cx);
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(e(3.))
        .min_h(e(43.))
        .child(icone(dessin, c.discret).size(e(7.)))
        .child(div().text_color(c.secondaire).child(texte))
}

impl Render for Soundboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let vue = cx.entity();
        // Mesure la largeur disponible pour choisir le nombre de colonnes.
        let mesure = canvas(
            move |boite, window, cx| {
                if (vue.read(cx).largeur - boite.size.width).abs() > px(0.5) {
                    let vue = vue.clone();
                    window.defer(cx, move |_, cx| {
                        vue.update(cx, |v, cx| {
                            v.largeur = boite.size.width;
                            cx.notify();
                        });
                    });
                }
            },
            |_, _, _, _| (),
        )
        .w_full()
        .h(px(0.));
        racine(cx)
            .id("soundboard")
            .size_full()
            .overflow_y_scroll()
            .bg(c.b2)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .px(e(6.))
                    .pb(e(5.))
                    .child(self.entete(cx))
                    .child(mesure)
                    .child(self.grille(cx))
                    .child(self.pied(window, cx)),
            )
            .children(self.menu(cx))
            .children(self.fenetre(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colonnes_et_raccourcis() {
        assert_eq!(colonnes(px(1072.)), 8);
        assert_eq!(colonnes(px(592.)), 4);
        assert_eq!(colonnes(px(10.)), 1);
        assert_eq!(rang("1"), Some(0));
        assert_eq!(rang("ç"), Some(8));
        assert_eq!(rang("0"), None);
    }
}
