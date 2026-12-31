//! Recherche et ses filtres (maquettes 48 et 33) : `de:`, `dans:`, `contient:`, `mentionne:`,
//! `avant:`, `après:` et `épinglé`.

use gpui_kit::{
    AnyElement, Context, Div, FontWeight, HighlightStyle, ObjectFit, SharedString, Stateful,
    StyledText, Window, base::Button, div, img, prelude::*, px,
};
use jiff::{civil::Date, tz::TimeZone};
use protocole::{GenreContenu, GenreSalon, IdSalon, IdUtilisateur, Recherche, limites::cle_pseudo};

use super::{Discussion, RECHERCHE, fil, fil::Genre, panneaux::Droite};
use crate::{
    composants::*,
    etat::{Ecran, Etat},
    jetons::{self, e},
    markdown::lien_sur,
    theme::{contour, couleurs, filet_interieur},
};

const CONTENUS: [(&str, GenreContenu); 4] = [
    ("image", GenreContenu::Image),
    ("video", GenreContenu::Video),
    ("lien", GenreContenu::Lien),
    ("fichier", GenreContenu::Fichier),
];

/// Nom lu et identifiant, de ce qu'un filtre peut désigner.
type Personnes = Vec<(IdUtilisateur, String)>;
type Salons = Vec<(IdSalon, String)>;

/// Les filtres proposés : ce qui s'écrit, ce qu'on attend, l'icône.
const AFFINER: [(&str, &str, &str); 6] = [
    ("de:", "une personne", "user"),
    ("dans:", "un salon", "hash"),
    ("contient:", "image, vidéo, lien, fichier", "paperclip"),
    ("mentionne:", "une personne", "at"),
    // « après: » se tape de la même façon ; une seule ligne les annonce (maquette 48).
    ("avant:", "une date", "calendar-blank"),
    ("épinglé", "", "push-pin"),
];

#[derive(Debug, Default, PartialEq)]
pub(super) struct Filtres {
    /// Sans le salon ni le serveur quand `dans:` manque.
    pub demande: Recherche,
    /// Les filtres compris : le morceau tapé et sa forme lisible.
    pub puces: Vec<(String, String)>,
    /// Un filtre dont la valeur ne désigne rien.
    pub inconnu: Option<String>,
}

impl Filtres {
    pub fn vide(&self) -> bool {
        self.puces.is_empty() && self.demande.texte.is_empty() && self.inconnu.is_none()
    }
}

const RECENTES_MAX: usize = 5;

/// Range une recherche en tête, sans doublon.
pub(super) fn retenir(recentes: &mut Vec<String>, saisie: &str) {
    let saisie = saisie.trim();
    if saisie.is_empty() {
        return;
    }
    recentes.retain(|r| r != saisie);
    recentes.insert(0, saisie.to_string());
    recentes.truncate(RECENTES_MAX);
}

/// `31/12/2026` ou `2026-12-31`, au début du jour, ici.
fn jour(valeur: &str) -> Option<i64> {
    let date: Date = match valeur.split('/').collect::<Vec<_>>()[..] {
        [j, m, a] => Date::new(a.parse().ok()?, m.parse().ok()?, j.parse().ok()?).ok()?,
        _ => valeur.parse().ok()?,
    };
    let minuit = TimeZone::system().to_timestamp(date.at(0, 0, 0, 0)).ok()?;
    Some(minuit.as_millisecond())
}

/// Sépare les filtres des mots cherchés. `personnes` et `salons` : clé sans accent, et nom lu.
pub(super) fn lire(
    saisie: &str,
    personnes: &[(IdUtilisateur, String)],
    salons: &[(IdSalon, String)],
) -> Filtres {
    let mut f = Filtres::default();
    let mut mots = Vec::new();
    // « de : nono » s'écrit aussi avec des espaces.
    let saisie = saisie.replace(" : ", ":");
    for morceau in saisie.split_whitespace() {
        if cle_pseudo(morceau) == "epingle" {
            f.demande.epingle = Some(true);
            f.puces.push((morceau.into(), "épinglé".into()));
            continue;
        }
        let Some((cle, valeur)) = morceau.split_once(':') else {
            mots.push(morceau);
            continue;
        };
        let cle = cle_pseudo(cle);
        let voulue = cle_pseudo(valeur.trim_start_matches(['@', '#']));
        let personne = || personnes.iter().find(|p| cle_pseudo(&p.1) == voulue);
        let lu: Option<String> = match cle.as_str() {
            "de" | "mentionne" | "dans" | "contient" | "avant" | "apres" if valeur.is_empty() => {
                // En train d'être tapé.
                continue;
            }
            "de" => personne().map(|(id, nom)| {
                f.demande.auteur = Some(*id);
                format!("de : {nom}")
            }),
            "mentionne" => personne().map(|(id, nom)| {
                f.demande.mentionne = Some(*id);
                format!("mentionne : {nom}")
            }),
            "dans" => salons.iter().find(|s| cle_pseudo(&s.1) == voulue).map(|(id, nom)| {
                f.demande.salon = Some(*id);
                format!("dans : {nom}")
            }),
            "contient" => CONTENUS.iter().find(|c| c.0 == voulue).map(|(_, genre)| {
                f.demande.contient = Some(*genre);
                format!("contient : {valeur}")
            }),
            "avant" => jour(valeur).map(|quand| {
                f.demande.jusqu_a = Some(quand);
                format!("avant : {valeur}")
            }),
            // Le jour donné ne compte pas : à partir du lendemain.
            "apres" => jour(valeur).map(|quand| {
                f.demande.depuis = Some(quand + 86_400_000);
                format!("après : {valeur}")
            }),
            // Une adresse, une heure : des mots comme les autres.
            _ => {
                mots.push(morceau);
                continue;
            }
        };
        match lu {
            Some(lu) => f.puces.push((morceau.into(), lu)),
            None => f.inconnu = Some(morceau.into()),
        }
    }
    f.demande.texte = mots.join(" ");
    f
}

/// Le même tri que le serveur, pour les données d'exemple.
fn correspond(m: &fil::Message, r: &Recherche) -> bool {
    let contient = |genre| {
        m.pieces.iter().any(|p| match genre {
            GenreContenu::Image => p.genre == fil::Genre::Image,
            GenreContenu::Video => p.genre == fil::Genre::Video,
            GenreContenu::Fichier => p.genre == fil::Genre::Fichier,
            GenreContenu::Lien => false,
        }) || (genre == GenreContenu::Lien && m.texte.split_whitespace().any(lien_sur))
    };
    let quand = m.envoye_le();
    (r.texte.is_empty() || m.contient(&r.texte))
        && r.auteur.is_none_or(|a| m.auteur == a)
        && r.mentionne.is_none_or(|q| m.texte.contains(&format!("<@{}>", q.0)))
        && r.contient.is_none_or(contient)
        && r.epingle.is_none_or(|e| m.epingle == e)
        && r.depuis.is_none_or(|d| quand == 0 || quand >= d)
        && r.jusqu_a.is_none_or(|d| quand == 0 || quand < d)
}

/// Le mot trouvé en jaune, s'il se repère sans ambiguïté.
fn surligne(texte: &str, mot: &str, style: HighlightStyle) -> StyledText {
    let (bas, mot) = (texte.to_lowercase(), mot.to_lowercase());
    let plage = (bas.len() == texte.len() && !mot.is_empty())
        .then(|| bas.find(&mot).map(|i| i..i + mot.len()))
        .flatten()
        .filter(|p| texte.is_char_boundary(p.start) && texte.is_char_boundary(p.end));
    StyledText::new(texte.to_string()).with_highlights(plage.map(|p| (p, style)))
}

impl Discussion {
    /// Salons texte du serveur montré, et ceux qui l'habitent.
    fn connus(&self, etat: &Etat) -> (Personnes, Salons) {
        let personnes =
            self.membres_du_salon(etat).into_iter().map(|u| (u.id, u.pseudo.clone())).collect();
        let salons = etat
            .salons
            .iter()
            .filter(|s| s.serveur == etat.serveur)
            .map(|s| (s.id, s.nom.clone()))
            .collect();
        (personnes, salons)
    }

    pub(super) fn filtres(&self, cx: &gpui_kit::App) -> Filtres {
        let saisie = self.recherche.read(cx).value();
        let (personnes, salons) = self.connus(self.etat.read(cx));
        lire(&saisie, &personnes, &salons)
    }

    pub(super) fn chercher(&mut self, cx: &mut Context<Self>) {
        let filtres = self.filtres(cx);
        (self.cherche, self.trouves) = (None, Vec::new());
        if filtres.vide() || filtres.inconnu.is_some() {
            return;
        }
        let etat = self.etat.read(cx);
        let (serveur, moi) = (etat.serveur, etat.moi);
        let mut demande = filtres.demande;
        if self.privee {
            demande.salon = Some(self.salon);
        } else if demande.salon.is_none() {
            demande.serveur = Some(serveur);
        }
        let Some(client) = etat.client.clone() else {
            // Sans serveur : ce qui est chargé.
            let ici: Vec<IdSalon> = match demande.salon {
                Some(salon) => vec![salon],
                None => etat
                    .salons
                    .iter()
                    .filter(|s| s.serveur == serveur && s.genre == GenreSalon::Texte)
                    .map(|s| s.id)
                    .collect(),
            };
            let depot = self.depot.read(cx);
            self.trouves = ici
                .into_iter()
                .filter_map(|s| depot.fils.get(&s).map(|f| (s, f)))
                .flat_map(|(s, f)| f.messages.iter().map(move |m| (s, m)))
                .filter(|(_, m)| correspond(m, &demande))
                .map(|(s, m)| (s, m.clone()))
                .collect();
            self.trouves.sort_by_key(|(_, m)| m.id);
            return;
        };
        // Remplacer la tâche abandonne la recherche précédente.
        // shortcut: la première page seulement ; `avant` pour la suite quand elle manquera.
        self.cherche = Some(cx.spawn(async move |vue, cx| {
            cx.background_executor().timer(RECHERCHE).await;
            let page = client.rechercher(demande).await;
            let _ = vue.update(cx, |vue, cx| {
                vue.cherche = None;
                match page {
                    Ok(page) => {
                        let messages = page.messages.into_iter();
                        vue.trouves =
                            messages.map(|m| (m.salon, fil::Message::recu(m, moi))).collect();
                    }
                    Err(echec) => vue.erreur = Some(echec.message.into()),
                }
                cx.notify();
            });
        }));
    }

    /// Ajoute un filtre ou sa valeur au champ, et y laisse le curseur.
    fn completer(&mut self, saisie: String, window: &mut Window, cx: &mut Context<Self>) {
        self.recherche.update(cx, |champ, cx| {
            champ.set_value(saisie, window, cx);
            champ.focus(window, cx);
        });
        // `set_value` ne prévient pas.
        self.chercher(cx);
        cx.notify();
    }

    /// Une ligne cliquable sous le champ.
    fn proposition(
        &self,
        rang: usize,
        icone_de: &'static str,
        titre: String,
        detail: &'static str,
        saisie: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = couleurs(cx);
        let halo = c.halo(c.b1, c.accent);
        let vue = cx.entity();
        Button::new(("affiner", rang))
            .accessibility_label(format!("{titre} {detail}"))
            .flex()
            .flex_none()
            .justify_start()
            .items_center()
            .gap(e(2.5))
            .w_full()
            .h(jetons::CONTROLE)
            .px(e(2.))
            .rounded(jetons::RAYON_LIGNE)
            .cursor_pointer()
            .group("proposition")
            .hover(|s| s.bg(c.accent).text_color(c.sur_accent))
            .focus_visible(|s| s.shadow(halo))
            .child(
                icone(icone_de, c.secondaire)
                    .group_hover("proposition", |s| s.text_color(c.sur_accent)),
            )
            .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).child(titre))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.discret)
                    .group_hover("proposition", |s| s.text_color(c.sur_accent))
                    .child(detail),
            )
            .on_click(move |_, window, cx| {
                vue.update(cx, |vue, cx| vue.completer(saisie.clone(), window, cx));
            })
            .into_any_element()
    }

    /// Sous le champ : les valeurs du filtre en cours de frappe, sinon les filtres.
    fn affiner(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let saisie = self.recherche.read(cx).value().to_string();
        let debut = saisie.rfind(char::is_whitespace).map_or(0, |i| i + 1);
        let (avant, dernier) = saisie.split_at(debut);
        let (personnes, salons) = self.connus(self.etat.read(cx));
        let filtre = dernier.split_once(':').map(|(cle, v)| (cle_pseudo(cle), cle, cle_pseudo(v)));
        if let Some((cle, tapee, valeur)) = filtre {
            let (icone_de, noms): (&str, Vec<String>) = match cle.as_str() {
                "de" | "mentionne" => ("user", personnes.into_iter().map(|p| p.1).collect()),
                "dans" => ("hash", salons.into_iter().map(|s| s.1).collect()),
                "contient" => ("paperclip", CONTENUS.iter().map(|c| c.0.into()).collect()),
                _ => ("", Vec::new()),
            };
            // Déjà complet : plus rien à proposer.
            if noms.iter().all(|n| cle_pseudo(n) != valeur) {
                return noms
                    .into_iter()
                    .filter(|n| cle_pseudo(n).starts_with(&valeur))
                    .enumerate()
                    .map(|(i, nom)| {
                        // Un nom de salon avec des espaces se cherche par sa clé sans eux.
                        let suite = format!("{avant}{tapee}:{} ", cle_pseudo(&nom));
                        self.proposition(i, icone_de, nom, "", suite, cx)
                    })
                    .collect();
            }
        }
        if !saisie.trim().is_empty() {
            return Vec::new();
        }
        AFFINER
            .iter()
            .enumerate()
            .map(|(i, (filtre, detail, icone_de))| {
                let suite = match filtre.ends_with(':') {
                    true => (*filtre).to_string(),
                    false => format!("{filtre} "),
                };
                let titre = match *filtre {
                    "avant:" => "avant ou après :".into(),
                    f => f.replace(':', " :"),
                };
                self.proposition(i, icone_de, titre, detail, suite, cx)
            })
            .collect()
    }

    /// Rien de cherché encore : le champ se tient dans l'en-tête, avec son menu (maquette 48).
    pub(super) fn recherche_en_entete(&self, cx: &mut Context<Self>) -> bool {
        let f = self.filtres(cx);
        f.puces.is_empty()
            && f.demande.texte.is_empty()
            && (f.inconnu.is_none() || !self.affiner(cx).is_empty())
    }

    pub(super) fn retenir_recherche(&mut self, cx: &mut Context<Self>) {
        let saisie = self.recherche.read(cx).value();
        self.depot.update(cx, |d, _| retenir(&mut d.recentes, &saisie));
    }

    pub(super) fn menu_recherche(&mut self, cx: &mut Context<Self>) -> Div {
        let c = couleurs(cx);
        let touche = |nom: &'static str| {
            div()
                .flex_none()
                .px(e(2.))
                .rounded(jetons::RAYON_PETIT)
                .bg(c.b2)
                .shadow(filet_interieur(c.filet, px(1.)))
                .taille(jetons::TEXTE_SECONDAIRE)
                .text_color(c.secondaire)
                .child(nom)
        };
        let commande = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
        let titre = |texte: &'static str| {
            div()
                .px(e(2.))
                .py(e(1.))
                .taille(jetons::TEXTE_SECONDAIRE)
                .text_color(c.discret)
                .child(texte)
        };
        let mut lignes = vec![titre("Affiner").into_any_element()];
        lignes.extend(self.affiner(cx));
        let vide = self.recherche.read(cx).value().is_empty();
        let recentes = self.depot.read(cx).recentes.clone();
        if vide && !recentes.is_empty() {
            lignes.push(div().flex_none().my(e(1.)).h(px(1.)).bg(c.filet).into_any_element());
            lignes.push(titre("Recherches récentes").into_any_element());
            for (i, recente) in recentes.into_iter().enumerate() {
                lignes.push(self.proposition(
                    AFFINER.len() + i,
                    "clock-counter-clockwise",
                    recente.clone(),
                    "",
                    recente,
                    cx,
                ));
            }
        }
        let mut ombre = contour(c.ombre.opacity(0.5), px(0.));
        ombre.offset.y = e(2.);
        ombre.blur_radius = e(6.);
        div()
            .absolute()
            .occlude()
            .top(e(1.5))
            .right(e(4.))
            .flex()
            .flex_col()
            .gap(e(2.5))
            .w(e(100.))
            .max_w(gpui_kit::relative(0.9))
            .child(
                Champ::new(&self.recherche)
                    .icone("magnifying-glass")
                    .compact()
                    .fin(div().flex().gap(e(2.)).child(touche(commande)).child(touche("F"))),
            )
            .child(
                div()
                    .id("menu-recherche")
                    .flex()
                    .flex_col()
                    .max_h(e(122.))
                    .overflow_y_scroll()
                    .p(e(2.))
                    .rounded(jetons::RAYON_IMAGE)
                    .bg(c.fond_menu())
                    .shadow(vec![ombre, contour(c.filet, px(1.))])
                    .children(lignes),
            )
    }

    pub(super) fn panneau_recherche(
        &mut self,
        cadre: Stateful<Div>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let c = couleurs(cx);
        let filtres = self.filtres(cx);
        let affiner = self.affiner(cx);
        let puces: Vec<_> = filtres
            .puces
            .iter()
            .enumerate()
            .map(|(i, (morceau, lu))| {
                let morceau = morceau.clone();
                let vue = cx.entity();
                Bouton::new(("puce", i), lu.clone()).icone("x").on_click(move |_, window, cx| {
                    vue.update(cx, |vue, cx| {
                        let saisie = vue.recherche.read(cx).value().replace(" : ", ":");
                        let reste: Vec<_> =
                            saisie.split_whitespace().filter(|m| *m != morceau).collect();
                        vue.completer(reste.join(" "), window, cx);
                    });
                })
            })
            .collect();
        let message = match &filtres.inconnu {
            Some(morceau) => Some(format!("« {morceau} » ne désigne rien. Vérifie le nom.")),
            None if filtres.vide() => None,
            None if self.cherche.is_some() => Some("Recherche…".into()),
            None if self.trouves.is_empty() => Some("Rien trouvé. Essaie un autre mot.".into()),
            None => None,
        };
        let nombre = self.trouves.len();
        let tri = (nombre > 0).then(|| {
            let onglet = |id: &'static str, nom: &'static str, anciens: bool| {
                let choisi = self.anciens == anciens;
                let halo = c.halo(c.b1, c.accent);
                Button::new(id)
                    .accessibility_label(nom)
                    .flex()
                    .items_center()
                    .h(jetons::CONTROLE)
                    .px(e(3.))
                    .rounded(jetons::RAYON_CONTROLE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .cursor_pointer()
                    .when(choisi, |b| b.bg(c.b4))
                    .when(!choisi, |b| b.text_color(c.secondaire).hover(|s| s.bg(c.b3)))
                    .focus_visible(|s| s.shadow(halo))
                    .child(nom)
                    .on_click(cx.listener(move |vue, _, _, cx| {
                        vue.anciens = anciens;
                        cx.notify();
                    }))
            };
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(e(1.))
                .mb(e(2.))
                .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(match nombre {
                    1 => "1 résultat".to_string(),
                    n => format!("{n} résultats"),
                }))
                .child(onglet("recents", "Récents", false))
                .child(onglet("anciens", "Anciens", true))
        });
        let mot = filtres.demande.texte;
        let style = HighlightStyle {
            background_color: Some(c.voix),
            color: Some(c.sur_accent),
            ..Default::default()
        };
        let mut trouves: Vec<&(IdSalon, fil::Message)> = self.trouves.iter().collect();
        if !self.anciens {
            trouves.reverse();
        }
        let cartes: Vec<_> = trouves
            .into_iter()
            .map(|(salon, m)| {
                let etat = self.etat.read(cx);
                let nom = etat.nom(m.auteur);
                let couleur =
                    etat.utilisateur(m.auteur).map_or(c.discret, |u| c.pseudo(u.bonhomme.c1));
                let image = self.etat.update(cx, |etat, cx| {
                    etat.avatar(m.auteur, e(8.), false, window, cx)
                });
                // La première image ou vidéo déjà chargée.
                let vignette = m.pieces.iter().find_map(|p| {
                    p.source.clone().filter(|_| matches!(p.genre, Genre::Image | Genre::Video))
                });
                let etat = self.etat.read(cx);
                let lieu: SharedString = etat
                    .salon(*salon)
                    .map_or_else(SharedString::default, |s| format!("# {}", s.nom).into());
                let extrait = m.extrait(|id| etat.utilisateur(id).map(|u| u.pseudo.clone()));
                let quand = format!("{}, {}", m.jour(), m.heure);
                let (vue, salon, id) = (cx.entity(), *salon, m.id);
                let halo = c.halo(c.b1, c.accent);
                let discret = || div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.discret);
                Button::new(("trouve", id as usize))
                    .accessibility_label(format!("{nom}, {quand} : {extrait}"))
                    .flex()
                    .flex_col()
                    .flex_none()
                    .items_start()
                    .gap(px(2.))
                    .w_full()
                    .mb(e(2.))
                    .p(e(3.))
                    .rounded(jetons::RAYON_CONTROLE)
                    .bg(c.b2)
                    .cursor_pointer()
                    .hover(|s| s.bg(c.b3))
                    .focus_visible(|s| s.shadow(halo))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .w_full()
                            .child(discret().child(lieu))
                            .child(discret().child(quand)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(e(2.5))
                            .w_full()
                            .mt(e(1.5))
                            .child(Avatar::new(e(8.), image))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .titre(jetons::TEXTE)
                                            .text_color(couleur)
                                            .child(nom),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .taille(jetons::TEXTE_SECONDAIRE)
                                            .line_clamp(3)
                                            .child(surligne(&extrait, &mot, style)),
                                    )
                                    .children(vignette.map(|source| {
                                        img(source)
                                            .w_full()
                                            .h(e(30.))
                                            .mt(e(1.5))
                                            .rounded(jetons::RAYON_CONTROLE)
                                            .object_fit(ObjectFit::Cover)
                                    })),
                            ),
                    )
                    .on_click(move |_, _, cx| {
                        vue.update(cx, |vue, cx| vue.aller_au_resultat(salon, id, cx));
                    })
            })
            .collect();
        let vue = cx.entity();
        let fermer = BoutonIcone::new("fermer-recherche", "x", "Fermer la recherche").on_click(
            move |_, window, cx| {
                vue.update(cx, |vue, cx| vue.montrer(Droite::Recherche, window, cx));
            },
        );
        cadre
            .child(
                div()
                    .flex_none()
                    .mb(e(2.))
                    .child(Champ::new(&self.recherche).icone("magnifying-glass").fin(fermer)),
            )
            .children(
                (!filtres.puces.is_empty()).then(|| {
                    div().flex().flex_wrap().flex_none().gap(e(1.)).mb(e(2.)).children(puces)
                }),
            )
            .children(affiner)
            .children(tri)
            .children(message.map(|texte: String| {
                div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.secondaire).child(texte)
            }))
            .children(cartes)
    }

    fn aller_au_resultat(&mut self, salon: IdSalon, id: i64, cx: &mut Context<Self>) {
        self.retenir_recherche(cx);
        if salon == self.salon {
            return self.aller_au_message(id, cx);
        }
        // La vue du salon visé le montrera une fois chargé.
        self.depot.update(cx, |d, _| d.cible = Some((salon, id)));
        self.etat.update(cx, |e, cx| e.aller(Ecran::Texte(salon), cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filtres_compris() {
        let personnes = [(IdUtilisateur(3), "Zoé".to_string())];
        let salons = [(IdSalon(2), "clips".to_string())];
        let f = |s| lire(s, &personnes, &salons);
        let lu = f("virage de : @zoe dans:#Clips contient:vidéo épinglé à 20:30");
        assert_eq!(lu.demande.texte, "virage à 20:30");
        assert_eq!(lu.demande.auteur, Some(IdUtilisateur(3)));
        assert_eq!(lu.demande.salon, Some(IdSalon(2)));
        assert_eq!(lu.demande.contient, Some(GenreContenu::Video));
        assert_eq!(lu.demande.epingle, Some(true));
        assert_eq!(lu.puces.len(), 4);
        assert_eq!(f("de:personne").inconnu.as_deref(), Some("de:personne"));
        assert!(f("de:").vide());
        let dates = f("avant:31/12/2026 après:2026-12-01").demande;
        // Du 2 au 30 décembre compris.
        assert_eq!(dates.jusqu_a.zip(dates.depuis).map(|(a, b)| (a - b) / 86_400_000), Some(29));
        assert!(f("avant:hier").inconnu.is_some());
    }

    #[test]
    fn recherches_recentes() {
        let mut r = Vec::new();
        for s in ["a", " b ", "", "a", "c", "d", "e", "f"] {
            retenir(&mut r, s);
        }
        assert_eq!(r, ["f", "e", "d", "c", "a"]);
    }
}
