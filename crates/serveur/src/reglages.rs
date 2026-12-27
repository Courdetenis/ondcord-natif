//! Réglages lus dans l'environnement, tous contrôlés au démarrage.

use anyhow::{Context, bail, ensure};
use lettre::message::Mailbox;
use protocole::Secret;
use std::path::PathBuf;

const CODE_MIN: usize = 16;
const SECRET_MIN: usize = 32;

/// Compte de courriel qui envoie les codes d'inscription.
pub struct Smtp {
    pub hote: String,
    pub port: u16,
    /// Utilisateur et mot de passe. Vide seulement pour un relais sur la machine elle-même.
    pub compte: Option<(String, Secret)>,
    pub expediteur: Mailbox,
}

impl Smtp {
    /// Sans chiffrement alors : rien ne sort de la machine.
    pub fn locale(&self) -> bool {
        ["127.0.0.1", "localhost"].contains(&self.hote.as_str())
    }

    fn lire(facultatif: impl Fn(&str) -> Option<String>) -> anyhow::Result<Option<Self>> {
        let Some(hote) = facultatif("SMTP_HOTE") else {
            let seul = ["SMTP_UTILISATEUR", "SMTP_MOT_DE_PASSE", "SMTP_EXPEDITEUR"]
                .into_iter()
                .find(|nom| facultatif(nom).is_some());
            ensure!(
                seul.is_none(),
                "SMTP_HOTE est vide alors que {} est rempli",
                seul.unwrap_or("")
            );
            return Ok(None);
        };
        let port = facultatif("SMTP_PORT").unwrap_or_else(|| "465".into());
        let port = port.parse().context("SMTP_PORT n'est pas un numéro de port")?;
        let compte = match (facultatif("SMTP_UTILISATEUR"), facultatif("SMTP_MOT_DE_PASSE")) {
            (Some(utilisateur), Some(mot_de_passe)) => Some((utilisateur, Secret(mot_de_passe))),
            (None, None) => None,
            _ => bail!("SMTP_UTILISATEUR et SMTP_MOT_DE_PASSE vont ensemble"),
        };
        let expediteur = facultatif("SMTP_EXPEDITEUR")
            .or_else(|| compte.as_ref().map(|c| c.0.clone()))
            .context("SMTP_EXPEDITEUR est vide")?;
        // L'erreur citerait l'adresse.
        let Ok(mut expediteur) = expediteur.parse::<Mailbox>() else {
            bail!("SMTP_EXPEDITEUR doit être une adresse e-mail");
        };
        expediteur.name.get_or_insert_with(|| "OndCord".into());
        let smtp = Self { hote, port, compte, expediteur };
        ensure!(smtp.locale() || smtp.compte.is_some(), "SMTP_UTILISATEUR est vide");
        Ok(Some(smtp))
    }
}

pub struct Reglages {
    pub donnees: PathBuf,
    pub url_livekit: String,
    pub url_interne: String,
    pub cle: String,
    pub secret: String,
    /// Logiciel d'essais de la porte 1. Vide : ses salons et sa page n'existent pas.
    pub code_acces: Option<String>,
    /// Recherche de GIF, confiée aux applications. Vide : elle n'existe pas.
    pub klipy: Option<String>,
    /// Vide : pas de courriel, donc une invitation obligatoire pour s'inscrire.
    pub smtp: Option<Smtp>,
    /// Sous ce seuil d'octets libres, plus de fichiers : la base et les sauvegardes passent d'abord.
    pub libre_min: u64,
}

pub fn donnees(variable: impl Fn(&str) -> Option<String>) -> PathBuf {
    variable("ONDCORD_DONNEES").filter(|v| !v.is_empty()).unwrap_or("donnees".into()).into()
}

impl Reglages {
    pub fn lire(variable: impl Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let facultatif = |nom: &str| variable(nom).filter(|v| !v.is_empty());
        let lire = |nom: &str| facultatif(nom).with_context(|| format!("{nom} est vide"));
        let reglages = Self {
            donnees: donnees(&variable),
            url_livekit: lire("LIVEKIT_URL_PUBLIQUE")?,
            url_interne: facultatif("LIVEKIT_URL_INTERNE")
                .unwrap_or_else(|| "http://127.0.0.1:7880".into()),
            cle: lire("LIVEKIT_CLE")?,
            secret: lire("LIVEKIT_SECRET")?,
            code_acces: facultatif("ONDCORD_CODE_ACCES"),
            klipy: facultatif("KLIPY_CLE"),
            smtp: Smtp::lire(facultatif)?,
            libre_min: 5 << 30,
        };
        ensure!(
            reglages.code_acces.as_ref().is_none_or(|c| c.len() >= CODE_MIN),
            "ONDCORD_CODE_ACCES : {CODE_MIN} caractères au minimum, ou rien"
        );
        ensure!(
            reglages.klipy.as_ref().is_none_or(|k| {
                k.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
            }),
            "KLIPY_CLE : lettres, chiffres, « - » et « _ » seulement"
        );
        ensure!(
            reglages.secret.len() >= SECRET_MIN,
            "LIVEKIT_SECRET : {SECRET_MIN} caractères au minimum"
        );
        ensure!(
            ["wss://", "ws://"].iter().any(|prefixe| {
                let Some(hote) = reglages.url_livekit.strip_prefix(prefixe) else { return false };
                hote.parse::<axum::http::uri::Authority>().is_ok_and(|a| {
                    !a.host().is_empty()
                        && !hote.contains('@')
                        && hote.bytes().all(|c| c.is_ascii_alphanumeric() || b".-:[]".contains(&c))
                        && (hote == a.host() || a.port_u16().is_some())
                })
            }),
            "LIVEKIT_URL_PUBLIQUE doit être une origine wss:// (ou ws:// pour un essai local), sans chemin"
        );
        Ok(reglages)
    }
}
