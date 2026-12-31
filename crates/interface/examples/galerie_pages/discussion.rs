//! Pages 4 et 5 : la maquette 1 assemblée avec les composants communs, puis les autres états.
//! Les pseudos et les messages sont ceux de la maquette : ils ne vivent qu'ici.

use std::rc::Rc;

use gpui_kit::{AnyElement, base::Button, rgb};
use interface::markdown::{Bloc, analyser};
use protocole::IdUtilisateur;

use super::*;

const MOI: IdUtilisateur = IdUtilisateur(1);

fn blocs(source: &str) -> Rc<[Bloc]> {
    analyser(source, |id| (id == MOI).then(|| "Alexis".into())).into()
}

fn auteur(qui: &str, corps: Couleur, c: Couleurs) -> Auteur {
    Auteur {
        nom: qui.to_string().into(),
        couleur: c.pseudo(corps),
        image: Some(avatar(qui, false)),
    }
}

fn rail(cx: &App) -> RailServeurs {
    RailServeurs::default()
        .child(PastilleServeur::new("mp", "Messages").icone("chats-circle").non_lus(2))
        .child(separateur_rail(cx))
        .child(
            PastilleServeur::new("canapes", "Les Canapés")
                .image(maquette("obj-couch.png"))
                .selectionnee(true),
        )
        .child(PastilleServeur::new("feu", "Le Feu").image(maquette("obj-fire.png")).non_lus(5))
        .child(PastilleServeur::new("clap", "Ciné").image(maquette("obj-clap.png")))
        .child(PastilleServeur::new("plus", "Ajouter un serveur"))
}

fn colonne(cx: &App) -> ColonneSalons {
    let c = couleurs(cx);
    let salon = |icone, nom: &'static str| LigneSalon::new(nom, icone, nom);
    let membre = |qui: &'static str, parle: bool, etat: Option<&'static str>| {
        let ligne = LigneMembreVocal::new(qui, qui, Some(avatar(qui, false))).parle(if parle {
            0.45
        } else {
            0.
        });
        match etat {
            Some(icone) => ligne.etat(icone),
            None => ligne,
        }
    };

    let appel = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(e(3.))
        .px(e(3.))
        .py(e(2.5))
        .border_t_1()
        .border_color(c.filet)
        .child(CourbeAudio::new(
            [0.25, 0.9, 0.45, 0.3, 0.55].map(|niveau| Barre { niveau, couleur: c.succes }).to_vec(),
            e(4.),
        ))
        .child(
            div().flex_1().child(div().font_weight(FontWeight::SEMIBOLD).child("Le Canapé")).child(
                div()
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.discret)
                    .child("18 ms, 5 personnes"),
            ),
        )
        .child(
            Button::new("raccrocher")
                .accessibility_label("Raccrocher")
                .size(jetons::CONTROLE)
                .child(icone_pleine("phone-disconnect", c.danger)),
        );

    let moi = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(e(1.5))
        .pt(e(2.5))
        .pb(e(1.))
        .pl(e(3.))
        .border_t_1()
        .border_color(c.filet)
        .child(Avatar::new(e(8.), Some(avatar("Alexis", false))).statut(Statut::EnLigne))
        .child(div().flex_1().ml(e(1.)).font_weight(FontWeight::SEMIBOLD).child("Alexis"))
        .child(BoutonIcone::new("micro", "microphone", "Couper le micro"))
        .child(BoutonIcone::new("casque", "headphones", "Couper le son"))
        .child(BoutonIcone::new("reglages", "gear-six", "Réglages"));

    ColonneSalons::new("Les Canapés")
        .menu(|_, _, _| {})
        .child(TitreSection::new("Discussions").premier())
        .child(salon("hash", "général").selectionnee(true))
        .child(salon("hash", "clips").non_lus(3))
        .child(salon("hash", "bons-plans"))
        .child(salon("hash", "musique"))
        .child(TitreSection::new("Vocaux"))
        .child(salon("couch", "Le Canapé").vive(true))
        .child(membre("Zélie", true, None))
        .child(membre("Alexis", false, None))
        .child(membre("Nono", true, Some("screencast")))
        .child(membre("Baptou", false, Some("speaker-hifi")))
        .child(membre("Kiwi", false, Some("microphone-slash")))
        .child(div().flex_none().h(e(1.5)))
        .child(salon("trophy", "Ranked"))
        .child(salon("moon", "AFK"))
        .pied(appel)
        .pied(moi)
}

fn membres(cx: &App) -> AnyElement {
    let c = couleurs(cx);
    let titre = |texte: &'static str| {
        div().mb(e(1.)).taille(jetons::TEXTE_SECONDAIRE).text_color(c.discret).child(texte)
    };
    let ligne = |qui: &'static str, detail: &'static str, statut: Statut| {
        div()
            .flex()
            .items_center()
            .gap(e(3.))
            .h(e(12.))
            .when(statut == Statut::HorsLigne, |d| d.opacity(0.72))
            .child(Avatar::new(e(8.), Some(avatar(qui, false))).statut(statut))
            .child(
                div()
                    .child(div().font_weight(FontWeight::SEMIBOLD).line_height(e(5.)).child(qui))
                    .child(
                        div()
                            .taille(jetons::TEXTE_SECONDAIRE)
                            .text_color(c.secondaire)
                            .child(detail),
                    ),
            )
    };
    div()
        .flex()
        .flex_col()
        .flex_none()
        .w(jetons::PANNEAU_DROIT)
        .h_full()
        .px(e(4.))
        .py(e(3.))
        .bg(c.b1)
        .child(
            div().mb(e(5.)).child(
                CarteSalonVocal::new("canape", "Le Canapé", 5)
                    .visuel(salon::vignette_piece(
                        protocole::Decor::Salon,
                        false,
                        gpui_kit::size(jetons::PANNEAU_DROIT - e(8.), e(31.)),
                    ))
                    .on_ouvrir(|_, _, _| {}),
            ),
        )
        .child(titre("En ligne, 5"))
        .child(ligne("Zélie", "En vocal", Statut::EnLigne))
        .child(ligne("Alexis", "En vocal", Statut::EnLigne))
        .child(ligne("Nono", "Partage son écran", Statut::EnLigne))
        .child(ligne("Baptou", "Sur enceintes", Statut::EnLigne))
        .child(ligne("Kiwi", "Mange un truc", Statut::Absent))
        .child(titre("Hors ligne, 3").mt(e(5.)))
        .child(ligne("Marlo", "Vu hier", Statut::HorsLigne))
        .child(ligne("Inès", "Vue lundi", Statut::HorsLigne))
        .child(ligne("Tim", "Vu il y a 2 h", Statut::HorsLigne))
        .into_any_element()
}

impl Galerie {
    /// La maquette 1.
    pub(super) fn discussion(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let reaction =
            |id: &'static str, icone, nombre, mienne| Reaction::new(id, icone, nombre, mienne);

        let messages = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .justify_end()
            .overflow_hidden()
            .pb(e(5.))
            .child(SeparateurDate::new("Aujourd'hui"))
            .child(LigneMessage::new(
                "m1",
                auteur("Zélie", Couleur::Jaune, c),
                "20:41",
                blocs("qui est chaud pour une course ce soir ? j'ai enfin réparé mon volant"),
            ))
            .child(
                LigneMessage::new(
                    "m2",
                    auteur("Baptou", Couleur::Turquoise, c),
                    "20:43",
                    blocs("moi, mais je reste sur les enceintes, flemme du casque"),
                )
                .reaction(reaction("canape", "couch", 3, true)),
            )
            .child(
                LigneMessage::new(
                    "m3",
                    auteur("Nono", Couleur::Ciel, c),
                    "20:58",
                    blocs("le dépassement de l'année, je m'en remets pas"),
                )
                .piece(Piece::Video {
                    vignette: maquette("rally.png"),
                    largeur: 1612,
                    hauteur: 907,
                    duree_ms: 14_000,
                })
                .reaction(reaction("feu", "fire", 4, true).teinte(rgb(0xFF8A4C).into()))
                .reaction(reaction("coupe", "trophy", 2, false).teinte(rgb(0xFFCB5C).into())),
            )
            .child(
                LigneMessage::new(
                    "m4",
                    auteur("Kiwi", Couleur::Rose, c),
                    "21:02",
                    blocs("<@1> à toi de lancer, on t'attend"),
                )
                .moi(MOI),
            );

        let centre = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(c.b2)
            .child(
                EnTete::new(Some("hash"), "général")
                    .child(BoutonIcone::new("epingles", "push-pin", "Messages épinglés"))
                    .child(BoutonIcone::new("chercher", "magnifying-glass", "Rechercher"))
                    .child(BoutonIcone::new("gens", "users-three", "Membres").actif(true)),
            )
            .child(messages)
            .child(self.saisies[0].clone());

        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(c.b0)
            .child(BarreTitre)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(rail(cx))
                    .child(colonne(cx))
                    .child(centre)
                    .child(membres(cx)),
            )
            .into_any_element()
    }

    /// Les états que la maquette 1 ne montre pas, et les listes déroulantes.
    pub(super) fn etats(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let messages = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(e(215.))
            .h_full()
            .overflow_hidden()
            .pt(e(2.))
            .child(SeparateurDate::new("Hier"))
            .child(
                LigneMessage::new(
                    "e1",
                    auteur("Nono", Couleur::Ciel, c),
                    "18:02",
                    blocs(
                        "**gras**, *italique*, ***les deux***, `code` et [un lien](https://exemple.fr) puis \
                         https://exemple.fr/suite.\n> une citation\n- premier\n  1. imbriqué\n\
                         ```\nfn main() {\n    println!(\"<b>pas du HTML</b>\");\n}\n```",
                    ),
                )
                .modifie(true),
            )
            .child(
                LigneMessage::new(
                    "e2",
                    auteur("Zélie", Couleur::Jaune, c),
                    "18:04",
                    blocs("oui, et [ce lien](javascript:alert(1)) reste du texte"),
                )
                .reponse("Nono", c.pseudo(Couleur::Ciel), "gras, italique, code et un lien")
                .piece(Piece::Image {
                    source: maquette("camp.png"),
                    nom: "campement.png".into(),
                    largeur: 320,
                    hauteur: 180,
                }),
            )
            .child(
                LigneMessage::new(
                    "e3",
                    auteur("Alexis", Couleur::Orange, c),
                    "18:05",
                    blocs("ce message part"),
                )
                .envoi(Envoi::EnCours),
            )
            .child(
                LigneMessage::new(
                    "e4",
                    auteur("Alexis", Couleur::Orange, c),
                    "18:05",
                    blocs("celui-ci n'est pas parti"),
                )
                .envoi(Envoi::Echec),
            );

        let section = |titre: &'static str| {
            div().flex().flex_col().gap(e(3.)).child(div().titre(jetons::TITRE_16).child(titre))
        };
        let droite = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(e(6.))
            .p(e(8.))
            .child(section("Liste déroulante").child(self.listes[0].clone()))
            // La place de la liste ouverte.
            .child(div().h(e(25.)))
            .child(section("Avec icône et bouton").child(self.listes[1].clone()))
            .child(
                section("Carte de salon sans image").child(
                    div()
                        .w(e(60.))
                        .child(CarteSalonVocal::new("afk", "AFK", 0).on_ouvrir(|_, _, _| {})),
                ),
            )
            .child(section("Champ d'écriture long").child(self.saisies[1].clone()));

        div().flex().size_full().bg(c.b2).child(messages).child(droite).into_any_element()
    }
}
