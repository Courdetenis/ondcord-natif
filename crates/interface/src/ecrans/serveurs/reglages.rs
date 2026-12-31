//! Réglages d'un serveur (maquette 39) : le rail, la colonne du serveur, puis la page.

use std::{cell::Cell, rc::Rc};

use client_reseau::{Client, Reponse};
use gpui_kit::{
    AnyElement, App, Context, Div, Entity, FocusHandle, FontWeight, KeyDownEvent, Pixels, Point,
    SharedString, Subscription, Window,
    base::{
        Button,
        input::{InputEvent, InputState},
    },
    canvas, div, img, point,
    prelude::*,
    px,
};
use protocole::{
    Ambiance, CreationSalon, GenreSalon, IdAutocollant, IdSalon, IdServeur, IdSon, IdUtilisateur,
    ModificationSalon, ModificationServeur, Presence, Role, Utilisateur,
    limites::{AUTOCOLLANTS_PAR_SERVEUR, SONS_PAR_SERVEUR},
};

use super::{
    choix::{ImageChoisie, ambiances, champ_texte, choisir_fichier, images},
    exemple::{Invitation, donnees},
    operations::{
        ImageLue, deplacer_salon, envoyer_image, lire_autocollant, lire_image, lire_son,
        nom_autocollant, nom_valide, supprimer_salon, supprimer_serveur,
    },
};
use crate::{
    branchement::{attendre, attendre_dans},
    composants::{
        menu::{self, Entree},
        *,
    },
    dates,
    ecrans::discussion::{Depot, Piece},
    etat::{Confirmer, Ecran, Etat, Superposition, icone_salon},
    jetons::{self, e},
    theme::{CouleurPad, contour, couleurs},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Ensemble,
    Salons,
    Membres,
    Bannis,
    Invitations,
    Soundboard,
    Autocollants,
    Supprimer,
    Quitter,
}

/// La place du bouton de rôle, notée au dessin pour y accrocher son menu.
#[derive(Clone, Default)]
struct Ancre(Rc<Cell<gpui_kit::Bounds<Pixels>>>);

impl Ancre {
    fn mesure(&self) -> impl IntoElement + use<> {
        let place = self.0.clone();
        canvas(move |b, _, _| place.set(b), |_, (), _, _| ()).absolute().size_full()
    }

    fn sous_le_role(&self) -> Point<Pixels> {
        let b = self.0.get();
        point(b.right() - px(232.), b.bottom() + e(2.))
    }
}

const PAGES: [(Page, &str, &str, CouleurPad); 6] = [
    (Page::Ensemble, "Présentation", "identification-card", CouleurPad::Saumon),
    (Page::Salons, "Salons", "hash", CouleurPad::Ciel),
    (Page::Membres, "Membres", "users", CouleurPad::Soleil),
    (Page::Autocollants, "Autocollants", "smiley", CouleurPad::Rose),
    (Page::Soundboard, "Soundboard", "music-notes", CouleurPad::Menthe),
    (Page::Invitations, "Invitations", "ticket", CouleurPad::Lavande),
];

/// Ce qui attend une confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AConfirmer {
    Salon(IdSalon),
    Son(IdSon),
    Autocollant(IdAutocollant),
}

/// Le salon qu'on fait glisser.
#[derive(Clone)]
struct Glisse {
    id: IdSalon,
    nom: SharedString,
}

impl Render for Glisse {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        racine(cx)
            .px(e(3.))
            .py(e(2.))
            .rounded(jetons::RAYON_LIGNE)
            .bg(c.b4)
            .shadow(vec![contour(c.accent, px(1.))])
            .child(self.nom.clone())
    }
}

pub struct ReglagesServeur {
    etat: Entity<Etat>,
    depot: Entity<Depot>,
    serveur: IdServeur,
    page: Page,
    focus: FocusHandle,
    nom: Entity<InputState>,
    image: ImageChoisie,
    nouveau_salon: Entity<InputState>,
    nouveau_vocal: bool,
    renomme: Option<IdSalon>,
    renommage: Entity<InputState>,
    a_confirmer: Option<AConfirmer>,
    confirmation: Entity<InputState>,
    erreur: Option<SharedString>,
    info: Option<SharedString>,
    /// Lues sur le serveur en ouvrant la page.
    invitations: Option<Vec<Invitation>>,
    /// Lus de même ; `None` : pas encore reçus.
    bannis: Option<Vec<Utilisateur>>,
    recherche: Entity<InputState>,
    _abonnements: [Subscription; 7],
}

impl ReglagesServeur {
    pub fn new(
        etat: Entity<Etat>,
        serveur: IdServeur,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let nom = champ_texte("Nom du serveur", window, cx);
        let nouveau_salon = champ_texte("Nom du salon", window, cx);
        let renommage = champ_texte("Nom du salon", window, cx);
        let confirmation = champ_texte("Nom du serveur", window, cx);
        let recherche = champ_texte("Chercher", window, cx);
        let (actuel, image) = etat.read(cx).serveur(serveur).map_or_else(
            || (String::new(), protocole::ImageServeur::Canape),
            |s| (s.nom.clone(), s.image.clone()),
        );
        nom.update(cx, |n, cx| n.set_value(actuel, window, cx));
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let entree = |e: &InputEvent| matches!(e, InputEvent::PressEnter { .. });
        // Les images des autocollants arrivent par lui.
        let depot = Depot::de(&etat, cx);
        let _abonnements = [
            cx.observe(&depot, |_, _, cx| cx.notify()),
            cx.observe(&etat, |vue: &mut Self, etat, cx| {
                // Un code a pu être créé dans la fenêtre d'invitation.
                if matches!(
                    etat.read(cx).superposition,
                    Some(Superposition::Inviter | Superposition::Confirmer(_))
                ) {
                    (vue.invitations, vue.bannis) = (None, None);
                } else if vue.page == Page::Invitations && vue.invitations.is_none() {
                    vue.lire_invitations(cx);
                } else if vue.page == Page::Bannis && vue.bannis.is_none() && vue.erreur.is_none() {
                    vue.lire_bannis(cx);
                }
                cx.notify();
            }),
            cx.observe(&recherche, |_, _, cx| cx.notify()),
            cx.subscribe(&nom, move |vue, _, e, cx| {
                if entree(e) {
                    vue.enregistrer_nom(cx);
                }
                cx.notify();
            }),
            cx.subscribe_in(&nouveau_salon, window, move |vue, _, e, window, cx| {
                if entree(e) {
                    vue.ajouter(window, cx);
                }
                cx.notify();
            }),
            cx.subscribe(&renommage, move |vue, _, e, cx| {
                if entree(e) {
                    vue.renommer(cx);
                }
                cx.notify();
            }),
            cx.subscribe(&confirmation, move |vue, _, e, cx| {
                if entree(e) {
                    vue.supprimer(cx);
                }
                cx.notify();
            }),
        ];
        Self {
            etat,
            depot,
            serveur,
            page: Page::Ensemble,
            focus,
            nom,
            image: ImageChoisie::new(image),
            nouveau_salon,
            nouveau_vocal: false,
            renomme: None,
            renommage,
            a_confirmer: None,
            confirmation,
            erreur: None,
            info: None,
            invitations: None,
            bannis: None,
            recherche,
            _abonnements,
        }
    }

    fn aller_page(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        (self.erreur, self.info, self.a_confirmer, self.renomme) = (None, None, None, None);
        match page {
            Page::Invitations => self.lire_invitations(cx),
            Page::Bannis => self.lire_bannis(cx),
            _ => {}
        }
        cx.notify();
    }

    fn client(&self, cx: &App) -> Option<Client> {
        self.etat.read(cx).client.clone()
    }

    /// Lance une action ; l'échec s'affiche dans la page, l'effet revient par un événement.
    fn demander<T: 'static>(
        &mut self,
        demande: Reponse<T>,
        cx: &mut Context<Self>,
        reussi: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        (self.erreur, self.info) = (None, None);
        cx.notify();
        attendre(demande, cx, |vue, reponse, cx| match reponse {
            Ok(valeur) => reussi(vue, valeur, cx),
            Err(erreur) => vue.erreur = Some(erreur),
        });
    }

    fn lire_invitations(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client(cx) else { return };
        // Vide pendant la lecture : évite de la relancer.
        self.invitations.get_or_insert_default();
        self.demander(client.invitations(self.serveur), cx, |vue, liste, _| {
            vue.invitations = Some(liste.into_iter().map(Into::into).collect());
        });
    }

    fn lire_bannis(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client(cx) else { return };
        self.bannis = None;
        self.demander(client.bannis(self.serveur), cx, |vue, liste, _| vue.bannis = Some(liste));
    }

    fn readmettre(&mut self, id: IdUtilisateur, cx: &mut Context<Self>) {
        let serveur = self.serveur;
        if let Some(client) = self.client(cx) {
            return self.demander(client.bannir(serveur, id, false), cx, |vue, (), cx| {
                vue.lire_bannis(cx);
            });
        }
        donnees(serveur, cx).bannis.retain(|b| *b != id);
        cx.notify();
    }

    /// Mon rôle ici : décide de ce qui est proposé. Le serveur vérifiera de son côté.
    fn mon_role(&self, cx: &mut App) -> Role {
        let etat = self.etat.read(cx);
        etat.role(self.serveur, etat.moi).unwrap_or(Role::Membre)
    }

    fn modifier_serveur(&mut self, demande: ModificationServeur, cx: &mut Context<Self>) {
        let id = self.serveur;
        if let Some(client) = self.client(cx) {
            let renomme = demande.nom.is_some();
            return self.demander(client.modifier_serveur(id, demande), cx, move |v, (), _| {
                v.info = renomme.then(|| "Nom enregistré.".into());
            });
        }
        self.etat.update(cx, |etat, cx| {
            if let Some(s) = etat.serveurs.iter_mut().find(|s| s.id == id) {
                let ModificationServeur { nom, image, ambiance } = demande;
                s.nom = nom.unwrap_or_else(|| s.nom.clone());
                s.image = image.unwrap_or_else(|| s.image.clone());
                s.ambiance = ambiance.unwrap_or(s.ambiance);
                cx.notify();
            }
        });
    }

    fn enregistrer_nom(&mut self, cx: &mut Context<Self>) {
        match nom_valide(&self.nom.read(cx).value()) {
            Ok(nom) => {
                let reel = self.client(cx).is_some();
                let demande = ModificationServeur { nom: Some(nom), ..Default::default() };
                self.modifier_serveur(demande, cx);
                if !reel {
                    (self.erreur, self.info) = (None, Some("Nom enregistré.".into()));
                }
            }
            Err(erreur) => (self.erreur, self.info) = (Some(erreur.into()), None),
        }
        cx.notify();
    }

    fn ajouter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match nom_valide(&self.nouveau_salon.read(cx).value()) {
            Ok(nom) => {
                let (serveur, vocal) = (self.serveur, self.nouveau_vocal);
                let genre = if vocal {
                    GenreSalon::Vocal { decor: protocole::Decor::Salon }
                } else {
                    GenreSalon::Texte
                };
                if let Some(client) = self.client(cx) {
                    self.erreur = None;
                    let saisi = self.nouveau_salon.read(cx).value();
                    let demande = client.creer_salon(
                        serveur,
                        CreationSalon {
                            nom,
                            genre,
                            categorie: None,
                            reserve_a: None,
                            places: None,
                        },
                    );
                    return attendre_dans(demande, window, cx, move |v, reponse, window, cx| {
                        match reponse {
                            Ok(salon) => {
                                v.etat.update(cx, |etat, _| etat.ajouter_salon(salon));
                                v.nouveau_salon.update(cx, |n, cx| {
                                    // Le nom suivant est peut-être déjà en cours de frappe.
                                    if n.value() == saisi {
                                        n.set_value("", window, cx);
                                    }
                                });
                            }
                            Err(erreur) => v.erreur = Some(erreur),
                        }
                    });
                }
                self.etat.update(cx, |etat, cx| {
                    let salon = super::operations::simple(nom, genre);
                    super::operations::ajouter_salon(etat, serveur, salon);
                    cx.notify();
                });
                self.nouveau_salon.update(cx, |n, cx| n.set_value("", window, cx));
                self.erreur = None;
            }
            Err(erreur) => self.erreur = Some(erreur.into()),
        }
        cx.notify();
    }

    fn renommer(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.renomme else { return };
        match nom_valide(&self.renommage.read(cx).value()) {
            Ok(nom) if self.client(cx).is_some() => {
                let Some(client) = self.client(cx) else { return };
                let demande = ModificationSalon { nom: Some(nom), ..Default::default() };
                self.demander(client.modifier_salon(id, demande), cx, move |v, (), _| {
                    if v.renomme == Some(id) {
                        v.renomme = None;
                    }
                });
            }
            Ok(nom) => {
                self.etat.update(cx, |etat, cx| {
                    if let Some(s) = etat.salons.iter_mut().find(|s| s.id == id) {
                        s.nom = nom;
                        cx.notify();
                    }
                });
                (self.renomme, self.erreur) = (None, None);
            }
            Err(erreur) => self.erreur = Some(erreur.into()),
        }
        cx.notify();
    }

    fn supprimer(&mut self, cx: &mut Context<Self>) {
        let id = self.serveur;
        let nom = self.etat.read(cx).serveur(id).map(|s| s.nom.clone()).unwrap_or_default();
        if self.mon_role(cx) != Role::Proprietaire || self.confirmation.read(cx).value() != nom {
            return;
        }
        if let Some(client) = self.client(cx) {
            // L'événement du serveur fait quitter cette page.
            return self.demander(client.supprimer_serveur(id), cx, |_, (), _| {});
        }
        self.etat.update(cx, |etat, cx| {
            supprimer_serveur(etat, id);
            let salon = etat.salons_de(etat.serveur, false).next().map(|s| s.id);
            etat.aller(salon.map_or(Ecran::Amis, Ecran::Texte), cx);
        });
    }

    fn quitter(&mut self, cx: &mut Context<Self>) {
        let moi = self.etat.read(cx).moi;
        if let Some(client) = self.client(cx) {
            self.demander(client.retirer_membre(self.serveur, moi), cx, |_, (), _| {});
        }
    }

    fn changer_role(&mut self, id: IdUtilisateur, role: Role, cx: &mut Context<Self>) {
        let serveur = self.serveur;
        if let Some(client) = self.client(cx) {
            return self.demander(client.changer_role(serveur, id, role), cx, |_, (), _| {});
        }
        self.etat.update(cx, |etat, cx| {
            let mut membres = etat.membres.iter_mut();
            if let Some(m) = membres.find(|m| m.serveur == serveur && m.utilisateur == id) {
                m.role = role;
            }
            cx.notify();
        });
    }

    fn deplacer(&mut self, id: IdSalon, cible: IdSalon, cx: &mut Context<Self>) {
        let Some(client) = self.client(cx) else {
            return self.etat.update(cx, |etat, cx| {
                deplacer_salon(&mut etat.salons, id, cible);
                cx.notify();
            });
        };
        let mut salons = self.etat.read(cx).salons.clone();
        deplacer_salon(&mut salons, id, cible);
        salons.retain(|s| s.serveur == self.serveur);
        let groupes = self.etat.read(cx).groupes(self.serveur, &salons);
        self.demander(client.ordonner_salons(self.serveur, groupes), cx, |_, (), _| {});
    }

    fn retirer_salon(&mut self, id: IdSalon, cx: &mut Context<Self>) {
        self.a_confirmer = None;
        if let Some(client) = self.client(cx) {
            return self.demander(client.supprimer_salon(id), cx, |_, (), _| {});
        }
        self.erreur = self
            .etat
            .update(cx, |etat, cx| {
                cx.notify();
                supprimer_salon(etat, id)
            })
            .err()
            .map(Into::into);
        cx.notify();
    }

    fn colonne(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let serveur = self.serveur;
        let lu = self.etat.read(cx).serveur(serveur);
        let feu = lu.is_some_and(|s| matches!(s.image, protocole::ImageServeur::Feu));
        let nom = lu.map(|s| s.nom.clone()).unwrap_or_default();
        let ligne =
            |page, nom: &'static str, dessin, couleur: gpui_kit::Hsla, cx: &mut Context<Self>| {
                LigneSalon::new(nom, dessin, nom)
                    .tuile(couleur)
                    .selectionnee(self.page == page)
                    .on_click({
                        let vue = cx.entity();
                        move |_, _, cx| vue.update(cx, |v, cx| v.aller_page(page, cx))
                    })
                    .into_any_element()
            };
        let mut lignes: Vec<AnyElement> = PAGES
            .into_iter()
            .map(|(page, nom, dessin, couleur)| ligne(page, nom, dessin, couleur.couleur(), cx))
            .collect();
        if self.mon_role(cx) >= Role::Administrateur {
            let couleur = CouleurPad::Saumon.couleur();
            lignes.push(ligne(Page::Bannis, "Bannis", "prohibit", couleur, cx));
        }
        if self.mon_role(cx) == Role::Proprietaire {
            lignes.push(div().h(e(4.)).flex_none().into_any_element());
            lignes.push(ligne(Page::Supprimer, "Supprimer le serveur", "trash", c.danger, cx));
        } else {
            lignes.push(div().h(e(4.)).flex_none().into_any_element());
            lignes.push(ligne(Page::Quitter, "Quitter le serveur", "sign-out", c.danger, cx));
        }
        let pied = crate::application::pied(&self.etat, window, cx);
        let suivi = self.etat.clone();
        ColonneSalons::new(nom)
            .banniere(if feu {
                crate::etat::png!("serveurs/ban-fire.png")
            } else {
                crate::etat::png!("serveurs/ban-couch.png")
            })
            .menu(move |_, window, cx| {
                let a = point(jetons::RAIL + e(2.), jetons::BARRE_TITRE + e(26.));
                super::menus::serveur(&suivi, serveur, a, window, cx);
            })
            .children(lignes)
            .pied(pied)
    }

    fn ensemble(&self, admin: bool, cx: &mut Context<Self>) -> Div {
        let ambiance =
            self.etat.read(cx).serveur(self.serveur).map_or_else(Ambiance::default, |s| s.ambiance);
        let page = div().flex().flex_col();
        if !admin {
            return page.child(vide("Seuls les administrateurs changent le serveur.", cx));
        }
        page.child(libelle("Nom"))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(e(2.))
                    .child(div().flex_1().child(Champ::new(&self.nom).erreur(self.erreur.clone())))
                    .child(
                        div().py(px(2.)).child(
                            Bouton::new("enregistrer", "Enregistrer")
                                .principal()
                                .grand()
                                .on_click(cx.listener(|v, _, _, cx| v.enregistrer_nom(cx))),
                        ),
                    ),
            )
            .child(libelle("Image"))
            .child(images(
                &self.image,
                |v: &mut Self, image, cx| {
                    v.erreur = image.erreur.clone();
                    if image.erreur.is_none() {
                        let (choix, envoyee) = (image.image.clone(), image.envoyee.clone());
                        v.image = image;
                        v.changer_image(choix, envoyee, cx);
                    }
                    cx.notify();
                },
                cx,
            ))
            .child(libelle("Ambiance"))
            .child(ambiances(
                ambiance,
                |v: &mut Self, ambiance, _, cx| {
                    let ambiance = Some(ambiance);
                    v.modifier_serveur(ModificationServeur { ambiance, ..Default::default() }, cx);
                    cx.notify();
                },
                cx,
            ))
    }

    fn changer_image(
        &mut self,
        image: protocole::ImageServeur,
        envoyee: Option<std::sync::Arc<ImageLue>>,
        cx: &mut Context<Self>,
    ) {
        let Some(client) = self.client(cx) else {
            let image = Some(image);
            return self.modifier_serveur(ModificationServeur { image, ..Default::default() }, cx);
        };
        let id = self.serveur;
        let demande = async move {
            let image = Some(envoyer_image(&client, image, envoyee).await?);
            client.modifier_serveur(id, ModificationServeur { image, ..Default::default() }).await
        };
        self.demander(Box::pin(demande), cx, |_, (), _| {});
    }

    fn ligne_salon(&self, id: IdSalon, admin: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let Some(salon) = self.etat.read(cx).salon(id).cloned() else {
            return div().into_any_element();
        };
        let freres: Vec<IdSalon> = self
            .etat
            .read(cx)
            .salons_de(self.serveur, salon.genre != GenreSalon::Texte)
            .map(|s| s.id)
            .collect();
        let rang = freres.iter().position(|s| *s == id).unwrap_or(0);
        let cle = id.0 as usize;
        let vue = cx.entity();
        let bouger = |cible: Option<IdSalon>| {
            let vue = vue.clone();
            move |_: &gpui_kit::ClickEvent, _: &mut Window, cx: &mut App| {
                if let Some(cible) = cible {
                    vue.update(cx, |v, cx| v.deplacer(id, cible, cx));
                }
            }
        };
        let base = rangee(cx)
            .child(icone("dots-six-vertical", c.discret))
            .child(icone(icone_salon(&salon), c.secondaire));
        let nom: SharedString = salon.nom.clone().into();
        if self.renomme == Some(id) {
            return base
                .child(div().flex_1().child(Champ::new(&self.renommage)))
                .child(
                    Bouton::new(("ok", cle), "Enregistrer")
                        .principal()
                        .on_click(cx.listener(|v, _, _, cx| v.renommer(cx))),
                )
                .into_any_element();
        }
        let base = base.child(div().flex_1().min_w_0().truncate().child(nom.clone()));
        if !admin {
            return base.into_any_element();
        }
        if self.a_confirmer == Some(AConfirmer::Salon(id)) {
            return base
                .child(div().text_color(c.secondaire).child("Messages perdus."))
                .child(Bouton::new(("non", cle), "Garder").on_click(cx.listener(|v, _, _, cx| {
                    v.a_confirmer = None;
                    cx.notify();
                })))
                .child(
                    Bouton::new(("oui", cle), "Supprimer")
                        .danger()
                        .on_click(cx.listener(move |v, _, _, cx| v.retirer_salon(id, cx))),
                )
                .into_any_element();
        }
        let glisse = Glisse { id, nom };
        base.child(
            BoutonIcone::new(("haut", cle), "caret-up", "Monter")
                .on_click(bouger(rang.checked_sub(1).and_then(|r| freres.get(r)).copied())),
        )
        .child(
            BoutonIcone::new(("bas", cle), "caret-down", "Descendre")
                .on_click(bouger(freres.get(rang + 1).copied())),
        )
        .child(BoutonIcone::new(("renommer", cle), "pencil-simple", "Renommer").on_click({
            let vue = cx.entity();
            move |_, window, cx| {
                vue.update(cx, |v, cx| {
                    v.renomme = Some(id);
                    let nom = v.etat.read(cx).salon(id).map(|s| s.nom.clone()).unwrap_or_default();
                    v.renommage.update(cx, |r, cx| r.set_value(nom, window, cx));
                    window.focus(&gpui_kit::Focusable::focus_handle(&v.renommage, cx), cx);
                    cx.notify();
                });
            }
        }))
        .child(BoutonIcone::new(("supprimer", cle), "trash", "Supprimer").on_click(cx.listener(
            move |v, _, _, cx| {
                v.a_confirmer = Some(AConfirmer::Salon(id));
                cx.notify();
            },
        )))
        .id(("salon", cle))
        .cursor_grab()
        .on_drag(glisse, |g, _, _, cx| cx.new(|_| g.clone()))
        .drag_over::<Glisse>(move |s, _, _, _| s.bg(c.b4))
        .on_drop(cx.listener(move |v, g: &Glisse, _, cx| {
            v.deplacer(g.id, id, cx);
        }))
        .into_any_element()
    }

    fn salons(&self, admin: bool, cx: &mut Context<Self>) -> Div {
        let mut page = div().flex().flex_col();
        for (titre, vocaux) in [("Discussions", false), ("Vocaux", true)] {
            let ids: Vec<IdSalon> =
                self.etat.read(cx).salons_de(self.serveur, vocaux).map(|s| s.id).collect();
            page = page.child(libelle(titre));
            if ids.is_empty() {
                page = page.child(vide("Aucun salon.", cx));
            }
            for id in ids {
                page = page.child(self.ligne_salon(id, admin, cx));
            }
        }
        if !admin {
            return page;
        }
        let vue = cx.entity();
        page.child(libelle("Nouveau salon"))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(e(2.))
                    .child(
                        div().py(px(2.)).child(
                            Segmente::new(
                                "genre",
                                ["Texte", "Vocal"],
                                usize::from(self.nouveau_vocal),
                            )
                            .on_change(move |i, _, cx| {
                                vue.update(cx, |v, cx| {
                                    v.nouveau_vocal = i == 1;
                                    cx.notify();
                                });
                            }),
                        ),
                    )
                    .child(div().flex_1().child(Champ::new(&self.nouveau_salon)))
                    .child(
                        div().py(px(2.)).child(
                            Bouton::new("ajouter", "Créer")
                                .principal()
                                .grand()
                                .on_click(cx.listener(|v, _, window, cx| v.ajouter(window, cx))),
                        ),
                    ),
            )
            .children(self.erreur.clone().map(|e| erreur(e, cx)))
    }

    /// Ce que mon rôle permet de faire à cette personne (maquette 39).
    fn menu_membre(
        &self,
        id: IdUtilisateur,
        a: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let serveur = self.serveur;
        let mon_role = self.mon_role(cx);
        let etat = self.etat.read(cx);
        let Some(son_role) = etat.role(serveur, id) else { return };
        if id == etat.moi || mon_role <= son_role || mon_role < Role::Administrateur {
            return;
        }
        let nom = etat.nom(id);
        let vue = cx.entity();
        let proprietaire = mon_role == Role::Proprietaire;
        let confirmer = |quoi: Confirmer| {
            let etat = self.etat.clone();
            move |_: &mut Window, cx: &mut App| {
                etat.update(cx, |e, cx| e.ouvrir(Superposition::Confirmer(quoi), cx));
            }
        };
        let mut lignes = Vec::new();
        if proprietaire {
            for (role, texte, detail) in [
                (Role::Administrateur, "Admin", "Gère salons, sons et membres"),
                (Role::Membre, "Membre", "Parle, écrit, ajoute des sons"),
            ] {
                let vue = vue.clone();
                let entree = Entree::action(texte, move |_, cx| {
                    vue.update(cx, |v, cx| v.changer_role(id, role, cx));
                });
                lignes.push(entree.radio(son_role == role).detail(detail));
            }
            lignes.push(Entree::filet());
            let donner = confirmer(Confirmer::Proprietaire(serveur, id));
            lignes.push(Entree::action("Donner la propriété", donner).icone("crown"));
        }
        let exclure = confirmer(Confirmer::Exclure(serveur, id));
        lignes.push(Entree::action(format!("Exclure {nom}"), exclure).icone("user-minus").danger());
        let bannir = confirmer(Confirmer::Bannir(serveur, id));
        lignes.push(Entree::action(format!("Bannir {nom}"), bannir).icone("prohibit").danger());
        menu::ouvrir_large(a, px(284.), lignes, window, cx);
    }

    fn membres(&self, role: Role, window: &Window, cx: &mut Context<Self>) -> Div {
        let c = couleurs(cx);
        let cherche = self.recherche.read(cx).value().to_lowercase();
        let (moi, total, membres) = {
            let etat = self.etat.read(cx);
            let ici = etat.membres.iter().filter(|m| m.serveur == self.serveur);
            let total = ici.clone().count();
            let mut membres: Vec<_> = ici
                .filter(|m| etat.nom(m.utilisateur).to_lowercase().contains(&cherche))
                .map(|m| (m.utilisateur, m.role, m.arrive_le))
                .collect();
            membres.sort_by_key(|(_, role, arrive)| (std::cmp::Reverse(*role), *arrive));
            (etat.moi, total, membres)
        };
        let colonnes =
            |arrivee: AnyElement, vu: AnyElement, son_role: AnyElement, fin: AnyElement| {
                [
                    div().w(e(45.)).flex_none().child(arrivee),
                    div().w(e(45.)).flex_none().child(vu),
                    div().w(e(38.)).flex_none().child(son_role),
                    div().w(e(9.)).flex_none().flex().justify_end().child(fin),
                ]
            };
        let mot = |texte: &'static str| texte.into_any_element();
        let entete = div()
            .flex()
            .items_center()
            .h(e(10.))
            .border_b_1()
            .border_color(c.filet)
            .taille(jetons::TEXTE_SECONDAIRE)
            .text_color(c.discret)
            .child(
                div().flex_1().child(format!("{total} membre{}", if total > 1 { "s" } else { "" })),
            )
            .children(colonnes(mot("Arrivée"), mot("Vu"), mot("Rôle"), mot("")));
        let mut page = div().flex().flex_col().child(entete);
        if membres.is_empty() {
            page = page.child(vide("Personne à ce nom.", cx));
        }
        for (id, son_role, arrive) in membres {
            let (nom, avatar) = self
                .etat
                .update(cx, |etat, cx| (etat.nom(id), etat.avatar(id, e(10.), false, window, cx)));
            let cle = id.0 as usize;
            let utilisateur = self.etat.read(cx).utilisateur(id);
            let vu = match utilisateur.map(|u| (u.presence, u.vu_le)) {
                Some((Presence::EnLigne | Presence::Absent | Presence::NePasDeranger, _)) => {
                    "Maintenant".to_string()
                }
                Some((_, Some(quand))) => dates::jour(quand),
                _ => "Hors ligne".to_string(),
            };
            let arrivee = if arrive > 0 { dates::date(arrive) } else { "Inconnue".into() };
            let pastille = match son_role {
                Role::Proprietaire => c.voix,
                Role::Administrateur => c.accent,
                Role::Membre => CouleurPad::Ciel.couleur(),
            };
            let nom_role = match son_role {
                Role::Proprietaire => "Propriétaire",
                Role::Administrateur => "Admin",
                Role::Membre => "Membre",
            };
            let gerable = id != moi && role > son_role && role >= Role::Administrateur;
            let halo = c.halo(c.b2, c.texte);
            // Le menu s'ouvre sous le bouton, à la souris comme au clavier.
            let ancre = Ancre::default();
            let bouton_role = Button::new(("role", cle))
                .relative()
                .child(ancre.mesure())
                .accessibility_label(format!("Rôle de {nom} : {nom_role}"))
                .disabled(!gerable)
                .flex()
                .justify_start()
                .gap(e(2.))
                .w(e(37.))
                .h(jetons::CONTROLE)
                .px(e(2.5))
                .rounded(jetons::RAYON_SEGMENT)
                .bg(c.b3)
                .focus_visible(|s| s.shadow(halo))
                .child(div().size(e(2.5)).rounded_full().bg(pastille))
                .child(div().flex_1().child(nom_role))
                .when(son_role == Role::Proprietaire, |b| {
                    b.child(icone_pleine("crown", c.voix).size(e(4.)))
                })
                .when(gerable, |b| {
                    b.cursor_pointer().child(icone("caret-down", c.texte).size(e(4.)))
                })
                .on_click(cx.listener({
                    let ancre = ancre.clone();
                    move |v, _, window, cx| v.menu_membre(id, ancre.sous_le_role(), window, cx)
                }));
            let points = if gerable {
                BoutonIcone::new(("plus", cle), "dots-three-vertical", "Actions")
                    .on_click({
                        let vue = cx.entity();
                        move |_, window, cx| {
                            let a = ancre.sous_le_role();
                            vue.update(cx, |v, cx| v.menu_membre(id, a, window, cx));
                        }
                    })
                    .into_any_element()
            } else {
                div().into_any_element()
            };
            let pseudo = format!("@{}", nom.to_lowercase());
            page = page.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(e(16.))
                    .border_b_1()
                    .border_color(c.filet)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .gap(e(3.5))
                            .child(Avatar::new(e(10.), avatar))
                            .child(
                                div()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .truncate()
                                            .child(nom),
                                    )
                                    .child(
                                        div()
                                            .taille(jetons::TEXTE_SECONDAIRE)
                                            .text_color(c.secondaire)
                                            .truncate()
                                            .child(pseudo),
                                    ),
                            ),
                    )
                    .children(colonnes(
                        arrivee.into_any_element(),
                        vu.into_any_element(),
                        bouton_role.into_any_element(),
                        points,
                    )),
            );
        }
        page
    }

    fn page_bannis(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let c = couleurs(cx);
        let bannis: Option<Vec<IdUtilisateur>> = match self.client(cx) {
            Some(_) => self.bannis.as_ref().map(|b| b.iter().map(|u| u.id).collect()),
            None => Some(donnees(self.serveur, cx).bannis.clone()),
        };
        let page = div().flex().flex_col();
        let Some(bannis) = bannis else {
            if self.erreur.is_some() {
                return page.child(
                    div().flex().child(
                        Bouton::new("relire-bannis", "Réessayer")
                            .on_click(cx.listener(|v, _, _, cx| v.lire_bannis(cx))),
                    ),
                );
            }
            return page.child(vide("Chargement…", cx));
        };
        if bannis.is_empty() {
            return page.child(vide("Personne n'est banni.", cx));
        }
        let mut page = page;
        for id in bannis {
            // Un banni n'est plus forcément connu : la réponse du serveur porte son pseudo.
            let recu = self.bannis.iter().flatten().find(|u| u.id == id).map(|u| u.pseudo.clone());
            let (nom, avatar) = self
                .etat
                .update(cx, |etat, cx| (etat.nom(id), etat.avatar(id, e(8.), false, window, cx)));
            let nom = recu.map_or(nom, SharedString::from);
            page = page.child(
                rangee(cx)
                    .child(Avatar::new(e(8.), avatar))
                    .child(div().flex_1().min_w_0().truncate().text_color(c.texte).child(nom))
                    .child(
                        Bouton::new(("readmettre", id.0 as usize), "Réadmettre")
                            .on_click(cx.listener(move |v, _, _, cx| v.readmettre(id, cx))),
                    ),
            );
        }
        page
    }

    fn invitations(&self, admin: bool, cx: &mut Context<Self>) -> Div {
        let c = couleurs(cx);
        let invitations = match self.client(cx) {
            Some(_) => self.invitations.clone().unwrap_or_default(),
            None => donnees(self.serveur, cx).invitations.clone(),
        };
        let mut page = div().flex().flex_col();
        if invitations.is_empty() {
            page = page.child(vide("Aucune invitation active.", cx));
        }
        for (i, invitation) in invitations.into_iter().enumerate() {
            let code = invitation.code.clone();
            let par = self.etat.read(cx).nom(invitation.par);
            let reste = invitation
                .utilisations
                .map_or("sans limite".to_string(), |n| format!("{n} utilisations"));
            let copier = code.clone();
            page = page.child(
                rangee(cx)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(code.clone()))
                            .child(
                                div()
                                    .taille(jetons::TEXTE_SECONDAIRE)
                                    .text_color(c.secondaire)
                                    .child(format!("Par {par}, {}, {reste}", invitation.duree)),
                            ),
                    )
                    .child(BoutonIcone::new(("copier", i), "copy", "Copier le code").on_click(
                        cx.listener(move |v, _, _, cx| {
                            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
                                copier.to_string(),
                            ));
                            v.info = Some("Code copié.".into());
                            cx.notify();
                        }),
                    ))
                    .when(admin, |l| {
                        l.child(BoutonIcone::new(("revoquer", i), "trash", "Révoquer").on_click(
                            cx.listener(move |v, _, _, cx| {
                                let Some(client) = v.client(cx) else {
                                    donnees(v.serveur, cx).invitations.retain(|i| i.code != code);
                                    v.info = None;
                                    return cx.notify();
                                };
                                let (demande, code) =
                                    (client.supprimer_invitation(&code), code.clone());
                                v.demander(demande, cx, move |v, (), _| {
                                    v.invitations
                                        .get_or_insert_default()
                                        .retain(|i| i.code != code);
                                });
                            }),
                        ))
                    }),
            );
        }
        page.child(div().flex().mt(e(4.)).child(
            Bouton::new("inviter", "Inviter des amis").principal().on_click(cx.listener(
                |v, _, _, cx| {
                    let serveur = v.serveur;
                    v.etat.update(cx, |etat, cx| {
                        etat.serveur = serveur;
                        etat.ouvrir(Superposition::Inviter, cx);
                    });
                },
            )),
        ))
    }

    /// Les sons du serveur. S'ajoutent dans la même fenêtre que depuis le salon vocal.
    fn sons_recus(&self, cx: &mut Context<Self>) -> Div {
        let c = couleurs(cx);
        let lu = self.etat.read(cx);
        let sons: Vec<_> = lu
            .sons_de(self.serveur)
            .map(|s| {
                (
                    s.id,
                    s.nom.clone(),
                    lu.nom(s.ajoute_par),
                    lu.peut_retirer(s.serveur, s.ajoute_par),
                )
            })
            .collect();
        let etat = self.etat.clone();
        let ajouter = Bouton::new("son-ajouter", "Ajouter un son")
            .principal()
            .desactive(sons.len() >= SONS_PAR_SERVEUR)
            .on_click(move |_, _, cx| {
                etat.update(cx, |etat, cx| etat.ouvrir(Superposition::AjoutSon, cx));
            });
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(e(3.))
                    .text_color(c.secondaire)
                    .child(format!("{} / {SONS_PAR_SERVEUR} sons", sons.len())),
            )
            .when(sons.is_empty(), |d| d.child(vide("Aucun son pour l'instant.", cx)))
            .children(sons.into_iter().map(|(id, nom, par, retirer)| {
                let ligne = rangee(cx)
                    .child(icone("music-note", c.secondaire))
                    .child(div().flex_1().min_w_0().truncate().child(nom.clone()))
                    .child(div().flex_none().text_color(c.discret).child(par));
                if !retirer {
                    return ligne;
                }
                let cle = id.0 as usize;
                if self.a_confirmer != Some(AConfirmer::Son(id)) {
                    let nom = format!("Supprimer « {nom} »");
                    return ligne.child(BoutonIcone::new(("son", cle), "trash", nom).on_click(
                        cx.listener(move |v, _, _, cx| {
                            v.a_confirmer = Some(AConfirmer::Son(id));
                            cx.notify();
                        }),
                    ));
                }
                ligne
                    .child(Bouton::new(("garder-son", cle), "Garder").on_click(cx.listener(
                        |v, _, _, cx| {
                            v.a_confirmer = None;
                            cx.notify();
                        },
                    )))
                    .child(Bouton::new(("oui-son", cle), "Supprimer").danger().on_click(
                        cx.listener(move |v, _, _, cx| {
                            v.a_confirmer = None;
                            if let Some(client) = v.client(cx) {
                                v.demander(client.supprimer_son(id), cx, |_, (), _| {});
                            }
                        }),
                    ))
            }))
            .child(div().flex().mt(e(4.)).child(ajouter))
    }

    fn soundboard(&self, admin: bool, cx: &mut Context<Self>) -> Div {
        let c = couleurs(cx);
        let sons = donnees(self.serveur, cx).sons.clone();
        let total = sons.len();
        let mut page = div().flex().flex_col().child(
            div()
                .mb(e(3.))
                .text_color(c.secondaire)
                .child(format!("{total} / {SONS_PAR_SERVEUR} sons")),
        );
        if sons.is_empty() {
            page = page.child(vide("Aucun son pour l'instant.", cx));
        }
        for (i, son) in sons.into_iter().enumerate() {
            page = page.child(
                rangee(cx)
                    .child(icone("music-note", c.secondaire))
                    .child(div().flex_1().min_w_0().truncate().child(son))
                    .when(admin, |l| {
                        l.child(BoutonIcone::new(("son", i), "trash", "Supprimer").on_click(
                            cx.listener(move |v, _, _, cx| {
                                let sons = &mut donnees(v.serveur, cx).sons;
                                if i < sons.len() {
                                    sons.remove(i);
                                }
                                cx.notify();
                            }),
                        ))
                    }),
            );
        }
        let plein = total >= SONS_PAR_SERVEUR;
        page.child(div().flex().mt(e(4.)).child(
            Bouton::new("son-ajouter", "Ajouter un son").principal().desactive(plein).on_click(
                cx.listener(|v, _, _, cx| {
                    v.erreur = None;
                    choisir_fichier(
                        lire_son,
                        |v: &mut Self, lu, nom, cx| match lu {
                            Ok(()) => donnees(v.serveur, cx).sons.push(nom),
                            Err(e) => v.erreur = Some(e.into()),
                        },
                        cx,
                    );
                }),
            ),
        ))
        .children(self.erreur.clone().map(|e| erreur(e, cx)))
    }

    /// Ceux que le serveur connaît. Un membre en ajoute, et retire les siens.
    fn autocollants_recus(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let c = couleurs(cx);
        let lu = self.etat.read(cx);
        let autocollants: Vec<_> = lu
            .autocollants
            .iter()
            .filter(|a| a.serveur == self.serveur)
            .map(|a| (a.clone(), lu.peut_retirer(a.serveur, a.ajoute_par)))
            .collect();
        let nombre = autocollants.len();
        let cote = (f32::from(e(24.)) * window.scale_factor()).ceil() as u32;
        let mut grille = div().flex().flex_wrap().gap(e(3.));
        for (a, retirer) in autocollants {
            let (id, cle) = (a.id, a.id.0 as usize);
            let piece = Piece::autocollant(&a.nom, &a.fichier, (a.largeur, a.hauteur));
            let image = self.depot.update(cx, |d, cx| d.joint(&piece, cote, cx));
            let case =
                tuile(cx)
                    .child(div().size(e(24.)).children(image.ok().flatten().map(|image| {
                        ImageAnimee::new(image, px(0.), gpui_kit::ObjectFit::Contain)
                    })))
                    .child(div().w_full().truncate().text_center().child(a.nom.clone()));
            grille = grille.child(if !retirer {
                case
            } else if self.a_confirmer != Some(AConfirmer::Autocollant(id)) {
                let nom = format!("Supprimer « {} »", a.nom);
                case.child(BoutonIcone::new(("collant", cle), "trash", nom).on_click(cx.listener(
                    move |v, _, _, cx| {
                        v.a_confirmer = Some(AConfirmer::Autocollant(id));
                        cx.notify();
                    },
                )))
            } else {
                case.child(Bouton::new(("oui-collant", cle), "Supprimer").danger().on_click(
                    cx.listener(move |v, _, _, cx| {
                        v.a_confirmer = None;
                        if let Some(client) = v.client(cx) {
                            v.demander(client.supprimer_autocollant(id), cx, |_, (), _| {});
                        }
                    }),
                ))
                .child(Bouton::new(("garder-collant", cle), "Garder").on_click(
                    cx.listener(|v, _, _, cx| {
                        v.a_confirmer = None;
                        cx.notify();
                    }),
                ))
            });
        }
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .mb(e(3.))
                    .text_color(c.secondaire)
                    .child(format!("{nombre} / {AUTOCOLLANTS_PAR_SERVEUR} autocollants")),
            )
            .map(|d| match nombre {
                0 => d.child(vide("Aucun autocollant. Ajoute un PNG, un WebP ou un GIF.", cx)),
                _ => d.child(grille),
            })
            .child(
                div().flex().mt(e(4.)).child(
                    Bouton::new("collant-ajouter", "Ajouter un autocollant")
                        .principal()
                        .desactive(nombre >= AUTOCOLLANTS_PAR_SERVEUR)
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.erreur = None;
                            choisir_fichier(
                                |chemin| {
                                    lire_autocollant(chemin)
                                        .map(|image| (nom_autocollant(chemin), image))
                                },
                                |v: &mut Self, lu, _, cx| match (lu, v.client(cx)) {
                                    (Ok((nom, image)), Some(client)) => {
                                        let envoi =
                                            client.ajouter_autocollant(v.serveur, &nom, image);
                                        v.demander(envoi, cx, |_, _, _| {});
                                    }
                                    (Err(raison), _) => v.erreur = Some(raison.into()),
                                    _ => {}
                                },
                                cx,
                            );
                        })),
                ),
            )
    }

    fn autocollants(&self, admin: bool, cx: &mut Context<Self>) -> Div {
        let autocollants = donnees(self.serveur, cx).autocollants.clone();
        let mut page = div().flex().flex_col();
        if autocollants.is_empty() {
            page = page.child(vide("Aucun autocollant. Ajoute une image de tes soirées.", cx));
        }
        let mut grille = div().flex().flex_wrap().gap(e(3.));
        for (i, (nom, image)) in autocollants.into_iter().enumerate() {
            grille = grille.child(
                tuile(cx)
                    .children(image.map(|image| {
                        img(image.source()).size(e(24.)).object_fit(gpui_kit::ObjectFit::Contain)
                    }))
                    .child(div().w_full().truncate().text_center().child(nom))
                    .when(admin, |d| {
                        d.child(BoutonIcone::new(("collant", i), "trash", "Supprimer").on_click(
                            cx.listener(move |v, _, _, cx| {
                                let liste = &mut donnees(v.serveur, cx).autocollants;
                                if i < liste.len() {
                                    liste.remove(i);
                                }
                                cx.notify();
                            }),
                        ))
                    }),
            );
        }
        page = page.child(grille);
        if !admin {
            return page;
        }
        page.child(div().flex().mt(e(4.)).child(
            Bouton::new("collant-ajouter", "Ajouter un autocollant").principal().on_click(
                cx.listener(|v, _, _, cx| {
                    v.erreur = None;
                    choisir_fichier(
                        lire_image,
                        |v: &mut Self, lu, nom, cx| match lu {
                            Ok(image) => {
                                donnees(v.serveur, cx).autocollants.push((nom, Some(image)));
                            }
                            Err(e) => v.erreur = Some(e.into()),
                        },
                        cx,
                    );
                }),
            ),
        ))
        .children(self.erreur.clone().map(|e| erreur(e, cx)))
    }

    fn suppression(&self, cx: &mut Context<Self>) -> Div {
        let c = couleurs(cx);
        let nom =
            self.etat.read(cx).serveur(self.serveur).map(|s| s.nom.clone()).unwrap_or_default();
        let pret = self.confirmation.read(cx).value() == nom;
        div()
            .flex()
            .flex_col()
            .child(div().text_color(c.secondaire).child(
                "Les salons, les messages et les sons disparaissent pour tout le monde. \
                 C'est définitif.",
            ))
            .child(libelle_libre(format!("Écris « {nom} » pour confirmer")))
            .child(Champ::new(&self.confirmation))
            .child(
                div().flex().mt(e(4.)).child(
                    Bouton::new("supprimer-serveur", "Supprimer le serveur")
                        .danger()
                        .grand()
                        .desactive(!pret)
                        .on_click(cx.listener(|v, _, _, cx| v.supprimer(cx))),
                ),
            )
    }

    fn depart(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .child(div().text_color(couleurs(cx).secondaire).child(
                "Tu ne verras plus ses salons. Tes messages restent. Pour revenir, il faudra un \
                 nouveau code.",
            ))
            .child(
                div().flex().mt(e(4.)).child(
                    Bouton::new("quitter-serveur", "Quitter le serveur")
                        .danger()
                        .grand()
                        .on_click(cx.listener(|v, _, _, cx| v.quitter(cx))),
                ),
            )
    }

    fn touche(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if ev.keystroke.key != "escape" {
            return;
        }
        // Échap annule d'abord ce qui est en cours, puis quitte.
        if self.renomme.take().is_some() | self.a_confirmer.take().is_some() {
            window.focus(&self.focus, cx);
            cx.notify();
        } else {
            self.etat.update(cx, |etat, cx| etat.revenir(cx));
        }
        cx.stop_propagation();
    }
}

fn libelle(texte: &'static str) -> Div {
    libelle_libre(texte)
}

fn libelle_libre(texte: impl Into<SharedString>) -> Div {
    div().flex_none().mt(e(6.)).mb(e(2.)).font_weight(FontWeight::SEMIBOLD).child(texte.into())
}

fn vide(texte: &'static str, cx: &App) -> Div {
    div().flex_none().py(e(3.)).text_color(couleurs(cx).discret).child(texte)
}

fn erreur(texte: SharedString, cx: &App) -> Div {
    div().mt(e(2.)).taille(jetons::TEXTE_SECONDAIRE).text_color(couleurs(cx).erreur).child(texte)
}

fn rangee(cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(e(3.))
        .min_h(e(13.))
        .px(e(3.))
        .mb(e(1.))
        .rounded(jetons::RAYON_CONTROLE)
        .bg(couleurs(cx).b1)
}

fn tuile(cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(e(1.))
        .w(e(32.))
        .p(e(2.))
        .rounded(jetons::RAYON_CONTROLE)
        .bg(couleurs(cx).b3)
}

impl ReglagesServeur {
    /// Chercher et inviter, à côté du titre.
    fn outils_membres(&self) -> Div {
        let etat = self.etat.clone();
        div()
            .flex()
            .items_center()
            .gap(e(2.))
            .child(div().w(e(65.)).child(Champ::new(&self.recherche).icone("magnifying-glass")))
            .child(
                Bouton::new("inviter-ici", "Inviter")
                    .principal()
                    .grand()
                    .icone("user-plus")
                    .on_click(move |_, _, cx| {
                        etat.update(cx, |e, cx| e.ouvrir(Superposition::Inviter, cx));
                    }),
            )
    }
}

impl Render for ReglagesServeur {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        // Serveur disparu : rien à régler.
        if self.etat.read(cx).serveur(self.serveur).is_none() {
            return div().size_full().bg(c.b2).into_any_element();
        }
        let role = self.mon_role(cx);
        let admin = role >= Role::Administrateur;
        let reel = self.client(cx).is_some();
        // Les autres pages placent leur erreur près du champ.
        let echec = matches!(
            self.page,
            Page::Membres
                | Page::Bannis
                | Page::Invitations
                | Page::Soundboard
                | Page::Supprimer
                | Page::Quitter
        ) || reel && self.page == Page::Autocollants;
        let echec = self.erreur.clone().filter(|_| echec).map(|texte| erreur(texte, cx));
        let (titre, corps) = match self.page {
            Page::Soundboard if reel => ("Soundboard", self.sons_recus(cx)),
            Page::Autocollants if reel => ("Autocollants", self.autocollants_recus(window, cx)),
            Page::Ensemble => ("Présentation", self.ensemble(admin, cx)),
            Page::Salons => ("Salons", self.salons(admin, cx)),
            Page::Membres => ("Membres", self.membres(role, window, cx)),
            Page::Bannis => ("Bannis", self.page_bannis(window, cx)),
            Page::Invitations => ("Invitations", self.invitations(admin, cx)),
            Page::Soundboard => ("Soundboard", self.soundboard(admin, cx)),
            Page::Autocollants => ("Autocollants", self.autocollants(admin, cx)),
            Page::Supprimer => ("Supprimer le serveur", self.suppression(cx)),
            Page::Quitter => ("Quitter le serveur", self.depart(cx)),
        };
        // Ces deux pages commencent par un libellé, qui apporte déjà cet écart.
        let sous_titre = if matches!(self.page, Page::Ensemble | Page::Salons) { 0. } else { 6. };
        div()
            .id("reglages-serveur")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::touche))
            .flex()
            .size_full()
            .child(self.colonne(window, cx))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .bg(c.b2)
                    .child(
                        div()
                            .id("page")
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .pt(e(7.))
                            .pb(e(12.))
                            .pl(e(12.))
                            .pr(e(18.))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_none()
                                    .max_w(px(if self.page == Page::Membres {
                                        1040.
                                    } else {
                                        720.
                                    }))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(e(2.))
                                            .mb(e(sous_titre))
                                            .child(
                                                div().titre(jetons::TITRE_28).flex_1().child(titre),
                                            )
                                            .when(self.page == Page::Membres, |d| {
                                                d.child(self.outils_membres())
                                            }),
                                    )
                                    .child(corps)
                                    .children(echec)
                                    .children(
                                        self.info
                                            .clone()
                                            .map(|i| div().mt(e(3.)).text_color(c.succes).child(i)),
                                    ),
                            ),
                    )
                    .child(div().absolute().top(e(7.)).right(e(6.)).child(
                        BoutonIcone::new("fermer", "x", "Fermer les réglages (Échap)").on_click({
                            let etat = self.etat.clone();
                            move |_, _, cx| etat.update(cx, |e, cx| e.revenir(cx))
                        }),
                    )),
            )
            .into_any_element()
    }
}
