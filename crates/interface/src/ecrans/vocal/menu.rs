//! Clic droit sur une personne (maquette 30) et menus du micro et du casque (maquette 29).

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FontWeight, MouseButton, Pixels, Point,
    SharedString, Window, base::slider::SliderState, div, prelude::*, px,
};
use protocole::{IdServeur, IdUtilisateur, Role};

use crate::{
    appel::Mesure,
    branchement::agir,
    composants::{
        menu::{self, Entree},
        *,
    },
    etat::{Ecran, Etat, PageReglages, Superposition},
    jetons::{self, e},
    preferences::{self, preferences},
    theme::couleurs,
};

/// Volume d'une personne, en pourcentage.
const VOLUME_MAX: f32 = 200.;

/// Menu d'une personne : tuile, liste des salons ou étiquette.
pub(crate) fn menu_personne(
    etat: &Entity<Etat>,
    id: IdUtilisateur,
    position: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let entrees = entrees_personne(etat, id, cx);
    // Les largeurs des maquettes 30 et 29.
    menu::ouvrir_large(position, e(75.), entrees, window, cx);
}

fn entrees_personne(etat: &Entity<Etat>, id: IdUtilisateur, cx: &mut App) -> Vec<Entree> {
    let lu = etat.read(cx);
    let nom = lu.nom(id);
    let moi = lu.moi;
    let present = lu.presents.iter().find(|p| p.id == id);
    let serveur = present.and_then(|p| lu.salon(p.salon)).map_or(lu.serveur, |s| s.serveur);
    let enceintes = present.is_some_and(|p| p.enceintes);
    let admin = peut_exclure(lu.role(serveur, moi), lu.role(serveur, id));
    let gardees = preferences(cx);
    let (muet, sons_coupes) = (gardees.muets.contains(&id.0), gardees.sons_coupes.contains(&id.0));
    let volume = gardees.personnes.get(&id.0).copied().unwrap_or(100.);

    let aller = |ecran: Ecran| {
        let etat = etat.clone();
        move |_: &mut Window, cx: &mut App| etat.update(cx, |e, cx| e.aller(ecran, cx))
    };
    let profil = {
        let etat = etat.clone();
        Entree::action("Voir son profil", move |_, cx| {
            etat.update(cx, |e, cx| e.ouvrir(Superposition::Profil(id), cx));
        })
        .icone("user-circle")
    };
    if id == moi {
        return vec![Entree::titre(nom), profil];
    }

    let curseur =
        curseur(volume, VOLUME_MAX, cx, move |v, p| _ = p.personnes.insert(id.0, v), etat);
    let tete = {
        let (etat, nom) = (etat.clone(), nom.clone());
        Entree::curseur(curseur.clone(), move |window, cx| {
            tete(&etat, id, &nom, enceintes, &curseur, window, cx).into_any_element()
        })
    };
    let basculer =
        |choix: fn(&mut preferences::Preferences) -> &mut std::collections::BTreeSet<i64>| {
            let etat = etat.clone();
            move |_: &mut Window, cx: &mut App| {
                preferences::modifier(cx, |p| {
                    let ensemble = choix(p);
                    if !ensemble.remove(&id.0) {
                        ensemble.insert(id.0);
                    }
                });
                etat.update(cx, |e, cx| {
                    e.regler_volumes(cx);
                    cx.notify();
                });
            }
        };
    let mut entrees = vec![
        tete,
        Entree::filet(),
        Entree::action(format!("Écrire à {nom}"), aller(Ecran::Prive(id))).icone("chat-circle"),
        profil,
        Entree::action("Couper pour moi", basculer(|p| &mut p.muets))
            .icone("speaker-slash")
            .case(muet),
        Entree::action("Couper sa soundboard", basculer(|p| &mut p.sons_coupes))
            .icone("music-notes")
            .case(sons_coupes),
    ];
    if admin {
        entrees.push(Entree::filet());
        entrees.push(confirmer(etat, "Exclure du serveur", "sign-out", &nom, serveur, id, false));
        entrees.push(
            confirmer(etat, "Bannir du serveur", "phone-disconnect", &nom, serveur, id, true)
                .danger(),
        );
    }
    entrees
}

/// Comme le serveur : on n'agit que sur un rôle plus bas que le sien.
fn peut_exclure(moi: Option<Role>, autre: Option<Role>) -> bool {
    moi >= Some(Role::Administrateur) && moi > autre && autre.is_some()
}

/// Le sous-menu tient lieu de confirmation.
fn confirmer(
    etat: &Entity<Etat>,
    texte: &'static str,
    icone: &'static str,
    nom: &SharedString,
    serveur: IdServeur,
    id: IdUtilisateur,
    bannir: bool,
) -> Entree {
    let etat = etat.clone();
    let oui = Entree::action(format!("Oui, {nom} s'en va"), move |_, cx| {
        let retirer = move |e: &mut Etat| {
            e.membres.retain(|m| m.serveur != serveur || m.utilisateur != id);
        };
        match etat.read(cx).client.clone() {
            Some(client) if bannir => {
                agir(&etat, client.bannir(serveur, id, true), cx, |_, (), _| {});
            }
            Some(client) => agir(&etat, client.retirer_membre(serveur, id), cx, |_, (), _| {}),
            None => etat.update(cx, |e, cx| {
                retirer(e);
                cx.notify();
            }),
        }
    })
    .danger();
    Entree::sous_menu(texte, vec![oui]).icone(icone)
}

/// Un curseur de menu : sa valeur s'écrit dans les réglages puis s'applique à l'appel.
fn curseur(
    depart: f32,
    max: f32,
    cx: &mut App,
    garder: impl Fn(f32, &mut preferences::Preferences) + 'static,
    etat: &Entity<Etat>,
) -> Entity<SliderState> {
    let curseur = cx.new(|_| SliderState::new().min(0.).max(max).step(5.).default_value(depart));
    let etat = etat.clone();
    cx.observe(&curseur, move |curseur, cx| {
        let valeur = curseur.read(cx).value().end();
        preferences::modifier(cx, |p| garder(valeur, p));
        etat.update(cx, |e, cx| e.regler_volumes(cx));
    })
    .detach();
    curseur
}

/// Nom du réglage, pourcentage et curseur, avec un repère à 100 %.
fn volume(
    titre: &'static str,
    curseur: &Entity<SliderState>,
    max: f32,
    nom: String,
    cx: &App,
) -> gpui_kit::Div {
    let c = couleurs(cx);
    let valeur = curseur.read(cx).value().end();
    div()
        .flex()
        .flex_col()
        .px(e(2.5))
        .child(
            div()
                .flex()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .text_color(c.secondaire)
                        .child(titre),
                )
                .child(div().font_weight(FontWeight::SEMIBOLD).child(format!("{valeur:.0} %"))),
        )
        .child(
            div()
                .flex()
                .relative()
                .when(max > 100., |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(gpui_kit::relative(100. / max))
                            .top(e(1.))
                            .w(px(2.))
                            .h(e(2.5))
                            .bg(c.discret),
                    )
                })
                .child(Curseur::new(curseur, nom)),
        )
}

fn tete(
    etat: &Entity<Etat>,
    id: IdUtilisateur,
    nom: &SharedString,
    enceintes: bool,
    curseur: &Entity<SliderState>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let c = couleurs(cx);
    let image = etat.update(cx, |etat, cx| etat.avatar(id, e(10.), false, window, cx));
    div()
        .flex()
        .flex_col()
        .gap(e(2.))
        .py(e(1.5))
        .child(
            div()
                .flex()
                .items_center()
                .gap(e(3.))
                .px(e(2.5))
                .child(Avatar::new(e(10.), image))
                .child(
                    div()
                        .min_w_0()
                        .child(div().titre(jetons::TEXTE).truncate().child(nom.clone()))
                        .child(
                            div()
                                .taille(jetons::TEXTE_SECONDAIRE)
                                .text_color(c.discret)
                                .child(if enceintes { "Sur enceintes" } else { "Au casque" }),
                        ),
                ),
        )
        .child(volume("Volume, pour toi seul", curseur, VOLUME_MAX, format!("Volume de {nom}"), cx))
}

/// Seize paliers, redessinés seulement quand le micro est lu.
struct Jauge {
    etat: Entity<Etat>,
    niveau: f32,
}

impl Jauge {
    fn new(etat: Entity<Etat>, cx: &mut Context<Self>) -> Self {
        cx.subscribe(&etat, |jauge: &mut Self, etat, _: &Mesure, cx| {
            let capte = etat.read(cx).ligne.as_ref().map_or(0., |l| l.micro.capte);
            let niveau = (capte.clamp(0., 1.) * 30.).round();
            if niveau != jauge.niveau {
                jauge.niveau = niveau;
                cx.notify();
            }
        })
        .detach();
        Self { etat, niveau: 0. }
    }
}

impl Render for Jauge {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let coupe = self.etat.read(cx).appel.micro_coupe;
        let niveau = if coupe { 0. } else { self.niveau };
        div()
            .flex()
            .items_center()
            .gap(px(2.))
            .px(e(2.5))
            .py(e(1.5))
            .child(icone("microphone", c.secondaire).mr(e(1.5)))
            .children((0..30).map(|i| {
                let allume = (i as f32) < niveau;
                let couleur = match (allume, i >= 14) {
                    (false, _) => c.b4,
                    (true, false) => c.accent,
                    (true, true) => c.voix,
                };
                div().flex_1().h(e(3.)).rounded(px(2.)).bg(couleur)
            }))
    }
}

/// Menu du micro, ou du casque avec `sortie`. Les appareils se cherchent hors du fil d'affichage.
pub(crate) fn menu_son(
    etat: &Entity<Etat>,
    sortie: bool,
    position: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    if etat.read(cx).client.is_none() {
        let entrees = entrees_son(etat, sortie, super::exemple::appareils(sortie), cx);
        return menu::ouvrir_large(position, e(85.), entrees, window, cx);
    }
    let recherche = cx.background_executor().spawn(async { audio::peripheriques() });
    let etat = etat.clone();
    window
        .spawn(cx, async move |cx| {
            let trouves = recherche.await.unwrap_or_default();
            let appareils = if sortie { trouves.sorties } else { trouves.micros };
            _ = cx.update(|window, cx| {
                let entrees = entrees_son(&etat, sortie, appareils, cx);
                menu::ouvrir_large(position, e(85.), entrees, window, cx);
            });
        })
        .detach();
}

/// Écrit un réglage du son et l'applique.
fn regler_son(
    etat: &Entity<Etat>,
    cx: &mut App,
    changer: impl FnOnce(&mut preferences::Preferences),
) {
    preferences::modifier(cx, changer);
    etat.update(cx, |e, cx| {
        Etat::regler_son(e, cx);
        e.accorder_touches(cx);
        e.annoncer(cx);
    });
}

fn segments(
    etat: &Entity<Etat>,
    id: &'static str,
    choix: &'static [&'static str],
    lire: fn(&preferences::Preferences) -> usize,
    ecrire: fn(&mut preferences::Preferences, usize),
) -> Entree {
    let etat = etat.clone();
    Entree::libre(move |_, cx| -> AnyElement {
        let etat = etat.clone();
        div()
            .px(e(1.))
            .child(Segmente::new(id, choix.iter().copied(), lire(&preferences(cx))).on_change(
                move |i, window, cx| {
                    regler_son(&etat, cx, |p| ecrire(p, i));
                    window.refresh();
                },
            ))
            .into_any_element()
    })
}

fn entrees_son(
    etat: &Entity<Etat>,
    sortie: bool,
    appareils: Vec<media_api::Peripherique>,
    cx: &mut App,
) -> Vec<Entree> {
    let gardees = preferences(cx);
    let garde = if sortie { gardees.sortie.clone() } else { gardees.micro.clone() };
    let parler = gardees.touche_parler;
    let touche = gardees.raccourcis[2].clone();
    let choisir = |texte: SharedString, id: Option<String>| {
        let coche = id == garde;
        let etat = etat.clone();
        Entree::action(texte, move |_, cx| {
            let id = id.clone();
            regler_son(&etat, cx, |p| *if sortie { &mut p.sortie } else { &mut p.micro } = id);
        })
        .radio(coche)
    };
    let mut entrees = vec![Entree::titre(if sortie { "Sortie" } else { "Micro" })];
    for a in appareils {
        entrees.push(choisir(a.nom.into(), Some(a.id)));
    }
    let defaut =
        if sortie { "Sortie par défaut du système" } else { "Micro par défaut du système" };
    entrees.push(choisir(defaut.into(), None));
    if sortie {
        let depart = preferences(cx).volumes[0];
        let curseur = curseur(depart, 200., cx, |v, p| p.volumes[0] = v, etat);
        entrees.push(Entree::curseur(curseur.clone(), move |_, cx| {
            volume("Volume des voix", &curseur, 200., "Volume des voix".into(), cx)
                .into_any_element()
        }));
    } else {
        let jauge = cx.new(|cx| Jauge::new(etat.clone(), cx));
        entrees.push(Entree::libre(move |_, _| jauge.clone().into_any_element()));
    }
    entrees.extend([
        Entree::filet(),
        Entree::titre("J'écoute avec"),
        segments(
            etat,
            "ecoute",
            &["Un casque", "Des enceintes"],
            |p| usize::from(p.enceintes),
            |p, i| p.enceintes = i == 1,
        ),
    ]);
    if !sortie {
        entrees.extend([
            Entree::titre("Réduction de bruit"),
            segments(etat, "bruit", &["Aucune", "Douce", "Forte"], |p| p.bruit, |p, i| p.bruit = i),
        ]);
    }
    entrees.push(Entree::filet());
    let reglages = || {
        let etat = etat.clone();
        move |_: &mut Window, cx: &mut App| {
            etat.update(cx, |e, cx| e.aller(Ecran::Reglages(PageReglages::VoixEtSon), cx));
        }
    };
    if !sortie {
        let etat = etat.clone();
        let mut ligne = Entree::action("Appuyer pour parler", move |_, cx| {
            regler_son(&etat, cx, |p| p.touche_parler = !p.touche_parler);
        })
        .case_devant(parler);
        if let Some(touche) = touche {
            ligne = ligne.raccourci(crate::bureau::lisible(&touche));
        }
        entrees.push(ligne);
        entrees.push(Entree::action("Tester mon micro", reglages()).icone("waveform"));
    }
    entrees.push(Entree::action("Voix et son", reglages()).icone("gear-six"));
    entrees
}

/// Clic droit, touche Menu ou Maj+F10 sur un bouton : ouvre son menu.
pub(crate) fn avec_menu(
    bouton: impl IntoElement,
    etat: &Entity<Etat>,
    sortie: bool,
) -> impl IntoElement {
    let (souris, clavier) = (etat.clone(), etat.clone());
    div()
        .flex_none()
        .on_mouse_down(MouseButton::Right, move |ev, window, cx| {
            menu_son(&souris, sortie, ev.position, window, cx);
        })
        .on_key_down(move |ev, window, cx| {
            if touche_menu(&ev.keystroke) {
                let position = window.mouse_position();
                menu_son(&clavier, sortie, position, window, cx);
            }
        })
        .child(bouton)
}

pub(crate) fn touche_menu(t: &gpui_kit::Keystroke) -> bool {
    t.key == "menu" || (t.key == "f10" && t.modifiers.shift)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_n_exclut_que_plus_bas_que_soi() {
        use Role::{Administrateur as A, Membre as M, Proprietaire as P};
        assert!(peut_exclure(Some(A), Some(M)) && peut_exclure(Some(P), Some(A)));
        for (moi, autre) in [(M, M), (A, A), (A, P)] {
            assert!(!peut_exclure(Some(moi), Some(autre)));
        }
        assert!(!peut_exclure(Some(P), None) && !peut_exclure(None, Some(M)));
    }
}
