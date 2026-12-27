//! Menus du serveur, d'un salon et d'une catégorie (maquettes 21 et 36).

use gpui_kit::{App, ClipboardItem, Entity, Pixels, Point, Window, px};
use protocole::{
    Cible, CreationSalon, GenreSalon, IdCategorie, IdSalon, IdServeur,
    NiveauNotification as Niveau, Role,
};

use super::notifications::{SANS_FIN, changer, demain_8h, marquer_lus};
use crate::{
    composants::menu::{self, Entree},
    dates,
    etat::{Confirmer, Ecran, Etat, Superposition},
    preferences,
};

fn admin(etat: &Etat, serveur: IdServeur) -> bool {
    etat.role(serveur, etat.moi) >= Some(Role::Administrateur)
}

/// Ouvre cette fenêtre, sur ce serveur.
fn ouvrir(
    etat: &Entity<Etat>,
    texte: &'static str,
    serveur: IdServeur,
    fenetre: Superposition,
) -> Entree {
    let etat = etat.clone();
    Entree::action(texte, move |_, cx| {
        etat.update(cx, |etat, cx| {
            if etat.serveur != serveur {
                etat.montrer_serveur(serveur, cx);
            }
            etat.ouvrir(fenetre, cx);
        });
    })
}

/// « Couper le son » ou le remettre.
fn durees(etat: &Entity<Etat>, cible: Cible) -> Vec<Entree> {
    let mut lignes = vec![Entree::titre("Pendant")];
    for (texte, minutes) in [("15 minutes", 15), ("1 heure", 60), ("8 heures", 480)] {
        let etat = etat.clone();
        lignes.push(Entree::action(texte, move |_, cx| {
            let fin = dates::maintenant() + minutes * 60_000;
            changer(&etat, cible, cx, |r| r.silence_jusqu_a = Some(fin));
        }));
    }
    for (texte, demain) in [("Jusqu'à demain, 8 h", true), ("Jusqu'à ce que je le remette", false)]
    {
        let etat = etat.clone();
        lignes.push(Entree::action(texte, move |_, cx| {
            let fin = if demain { demain_8h() } else { SANS_FIN };
            changer(&etat, cible, cx, |r| r.silence_jusqu_a = Some(fin));
        }));
    }
    lignes
}

fn remettre_le_son(etat: &Entity<Etat>, cible: Cible) -> Entree {
    let etat = etat.clone();
    Entree::action("Remettre le son", move |_, cx| {
        changer(&etat, cible, cx, |r| r.silence_jusqu_a = None);
    })
    .icone("bell")
}

fn niveaux(etat: &Entity<Etat>, cible: Cible, cx: &App) -> Vec<Entree> {
    let choisi = etat.read(cx).reglage(cible).niveau;
    let salon = matches!(cible, Cible::Salon(_));
    let mut lignes = vec![Entree::titre("Prévenir pour")];
    let choix = [
        (salon.then_some(("Comme le serveur", None))),
        Some(("Tous les messages", Some(Niveau::Tout))),
        Some(("Les mentions seulement", Some(Niveau::Mentions))),
        Some(("Rien", Some(Niveau::Rien))),
    ];
    for (texte, niveau) in choix.into_iter().flatten() {
        let etat = etat.clone();
        // Sans réglage, un serveur ne prévient que pour les mentions.
        let coche = match (salon, choisi) {
            (false, None) => niveau == Some(Niveau::Mentions),
            _ => choisi == niveau,
        };
        let entree = Entree::action(texte, move |_, cx| {
            changer(&etat, cible, cx, |r| r.niveau = niveau);
        });
        lignes.push(entree.radio(coche));
    }
    lignes
}

fn notifications_serveur(etat: &Entity<Etat>, id: IdServeur, a: Point<Pixels>, cx: &App) -> Entree {
    let cible = Cible::Serveur(id);
    let mut lignes = niveaux(etat, cible, cx);
    lignes.push(Entree::filet());
    let ignore = etat.read(cx).reglage(cible).ignorer_tous;
    let suivi = etat.clone();
    lignes.push(
        Entree::action("Ignorer @tous", move |_, cx| {
            changer(&suivi, cible, cx, |r| r.ignorer_tous = !ignore);
        })
        .case(ignore),
    );
    let arrivees = preferences::preferences(cx).notifier_arrivees;
    lignes.push(
        Entree::action("Prévenir quand un ami arrive en vocal", move |_, cx| {
            preferences::modifier(cx, |p| p.notifier_arrivees = !arrivees);
        })
        .case(arrivees),
    );
    lignes.push(Entree::filet());
    lignes.push(if etat.read(cx).serveur_silencieux(id) {
        remettre_le_son(etat, cible)
    } else {
        // Les menus n'ont qu'un niveau de sous-menu : les durées remplacent le menu.
        let etat = etat.clone();
        Entree::action("Couper le son du serveur", move |window, cx| {
            menu::ouvrir(a, durees(&etat, cible), window, cx);
        })
        .icone("bell-slash")
        .suite()
    });
    Entree::sous_menu("Notifications", lignes).icone("bell").large(px(336.))
}

pub(crate) fn entrees_serveur(
    etat: &Entity<Etat>,
    id: IdServeur,
    a: Point<Pixels>,
    cx: &App,
) -> Vec<Entree> {
    let lu = etat.read(cx);
    let Some(nom) = lu.serveur(id).map(|s| s.nom.clone()) else { return Vec::new() };
    let admin = admin(lu, id);
    let mut lignes =
        vec![ouvrir(etat, "Inviter des amis", id, Superposition::Inviter).icone("user-plus")];
    if admin {
        let suivi = etat.clone();
        lignes.push(
            Entree::action("Réglages du serveur", move |_, cx| {
                suivi.update(cx, |e, cx| e.aller(Ecran::ReglagesServeur(id), cx));
            })
            .icone("gear-six"),
        );
        let salon = Superposition::CreerSalonDans(None, false);
        lignes.push(ouvrir(etat, "Créer un salon", id, salon).icone("plus-circle"));
        let categorie = Superposition::NomCategorie(None);
        lignes.push(ouvrir(etat, "Créer une catégorie", id, categorie).icone("folder-plus"));
    }
    lignes.push(Entree::filet());
    lignes.push(notifications_serveur(etat, id, a, cx));
    let masques = preferences::preferences(cx).masquer_muets;
    let suivi = etat.clone();
    lignes.push(
        Entree::action("Masquer les salons muets", move |_, cx| {
            preferences::modifier(cx, |p| p.masquer_muets = !masques);
            suivi.update(cx, |_, cx| cx.notify());
        })
        .icone("eye-slash")
        .case(masques),
    );
    lignes.push(Entree::filet());
    let suivi = etat.clone();
    lignes.push(
        Entree::action("Tout lire", move |_, cx| tout_lire(&suivi, id, cx))
            .icone("checks")
            .raccourci("Maj Échap"),
    );
    lignes.push(Entree::filet());
    let quitter = Superposition::Confirmer(Confirmer::Quitter(id));
    let suivi = etat.clone();
    lignes.push(
        Entree::action(format!("Quitter {nom}"), move |_, cx| {
            suivi.update(cx, |e, cx| e.ouvrir(quitter, cx));
        })
        .icone("sign-out")
        .danger(),
    );
    lignes
}

pub(crate) fn tout_lire(etat: &Entity<Etat>, serveur: IdServeur, cx: &mut App) {
    let salons = etat.read(cx).salons.iter().filter(|s| s.serveur == serveur).map(|s| s.id);
    let salons = salons.collect();
    marquer_lus(etat, salons, cx);
}

pub(crate) fn serveur(
    etat: &Entity<Etat>,
    id: IdServeur,
    a: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let lignes = entrees_serveur(etat, id, a, cx);
    menu::ouvrir_large(a, px(300.), lignes, window, cx);
}

/// Crée le même salon à côté de l'original.
fn dupliquer(etat: &Entity<Etat>, id: IdSalon, cx: &mut App) {
    let Some(salon) = etat.read(cx).salon(id).cloned() else { return };
    let demande = CreationSalon {
        nom: salon.nom.chars().take(32).chain(" (copie)".chars()).collect(),
        genre: salon.genre,
        categorie: salon.categorie,
        reserve_a: salon.reserve_a,
        places: salon.places,
    };
    match etat.read(cx).client.clone() {
        Some(client) => {
            let demande = client.creer_salon(salon.serveur, demande);
            super::envoyer(etat, demande, cx, |etat, salon| etat.ajouter_salon(salon));
        }
        None => etat.update(cx, |etat, cx| {
            super::operations::ajouter_salon(etat, salon.serveur, demande);
            cx.notify();
        }),
    }
}

pub(crate) fn entrees_salon(etat: &Entity<Etat>, id: IdSalon, cx: &App) -> Vec<Entree> {
    let lu = etat.read(cx);
    let Some(salon) = lu.salon(id).cloned() else { return Vec::new() };
    let admin = admin(lu, salon.serveur);
    let texte = salon.genre == GenreSalon::Texte;
    let dernier_texte = texte && lu.salons_de(salon.serveur, false).count() == 1;
    let cible = Cible::Salon(id);
    let muet = lu.reglage(cible).silence_jusqu_a.is_some_and(|fin| fin > dates::maintenant());
    let non_lus = lu.non_lus(id) > 0;
    let suivi = etat.clone();
    let mut lire =
        Entree::action("Marquer comme lu", move |_, cx| marquer_lus(&suivi, vec![id], cx))
            .icone("checks");
    if !non_lus {
        lire = lire.grisee("Tu as tout lu.");
    }
    let mut lignes = vec![
        lire,
        if muet {
            remettre_le_son(etat, cible)
        } else {
            Entree::sous_menu("Couper le son", durees(etat, cible))
                .icone("bell-slash")
                .large(px(232.))
        },
        Entree::sous_menu("Notifications", niveaux(etat, cible, cx)).icone("bell"),
        Entree::filet(),
        ouvrir(etat, "Inviter ici", salon.serveur, Superposition::Inviter).icone("user-plus"),
    ];
    let lien = format!("ondcord://salon/{}/{}", salon.serveur.0, id.0);
    lignes.push(
        Entree::action("Copier le lien", move |_, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(lien.clone()));
        })
        .icone("link"),
    );
    if !admin {
        return lignes;
    }
    let modifier = Superposition::ModifierSalon(id);
    lignes.push(Entree::filet());
    lignes.push(ouvrir(etat, "Modifier le salon", salon.serveur, modifier).icone("pencil-simple"));
    let suivi = etat.clone();
    lignes.push(Entree::action("Dupliquer", move |_, cx| dupliquer(&suivi, id, cx)).icone("copy"));
    let creer = Superposition::CreerSalonDans(salon.categorie, !texte);
    lignes.push(ouvrir(etat, "Créer un salon", salon.serveur, creer).icone("plus-circle"));
    lignes.push(Entree::filet());
    let supprimer = Superposition::Confirmer(Confirmer::Salon(id));
    let mut entree =
        ouvrir(etat, "Supprimer le salon", salon.serveur, supprimer).icone("trash").danger();
    if dernier_texte {
        entree = entree.grisee("Garde au moins un salon de discussion.");
    }
    lignes.push(entree);
    lignes
}

pub(crate) fn salon(
    etat: &Entity<Etat>,
    id: IdSalon,
    a: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let lignes = entrees_salon(etat, id, cx);
    menu::ouvrir_large(a, px(276.), lignes, window, cx);
}

pub(crate) fn categorie(
    etat: &Entity<Etat>,
    id: IdCategorie,
    a: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let lu = etat.read(cx);
    let Some(serveur) = lu.categories.iter().find(|c| c.id == id).map(|c| c.serveur) else {
        return;
    };
    if !admin(lu, serveur) {
        return;
    }
    let renommer = Superposition::NomCategorie(Some(id));
    let creer = Superposition::CreerSalonDans(Some(id), false);
    let supprimer = Superposition::Confirmer(Confirmer::Categorie(id));
    let lignes = vec![
        ouvrir(etat, "Renommer", serveur, renommer).icone("pencil-simple"),
        ouvrir(etat, "Créer un salon", serveur, creer).icone("plus-circle"),
        Entree::filet(),
        ouvrir(etat, "Supprimer la catégorie", serveur, supprimer).icone("trash").danger(),
    ];
    menu::ouvrir(a, lignes, window, cx);
}

/// Replie ou déplie, et s'en souvient.
pub(crate) fn replier(etat: &Entity<Etat>, id: IdCategorie, cx: &mut App) {
    preferences::modifier(cx, |p| {
        if !p.replies.remove(&id.0) {
            p.replies.insert(id.0);
        }
    });
    etat.update(cx, |_, cx| cx.notify());
}
