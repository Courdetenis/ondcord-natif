//! Le rail des serveurs et la colonne des salons.

use gpui_kit::{
    AnyElement, App, Entity, FontWeight, ImageSource, KeyDownEvent, MouseButton, MouseDownEvent,
    SharedString, Window, base::Button, div, img, point, prelude::*, px,
};
use protocole::{Categorie, GenreSalon, IdCategorie, IdSalon, IdServeur, Role, Salon};

use super::{menus, nouveau_salon::PLACES};
use crate::{
    composants::*,
    ecrans::vocal::menu_personne,
    etat::{Ecran, Etat, Superposition, icone_salon, image_serveur},
    jetons::{self, e},
    jeu::EnCours,
    preferences::preferences,
    theme::{contour, couleurs},
};

/// Menu au clavier : Maj+F10 ou la touche « menu ».
fn touche_menu(ev: &KeyDownEvent) -> bool {
    let k = &ev.keystroke;
    k.key == "menu" || (k.key == "f10" && k.modifiers.shift)
}

pub(crate) fn rail(etat: &Entity<Etat>, cx: &App) -> impl IntoElement + use<> {
    let lu = etat.read(cx);
    let prive = matches!(lu.ecran, Ecran::Amis | Ecran::Prive(_));
    let (amis, ajout) = (etat.clone(), etat.clone());
    RailServeurs::default()
        .child(
            PastilleServeur::new("prives", "Messages privés")
                .icone("chats-circle")
                .selectionnee(prive)
                .non_lus(lu.prives_en_attente())
                .on_click(move |_, _, cx| amis.update(cx, |e, cx| e.aller(Ecran::Amis, cx))),
        )
        .child(separateur_rail(cx))
        .children(lu.serveurs.iter().map(|s| {
            let actif = !prive && lu.serveur == s.id;
            let (montrer, menu, clavier, bulle, id) =
                (etat.clone(), etat.clone(), etat.clone(), etat.clone(), s.id);
            div()
                .id(("rail-serveur", id.0 as usize))
                .flex_none()
                .on_key_down(move |ev, window, cx| {
                    if touche_menu(ev) {
                        menus::serveur(&clavier, id, window.mouse_position(), window, cx);
                        cx.stop_propagation();
                    }
                })
                .child(
                    PastilleServeur::new(("serveur", id.0 as usize), s.nom.clone())
                        .image(image_serveur(&s.image, cx))
                        .selectionnee(actif)
                        .non_lus(if actif { 0 } else { lu.pastille_serveur(id) })
                        .bulle(move |window, cx| infobulle_serveur(&bulle, id, window, cx))
                        .on_clic_droit(move |a, window, cx| {
                            menus::serveur(&menu, id, a, window, cx)
                        })
                        .on_click(move |_, _, cx| {
                            montrer.update(cx, |etat, cx| etat.montrer_serveur(id, cx));
                        }),
                )
        }))
        .child(
            PastilleServeur::new("ajouter", "Créer ou rejoindre un serveur")
                .icone("plus")
                .on_click(move |_, _, cx| {
                    ajout.update(cx, |e, cx| e.ouvrir(Superposition::CreerServeur, cx));
                }),
        )
}

/// « 1 mention, 12 messages non lus ».
fn resume(mentions: u32, non_lus: u32) -> String {
    let s = |n| if n > 1 { "s" } else { "" };
    let messages = format!("{non_lus} message{} non lu{}", s(non_lus), s(non_lus));
    match (mentions, non_lus) {
        (0, 0) => "Tout est lu".into(),
        (0, _) => messages,
        _ => format!("{mentions} mention{}, {messages}", s(mentions)),
    }
}

/// Nom, qui est en vocal, mentions et non-lus (maquette 37).
fn infobulle_serveur(
    etat: &Entity<Etat>,
    id: IdServeur,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let c = couleurs(cx);
    let (fond, texte) = (c.texte, if c.clair { c.blanc } else { c.sur_accent });
    let lu = etat.read(cx);
    let Some(nom) = lu.serveur(id).map(|s| s.nom.clone()) else { return div().into_any_element() };
    let salons = lu.salons.iter().filter(|s| s.serveur == id);
    let (mut mentions, mut non_lus) = (0, 0);
    for s in salons.clone() {
        mentions += lu.mentions_de(s.id);
        non_lus += lu.non_lus(s.id);
    }
    let vocaux: Vec<_> = salons
        .map(|s| {
            let ici: Vec<_> = lu.presents_dans(s.id).map(|p| p.id).collect();
            (s.nom.clone(), icone_salon(s), ici)
        })
        .filter(|(_, _, ici)| !ici.is_empty())
        .collect();
    let mut bulle = racine(cx)
        .flex()
        .flex_col()
        .gap(e(2.))
        .px(e(3.))
        .py(e(2.5))
        .rounded(px(9.))
        .bg(fond)
        .text_color(texte)
        .shadow(vec![contour(c.filet, px(1.))])
        .child(div().titre(jetons::TITRE_16).child(nom));
    for (salon, dessin, ici) in vocaux {
        let avatars: Vec<Option<ImageSource>> = etat.update(cx, |etat, cx| {
            ici.iter().take(5).map(|p| etat.avatar(*p, e(6.), false, window, cx)).collect()
        });
        bulle = bulle.child(
            div()
                .flex()
                .items_center()
                .gap(e(2.))
                .child(icone_pleine(dessin, c.accent_fort()).size(e(4.)))
                .child(div().font_weight(FontWeight::MEDIUM).child(salon))
                .child(div().flex().children(avatars.into_iter().enumerate().map(|(i, image)| {
                    div()
                        .when(i > 0, |d| d.ml(-e(2.)))
                        .rounded_full()
                        .shadow(vec![contour(fond, px(2.))])
                        .children(image.map(|image| img(image).size(e(6.)).rounded_full()))
                }))),
        );
    }
    bulle
        .child(
            div()
                .taille(jetons::TEXTE_SECONDAIRE)
                .font_weight(FontWeight::MEDIUM)
                .child(resume(mentions, non_lus)),
        )
        .into_any_element()
}

/// Titre d'une section, avec son « + » au survol pour qui peut créer un salon ici.
fn titre(
    etat: &Entity<Etat>,
    nom: SharedString,
    categorie: Option<(IdCategorie, bool)>,
    vocal: bool,
    premier: bool,
    admin: bool,
    cx: &App,
) -> AnyElement {
    let c = couleurs(cx);
    let halo = c.halo(c.b1, c.accent);
    let cle = categorie.map_or(-1 - i64::from(vocal), |(id, _)| id.0);
    let groupe = SharedString::from(format!("section-{cle}"));
    let plus = admin.then(|| {
        let etat = etat.clone();
        let fenetre = Superposition::CreerSalonDans(categorie.map(|(id, _)| id), vocal);
        let dire = SharedString::from(format!("Créer un salon dans {nom}"));
        Button::new(("plus", cle as usize))
            .accessibility_label(dire.clone())
            .flex_none()
            .size(e(5.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(jetons::RAYON_PETIT)
            .cursor_pointer()
            .tooltip(infobulle(dire))
            .opacity(0.)
            .group_hover(groupe.clone(), |s| s.opacity(1.))
            .focus_visible(|s| s.opacity(1.).shadow(halo.clone()))
            .child(icone("plus", c.discret).size(e(3.5)))
            .on_click(move |_, _, cx| etat.update(cx, |e, cx| e.ouvrir(fenetre, cx)))
    });
    let libelle =
        div().flex().items_center().gap(e(1.)).min_w_0().child(div().truncate().child(nom.clone()));
    let libelle = match categorie {
        None => libelle.flex_1().into_any_element(),
        Some((id, repliee)) => {
            let (clic, menu, clavier) = (etat.clone(), etat.clone(), etat.clone());
            let chevron = if repliee { "caret-right" } else { "caret-down" };
            div()
                .id(("categorie", cle as usize))
                .flex_1()
                .min_w_0()
                .on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                    menus::categorie(&menu, id, ev.position, window, cx);
                })
                .on_key_down(move |ev, window, cx| {
                    if touche_menu(ev) {
                        menus::categorie(&clavier, id, window.mouse_position(), window, cx);
                        cx.stop_propagation();
                    }
                })
                .child(
                    Button::new(("replier", cle as usize))
                        .accessibility_label(format!(
                            "{} {nom}",
                            if repliee { "Déplier" } else { "Replier" }
                        ))
                        .justify_start()
                        .w_full()
                        .rounded(jetons::RAYON_PETIT)
                        .cursor_pointer()
                        .focus_visible(|s| s.shadow(halo.clone()))
                        .child(libelle.child(icone(chevron, c.discret).size(e(3.))))
                        .on_click(move |_, _, cx| menus::replier(&clic, id, cx)),
                )
                .into_any_element()
        }
    };
    div()
        .group(groupe)
        .flex()
        .flex_none()
        .items_center()
        .px(e(3.))
        .mt(e(if premier { 2. } else { 5. }))
        .mb(e(1.5))
        .taille(jetons::TEXTE_SECONDAIRE)
        .text_color(c.discret)
        .child(libelle)
        .children(plus)
        .into_any_element()
}

fn icone_vocal(salon: &Salon) -> &'static str {
    // Les noms usuels ont leur icône dans la maquette 01.
    match (salon.nom.as_str(), salon.genre) {
        ("AFK", _) => "moon",
        (_, GenreSalon::Vocal { .. } | GenreSalon::Texte) => icone_salon(salon),
    }
}

/// La ligne d'un salon et, en vocal, les personnes présentes.
fn salon(etat: &Entity<Etat>, salon: &Salon, window: &Window, cx: &mut App) -> Vec<AnyElement> {
    let id = salon.id;
    let vocal = salon.genre != GenreSalon::Texte;
    let (choisi, pastille, muet, presents) = {
        let lu = etat.read(cx);
        let choisi =
            matches!(lu.ecran, Ecran::Texte(s) | Ecran::Vocal(s) | Ecran::Partage(s, _) if s == id);
        let presents: Vec<_> = lu.presents_dans(id).copied().collect();
        (choisi, lu.pastille(id), lu.silencieux(id), presents)
    };
    let (clic, menu, clavier) = (etat.clone(), etat.clone(), etat.clone());
    let dessin = if vocal { icone_vocal(salon) } else { "hash" };
    let ligne = LigneSalon::new(("salon", id.0 as usize), dessin, salon.nom.clone())
        .selectionnee(choisi)
        .non_lus(pastille)
        .muette(muet)
        .vive(!presents.is_empty())
        .detail(
            (!presents.is_empty())
                .then(|| format!("{} sur {}", presents.len(), salon.places.unwrap_or(PLACES))),
        )
        .on_clic_droit(move |a, window, cx| menus::salon(&menu, id, a, window, cx))
        .on_click(move |_, _, cx| {
            clic.update(cx, |e, cx| match vocal {
                true => e.rejoindre(id, cx),
                false => e.aller(Ecran::Texte(id), cx),
            });
        });
    let mut lignes = vec![
        div()
            .id(("ligne", id.0 as usize))
            .flex_none()
            .on_key_down(move |ev, window, cx| {
                if touche_menu(ev) {
                    menus::salon(&clavier, id, window.mouse_position(), window, cx);
                    cx.stop_propagation();
                }
            })
            .child(ligne)
            .into_any_element(),
    ];
    let vide = presents.is_empty();
    for p in presents {
        let (nom, image, jeu) = etat.update(cx, |etat, cx| {
            let image = etat.avatar(p.id, e(6.), p.niveau > 0., window, cx);
            (etat.nom(p.id), image, etat.utilisateur(p.id).and_then(EnCours::de))
        });
        let (profil, souris, clavier) = (etat.clone(), etat.clone(), etat.clone());
        let ligne = LigneMembreVocal::new(("present", p.id.0 as usize), nom, image)
            .parle(p.niveau)
            .jeu(jeu)
            .when(p.partage, |l| l.etat("screencast"))
            .when(p.camera, |l| l.etat("video-camera"))
            .when(p.enceintes, |l| l.etat("speaker-hifi"))
            .when(p.sourdine, |l| l.etat("headphones-slash"))
            .when(p.micro_coupe, |l| l.etat("microphone-slash"))
            .on_click(move |_, _, cx| {
                profil.update(cx, |e, cx| e.ouvrir(Superposition::Profil(p.id), cx));
            });
        lignes.push(
            div()
                .flex_none()
                .on_mouse_down(MouseButton::Right, move |ev, window, cx| {
                    menu_personne(&souris, p.id, ev.position, window, cx);
                })
                .on_key_down(move |ev, window, cx| {
                    if touche_menu(ev) {
                        menu_personne(&clavier, p.id, window.mouse_position(), window, cx);
                        cx.stop_propagation();
                    }
                })
                .child(ligne)
                .into_any_element(),
        );
    }
    if !vide {
        lignes.push(div().h(e(1.5)).flex_none().into_any_element());
    }
    lignes
}

/// Une catégorie repliée garde ce qu'on ne doit pas rater.
fn reste_visible(etat: &Etat, salon: IdSalon) -> bool {
    etat.pastille(salon) > 0
        || etat.vocal == Some(salon)
        || matches!(etat.ecran, Ecran::Texte(s) | Ecran::Vocal(s) if s == salon)
}

pub(crate) fn colonne(
    etat: &Entity<Etat>,
    pied: impl IntoElement,
    window: &Window,
    cx: &mut App,
) -> impl IntoElement {
    let p = preferences(cx);
    let lu = etat.read(cx);
    let serveur = lu.serveur;
    let feu = lu.serveur(serveur).is_some_and(|s| matches!(s.image, protocole::ImageServeur::Feu));
    let nom: SharedString = lu.serveur(serveur).map(|s| s.nom.clone()).unwrap_or_default().into();
    let admin = lu.role(serveur, lu.moi) >= Some(Role::Administrateur);
    let salons: Vec<Salon> = lu
        .salons
        .iter()
        .filter(|s| s.serveur == serveur)
        .filter(|s| !(p.masquer_muets && lu.silencieux(s.id) && !reste_visible(lu, s.id)))
        .cloned()
        .collect();
    let categories: Vec<Categorie> =
        lu.categories.iter().filter(|c| c.serveur == serveur).cloned().collect();
    let repliee = |id: IdCategorie| p.replies.contains(&id.0);
    let caches: Vec<IdSalon> = salons
        .iter()
        .filter(|s| s.categorie.is_some_and(repliee) && !reste_visible(lu, s.id))
        .map(|s| s.id)
        .collect();

    let mut lignes = Vec::new();
    let sans = |vocaux: bool| {
        salons
            .iter()
            .filter(move |s| s.categorie.is_none() && (s.genre != GenreSalon::Texte) == vocaux)
    };
    // Les deux sections sans catégorie ; vides, elles ne restent que s'il n'y a rien d'autre.
    for (vocaux, texte) in [(false, "Discussions"), (true, "Vocaux")] {
        if !categories.is_empty() && sans(vocaux).next().is_none() {
            continue;
        }
        lignes.push(titre(etat, texte.into(), None, vocaux, lignes.is_empty(), admin, cx));
        for s in sans(vocaux) {
            lignes.extend(salon(etat, s, window, cx));
        }
    }
    for c in categories {
        let ferme = repliee(c.id);
        let premier = lignes.is_empty();
        lignes.push(titre(etat, c.nom.into(), Some((c.id, ferme)), false, premier, admin, cx));
        for s in salons.iter().filter(|s| s.categorie == Some(c.id) && !caches.contains(&s.id)) {
            lignes.extend(salon(etat, s, window, cx));
        }
    }
    let suivi = etat.clone();

    ColonneSalons::new(nom)
        .banniere(if feu {
            crate::etat::png!("serveurs/ban-fire.png")
        } else {
            crate::etat::png!("serveurs/ban-couch.png")
        })
        .menu(move |_, window, cx| {
            // Sous le nom du serveur, comme sur la maquette 21.
            let a = point(jetons::RAIL + e(2.), jetons::BARRE_TITRE + e(26.));
            menus::serveur(&suivi, serveur, a, window, cx);
        })
        .children(lignes)
        .pied(pied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exemple::{ALEXIS, LE_CANAPE};

    #[test]
    fn resume_et_repli() {
        assert_eq!(resume(0, 0), "Tout est lu");
        assert_eq!(resume(0, 1), "1 message non lu");
        assert_eq!(resume(5, 12), "5 mentions, 12 messages non lus");
        let mut etat = crate::exemple::etat();
        assert_eq!(etat.moi, ALEXIS);
        assert!(reste_visible(&etat, LE_CANAPE), "mon vocal");
        assert!(reste_visible(&etat, IdSalon(2)), "non lu");
        assert!(!reste_visible(&etat, IdSalon(3)));
        etat.ecran = Ecran::Texte(IdSalon(3));
        assert!(reste_visible(&etat, IdSalon(3)));
    }
}
