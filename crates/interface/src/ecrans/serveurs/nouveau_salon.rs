//! Créer ou modifier un salon (maquette 40).

use gpui_kit::{
    Context, Entity, FontWeight, ImageSource, Pixels, Point, SharedString, Subscription, Window,
    base::{
        Button,
        input::{InputEvent, InputState},
        slider::SliderState,
    },
    div, img, point,
    prelude::*,
    px,
};
use protocole::{
    CreationSalon, Decor, GenreSalon, IdCategorie, IdSalon, IdUtilisateur, ModificationSalon,
    limites::PERSONNES_EN_VOCAL,
};

use super::{
    choix::champ_texte,
    operations::{NOM_MAX, ajouter_salon, nom_valide},
};
use crate::{
    branchement::attendre,
    composants::{
        menu::{self, Entree},
        *,
    },
    etat::{Ecran, Etat, Superposition, png},
    jetons::{self, e},
    theme::{contour, couleurs},
};

pub(super) const PLACES: u32 = PERSONNES_EN_VOCAL as u32;

pub struct CreerSalon {
    etat: Entity<Etat>,
    /// Le salon modifié ; `None` : on en crée un.
    modifie: Option<IdSalon>,
    categorie: Option<IdCategorie>,
    modale: Entity<EtatModale>,
    nom: Entity<InputState>,
    vocal: bool,
    decor: Decor,
    prive: bool,
    choisis: Vec<IdUtilisateur>,
    places: Entity<SliderState>,
    erreur: Option<SharedString>,
    occupe: bool,
    _abonnements: [Subscription; 3],
}

impl CreerSalon {
    pub fn new(
        etat: Entity<Etat>,
        fenetre: Superposition,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (mut categorie, mut vocal, mut modifie) = (None, false, None);
        match fenetre {
            Superposition::CreerSalonDans(ou, en_vocal) => (categorie, vocal) = (ou, en_vocal),
            Superposition::ModifierSalon(id) => modifie = Some(id),
            _ => {}
        }
        let actuel = modifie.and_then(|id| etat.read(cx).salon(id).cloned());
        let mut decor = Decor::Salon;
        let mut places = PLACES;
        let mut choisis = None;
        if let Some(s) = &actuel {
            vocal = s.genre != GenreSalon::Texte;
            if let GenreSalon::Vocal { decor: d } = s.genre {
                decor = d;
            }
            places = s.places.unwrap_or(PLACES);
            choisis = s.reserve_a.clone();
        }
        let modale = cx.new(|cx| EtatModale::new(cx));
        let nom = champ_texte("Nom du salon", window, cx);
        if let Some(s) = &actuel {
            nom.update(cx, |n, cx| n.set_value(s.nom.clone(), window, cx));
        }
        let places = cx.new(|_| {
            SliderState::new().min(1.).max(PLACES as f32).step(1.).default_value(places as f32)
        });
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        window.focus(&gpui_kit::Focusable::focus_handle(&nom, cx), cx);
        let _abonnements = [
            cx.observe(&modale, |vue: &mut Self, modale, cx| {
                if !modale.read(cx).est_ouverte() {
                    vue.etat.update(cx, |etat, cx| etat.fermer(cx));
                }
            }),
            cx.subscribe(&nom, |vue, _, evenement, cx| {
                match evenement {
                    InputEvent::PressEnter { .. } => vue.valider(cx),
                    InputEvent::Change => vue.erreur = None,
                    _ => {}
                }
                cx.notify();
            }),
            cx.observe(&places, |_, _, cx| cx.notify()),
        ];
        Self {
            etat,
            modifie,
            categorie,
            modale,
            nom,
            vocal,
            decor,
            prive: choisis.is_some(),
            choisis: choisis.unwrap_or_default(),
            places,
            erreur: None,
            occupe: false,
            _abonnements,
        }
    }

    fn demande(&self, nom: String, cx: &Context<Self>) -> CreationSalon {
        let places = self.places.read(cx).value().end().round() as u32;
        CreationSalon {
            nom,
            genre: if self.vocal {
                GenreSalon::Vocal { decor: self.decor }
            } else {
                GenreSalon::Texte
            },
            categorie: self.categorie,
            reserve_a: self.prive.then(|| self.choisis.clone()),
            // Dix places, c'est la limite du serveur : rien à retenir.
            places: (self.vocal && places < PLACES).then_some(places),
        }
    }

    fn valider(&mut self, cx: &mut Context<Self>) {
        let nom = match nom_valide(&self.nom.read(cx).value()) {
            Ok(nom) => nom,
            Err(erreur) => {
                self.erreur = Some(erreur.into());
                return cx.notify();
            }
        };
        let demande = self.demande(nom, cx);
        let (client, serveur) = {
            let etat = self.etat.read(cx);
            (etat.client.clone(), etat.serveur)
        };
        if let Some(client) = client {
            if std::mem::replace(&mut self.occupe, true) {
                return;
            }
            self.erreur = None;
            if let Some(id) = self.modifie {
                let demande = ModificationSalon {
                    nom: Some(demande.nom),
                    decor: self.vocal.then_some(self.decor),
                    places: self.vocal.then(|| demande.places.unwrap_or(PLACES)),
                    reserve_a: Some(demande.reserve_a),
                };
                return attendre(client.modifier_salon(id, demande), cx, |vue, reponse, cx| {
                    match reponse {
                        Ok(()) => vue.etat.update(cx, |etat, cx| etat.fermer(cx)),
                        Err(erreur) => (vue.occupe, vue.erreur) = (false, Some(erreur)),
                    }
                });
            }
            let demande = client.creer_salon(serveur, demande);
            return attendre(demande, cx, |vue, reponse, cx| match reponse {
                Ok(salon) => vue.etat.update(cx, |etat, cx| {
                    let (id, texte) = (salon.id, salon.genre == GenreSalon::Texte);
                    etat.ajouter_salon(salon);
                    match texte {
                        true => etat.aller(Ecran::Texte(id), cx),
                        false => etat.fermer(cx),
                    }
                }),
                Err(erreur) => (vue.occupe, vue.erreur) = (false, Some(erreur)),
            });
        }
        let modifie = self.modifie;
        self.etat.update(cx, |etat, cx| {
            if let Some(s) = etat.salons.iter_mut().find(|s| Some(s.id) == modifie) {
                (s.nom, s.genre) = (demande.nom, demande.genre);
                (s.reserve_a, s.places) = (demande.reserve_a, demande.places);
                return etat.fermer(cx);
            }
            let texte = demande.genre == GenreSalon::Texte;
            let id = ajouter_salon(etat, etat.serveur, demande);
            match texte {
                true => etat.aller(Ecran::Texte(id), cx),
                // Créer un vocal n'y fait pas entrer : le micro ne s'ouvre pas sans le demander.
                false => etat.fermer(cx),
            }
        });
    }

    fn genre(&self, vocal: bool, cx: &mut Context<Self>) -> Button {
        let c = couleurs(cx);
        let choisi = self.vocal == vocal;
        let (nom, detail, dessin) = if vocal {
            ("Vocal", "Voix, écran, soundboard", "waveform")
        } else {
            ("Discussion", "Messages, images, clips", "hash")
        };
        let halo = c.halo(c.b2, c.accent);
        Button::new(nom)
            .accessibility_label(nom)
            .selected(choisi)
            // Le genre d'un salon ne change pas après coup.
            .disabled(self.modifie.is_some() && !choisi)
            .relative()
            .flex()
            .flex_1()
            .justify_start()
            .gap(e(3.5))
            .h(e(16.))
            .px(e(5.))
            .rounded(jetons::RAYON_IMAGE)
            .bg(if choisi { c.b3 } else { c.b1 })
            .when(choisi, |b| b.child(cerne(jetons::RAYON_IMAGE, px(0.), px(2.), c.accent)))
            .when(self.modifie.is_some() && !choisi, |b| b.opacity(0.45))
            .cursor_pointer()
            .focus_visible(|s| s.shadow(halo))
            .child(icone_pleine(dessin, c.accent).size(e(5.)))
            .child(div().child(div().font_weight(FontWeight::SEMIBOLD).child(nom)).child(
                div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.secondaire).child(detail),
            ))
            .on_click(cx.listener(move |vue, _, _, cx| {
                vue.vocal = vocal;
                cx.notify();
            }))
    }

    fn carte(
        &self,
        decor: Decor,
        nom: &'static str,
        image: ImageSource,
        cx: &mut Context<Self>,
    ) -> Button {
        let c = couleurs(cx);
        let choisi = self.decor == decor;
        let (fond, texte) = if choisi { (c.voix, c.sur_accent) } else { (c.bulle, c.sur_bulle) };
        let halo = c.halo(c.b2, c.accent);
        Button::new(nom)
            .accessibility_label(nom)
            .selected(choisi)
            .relative()
            .flex_none()
            .w(px(270.))
            .h(px(148.5))
            .rounded(jetons::RAYON_IMAGE)
            .cursor_pointer()
            .focus_visible(|s| s.shadow(halo))
            .child(img(image).w(px(270.)).h(px(148.5)).rounded(jetons::RAYON_IMAGE))
            .when(choisi, |b| b.child(cerne(jetons::RAYON_IMAGE, px(2.), px(3.), c.accent)))
            .child(
                div()
                    .absolute()
                    .left(e(2.5))
                    .bottom(e(2.5))
                    .flex()
                    .items_center()
                    .gap(e(2.))
                    .h(e(8.))
                    .px(e(2.5))
                    .rounded(jetons::RAYON_SEGMENT)
                    .bg(fond)
                    .shadow(vec![contour(c.blanc, px(2.))])
                    .text_color(texte)
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(choisi, |d| d.child(icone_pleine("check-circle", texte).size(e(4.))))
                    .child(nom),
            )
            .on_click(cx.listener(move |vue, _, _, cx| {
                vue.decor = decor;
                cx.notify();
            }))
    }

    /// Choisir qui voit le salon. Le menu se rouvre à chaque choix, pour en faire plusieurs.
    fn personnes(vue: Entity<Self>, a: Point<Pixels>, window: &mut Window, cx: &mut gpui_kit::App) {
        let lu = vue.read(cx);
        let etat = lu.etat.read(cx);
        let mut lignes = vec![Entree::titre("Qui le voit, avec les administrateurs")];
        for m in etat.membres.iter().filter(|m| m.serveur == etat.serveur) {
            let id = m.utilisateur;
            if id == etat.moi {
                continue;
            }
            let dedans = lu.choisis.contains(&id);
            let vue = vue.clone();
            lignes.push(
                Entree::action(etat.nom(id), move |window, cx| {
                    vue.update(cx, |v, cx| {
                        if dedans {
                            v.choisis.retain(|p| *p != id);
                        } else {
                            v.choisis.push(id);
                        }
                        cx.notify();
                    });
                    Self::personnes(vue.clone(), a, window, cx);
                })
                .case(dedans),
            );
        }
        menu::ouvrir_large(a, px(300.), lignes, window, cx);
    }

    fn prive(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let choisis: Vec<_> = self.choisis.iter().take(5).copied().collect();
        let avatars: Vec<_> = self.etat.update(cx, |etat, cx| {
            choisis.iter().map(|id| etat.avatar(*id, e(7.), false, window, cx)).collect()
        });
        let halo = c.halo(c.b2, c.accent);
        let vue = cx.entity();
        let qui = self.prive.then(|| {
            Button::new("personnes")
                .accessibility_label("Choisir les personnes")
                .flex()
                .h(e(8.))
                .min_w(e(8.))
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .tooltip(infobulle("Choisir les personnes"))
                .focus_visible(|s| s.shadow(halo))
                .map(|b| match avatars.is_empty() {
                    true => b.bg(c.b3).child(icone("plus", c.texte)),
                    false => b.children(avatars.into_iter().enumerate().map(|(i, image)| {
                        div().when(i > 0, |d| d.ml(-e(2.))).child(Avatar::new(e(7.), image))
                    })),
                })
                .on_click(move |_, window, cx| {
                    let a = window.mouse_position();
                    Self::personnes(vue.clone(), point(a.x, a.y), window, cx);
                })
        });
        let vue = cx.entity();
        div()
            .flex()
            .items_center()
            .gap(e(4.))
            .mt(e(5.))
            .child(
                div()
                    .flex_1()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Salon privé"))
                    .child(
                        div()
                            .taille(jetons::TEXTE_SECONDAIRE)
                            .text_color(c.secondaire)
                            .child("Seules les personnes choisies le voient"),
                    ),
            )
            .children(qui)
            .child(Interrupteur::new("prive", "Salon privé", self.prive).on_change(
                move |prive, _, cx| {
                    vue.update(cx, |v, cx| {
                        v.prive = prive;
                        cx.notify();
                    });
                },
            ))
    }
}

impl Render for CreerSalon {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let libelle = |texte: &'static str| {
            div().mt(e(5.)).mb(e(2.)).font_weight(FontWeight::SEMIBOLD).child(texte)
        };
        let (titre, action) = match self.modifie {
            Some(_) => ("Modifier le salon", "Enregistrer"),
            None => ("Nouveau salon", "Créer le salon"),
        };
        let fermer = self.modale.clone();
        let croix = self.modale.clone();
        let longueur = self.nom.read(cx).value().chars().count();
        let dessin = match (self.vocal, self.decor) {
            (false, _) => "hash",
            (true, Decor::Salon) => "couch",
            (true, Decor::Campement) => "campfire",
            (true, Decor::Toit) => "buildings",
            (true, Decor::Station) => "planet",
            (true, Decor::Lagon) => "fish",
        };
        let decors = self.vocal.then(|| {
            div().flex().flex_col().child(libelle("Décor")).child(
                div()
                    .flex()
                    .gap(e(3.))
                    .child(self.carte(
                        Decor::Salon,
                        "Le salon",
                        png!("discussion/carte-salon.png"),
                        cx,
                    ))
                    .child(self.carte(
                        Decor::Campement,
                        "Le campement",
                        png!("discussion/carte-campement.png"),
                        cx,
                    )),
            )
        });
        let places = self.vocal.then(|| {
            div()
                .flex()
                .items_center()
                .gap(e(4.))
                .mt(e(5.))
                .h(jetons::CHAMP)
                .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child("Places"))
                .child(div().flex().w(px(230.)).child(Curseur::new(&self.places, "Places")))
                .child(
                    div()
                        .w(e(6.))
                        .text_right()
                        .child(self.places.read(cx).value().end().round().to_string()),
                )
        });
        let contenu = div()
            .id("salon-contenu")
            .flex()
            .flex_col()
            .max_h(window.viewport_size().height - e(10.))
            .overflow_y_scroll()
            .p(e(6.))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .mb(e(4.))
                    .child(div().titre(jetons::TITRE_20).flex_1().child(titre))
                    .child(BoutonIcone::new("fermer", "x", "Fermer").on_click(
                        move |_, window, cx| croix.update(cx, |m, cx| m.fermer(window, cx)),
                    )),
            )
            .child(
                div().flex().gap(e(2.5)).child(self.genre(false, cx)).child(self.genre(true, cx)),
            )
            .child(libelle("Nom"))
            .child(
                div()
                    .relative()
                    .child(Champ::new(&self.nom).icone(dessin).erreur(self.erreur.clone()))
                    .child(
                        div()
                            .absolute()
                            .right(e(3.5))
                            .top(e(3.25))
                            .taille(jetons::TEXTE_SECONDAIRE)
                            .text_color(if longueur > NOM_MAX { c.erreur } else { c.discret })
                            .child(format!("{longueur} sur {NOM_MAX}")),
                    ),
            )
            .children(decors)
            .child(self.prive(window, cx))
            .children(places)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .gap(e(2.))
                    .mt(e(6.))
                    .child(Bouton::new("annuler", "Annuler").grand().on_click(
                        move |_, window, cx| fermer.update(cx, |m, cx| m.fermer(window, cx)),
                    ))
                    .child(
                        Bouton::new("creer", action)
                            .principal()
                            .grand()
                            .desactive(self.occupe)
                            .on_click(cx.listener(|vue, _, _, cx| vue.valider(cx))),
                    ),
            );
        modale(&self.modale, titre, px(600.), contenu, cx)
    }
}
