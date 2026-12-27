//! Réglages lus dans l'environnement, tous contrôlés au démarrage.

use crate::gifs::Source;
use anyhow::{Context, ensure};
use std::path::PathBuf;

const CODE_MIN: usize = 16;
const SECRET_MIN: usize = 32;

pub struct Reglages {
    pub donnees: PathBuf,
    pub url_livekit: String,
    pub url_interne: String,
    pub cle: String,
    pub secret: String,
    /// Logiciel d'essais de la porte 1. Vide : ses salons et sa page n'existent pas.
    pub code_acces: Option<String>,
    /// Recherche de GIF. Vide : elle n'existe pas.
    pub klipy: Option<Source>,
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
            klipy: facultatif("KLIPY_CLE").map(Source::klipy),
            libre_min: 5 << 30,
        };
        ensure!(
            reglages.code_acces.as_ref().is_none_or(|c| c.len() >= CODE_MIN),
            "ONDCORD_CODE_ACCES : {CODE_MIN} caractères au minimum, ou rien"
        );
        ensure!(
            reglages.klipy.as_ref().is_none_or(|k| {
                k.cle.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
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
