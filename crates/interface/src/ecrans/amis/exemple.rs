//! Données d'exemple de la maquette 06, pour les photos et les essais.

use protocole::{IdSalon, IdServeur, IdUtilisateur};

use crate::exemple::{BAPTOU, CANAPES, FEU, GENERAL, INES, KIWI, MARLO, NONO, TIM, ZELIE};

/// Demandes reçues, avec ce qui les présente.
pub(super) const RECUES: [(IdUtilisateur, &str); 2] =
    [(INES, "Amie de Zélie"), (TIM, "Ami de Nono et Kiwi")];

/// Une demande déjà partie, et des comptes du serveur à qui en envoyer une.
pub(super) const ENVOYEE: &str = "Sam";
pub(super) const COMPTES: [&str; 3] = ["Sam", "Lulu", "Max"];

/// Conversations : personne, dernier message, non lus.
pub(super) const CONVERSATIONS: [(IdUtilisateur, &str, u32); 5] = [
    (ZELIE, "t'as vu mon volant ?", 1),
    (BAPTOU, "Ça marche, à ce soir", 0),
    (NONO, "Tu as envoyé un clip", 0),
    (KIWI, "mdrrr", 0),
    (MARLO, "Joyeux Noël en avance", 0),
];

/// Messages déjà échangés : de moi, heure, texte.
pub(super) fn messages(avec: IdUtilisateur) -> &'static [(bool, &'static str, &'static str)] {
    match avec {
        ZELIE => &[
            (true, "20:36", "tu viens sur Turbo Colline ce soir ?"),
            (false, "20:39", "carrément, j'ai enfin réparé mon volant"),
            (true, "20:40", "le fameux"),
            (false, "20:41", "t'as vu mon volant ?"),
        ],
        BAPTOU => &[(true, "18:12", "21 h au Canapé ?"), (false, "18:14", "Ça marche, à ce soir")],
        NONO => &[(true, "17:02", "Tu as envoyé un clip")],
        KIWI => &[(true, "15:47", "je me suis enfermé dehors"), (false, "15:48", "mdrrr")],
        MARLO => &[(false, "11:05", "Joyeux Noël en avance")],
        _ => &[],
    }
}

/// Le jeu que la personne partage.
pub(super) fn partage(qui: IdUtilisateur) -> Option<&'static str> {
    (qui == NONO).then_some("Turbo Colline")
}

pub(super) fn description(qui: IdUtilisateur) -> &'static str {
    match qui {
        ZELIE => {
            "Pilote du dimanche. Je freine jamais, c'est un choix de vie. \
             Responsable officielle des playlists."
        }
        NONO => "Fait des clips de tout, surtout de tes erreurs.",
        BAPTOU => "Enceintes à fond, micro de studio.",
        KIWI => "Mange pendant les parties.",
        _ => "",
    }
}

/// Durée passée en vocal.
pub(super) fn duree_vocal(qui: IdUtilisateur) -> &'static str {
    match qui {
        ZELIE => "1 h 12",
        NONO => "48 min",
        _ => "20 min",
    }
}

pub(super) fn amis_depuis(qui: IdUtilisateur) -> &'static str {
    match qui {
        ZELIE => "mars 2021",
        NONO => "juin 2021",
        BAPTOU => "janvier 2022",
        _ => "septembre 2023",
    }
}

pub(super) fn en_commun(qui: IdUtilisateur) -> &'static [IdServeur] {
    match qui {
        ZELIE | NONO => &[CANAPES, FEU],
        INES | TIM => &[],
        _ => &[CANAPES],
    }
}

/// Salon, auteur, heure, texte : la boîte de réception de la maquette 34.
pub(super) fn mentions() -> [(IdSalon, IdUtilisateur, &'static str, &'static str); 3] {
    let veillee = IdSalon(8);
    [
        (GENERAL, KIWI, "21:02", "<@1> à toi de lancer, on t'attend"),
        (veillee, MARLO, "19:47", "<@tous> qui apporte les chamallows samedi ?"),
        (veillee, INES, "Hier", "c'est <@1> qui avait la tente, non ?"),
    ]
}
