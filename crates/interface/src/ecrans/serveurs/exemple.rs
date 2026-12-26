//! Ce que `Etat` ne porte pas encore : membres, invitations, sons et autocollants.
//! À retirer quand `client-reseau` les fournira.

use std::{collections::HashMap, sync::Arc};

use gpui_kit::{App, Global, Image, SharedString};
use protocole::{IdServeur, IdUtilisateur, ImageServeur, Role};

use crate::exemple::{ALEXIS, BAPTOU, CANAPES, KIWI, NONO, ZELIE};

#[derive(Clone)]
pub(super) struct Invitation {
    pub code: SharedString,
    pub par: IdUtilisateur,
    pub duree: SharedString,
    pub utilisations: Option<u32>,
}

#[derive(Clone, Default)]
pub(super) struct DonneesServeur {
    pub membres: Vec<(IdUtilisateur, Role)>,
    pub invitations: Vec<Invitation>,
    pub sons: Vec<SharedString>,
    pub autocollants: Vec<(SharedString, Option<Arc<Image>>)>,
}

#[derive(Default)]
struct Donnees(HashMap<IdServeur, DonneesServeur>);

impl Global for Donnees {}

pub(super) fn donnees(serveur: IdServeur, cx: &mut App) -> &mut DonneesServeur {
    cx.default_global::<Donnees>().0.entry(serveur).or_insert_with(|| initiales(serveur))
}

fn initiales(serveur: IdServeur) -> DonneesServeur {
    if serveur != CANAPES {
        return DonneesServeur {
            membres: vec![(ALEXIS, Role::Proprietaire)],
            ..Default::default()
        };
    }
    DonneesServeur {
        membres: vec![
            (ALEXIS, Role::Proprietaire),
            (ZELIE, Role::Administrateur),
            (NONO, Role::Membre),
            (BAPTOU, Role::Membre),
            (KIWI, Role::Membre),
        ],
        invitations: vec![
            Invitation {
                code: "K7QM-2XPA".into(),
                par: ALEXIS,
                duree: "expire dans 6 jours".into(),
                utilisations: Some(4),
            },
            Invitation {
                code: "R9TD-HW3C".into(),
                par: ZELIE,
                duree: "n'expire pas".into(),
                utilisations: None,
            },
        ],
        sons: ["Décollage", "Tambour", "Applaudissements", "Raté"].map(Into::into).to_vec(),
        autocollants: Vec::new(),
    }
}

/// Ce qu'un code d'invitation montre avant de rejoindre.
pub(super) struct Apercu {
    pub serveur: &'static str,
    pub par: &'static str,
    pub image: ImageServeur,
    pub membres: u32,
    pub en_vocal: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CodeRefuse {
    Vide,
    Expire,
    Inconnu,
}

impl CodeRefuse {
    pub fn message(self) -> &'static str {
        match self {
            Self::Vide => "Colle le code que ton ami t'a envoyé.",
            Self::Expire => "Cette invitation a expiré. Demande un nouveau code.",
            Self::Inconnu => "Ce code n'existe pas. Vérifie-le ou demande-en un autre.",
        }
    }
}

/// Deux codes d'essai : `CREPES` est valide, `ANCIEN` est expiré.
pub(super) fn apercu(code: &str) -> Result<Apercu, CodeRefuse> {
    match code.trim().to_uppercase().as_str() {
        "" => Err(CodeRefuse::Vide),
        "ANCIEN" => Err(CodeRefuse::Expire),
        "CREPES" => Ok(Apercu {
            serveur: "Soirée crêpes",
            par: "Nono",
            image: ImageServeur::Feu,
            membres: 4,
            en_vocal: 2,
        }),
        _ => Err(CodeRefuse::Inconnu),
    }
}
