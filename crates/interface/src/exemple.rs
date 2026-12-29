//! Données d'exemple des maquettes, pour les photos et les essais. L'application lancée ne les
//! montre jamais.

use protocole::*;

use crate::etat::{Etat, Present};

pub(crate) const ALEXIS: IdUtilisateur = IdUtilisateur(1);
pub(crate) const ZELIE: IdUtilisateur = IdUtilisateur(2);
pub(crate) const NONO: IdUtilisateur = IdUtilisateur(3);
pub(crate) const BAPTOU: IdUtilisateur = IdUtilisateur(4);
pub(crate) const KIWI: IdUtilisateur = IdUtilisateur(5);
pub(crate) const MARLO: IdUtilisateur = IdUtilisateur(6);
pub(crate) const INES: IdUtilisateur = IdUtilisateur(7);
pub(crate) const TIM: IdUtilisateur = IdUtilisateur(8);

pub(crate) const CANAPES: IdServeur = IdServeur(1);
pub(crate) const FEU: IdServeur = IdServeur(2);
pub(crate) const CINE: IdServeur = IdServeur(3);

pub(crate) const GENERAL: IdSalon = IdSalon(1);
pub(crate) const LE_CANAPE: IdSalon = IdSalon(5);
#[allow(dead_code, reason = "pour les scènes du campement")]
pub(crate) const LE_CAMP: IdSalon = IdSalon(9);

/// La recette d'une personne. Les amis des maquettes ont la leur, en attendant que le protocole
/// transporte les recettes.
pub(crate) fn recette(etat: &Etat, id: IdUtilisateur) -> Recette {
    if etat.client.is_none()
        && let Some(r) = ami(id)
    {
        return r;
    }
    etat.utilisateur(id).map(|u| u.bonhomme.into()).unwrap_or_default()
}
fn ami(id: IdUtilisateur) -> Option<Recette> {
    Some(match id {
        ALEXIS => Recette {
            c1: Couleur::Orange,
            c2: Couleur::Creme,
            c3: Couleur::Bleu,
            motif: Motif::Clair,
            chapeau: Chapeau::Casquette,
            tenue: Tenue::Rien,
            ..Recette::de(Famille::Poils)
        },
        ZELIE => Recette {
            tete: FormeTete::Large,
            c1: Couleur::Jaune,
            c3: Couleur::Rose,
            nez: Nez::Moustaches,
            bouche: Bouche::Chat,
            oreilles: Oreilles::Pointues,
            tenue: Tenue::Echarpe,
            ..Recette::de(Famille::Laine)
        },
        NONO => Recette {
            c1: Couleur::Bleu,
            c2: Couleur::Ciel,
            c3: Couleur::Jaune,
            sig: Signature::Astre,
            effet: Effet::Cosmos,
            ..Recette::de(Famille::Esprit)
        },
        BAPTOU => Recette {
            c3: Couleur::Orange,
            yeux: Yeux::Ronds,
            bouche: Bouche::Sourire,
            chapeau: Chapeau::Audio,
            sig: Signature::Bulles,
            ..Recette::de(Famille::Mare)
        },
        KIWI => {
            Recette { yeux: Yeux::Contents, effet: Effet::Coeurs, ..Recette::de(Famille::Bonbon) }
        }
        MARLO => Recette {
            c1: Couleur::Creme,
            c2: Couleur::Nuit,
            c3: Couleur::Rouge,
            yeux: Yeux::Ronds,
            bouche: Bouche::Sourire,
            extra: Extra::Rondes,
            sig: Signature::Nuage,
            ..Recette::de(Famille::Mouton)
        },
        INES => Recette {
            c1: Couleur::Turquoise,
            c3: Couleur::Rose,
            nez: Nez::Truffe,
            oreilles: Oreilles::Lapin,
            tenue: Tenue::Papillon,
            sig: Signature::Pompon,
            ..Recette::de(Famille::Papier)
        },
        TIM => Recette {
            c1: Couleur::Rouge,
            c3: Couleur::Jaune,
            effet: Effet::Rien,
            ..Recette::de(Famille::Pixel)
        },
        _ => return None,
    })
}

pub(crate) fn etat() -> Etat {
    use Accessoire as A;
    use CouleurCorps as C;
    use CouleurJoues as J;
    let personne =
        |id, pseudo: &str, corps, joues, regard, accessoire, presence, activite: &str| {
            Utilisateur {
                id,
                pseudo: pseudo.into(),
                description: String::new(),
                bonhomme: Bonhomme { corps, joues, regard, accessoire, ..Bonhomme::default() },
                photo: None,
                presence,
                activite: Some(activite.into()),
                statut: None,
                vu_le: None,
            }
        };
    use Presence::{Absent, EnLigne, HorsLigne};
    use Regard::{Content, Grands, Malin};
    let utilisateurs = vec![
        personne(
            ZELIE,
            "Zélie",
            C::Soleil,
            J::Rose,
            Grands,
            Some(A::Oreilles),
            EnLigne,
            "En vocal",
        ),
        personne(
            ALEXIS,
            "Alexis",
            C::Corail,
            J::Rose,
            Grands,
            Some(A::Casquette),
            EnLigne,
            "En vocal",
        ),
        personne(
            NONO,
            "Nono",
            C::Ciel,
            J::Rose,
            Grands,
            Some(A::Antennes),
            EnLigne,
            "Partage son écran",
        ),
        personne(
            BAPTOU,
            "Baptou",
            C::Menthe,
            J::Abricot,
            Grands,
            Some(A::Casque),
            EnLigne,
            "Sur enceintes",
        ),
        personne(
            KIWI,
            "Kiwi",
            C::Bonbon,
            J::Abricot,
            Content,
            Some(A::Feuille),
            Absent,
            "Mange un truc",
        ),
        personne(
            MARLO,
            "Marlo",
            C::Creme,
            J::Peche,
            Grands,
            Some(A::Lunettes),
            HorsLigne,
            "Vu hier",
        ),
        personne(INES, "Inès", C::Pomme, J::Rose, Malin, Some(A::Noeud), HorsLigne, "Vue lundi"),
        personne(
            TIM,
            "Tim",
            C::Corail,
            J::Peche,
            Grands,
            Some(A::Cornes),
            HorsLigne,
            "Vu il y a 2 h",
        ),
    ];
    let serveur = |id, nom: &str, image, ambiance| Serveur { id, nom: nom.into(), image, ambiance };
    let mut salons = Vec::new();
    let mut ajouter = |serveur, noms: &[(&str, GenreSalon)]| {
        for (position, (nom, genre)) in noms.iter().enumerate() {
            salons.push(Salon {
                id: IdSalon(salons.len() as i64 + 1),
                serveur,
                nom: (*nom).into(),
                genre: *genre,
                position: position as u32,
                categorie: None,
                reserve_a: None,
                places: None,
            });
        }
    };
    let texte = GenreSalon::Texte;
    let vocal = |decor| GenreSalon::Vocal { decor };
    ajouter(
        CANAPES,
        &[
            ("général", texte),
            ("clips", texte),
            ("bons-plans", texte),
            ("musique", texte),
            ("Le Canapé", vocal(Decor::Salon)),
            ("Ranked", vocal(Decor::Salon)),
            ("AFK", vocal(Decor::Salon)),
        ],
    );
    ajouter(FEU, &[("veillée", texte), ("Le Feu", vocal(Decor::Campement))]);
    ajouter(CINE, &[("séances", texte), ("Projection", vocal(Decor::Salon))]);
    let present = |id, salon, niveau, micro_coupe, enceintes, partage| Present {
        id,
        salon,
        niveau,
        micro_coupe,
        sourdine: false,
        enceintes,
        partage,
        camera: false,
        depuis: 0,
    };
    Etat {
        utilisateurs,
        amis: vec![ZELIE, NONO, BAPTOU, KIWI, MARLO, INES, TIM],
        serveurs: vec![
            serveur(CANAPES, "Les Canapés", ImageServeur::Canape, Ambiance::Reglisse),
            serveur(FEU, "Feu de camp", ImageServeur::Feu, Ambiance::Reglisse),
            serveur(CINE, "Ciné-club", ImageServeur::Clap, Ambiance::BleuNuit),
        ],
        membres: [
            (CANAPES, ALEXIS, Role::Proprietaire),
            (CANAPES, ZELIE, Role::Administrateur),
            (CANAPES, NONO, Role::Membre),
            (CANAPES, BAPTOU, Role::Membre),
            (CANAPES, KIWI, Role::Membre),
            (FEU, ALEXIS, Role::Proprietaire),
            (CINE, ALEXIS, Role::Proprietaire),
        ]
        .map(|(serveur, utilisateur, role)| Membre { serveur, utilisateur, role, arrive_le: 0 })
        .to_vec(),
        salons,
        non_lus: vec![(IdSalon(2), 3), (IdSalon(8), 5)],
        presents: vec![
            present(ZELIE, LE_CANAPE, 0.45, false, false, false),
            present(ALEXIS, LE_CANAPE, 0., false, false, false),
            present(NONO, LE_CANAPE, 0.45, false, false, true),
            present(BAPTOU, LE_CANAPE, 0., false, true, false),
            present(KIWI, LE_CANAPE, 0., true, false, false),
        ],
        vocal: Some(LE_CANAPE),
        ..Etat::new(ALEXIS, CANAPES)
    }
}
