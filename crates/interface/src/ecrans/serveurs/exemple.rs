//! Données d'exemple des photos : invitations, sons et autocollants.

use std::{collections::HashMap, sync::Arc};

use gpui_kit::{App, Global, SharedString};
use protocole::{ApercuInvitation, IdServeur, IdUtilisateur, ImageServeur};

use super::operations::ImageLue;
use crate::{
    dates,
    exemple::{ALEXIS, CANAPES, ZELIE},
};

#[derive(Clone)]
pub(super) struct Invitation {
    pub code: SharedString,
    pub par: IdUtilisateur,
    pub duree: SharedString,
    pub utilisations: Option<u32>,
}

impl From<protocole::Invitation> for Invitation {
    fn from(i: protocole::Invitation) -> Self {
        Self {
            code: i.code.into(),
            par: i.par,
            duree: dates::expiration(i.expire_le).into(),
            utilisations: i.utilisations_restantes,
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct DonneesServeur {
    pub invitations: Vec<Invitation>,
    pub bannis: Vec<IdUtilisateur>,
    pub sons: Vec<SharedString>,
    pub autocollants: Vec<(SharedString, Option<Arc<ImageLue>>)>,
}

#[derive(Default)]
struct Donnees(HashMap<IdServeur, DonneesServeur>);

impl Global for Donnees {}

pub(super) fn donnees(serveur: IdServeur, cx: &mut App) -> &mut DonneesServeur {
    cx.default_global::<Donnees>().0.entry(serveur).or_insert_with(|| initiales(serveur))
}

fn initiales(serveur: IdServeur) -> DonneesServeur {
    if serveur != CANAPES {
        return DonneesServeur::default();
    }
    DonneesServeur {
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
        bannis: Vec::new(),
    }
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
pub(super) fn apercu(code: &str) -> Result<ApercuInvitation, CodeRefuse> {
    match code.trim().to_uppercase().as_str() {
        "" => Err(CodeRefuse::Vide),
        "ANCIEN" => Err(CodeRefuse::Expire),
        "CREPES" => Ok(ApercuInvitation {
            serveur: "Soirée crêpes".into(),
            par: "Nono".into(),
            bonhomme: Default::default(),
            image: ImageServeur::Feu,
            membres: 4,
            en_vocal: 2,
        }),
        _ => Err(CodeRefuse::Inconnu),
    }
}
