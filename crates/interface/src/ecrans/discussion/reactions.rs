//! Pastilles de réaction, barre au survol et menu d'un message.

use gpui_kit::{
    AnyElement, App, ClipboardItem, Context, FontWeight, IntoElement, Keystroke, MouseButton,
    MouseDownEvent, Pixels, Point, Render, SharedString, Window,
    base::{Button, Toggle},
    div, img,
    prelude::*,
    px,
};
use protocole::{IdMessage, IdUtilisateur, Role};

use super::{Discussion, Fenetre, emojis, fil, selecteur};
use crate::{
    composants::{menu, menu::Entree, mouvement, *},
    etat::Superposition,
    jetons::{self, e},
    theme::{contour, couleurs, filet_interieur},
};

/// « Zélie, Baptou et toi ».
fn enumerer(mut noms: Vec<SharedString>, mienne: bool) -> String {
    if mienne {
        noms.push("toi".into());
    }
    match noms.as_slice() {
        [] => String::new(),
        [un] => un.to_string(),
        [debut @ .., fin] => {
            let debut: Vec<_> = debut.iter().map(SharedString::as_ref).collect();
            format!("{} et {fin}", debut.join(", "))
        }
    }
}

/// Au survol d'une réaction : l'émoji en grand, puis qui l'a mis (maquette 46).
struct Bulle {
    symbole: SharedString,
    dits: String,
    liste: bool,
}

impl Render for Bulle {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        racine(cx)
            .flex()
            .items_center()
            .gap(e(3.))
            .px(e(3.))
            .py(e(2.5))
            .rounded(jetons::RAYON_IMAGE)
            .bg(c.texte)
            .text_color(c.b0)
            .taille(jetons::TEXTE_SECONDAIRE)
            .children(emojis::image(&self.symbole).map(|image| img(image).size(e(8.))))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .max_w(e(90.))
                    .child(div().font_weight(FontWeight::BOLD).child(self.dits.clone()))
                    .children(self.liste.then_some("Clic droit pour voir la liste")),
            )
    }
}

impl Discussion {
    /// Une réaction : clic pour ajouter ou retirer, survol pour les noms, clic droit pour la liste.
    pub(super) fn pastille(
        &self,
        id: i64,
        rang: usize,
        (symbole, nombre, mienne): (SharedString, u32, bool),
        qui: Vec<IdUtilisateur>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = couleurs(cx);
        let etat = self.etat.read(cx);
        let noms: Vec<SharedString> = qui.iter().map(|q| etat.nom(*q)).collect();
        let dits = enumerer(noms, mienne);
        let liste = !dits.is_empty();
        let bulle = if liste { dits.clone() } else { format!("{nombre} fois") };
        let survol = symbole.clone();
        let lu = format!("{symbole}, {nombre}, {dits}");
        let halo = c.focus();
        let cle = format!("compte-{id}-{symbole}").into();
        let fois = mouvement::changements(cle, nombre, window, cx);
        let (vue, choisi) = (cx.entity(), symbole.clone());
        let dessin = match emojis::image(&symbole) {
            Some(image) => img(image).size(e(4.5)).into_any_element(),
            // Un nom d'icône d'une ancienne version, ou un émoji sans image fournie.
            None if symbole.is_ascii() => {
                icone_pleine(&symbole, c.accent).size(e(4.)).into_any_element()
            }
            None => div().child(symbole.clone()).into_any_element(),
        };
        let toggle = Toggle::new(("reaction", rang))
            .pressed(mienne)
            .accessibility_label(lu)
            .flex()
            .flex_none()
            .items_center()
            .gap(e(1.5))
            .h(e(7.))
            .px(e(2.5))
            .rounded(jetons::RAYON_LIGNE)
            .bg(if mienne { c.b4 } else { c.b3 })
            .taille(jetons::TEXTE_PASTILLE)
            .font_weight(FontWeight::MEDIUM)
            .cursor_pointer()
            .when(mienne, |t| t.shadow(filet_interieur(c.accent, px(1.5))))
            .focus_visible(|s| s.shadow(halo))
            .child(mouvement::saut(dessin, fois, e(1.5)))
            .child(mouvement::roule(nombre.to_string(), fois, e(2.)))
            .on_change(move |_, _, _, cx| {
                vue.update(cx, |vue, cx| vue.reagir_a(id, &choisi, cx));
            });
        div()
            .id(("pastille", rang))
            .flex_none()
            .tooltip(move |_, cx| {
                let (symbole, dits) = (survol.clone(), bulle.clone());
                cx.new(|_| Bulle { symbole, dits, liste }).into()
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |vue, ev: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    vue.qui_a_reagi(ev.position, &symbole, &qui, mienne, window, cx);
                }),
            )
            .child(toggle)
            .into_any_element()
    }

    /// La liste complète. Choisir un nom ouvre son profil.
    fn qui_a_reagi(
        &mut self,
        position: Point<Pixels>,
        symbole: &str,
        qui: &[IdUtilisateur],
        mienne: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let etat = self.etat.read(cx);
        let moi = mienne.then_some(etat.moi);
        let nom_symbole = emojis::EMOJIS
            .iter()
            .find(|e| emojis::image(symbole) == Some(e.image))
            .map_or(symbole, |e| e.nom);
        let mut entrees = vec![Entree::titre(format!("Ont réagi avec :{nom_symbole}:"))];
        entrees.extend(qui.iter().copied().chain(moi).map(|q| {
            let commun = self.etat.clone();
            Entree::action(etat.nom(q), move |_, cx| {
                commun.update(cx, |e, cx| e.ouvrir(Superposition::Profil(q), cx));
            })
            .icone("user")
        }));
        menu::ouvrir(position, entrees, window, cx);
    }

    /// Le bouton « + » après les pastilles.
    pub(super) fn ajouter_reaction(&self, id: i64, cx: &mut Context<Self>) -> AnyElement {
        let vue = cx.entity();
        BoutonIcone::new(("plus-reaction", id as usize), "smiley", "Ajouter une réaction")
            .on_click(move |_, window, cx| {
                vue.update(cx, |vue, cx| vue.viser(id, window, cx));
            })
            .into_any_element()
    }

    /// Ouvre le sélecteur pour réagir à ce message.
    pub(super) fn viser(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.reagir = Some(id);
        self.ouvrir_onglet(super::Panneau::Emoji, window, cx);
    }

    pub(super) fn peut_supprimer(&self, mien: bool, cx: &App) -> bool {
        let etat = self.etat.read(cx);
        let serveur = etat.salon(self.salon).map(|s| s.serveur);
        mien || (!self.privee
            && serveur.is_some_and(|s| etat.role(s, etat.moi) >= Some(Role::Administrateur)))
    }

    /// Maj saute la confirmation.
    pub(super) fn demander_suppression(
        &mut self,
        id: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.modifiers().shift {
            self.supprimer(id, cx);
        } else {
            self.ouvrir_fenetre(Fenetre::Supprimer(id), window, cx);
        }
    }

    pub(super) fn copier(&mut self, id: i64, cx: &mut Context<Self>) {
        let salon = self.salon;
        let texte = self.depot.update(cx, |d, _| d.message(salon, id).map(|m| m.texte.clone()));
        if let Some(texte) = texte.filter(|t| !t.is_empty()) {
            let texte = self.avec_pseudos(&texte, cx);
            cx.write_to_clipboard(ClipboardItem::new_string(texte));
        }
    }

    /// Le menu du clic droit et des trois points. Une action interdite n'y est pas.
    pub(super) fn menu_du_message(&mut self, id: i64, cx: &mut Context<Self>) -> Vec<Entree> {
        let salon = self.salon;
        let Some(message) = self.depot.update(cx, |d, _| d.message(salon, id).cloned()) else {
            return Vec::new();
        };
        let mien = message.auteur == self.etat.read(cx).moi;
        // Jamais parti : rien à faire avec, sinon le relire ou le jeter.
        let parti = id > 0;
        let vue = cx.entity();
        let action = |texte: &'static str,
                      f: fn(&mut Self, i64, &mut Window, &mut Context<Self>)| {
            let vue = vue.clone();
            Entree::action(texte, move |window, cx| {
                vue.update(cx, |vue, cx| f(vue, id, window, cx));
            })
        };
        let mut entrees = Vec::new();
        if parti {
            let rapides = vue.clone();
            entrees.push(Entree::libre(move |_, cx| rangee_rapide(&rapides, id, cx)));
            entrees.push(action("Ajouter une réaction", Self::viser).icone("smiley"));
            entrees.push(Entree::filet());
            entrees.push(
                action("Répondre", Self::repondre).icone("arrow-bend-up-left").raccourci("R"),
            );
            if mien {
                entrees
                    .push(action("Modifier", Self::modifier).icone("pencil-simple").raccourci("E"));
            }
            if self.tient_les_epingles(cx) {
                let nom = if message.epingle { "Désépingler" } else { "Épingler" };
                entrees.push(
                    action(nom, |vue, id, _, cx| vue.epingler(id, cx))
                        .icone("push-pin")
                        .raccourci("P"),
                );
            }
            entrees.push(Entree::filet());
        }
        if !message.texte.is_empty() {
            entrees.push(
                action("Copier le texte", |vue, id, _, cx| vue.copier(id, cx))
                    .icone("copy")
                    .raccourci(if cfg!(target_os = "macos") { "Cmd C" } else { "Ctrl C" }),
            );
        }
        if let Some(piece) = message.pieces.iter().find(|p| p.genre != fil::Genre::Autocollant) {
            let (vue, piece) = (vue.clone(), piece.clone());
            let nom = match piece.genre {
                fil::Genre::Image => "Enregistrer l'image",
                _ => "Enregistrer le fichier",
            };
            entrees.push(
                Entree::action(nom, move |window, cx| {
                    vue.update(cx, |vue, cx| vue.telecharger(id, 0, piece.clone(), window, cx));
                })
                .icone("download-simple"),
            );
        }
        if self.peut_supprimer(mien, cx) {
            entrees.push(Entree::filet());
            entrees.push(
                action("Supprimer", Self::demander_suppression)
                    .icone("trash")
                    .raccourci("Suppr")
                    .danger(),
            );
        }
        entrees
    }

    /// La petite barre au survol ou au focus clavier d'un message (maquette 22).
    pub(super) fn actions(&self, id: i64, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let rapides = selecteur::recents(3, cx).into_iter().enumerate().map(|(i, emoji)| {
            let vue = cx.entity();
            bouton_emoji(("rapide", i), emoji, e(8.5), cx)
                .on_click(move |_, _, cx| vue.update(cx, |vue, cx| vue.reagir_a(id, emoji.car, cx)))
        });
        let rapides: Vec<_> = rapides.collect();
        let bouton = |cle: &'static str,
                      icone: &'static str,
                      nom: &'static str,
                      f: fn(&mut Self, i64, &mut Window, &mut Context<Self>)| {
            let vue = cx.entity();
            BoutonIcone::new(cle, icone, nom).on_click(move |_, window, cx| {
                vue.update(cx, |vue, cx| f(vue, id, window, cx));
            })
        };
        let vue = cx.entity();
        div()
            .id(("actions", id as usize))
            .absolute()
            .top(-e(4.))
            .right(e(5.))
            .flex()
            .items_center()
            .gap(px(1.))
            .p(e(0.75))
            .rounded(jetons::RAYON_CONTROLE)
            .bg(c.b1)
            .shadow(vec![contour(c.filet, px(1.))])
            .children(rapides)
            .child(div().w(px(1.)).h(e(5.)).mx(e(1.)).bg(c.filet))
            .child(bouton("reagir", "smiley", "Réagir", Self::viser))
            .child(bouton("repondre", "arrow-bend-up-left", "Répondre", Self::repondre))
            .child(BoutonIcone::new("autres", "dots-three", "Autres actions").on_click(
                move |ev, window, cx| {
                    let entrees = vue.update(cx, |vue, cx| vue.menu_du_message(id, cx));
                    // Sous la barre, aligné sur son bord droit (maquette 22).
                    let position = ev.position() + gpui_kit::point(-e(57.), e(12.));
                    menu::ouvrir(position, entrees, window, cx);
                },
            ))
            .into_any_element()
    }

    /// Les raccourcis d'un message qui a le focus, ceux que montre son menu.
    pub(super) fn touche_message(
        &mut self,
        id: i64,
        touche: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let salon = self.salon;
        let moi = self.etat.read(cx).moi;
        let mien = self
            .depot
            .update(cx, |d, _| d.message(salon, id).map(|m| m.auteur == moi))
            .unwrap_or(false);
        let parti = id > 0;
        let m = touche.modifiers;
        match touche.key.as_str() {
            "c" if m.secondary(cx) => self.copier(id, cx),
            _ if m.control || m.alt || m.platform => return false,
            "r" if parti => self.repondre(id, window, cx),
            "e" if parti && mien => self.modifier(id, window, cx),
            "p" if parti && self.tient_les_epingles(cx) => self.epingler(id, cx),
            "delete" if self.peut_supprimer(mien, cx) => self.demander_suppression(id, window, cx),
            "menu" => self.ouvrir_menu(id, window.mouse_position(), window, cx),
            "f10" if m.shift => self.ouvrir_menu(id, window.mouse_position(), window, cx),
            _ => return false,
        }
        true
    }

    pub(super) fn ouvrir_menu(
        &mut self,
        id: i64,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entrees = self.menu_du_message(id, cx);
        menu::ouvrir(position, entrees, window, cx);
    }

    pub(super) fn reagir_a(&mut self, id: i64, symbole: &str, cx: &mut Context<Self>) {
        let salon = self.salon;
        if let Some(client) = self.etat.read(cx).client.clone() {
            let mienne = self.depot.update(cx, |d, _| {
                let message = d.message(salon, id);
                message.is_some_and(|m| m.reactions.iter().any(|r| r.0 == symbole && r.2))
            });
            self.demander(client.reagir(IdMessage(id), symbole, !mienne), cx);
            return cx.notify();
        }
        self.depot.update(cx, |d, cx| {
            if let Some(m) = d.message(salon, id) {
                m.reagir(symbole);
            }
            cx.notify();
        });
        self.liste.remeasure();
        cx.notify();
    }
}

fn bouton_emoji(
    id: (&'static str, usize),
    emoji: &'static emojis::Emoji,
    cote: Pixels,
    cx: &App,
) -> Button {
    let c = couleurs(cx);
    let halo = c.focus();
    Button::new(id)
        .accessibility_label(format!("Réagir avec :{}:", emoji.nom))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(cote)
        .rounded(jetons::RAYON_LIGNE)
        .cursor_pointer()
        .hover(|s| s.bg(c.b3))
        .focus_visible(|s| s.shadow(halo))
        .child(img(emoji.image).size(e(5.)))
}

/// Les six réactions en tête du menu.
fn rangee_rapide(vue: &gpui_kit::Entity<Discussion>, id: i64, cx: &mut App) -> AnyElement {
    let c = couleurs(cx);
    let cases: Vec<_> = selecteur::recents(6, cx)
        .into_iter()
        .enumerate()
        .map(|(i, emoji)| {
            let vue = vue.clone();
            bouton_emoji(("menu-rapide", i), emoji, e(9.), cx).bg(c.b3).on_click(
                move |_, window, cx| {
                    menu::fermer(window, cx);
                    vue.update(cx, |vue, cx| vue.reagir_a(id, emoji.car, cx));
                },
            )
        })
        .collect();
    div().flex().justify_between().pb(e(1.)).children(cases).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qui_en_une_phrase() {
        let noms = |n: &[&'static str]| n.iter().map(|n| SharedString::from(*n)).collect();
        assert_eq!(enumerer(noms(&["Zélie", "Baptou"]), true), "Zélie, Baptou et toi");
        assert_eq!(enumerer(noms(&["Zélie"]), false), "Zélie");
        assert_eq!(enumerer(noms(&[]), true), "toi");
    }
}
