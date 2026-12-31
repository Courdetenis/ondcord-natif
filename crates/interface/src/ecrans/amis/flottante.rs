//! Carte posée près de ce qu'on a cliqué, sans voile : carte de profil et « Mon statut ».

use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, BoxShadow, Div, Entity, FocusHandle, Focusable as _, Pixels, Role,
    SharedString, Stateful, Window, anchored,
    base::{
        FocusTrapElement as _,
        input::{Input, InputEditorStyle, InputState},
    },
    deferred, div, point,
    prelude::*,
    px, size,
};
use protocole::Decor;

use crate::{
    composants::{mouvement, *},
    jetons::{self, e},
    theme::{contour, couleurs, filet_interieur},
};

/// Le clavier va dans la carte, puis revient d'où il venait.
pub(super) struct Clavier {
    focus: FocusHandle,
    retour: Option<FocusHandle>,
}

impl Clavier {
    pub fn prendre(window: &mut Window, cx: &mut App) -> Self {
        let (retour, focus) = (window.focused(cx), cx.focus_handle());
        window.focus(&focus, cx);
        Self { focus, retour }
    }

    pub fn rendre(&mut self, window: &mut Window, cx: &mut App) {
        if let Some(retour) = self.retour.take() {
            window.focus(&retour, cx);
        }
    }
}

/// Échap et un clic dehors appellent `fermer`. `placer` donne les bords et la hauteur.
///
/// Sous `composants::menu`, que `base::Dialog` recouvrirait.
pub(super) fn flottante(
    clavier: &Clavier,
    nom: impl Into<SharedString>,
    placer: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
    fermer: impl Fn(&mut Window, &mut App) + 'static,
    contenu: impl IntoElement,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let c = couleurs(cx);
    let fermer = Rc::new(fermer);
    let echap = fermer.clone();
    let mut ombre: BoxShadow = contour(c.ombre, px(0.));
    ombre.offset.y = e(4.);
    ombre.blur_radius = e(10.);
    let carte = placer(div().id("carte-flottante"))
        .absolute()
        .occlude()
        .overflow_y_scroll()
        .rounded(jetons::RAYON_IMAGE)
        .bg(c.pop)
        .shadow(vec![ombre, contour(c.filet, px(1.))])
        .child(contenu);
    let fond = racine(cx)
        .id("sous-la-carte")
        .role(Role::Dialog)
        .aria_label(nom.into())
        .occlude()
        .w(window.viewport_size().width)
        .h(window.viewport_size().height)
        .track_focus(&clavier.focus)
        .focus_trap("carte-flottante", &clavier.focus)
        .on_key_down(move |ev, window, cx| {
            if ev.keystroke.key == "escape" {
                cx.stop_propagation();
                echap(window, cx);
            }
        })
        .child(div().id("dehors").absolute().inset_0().on_any_mouse_down(move |_, window, cx| {
            cx.stop_propagation();
            fermer(window, cx);
        }))
        .child(mouvement::fondu(carte));
    deferred(anchored().position(point(px(0.), px(0.))).child(fond)).with_priority(1).into_any()
}

/// La pièce en bandeau, en haut de la carte.
pub(super) fn bandeau(
    decor: Decor,
    hauteur: Pixels,
    largeur: Pixels,
    clair: bool,
) -> impl IntoElement {
    salon::vignette_piece(decor, !clair, size(largeur, hauteur)).rounded_t(jetons::RAYON_CONTROLE)
}

/// Habille le champ aux couleurs de l'ambiance.
pub(super) fn habiller(etat: &Entity<InputState>, cx: &mut App) {
    let c = couleurs(cx);
    etat.update(cx, |etat, _| {
        nommer(etat);
        etat.set_editor_style(InputEditorStyle {
            foreground: c.texte,
            muted_foreground: c.discret,
            caret: c.accent,
            selection: c.accent.opacity(0.35),
            ..Default::default()
        });
    });
}

/// La note : du texte nu, avec un contour quand on l'écrit.
pub(super) fn note_libre(
    etat: &Entity<InputState>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let c = couleurs(cx);
    habiller(etat, cx);
    let focus = etat.focus_handle(cx);
    let halo = focus.is_focused(window).then(|| contour(c.accent, px(2.)));
    div()
        .mx(-e(1.))
        .px(e(1.))
        .rounded(jetons::RAYON_PETIT)
        .shadow(halo.into_iter().collect())
        .child(Input::new(etat))
}

/// Une ligne à remplir. `avant` et `apres` : un émoji, un bouton.
pub(super) fn saisie(
    etat: &Entity<InputState>,
    avant: Option<AnyElement>,
    apres: Option<AnyElement>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let c = couleurs(cx);
    habiller(etat, cx);
    let focus = etat.focus_handle(cx);
    let halo = match focus.is_focused(window) {
        true => vec![contour(c.accent, px(2.))],
        false => filet_interieur(c.filet, px(1.)),
    };
    div()
        .id(("saisie", etat.entity_id()))
        .flex()
        .flex_none()
        .items_center()
        .gap(e(2.))
        .h(e(10.5))
        .px(e(3.))
        .rounded(jetons::RAYON_SEGMENT)
        .bg(c.b3)
        .shadow(halo)
        .cursor_text()
        .on_click(move |_, window, cx| window.focus(&focus, cx))
        .children(avant)
        .child(div().flex_1().min_w_0().child(Input::new(etat)))
        .children(apres)
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use gpui_kit::{AppContext as _, Modifiers, TestAppContext, base::Root, point, px, size};
    use protocole::{CodeErreur, IdUtilisateur, ModificationProfil, Presence, Profil};

    use crate::{
        application::Application,
        etat::Superposition,
        faux_serveur::{FauxServeur, attendre, personne, refuser, repondre},
    };

    /// Ce qui part vers le serveur : la durée de « Ne pas déranger », le statut, la note.
    #[gpui_kit::test]
    fn mon_statut_et_la_note_partent_au_serveur(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let recus = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let journal = recus.clone();
        let faux = FauxServeur::connecte(personne(1), move |demande, corps| {
            let corps = String::from_utf8_lossy(corps).into_owned();
            journal.lock().unwrap().push((demande.into(), corps.clone()));
            match demande {
                "PATCH /moi" => {
                    let demande: ModificationProfil = serde_json::from_str(&corps).unwrap();
                    let mut moi = personne(1);
                    moi.presence = demande.presence.unwrap_or(Presence::EnLigne);
                    moi.statut = demande.statut;
                    repondre(&moi)
                }
                "GET /utilisateurs/2" => repondre(&Profil {
                    utilisateur: personne(2),
                    serveurs_en_commun: Vec::new(),
                    amis_depuis: None,
                    note: "vieille note".into(),
                }),
                "PUT /utilisateurs/2/note" => repondre(&()),
                _ => refuser(CodeErreur::Introuvable, "Rien ici."),
            }
        });
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let mut application = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let vue = cx.new(Application::exemple);
            application = Some(vue.clone());
            Root::new(vue, window, cx)
        });
        cx.simulate_resize(size(px(1440.), px(900.)));
        let etat = application.unwrap().read_with(cx, |a, _| a.etat.clone());
        let ouverte = |cx: &mut gpui_kit::VisualTestContext| {
            etat.read_with(cx, |e, _| e.superposition.is_some())
        };
        etat.update(cx, |e, cx| {
            e.client = Some(faux.client.clone());
            e.ouvrir(Superposition::MonStatut, cx);
        });
        cx.run_until_parked();

        // La ligne de présence, puis au clavier : Ne pas déranger, 30 minutes.
        cx.simulate_click(point(px(230.), px(632.)), Modifiers::none());
        cx.run_until_parked();
        cx.simulate_keystrokes("down down down right enter");
        let presence = |recus: &[(String, String)]| {
            recus.iter().find(|(d, _)| d == "PATCH /moi").map(|(_, corps)| corps.clone())
        };
        attendre("la présence", cx, |_| presence(&recus.lock().unwrap()).is_some());
        let envoye: ModificationProfil =
            serde_json::from_str(&presence(&recus.lock().unwrap()).unwrap()).unwrap();
        assert_eq!(envoye.presence, Some(Presence::NePasDeranger));
        let reste = envoye.presence_jusqu_a.unwrap() - crate::dates::maintenant();
        assert!((29 * 60_000..=30 * 60_000).contains(&reste), "{reste}");
        assert!(ouverte(cx), "le menu se ferme, pas la carte");

        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!ouverte(cx));

        // La note du serveur arrive, se modifie, et part quand la carte se ferme.
        etat.update(cx, |e, cx| e.ouvrir(Superposition::Profil(IdUtilisateur(2)), cx));
        cx.run_until_parked();
        attendre("le profil", cx, |_| {
            recus.lock().unwrap().iter().any(|(d, _)| d == "GET /utilisateurs/2")
        });
        cx.run_until_parked();
        cx.simulate_click(point(px(5.), px(500.)), Modifiers::none());
        cx.run_until_parked();
        assert!(!ouverte(cx), "un clic dehors ferme");
        let note = |recus: &[(String, String)]| {
            recus.iter().find(|(d, _)| d.ends_with("/note")).map(|(_, corps)| corps.clone())
        };
        assert_eq!(note(&recus.lock().unwrap()), None, "une note intacte ne repart pas");

        etat.update(cx, |e, cx| e.ouvrir(Superposition::Profil(IdUtilisateur(2)), cx));
        cx.run_until_parked();
        let lectures =
            || recus.lock().unwrap().iter().filter(|(d, _)| d == "GET /utilisateurs/2").count();
        attendre("le profil relu", cx, |_| lectures() == 2);
        cx.run_until_parked();
        cx.simulate_keystrokes("tab tab tab end");
        cx.simulate_input(" et son volant");
        cx.simulate_keystrokes("escape");
        attendre("la note", cx, |_| note(&recus.lock().unwrap()).is_some());
        assert_eq!(
            note(&recus.lock().unwrap()).unwrap(),
            r#"{"note":"vieille note et son volant"}"#
        );
        cx.run_until_parked();
        assert!(!ouverte(cx));
    }
}
