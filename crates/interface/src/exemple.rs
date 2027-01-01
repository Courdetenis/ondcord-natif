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
pub(crate) const LE_TOIT: IdSalon = IdSalon(6);
/// Ajoutés après coup : leurs identifiants sont à part.
pub(crate) const LA_STATION: IdSalon = IdSalon(20);
pub(crate) const LE_LAGON: IdSalon = IdSalon(21);
#[allow(dead_code, reason = "pour les scènes du campement")]
pub(crate) const LE_CAMP: IdSalon = IdSalon(9);

/// La recette d'une personne. Les amis des maquettes ont la leur, en attendant que le protocole
/// transporte les recettes.
pub(crate) fn ami(id: IdUtilisateur) -> Option<Recette> {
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
    use Presence::{Absent, EnLigne, HorsLigne};
    let personne = |id, pseudo: &str, presence, activite: &str| Utilisateur {
        id,
        pseudo: pseudo.into(),
        description: String::new(),
        bonhomme: ami(id).unwrap_or_default(),
        photo: None,
        presence,
        activite: Some(activite.into()),
        activite_depuis: None,
        statut: None,
        vu_le: None,
    };
    let utilisateurs = vec![
        personne(ZELIE, "Zélie", EnLigne, "En vocal"),
        personne(ALEXIS, "Alexis", EnLigne, "En vocal"),
        personne(NONO, "Nono", EnLigne, "Partage son écran"),
        personne(BAPTOU, "Baptou", EnLigne, "Sur enceintes"),
        personne(KIWI, "Kiwi", Absent, "Mange un truc"),
        personne(MARLO, "Marlo", HorsLigne, "Vu hier"),
        personne(INES, "Inès", HorsLigne, "Vue lundi"),
        personne(TIM, "Tim", HorsLigne, "Vu il y a 2 h"),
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
            ("Le Toit", vocal(Decor::Toit)),
            ("AFK", vocal(Decor::Salon)),
        ],
    );
    ajouter(FEU, &[("veillée", texte), ("Le Feu", vocal(Decor::Campement))]);
    ajouter(CINE, &[("séances", texte), ("Projection", vocal(Decor::Salon))]);
    // La Station et Le Lagon se rangent avant AFK, sans décaler les identifiants des autres.
    let avant = salons.iter().position(|s: &Salon| s.nom == "AFK").unwrap_or(salons.len());
    let pieces = [(LA_STATION, "La Station", Decor::Station), (LE_LAGON, "Le Lagon", Decor::Lagon)];
    for (rang, (id, nom, decor)) in pieces.into_iter().enumerate() {
        let mut salon = salons[avant + rang - 1].clone();
        (salon.id, salon.nom, salon.genre) = (id, nom.into(), vocal(decor));
        salon.position += 1;
        salons.insert(avant + rang, salon);
    }
    for s in salons.iter_mut().filter(|s| s.nom == "AFK") {
        s.position += 2;
    }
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
        .map(|(serveur, utilisateur, role)| {
            // Arrivés début décembre 2026, comme sur la maquette 39.
            let arrive_le = 1_796_299_200_000 + utilisateur.0 * 86_400_000 / 2;
            Membre { serveur, utilisateur, role, arrive_le }
        })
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

/// Les maquettes 58 à 64 : trois personnes jouent.
pub(crate) fn en_jeu(etat: &mut Etat) {
    for (qui, jeu, minutes) in [
        (ZELIE, "Turbo Colline", 42),
        (ALEXIS, "Turbo Colline", 38),
        (NONO, "Donjon et Fromage, le retour", 72),
    ] {
        for u in etat.utilisateurs.iter_mut().filter(|u| u.id == qui) {
            u.activite = Some(format!("Joue à {jeu}"));
            u.activite_depuis = Some(crate::dates::maintenant() - minutes * 60_000);
        }
    }
    for u in etat.utilisateurs.iter_mut().filter(|u| u.id == BAPTOU) {
        u.activite = Some("En vocal, sur enceintes".into());
    }
}
