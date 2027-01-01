//! Carte de profil près de ce qu'on a cliqué (maquette 27) : Échap ou un clic dehors la ferment.

use gpui_kit::{
    AppContext as _, Context, Entity, FontWeight, ObjectFit, Pixels, SharedString, Subscription,
    Window,
    base::input::{InputEvent, InputState},
    div, img, point,
    prelude::*,
    px,
};
use protocole::{
    EnvoiMessage, EtatRelation, IdUtilisateur, Role,
    limites::{NOTE_MAX, cle_pseudo},
};

use super::{
    commun::{Ton, amis_depuis, bouton, description, duree_vocal, ecrire_a, portrait},
    flottante::{Clavier, bandeau, flottante, note_libre, saisie},
    relations::{relations, retirer},
    statut::grille_emojis,
};
use crate::{
    branchement::{agir, attendre},
    composants::{
        menu::{self, Entree},
        *,
    },
    ecrans::discussion,
    etat::{Ecran, Etat, PageReglages, image_serveur, statut},
    jetons::{self, e},
    jeu::EnCours,
    theme::couleurs,
};

const LARGEUR: Pixels = px(336.);
const TITRE_24: (Pixels, Pixels) = (px(24.), px(28.));

pub struct CarteProfil {
    etat: Entity<Etat>,
    qui: IdUtilisateur,
    clavier: Clavier,
    /// Coin haut gauche.
    place: gpui_kit::Point<Pixels>,
    note: Entity<InputState>,
    /// Ce que le serveur garde ; absent tant qu'il n'a pas répondu, pour ne rien écraser.
    note_gardee: Option<String>,
    message: Entity<InputState>,
    envoi: bool,
    refus: Option<SharedString>,
    choix_emoji: bool,
    _abonnements: Vec<Subscription>,
}

/// À gauche du clic s'il vient du bord droit, sinon à sa droite ; toujours entière en largeur.
fn placer(
    clic: gpui_kit::Point<Pixels>,
    fenetre: gpui_kit::Size<Pixels>,
) -> gpui_kit::Point<Pixels> {
    let droite = fenetre.width - LARGEUR - e(3.);
    let x = match clic.x > fenetre.width - jetons::PANNEAU_DROIT {
        true => droite - jetons::PANNEAU_DROIT,
        false => (clic.x + e(4.)).min(droite),
    };
    // La carte entière fait environ 500 px : elle remonte si le clic est trop bas.
    let y = (clic.y - e(52.)).min(fenetre.height - e(130.));
    point(x.max(e(3.)), y.max(jetons::BARRE_TITRE + jetons::ENTETE + e(2.)))
}

impl CarteProfil {
    pub fn new(
        etat: Entity<Etat>,
        qui: IdUtilisateur,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let clavier = Clavier::prendre(window, cx);
        let relations = relations(&etat, cx);
        let nom = etat.read(cx).nom(qui);
        let client = etat.read(cx).client.clone();
        let exemple = client.is_none().then(|| "Lui rendre son Switch".to_string());
        let mut champ = |indication: String, valeur: String, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(indication).default_value(valeur))
        };
        let note = champ("Écris une note".into(), exemple.clone().unwrap_or_default(), cx);
        let message = champ(format!("Écrire à {nom}"), String::new(), cx);
        let _abonnements = vec![
            cx.observe(&etat, |_, _, cx| cx.notify()),
            cx.observe(&relations, |_, _, cx| cx.notify()),
            cx.subscribe(&note, |vue: &mut Self, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    vue.garder_note(cx);
                }
                cx.notify();
            }),
            cx.subscribe(&message, |vue: &mut Self, _, ev: &InputEvent, cx| {
                if let InputEvent::PressEnter { .. } = ev {
                    vue.envoyer(cx);
                }
                cx.notify();
            }),
        ];
        if let Some(client) = client.filter(|_| etat.read(cx).moi != qui) {
            let demande = client.profil(qui);
            cx.spawn_in(window, async move |vue, cx| {
                // Sans réponse, la note reste fermée ; le reste de la carte vient de l'état.
                let Ok(profil) = demande.await else { return };
                let _ = vue.update_in(cx, |vue, window, cx| {
                    let lue = profil.note.clone();
                    vue.note.update(cx, |note, cx| note.set_value(lue, window, cx));
                    vue.note_gardee = Some(profil.note);
                    cx.notify();
                });
            })
            .detach();
        }
        let place = placer(window.mouse_position(), window.viewport_size());
        Self {
            etat,
            qui,
            clavier,
            place,
            note,
            note_gardee: exemple,
            message,
            envoi: false,
            refus: None,
            choix_emoji: false,
            _abonnements,
        }
    }

    fn garder_note(&mut self, cx: &mut Context<Self>) {
        let ecrite: String = self.note.read(cx).value().trim().chars().take(NOTE_MAX).collect();
        let Some(gardee) = self.note_gardee.as_mut().filter(|g| **g != ecrite) else { return };
        gardee.clone_from(&ecrite);
        if let Some(client) = self.etat.read(cx).client.clone() {
            agir(&self.etat, client.noter(self.qui, ecrite), cx, |_, (), _| {});
        }
    }

    /// Envoie, puis montre la conversation. En cas d'échec, le texte reste là.
    fn envoyer(&mut self, cx: &mut Context<Self>) {
        let texte = self.message.read(cx).value().trim().to_string();
        if texte.is_empty() || self.envoi {
            return;
        }
        let Some(client) = self.etat.read(cx).client.clone() else {
            return ecrire_a(&self.etat, self.qui, cx);
        };
        self.garder_note(cx);
        (self.envoi, self.refus) = (true, None);
        let connue = self.etat.read(cx).conversation(self.qui);
        let qui = self.qui;
        let demande = async move {
            let salon = match connue {
                Some(salon) => salon,
                None => client.conversation(qui).await?.salon,
            };
            let envoi = EnvoiMessage {
                cle: discussion::cle(),
                texte,
                reponse_a: None,
                pieces_jointes: Vec::new(),
                gif: None,
                autocollant: None,
            };
            client.envoyer_message(salon, envoi).await
        };
        attendre(Box::pin(demande), cx, move |vue: &mut Self, reponse, cx| match reponse {
            Ok(_) => ecrire_a(&vue.etat, qui, cx),
            Err(echec) => (vue.envoi, vue.refus) = (false, Some(echec)),
        });
    }

    fn quitter(
        &mut self,
        suite: impl FnOnce(&mut Etat, &mut Context<Etat>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.garder_note(cx);
        self.clavier.rendre(window, cx);
        self.etat.update(cx, |etat, cx| {
            etat.fermer(cx);
            suite(etat, cx);
        });
    }

    fn actions(&self, ami: bool, nom: &SharedString) -> Vec<Entree> {
        let ligne = |bloquer: bool, texte: String| {
            let (etat, qui) = (self.etat.clone(), self.qui);
            Entree::action(texte, move |_, cx| retirer(&etat, qui, bloquer, cx)).danger()
        };
        let ecrire = {
            let (etat, qui) = (self.etat.clone(), self.qui);
            Entree::action("Ouvrir la conversation", move |_, cx| ecrire_a(&etat, qui, cx))
                .icone("chat-circle")
        };
        let mut entrees = vec![ecrire, Entree::filet()];
        if ami {
            entrees.push(ligne(false, "Retirer des amis".into()).icone("user-minus"));
        }
        // Une seconde ligne à viser : bloquer ne part pas d'un clic de trop.
        let confirmer = vec![ligne(true, format!("Bloquer {nom}"))];
        entrees.push(Entree::sous_menu("Bloquer", confirmer).icone("prohibit").danger());
        entrees
    }

    /// « En vocal, Le Canapé », depuis quand et avec combien d'autres.
    fn en_vocal(&self, cx: &mut Context<Self>) -> Option<gpui_kit::Div> {
        let c = couleurs(cx);
        let lu = self.etat.read(cx);
        let present = lu.presents.iter().find(|p| p.id == self.qui)?;
        let salon = lu.salon(present.salon)?;
        let autres = lu.presents_dans(present.salon).count() - 1;
        let duree = duree_vocal(lu, self.qui);
        let detail = match autres {
            0 => format!("Depuis {duree}"),
            1 => format!("Depuis {duree}, avec 1 autre"),
            n => format!("Depuis {duree}, avec {n} autres"),
        };
        let image = lu.serveur(salon.serveur).map(|s| image_serveur(&s.image, cx));
        Some(
            div()
                .flex()
                .items_center()
                .gap(e(3.))
                .mt(e(3.5))
                .p(e(2.5))
                .rounded(jetons::RAYON_CONTROLE)
                .bg(c.b3)
                .children(
                    image.map(|i| img(i).flex_none().size(e(11.)).rounded(jetons::RAYON_SEGMENT)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .child(format!("En vocal, {}", salon.nom)),
                        )
                        .child(
                            div()
                                .taille(jetons::TEXTE_SECONDAIRE)
                                .text_color(c.secondaire)
                                .truncate()
                                .child(detail),
                        ),
                ),
        )
    }
}

impl Render for CarteProfil {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let qui = self.qui;
        let image = portrait(&self.etat, qui, e(21.), window, cx);
        let vocal = self.en_vocal(cx);
        let jeu = self.etat.read(cx).utilisateur(qui).and_then(EnCours::de);
        let jeu = jeu.map(|jeu| bloc_jeu(jeu, window, cx).mt(e(3.5)));
        // Les deux blocs vont ensemble.
        let vocal = vocal.map(|d| if jeu.is_some() { d.mt(e(2.)) } else { d });
        let lu = self.etat.read(cx);
        let decor = lu.decor_de(qui);
        let (nom, moi, ami) = (lu.nom(qui), lu.moi == qui, lu.amis.contains(&qui));
        let personne = lu.utilisateur(qui);
        let presence = personne.map(|u| statut(u.presence));
        let ecrit = personne.and_then(|u| u.statut.clone());
        let bio = description(lu, qui);
        let depuis = ami.then(|| amis_depuis(lu, qui));
        let role = lu.role(lu.serveur, qui).map(|role| match role {
            Role::Proprietaire => ("Propriétaire", c.accent),
            Role::Administrateur => ("Admin", c.accent),
            Role::Membre => ("Membre", c.discret),
        });

        let boutons = (!moi).then(|| {
            let entrees = self.actions(ami, &nom);
            let client = lu.client.clone();
            let (etat, pseudo) = (self.etat.clone(), nom.clone());
            let demande = lu
                .relations
                .iter()
                .any(|r| r.avec == qui && matches!(r.etat, EtatRelation::DemandeEnvoyee));
            let (image, dit) = match &depuis {
                Some(depuis) => ("user-check", format!("Amis depuis {depuis}")),
                None if demande => ("clock", "Demande envoyée".into()),
                None => ("user-plus", "Demander en ami".into()),
            };
            let demandable = depuis.is_none() && !demande;
            let relation = bouton("ami", dit.clone(), Ton::Neutre, jetons::CONTROLE, c)
                .tooltip(infobulle(dit))
                .child(icone(image, c.texte))
                // La réponse arrive par le direct, qui change l'icône.
                .on_click(move |_, _, cx| {
                    if let Some(client) = client.as_ref().filter(|_| demandable) {
                        agir(&etat, client.demander_ami(&pseudo), cx, |_, _, _| {});
                    }
                });
            div().flex().gap(px(6.)).child(relation.w(jetons::CONTROLE)).child(
                bouton("plus", "Autres actions", Ton::Neutre, jetons::CONTROLE, c)
                    .w(jetons::CONTROLE)
                    .child(icone("dots-three", c.texte))
                    .on_click(move |ev, window, cx| {
                        menu::ouvrir(ev.position(), entrees.clone(), window, cx);
                    }),
            )
        });
        let tete = div()
            .flex()
            .items_end()
            .mt(-e(10.5))
            .child(
                div()
                    .relative()
                    .flex_none()
                    .p(px(5.))
                    .ml(px(-5.))
                    .rounded_full()
                    .bg(c.pop)
                    .children(image.map(|image| {
                        img(image).size(e(21.)).rounded_full().object_fit(ObjectFit::Cover)
                    }))
                    .children(presence.map(|p| {
                        let fond = match p {
                            Statut::EnLigne => c.succes,
                            Statut::Absent => c.absent,
                            Statut::Occupe => c.danger,
                            Statut::HorsLigne => c.discret,
                        };
                        div()
                            .absolute()
                            .right(px(5.))
                            .bottom(px(5.))
                            .size(e(6.))
                            .p(px(4.))
                            .rounded_full()
                            .bg(c.pop)
                            .child(div().size_full().rounded_full().bg(fond))
                    })),
            )
            .child(div().flex_1())
            .children(boutons);

        let note = (!moi).then(|| {
            div()
                .child(
                    div()
                        .mt(e(3.5))
                        .mb(e(1.))
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .text_color(c.secondaire)
                        .child("Note, visible par toi seul"),
                )
                .child(match self.note_gardee {
                    Some(_) => note_libre(&self.note, window, cx).into_any_element(),
                    None => {
                        div().text_color(c.discret).child("Note indisponible").into_any_element()
                    }
                })
        });
        let fin = if moi {
            bouton("modifier", "Modifier mon profil", Ton::Neutre, jetons::CONTROLE_GRAND, c)
                .w_full()
                .mt(e(3.5))
                .child("Modifier mon profil")
                .on_click(cx.listener(|vue, _, window, cx| {
                    let profil = Ecran::Reglages(PageReglages::Profil);
                    vue.quitter(|etat, cx| etat.aller(profil, cx), window, cx);
                }))
                .into_any_element()
        } else {
            // Entrée envoie.
            let emoji = BoutonIcone::new("emoji", "smiley", "Choisir un émoji")
                .actif(self.choix_emoji)
                .on_click(cx.listener(|vue, _, _, cx| {
                    vue.choix_emoji = !vue.choix_emoji;
                    cx.notify();
                }));
            let vue = cx.entity();
            let grille = self.choix_emoji.then(|| {
                grille_emojis(c, move |emoji, window, cx| {
                    vue.update(cx, |vue, cx| {
                        vue.choix_emoji = false;
                        vue.message.update(cx, |champ, cx| {
                            champ.insert(emoji, window, cx);
                            champ.focus(window, cx);
                        });
                        cx.notify();
                    });
                })
            });
            div()
                .mt(e(3.5))
                .child(saisie(&self.message, None, Some(emoji.into_any_element()), window, cx))
                .children(grille)
                .children(self.refus.clone().map(|refus| {
                    div()
                        .mt(e(1.5))
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .text_color(c.erreur)
                        .child(refus)
                }))
                .into_any_element()
        };
        let contenu =
            div().flex().flex_col().child(bandeau(decor, e(26.), LARGEUR, c.clair)).child(
                div()
                    .px(e(5.))
                    .pb(e(4.5))
                    .child(tete)
                    .child(div().mt(e(3.)).titre(TITRE_24).truncate().child(nom.clone()))
                    .child(div().text_color(c.secondaire).child(format!("@{}", cle_pseudo(&nom))))
                    .children(ecrit.map(|s| div().mt(e(2.5)).child(s)))
                    .children(jeu)
                    .children(vocal)
                    .when(!bio.is_empty(), |d| {
                        d.child(div().mt(e(3.)).text_color(c.secondaire).child(bio))
                    })
                    .children(role.map(|(nom, couleur)| {
                        div().flex().mt(e(3.5)).child(
                            div()
                                .flex()
                                .items_center()
                                .gap(e(2.))
                                .h(e(7.))
                                .px(e(2.5))
                                .rounded(jetons::RAYON_LIGNE)
                                .bg(c.b3)
                                .font_weight(FontWeight::MEDIUM)
                                .child(div().size(e(2.5)).rounded_full().bg(couleur))
                                .child(nom),
                        )
                    }))
                    .children(note)
                    .child(fin),
            );
        let (vue, place) = (cx.entity(), self.place);
        let bas = window.viewport_size().height - place.y - e(3.);
        flottante(
            &self.clavier,
            format!("Profil de {nom}"),
            |p| p.w(LARGEUR).left(place.x).top(place.y).max_h(bas),
            move |window, cx| vue.update(cx, |vue, cx| vue.quitter(|_, _| {}, window, cx)),
            contenu,
            window,
            cx,
        )
    }
}
