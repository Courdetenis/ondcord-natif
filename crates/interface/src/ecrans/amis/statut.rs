//! « Mon statut » (maquette 28) : présence avec sa durée, statut écrit, et mes raccourcis.

use gpui_kit::{
    AppContext as _, ClipboardItem, Context, Entity, FontWeight, Subscription, Window,
    base::{
        Button,
        input::{InputEvent, InputState},
    },
    div,
    prelude::*,
    px,
};
use jiff::{ToSpan as _, ZonedDateTime};
use protocole::{
    Decor, Horodatage, ModificationProfil, Presence,
    limites::{STATUT_MAX, cle_pseudo},
};

use super::{
    commun::{avatar, nom_presence},
    flottante::{Clavier, bandeau, flottante, saisie},
};
use crate::{
    branchement::agir,
    composants::{
        menu::{self, Entree},
        *,
    },
    dates,
    etat::{Ecran, Etat, PageReglages},
    jetons::{self, e},
    theme::{Couleurs, couleurs, filet_interieur},
};

const LARGEUR: gpui_kit::Pixels = px(300.);
const MINUTE: Horodatage = 60_000;
/// À poser devant le statut, ou dans un message depuis la carte de profil.
const EMOJIS: [&str; 16] =
    ["🎮", "🏎", "🎧", "🎬", "🍕", "🍿", "🍺", "☕", "😴", "🌙", "💼", "📚", "🏃", "🔥", "🎉", "👀"];

/// L'émoji de tête et le reste. Un mot sans lettre ni chiffre, hors ASCII, est un émoji.
pub(super) fn decouper(statut: &str) -> (Option<&str>, &str) {
    let statut = statut.trim();
    let (tete, reste) = statut.split_once(' ').unwrap_or((statut, ""));
    let emoji = !tete.is_empty() && tete.chars().all(|c| !c.is_ascii() && !c.is_alphanumeric());
    if emoji { (Some(tete), reste.trim()) } else { (None, statut) }
}

/// Demain à 8 h, heure de cet ordinateur.
fn demain_matin(maintenant: &ZonedDateTime) -> Option<Horodatage> {
    let demain = maintenant.date().checked_add(1.day()).ok()?;
    let matin = demain.at(8, 0, 0, 0).to_zoned_datetime(maintenant.time_zone().clone()).ok()?;
    Some(matin.timestamp().as_millisecond())
}

/// `jusqu_a` : retour à « en ligne » à cette heure, sinon jusqu'au prochain choix.
fn choisir_presence(
    etat: &Entity<Etat>,
    presence: Presence,
    jusqu_a: Option<Horodatage>,
    cx: &mut gpui_kit::App,
) {
    let demande = ModificationProfil {
        presence: Some(presence),
        presence_jusqu_a: jusqu_a,
        ..Default::default()
    };
    modifier(etat, demande, cx);
}

fn modifier(etat: &Entity<Etat>, demande: ModificationProfil, cx: &mut gpui_kit::App) {
    if let Some(client) = etat.read(cx).client.clone() {
        return agir(etat, client.modifier_profil(demande), cx, |etat, utilisateur, _| {
            etat.recevoir_utilisateur(utilisateur);
        });
    }
    etat.update(cx, |etat, cx| {
        let moi = etat.moi;
        if let Some(u) = etat.utilisateurs.iter_mut().find(|u| u.id == moi) {
            u.presence = demande.presence.unwrap_or(u.presence);
            if let Some(statut) = demande.statut {
                u.statut = Some(statut).filter(|s| !s.is_empty());
            }
        }
        cx.notify();
    });
}

fn presences(etat: &Entity<Etat>, actuelle: Option<Presence>, c: Couleurs) -> Vec<Entree> {
    let choix = |texte: &'static str, presence, jusqu_a: fn() -> Option<Horodatage>| {
        let etat = etat.clone();
        Entree::action(texte, move |_, cx| choisir_presence(&etat, presence, jusqu_a(), cx))
    };
    let simple = |texte, presence, image, teinte| {
        choix(texte, presence, || None)
            .icone_teinte(image, teinte)
            .coche(actuelle == Some(presence))
    };
    let pendant = vec![
        Entree::titre("Pendant"),
        choix("30 minutes", Presence::NePasDeranger, || Some(dates::maintenant() + 30 * MINUTE)),
        choix("1 heure", Presence::NePasDeranger, || Some(dates::maintenant() + 60 * MINUTE)),
        choix("Jusqu'à demain, 8 h", Presence::NePasDeranger, || {
            demain_matin(&ZonedDateTime::now())
        }),
        choix("Jusqu'à ce que je change", Presence::NePasDeranger, || None),
    ];
    vec![
        simple("En ligne", Presence::EnLigne, "record", c.succes),
        simple("Absent", Presence::Absent, "moon", c.absent),
        Entree::sous_menu("Ne pas déranger", pendant)
            .icone_teinte("prohibit", c.danger)
            .coche(actuelle == Some(Presence::NePasDeranger)),
        Entree::libre(|_, cx| {
            div()
                .pl(e(10.))
                .pr(e(2.5))
                .pb(e(2.))
                .taille(jetons::TEXTE_SECONDAIRE)
                .text_color(couleurs(cx).secondaire)
                .child("Aucun son ni bulle, les mentions attendent")
                .into_any_element()
        }),
        simple("Invisible", Presence::Invisible, "record", c.discret),
    ]
}

pub(super) fn grille_emojis(
    c: Couleurs,
    choisir: impl Fn(&'static str, &mut Window, &mut gpui_kit::App) + 'static,
) -> gpui_kit::Div {
    let choisir = std::rc::Rc::new(choisir);
    div().flex().flex_wrap().gap(e(0.5)).mt(e(1.5)).children(EMOJIS.map(|emoji| {
        let choisir = choisir.clone();
        Button::new(emoji)
            .accessibility_label(emoji)
            .flex()
            .items_center()
            .justify_center()
            .size(e(7.5))
            .rounded(jetons::RAYON_PETIT)
            .cursor_pointer()
            .hover(move |s| s.bg(c.b3))
            .focus_visible(move |s| s.shadow(c.focus()))
            .child(emoji)
            .on_click(move |_, window, cx| choisir(emoji, window, cx))
    }))
}

pub struct MonStatut {
    etat: Entity<Etat>,
    clavier: Clavier,
    statut: Entity<InputState>,
    emoji: Option<String>,
    choix_emoji: bool,
    _abonnements: [Subscription; 2],
}

impl MonStatut {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let clavier = Clavier::prendre(window, cx);
        let ecrit = {
            let lu = etat.read(cx);
            lu.utilisateur(lu.moi).and_then(|u| u.statut.clone()).unwrap_or_default()
        };
        let (emoji, texte) = decouper(&ecrit);
        let statut = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Écris ton statut")
                .default_value(texte.to_string())
        });
        let saisie = cx.subscribe(&statut, |vue: &mut Self, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                vue.enregistrer(cx);
            }
            cx.notify();
        });
        let suivi = cx.observe(&etat, |_, _, cx| cx.notify());
        Self {
            emoji: emoji.map(str::to_owned),
            etat,
            clavier,
            statut,
            choix_emoji: false,
            _abonnements: [saisie, suivi],
        }
    }

    fn ecrit(&self, cx: &gpui_kit::App) -> String {
        let texte = self.statut.read(cx).value();
        let entier = format!("{} {}", self.emoji.as_deref().unwrap_or(""), texte.trim());
        entier.trim().chars().take(STATUT_MAX).collect()
    }

    fn enregistrer(&mut self, cx: &mut Context<Self>) {
        let voulu = self.ecrit(cx);
        let lu = self.etat.read(cx);
        let garde = lu.utilisateur(lu.moi).and_then(|u| u.statut.clone()).unwrap_or_default();
        if voulu != garde {
            let demande = ModificationProfil { statut: Some(voulu), ..Default::default() };
            modifier(&self.etat, demande, cx);
        }
    }

    /// Garde le statut, ferme, puis fait la suite.
    fn quitter(
        &mut self,
        suite: impl FnOnce(&mut Etat, &mut Context<Etat>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.enregistrer(cx);
        self.clavier.rendre(window, cx);
        self.etat.update(cx, |etat, cx| {
            etat.fermer(cx);
            suite(etat, cx);
        });
    }

    fn ligne(
        &self,
        id: &'static str,
        dessin: impl IntoElement,
        texte: &'static str,
        danger: bool,
        cx: &Context<Self>,
    ) -> Button {
        let c = couleurs(cx);
        Button::new(id)
            .accessibility_label(texte)
            .flex()
            .flex_none()
            .items_center()
            .gap(e(3.))
            .w_full()
            .h(e(8.5))
            .px(e(2.5))
            .rounded(jetons::RAYON_PETIT)
            .font_weight(FontWeight::MEDIUM)
            .text_color(if danger { c.erreur } else { c.texte })
            .cursor_pointer()
            .hover(|s| s.bg(c.b3))
            .focus_visible(|s| s.shadow(c.focus()))
            .child(dessin)
            .child(div().flex_1().min_w_0().truncate().child(texte))
    }
}

impl Render for MonStatut {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let moi = self.etat.read(cx).moi;
        let portrait = avatar(&self.etat, moi, e(17.), None, window, cx);
        let lu = self.etat.read(cx);
        let decor = match lu.presents.iter().any(|p| p.id == moi) {
            true => lu.decor_de(moi),
            false => Decor::Campement,
        };
        let nom = lu.nom(moi);
        let presence = lu.utilisateur(moi).map(|u| u.presence);
        let dit = match presence {
            Some(Presence::Invisible) => "Invisible",
            Some(autre) => nom_presence(autre),
            None => "",
        };
        let point = match presence {
            Some(Presence::EnLigne) => c.succes,
            Some(Presence::Absent) => c.absent,
            Some(Presence::NePasDeranger) => c.danger,
            _ => c.discret,
        };
        let ecrit = !self.ecrit(cx).is_empty();

        let emoji = Button::new("emoji")
            .accessibility_label("Choisir un émoji")
            .flex()
            .items_center()
            .justify_center()
            .size(e(7.))
            .rounded(jetons::RAYON_PETIT)
            .cursor_pointer()
            .hover(|s| s.bg(c.b4))
            .focus_visible(|s| s.shadow(c.focus()))
            .map(|b| match &self.emoji {
                Some(emoji) => b.child(emoji.clone()),
                None => b.child(icone("smiley", c.discret)),
            })
            .on_click(cx.listener(|vue, _, _, cx| {
                vue.choix_emoji = !vue.choix_emoji;
                cx.notify();
            }));
        let effacer = ecrit.then(|| {
            Button::new("effacer")
                .accessibility_label("Effacer le statut")
                .p(e(1.))
                .rounded(jetons::RAYON_PETIT)
                .cursor_pointer()
                .hover(|s| s.bg(c.b4))
                .focus_visible(|s| s.shadow(c.focus()))
                .child(icone("x", c.discret).size(e(4.)))
                .on_click(cx.listener(|vue, _, window, cx| {
                    vue.emoji = None;
                    vue.statut.update(cx, |s, cx| s.set_value("", window, cx));
                    vue.enregistrer(cx);
                    cx.notify();
                }))
                .into_any_element()
        });
        let vue = cx.entity();
        let grille = self.choix_emoji.then(|| {
            grille_emojis(c, move |emoji, _, cx| {
                vue.update(cx, |vue, cx| {
                    (vue.emoji, vue.choix_emoji) = (Some(emoji.into()), false);
                    vue.enregistrer(cx);
                    cx.notify();
                });
            })
        });

        let rond = div()
            .size(jetons::ICONE)
            .flex()
            .items_center()
            .justify_center()
            .child(div().size(e(2.5)).rounded_full().bg(point));
        let etat = self.etat.clone();
        let entete = div().child(bandeau(decor, e(21.), LARGEUR - e(3.), c.clair)).child(
            div()
                .px(e(2.5))
                .pb(e(2.5))
                .child(
                    div()
                        .mt(-e(8.5))
                        .size(e(19.))
                        .p(e(1.))
                        .rounded_full()
                        .bg(c.pop)
                        .relative()
                        .child(portrait),
                )
                .child(div().titre(jetons::TITRE_20).truncate().child(nom.clone()))
                .child(
                    div()
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .text_color(c.secondaire)
                        .child(format!("@{}", cle_pseudo(&nom))),
                )
                .child(div().mt(e(2.5)).child(saisie(
                    &self.statut,
                    Some(emoji.into_any_element()),
                    effacer,
                    window,
                    cx,
                )))
                .children(grille),
        );
        let filet = || div().flex_none().h(px(1.)).mx(e(1.)).my(px(6.)).bg(c.filet);
        let vue = cx.entity();
        let regler = |page: PageReglages| {
            let vue = vue.clone();
            move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut gpui_kit::App| {
                vue.update(cx, |vue, cx| {
                    vue.quitter(|etat, cx| etat.aller(Ecran::Reglages(page), cx), window, cx);
                });
            }
        };
        let contenu = div()
            .flex()
            .flex_col()
            .p(px(6.))
            .child(entete)
            .child(filet())
            .child(
                self.ligne("presence", rond, dit, false, cx)
                    .child(icone("caret-right", c.discret).size(e(3.5)))
                    .on_click(move |ev, window, cx| {
                        let entrees = presences(&etat, presence, couleurs(cx));
                        // À droite de la carte, à la hauteur de la ligne.
                        let x = e(20.) + LARGEUR + px(6.);
                        let y = ev.position().y - e(22.);
                        menu::ouvrir(gpui_kit::point(x, y), entrees, window, cx);
                    }),
            )
            .child(
                self.ligne(
                    "bonhomme",
                    icone("cat", c.secondaire),
                    "Changer mon bonhomme",
                    false,
                    cx,
                )
                .on_click(regler(PageReglages::Bonhomme)),
            )
            .child(
                self.ligne(
                    "profil",
                    icone("pencil-simple", c.secondaire),
                    "Modifier mon profil",
                    false,
                    cx,
                )
                .on_click(regler(PageReglages::Profil)),
            )
            .child(filet())
            .child(
                self.ligne("copier", icone("at", c.secondaire), "Copier mon pseudo", false, cx)
                    .on_click(cx.listener(move |vue, _, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(nom.to_string()));
                        vue.quitter(|_, _| {}, window, cx);
                    })),
            )
            .child(
                self.ligne("reglages", icone("gear-six", c.secondaire), "Réglages", false, cx)
                    .children(["Ctrl", ","].map(|touche| {
                        div()
                            .flex_none()
                            .px(e(1.75))
                            .rounded(jetons::RAYON_PETIT)
                            .shadow(filet_interieur(c.discret.opacity(0.35), px(1.)))
                            .taille(jetons::TEXTE_SECONDAIRE)
                            .text_color(c.discret)
                            .child(touche)
                    }))
                    .on_click(regler(PageReglages::VoixEtSon)),
            )
            .child(
                self.ligne("deconnecter", icone("sign-out", c.erreur), "Se déconnecter", true, cx)
                    .on_click(cx.listener(|vue, _, window, cx| {
                        vue.quitter(
                            |etat, cx| match etat.client.is_some() {
                                true => etat.deconnecter(cx),
                                false => etat.aller(Ecran::Connexion, cx),
                            },
                            window,
                            cx,
                        );
                    })),
            );
        let vue = cx.entity();
        flottante(
            &self.clavier,
            "Mon statut",
            |p| {
                p.w(LARGEUR)
                    .left(e(20.))
                    .bottom(e(16.))
                    .max_h(window.viewport_size().height - e(27.))
            },
            move |window, cx| vue.update(cx, |vue, cx| vue.quitter(|_, _| {}, window, cx)),
            contenu,
            window,
            cx,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_emoji_de_tete_se_separe() {
        assert_eq!(decouper("🏆 volant réparé"), (Some("🏆"), "volant réparé"));
        assert_eq!(decouper("❤️"), (Some("❤️"), ""));
        assert_eq!(decouper("Écoute un truc"), (None, "Écoute un truc"));
        assert_eq!(decouper("être là"), (None, "être là"));
        assert_eq!(decouper("... bof"), (None, "... bof"));
        assert_eq!(decouper(""), (None, ""));
    }

    #[test]
    fn demain_a_huit_heures_meme_au_changement_d_heure() {
        for (ici, attendu) in [
            ("2026-12-27T21:03[Europe/Paris]", "2026-12-28T08:00[Europe/Paris]"),
            // Dans la nuit, l'heure passe de 2 h à 3 h.
            ("2026-03-28T23:00[Europe/Paris]", "2026-03-29T08:00[Europe/Paris]"),
            ("2026-12-31T00:10[Europe/Paris]", "2027-01-01T08:00[Europe/Paris]"),
        ] {
            let (ici, attendu): (ZonedDateTime, ZonedDateTime) =
                (ici.parse().unwrap(), attendu.parse().unwrap());
            assert_eq!(demain_matin(&ici), Some(attendu.timestamp().as_millisecond()));
        }
    }
}
