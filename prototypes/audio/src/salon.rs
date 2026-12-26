//! Connexion au salon LiveKit et fabrication du jeton.

use anyhow::{Context, Result};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use clap::Args;
use hmac::{Hmac, KeyInit, Mac};
use livekit::prelude::*;
use sha2::Sha256;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc::UnboundedReceiver;

#[derive(Args, Clone)]
pub struct Acces {
    #[arg(long, env = "LIVEKIT_URL", default_value = "ws://127.0.0.1:7880")]
    pub url: String,
    /// Jeton déjà fabriqué. Sinon, donner la clé et le secret.
    #[arg(long, env = "LIVEKIT_TOKEN", hide_env_values = true)]
    pub jeton: Option<String>,
    #[arg(long, env = "LIVEKIT_API_KEY", hide_env_values = true)]
    pub cle: Option<String>,
    #[arg(long, env = "LIVEKIT_API_SECRET", hide_env_values = true)]
    pub secret: Option<String>,
    #[arg(long, default_value = "test-audio")]
    pub salon: String,
    /// Nom dans le salon. Deux personnes ne peuvent pas porter le même.
    #[arg(long)]
    pub identite: String,
}

impl Acces {
    pub fn jeton_pour(&self, identite: &str) -> Result<String> {
        let cle = self.cle.as_deref().context("donner --jeton, ou --cle et --secret")?;
        let secret = self.secret.as_deref().context("--secret manque")?;
        let maintenant = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
        let entete = serde_json::json!({ "alg": "HS256", "typ": "JWT" });
        let droits = serde_json::json!({
            "iss": cle,
            "sub": identite,
            "nbf": maintenant - 60,
            "exp": maintenant + 6 * 3600,
            "video": { "room": self.salon, "roomJoin": true },
        });
        let [entete, droits] = [entete, droits].map(|v| URL_SAFE_NO_PAD.encode(v.to_string()));
        let mut signature = Hmac::<Sha256>::new_from_slice(secret.as_bytes())?;
        signature.update(format!("{entete}.{droits}").as_bytes());
        let signature = URL_SAFE_NO_PAD.encode(signature.finalize().into_bytes());
        Ok(format!("{entete}.{droits}.{signature}"))
    }

    pub async fn entrer(&self) -> Result<(Room, UnboundedReceiver<RoomEvent>)> {
        let jeton = match &self.jeton {
            Some(jeton) => jeton.clone(),
            None => self.jeton_pour(&self.identite)?,
        };
        let connexion = Room::connect(&self.url, &jeton, RoomOptions::default()).await;
        connexion.with_context(|| format!("connexion à {}", self.url))
    }
}

/// Voix mono à 64 kb/s, comme dans docs/04-media.md.
pub fn publication() -> TrackPublishOptions {
    TrackPublishOptions {
        source: TrackSource::Microphone,
        audio_encoding: Some(livekit::options::AudioEncoding { max_bitrate: 64_000 }),
        dtx: true,
        red: true,
        ..Default::default()
    }
}
