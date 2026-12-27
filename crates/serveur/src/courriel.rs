//! Envoi de courriel par le compte réglé dans l'environnement. Ni adresse, ni code, ni réponse du
//! serveur de courriel ne va dans le journal : une réponse cite souvent l'adresse.

use crate::reglages::Smtp;
use lettre::{
    Address, AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, header::ContentType},
    transport::smtp::{Error, authentication::Credentials},
};
use std::time::Duration;
use tokio::time::timeout;

/// Une demande dure 30 secondes au plus.
const DELAI: Duration = Duration::from_secs(20);

pub struct Courriel {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    expediteur: Mailbox,
}

/// Assez pour réparer ses réglages, sans rien citer.
fn raison(erreur: &Error) -> String {
    match erreur.status() {
        Some(code) if code.to_string() == "535" => {
            "utilisateur ou mot de passe refusé (535)".into()
        }
        Some(code) => format!("refus du serveur de courriel ({code})"),
        None if erreur.is_tls() => "connexion chiffrée impossible".into(),
        None => "serveur de courriel injoignable".into(),
    }
}

impl Courriel {
    pub fn new(smtp: &Smtp) -> anyhow::Result<Self> {
        type Transport = AsyncSmtpTransport<Tokio1Executor>;
        let transport = match smtp.port {
            // Rien ne sort de la machine.
            _ if smtp.locale() => Transport::builder_dangerous(&smtp.hote),
            465 => Transport::relay(&smtp.hote)?,
            // Le chiffrement est exigé avant d'envoyer le mot de passe.
            _ => Transport::starttls_relay(&smtp.hote)?,
        };
        let mut transport = transport.port(smtp.port).timeout(Some(DELAI));
        if let Some((utilisateur, mot_de_passe)) = &smtp.compte {
            transport = transport
                .credentials(Credentials::new(utilisateur.clone(), mot_de_passe.0.clone()));
        }
        Ok(Self { transport: transport.build(), expediteur: smtp.expediteur.clone() })
    }

    pub async fn envoyer(&self, a: Address, sujet: &str, texte: &str) -> anyhow::Result<()> {
        let message = Message::builder()
            .from(self.expediteur.clone())
            .to(a.into())
            .subject(sujet)
            .header(ContentType::TEXT_PLAIN)
            .body(texte.to_owned())
            .map_err(|_| anyhow::anyhow!("courriel non écrit"))?;
        match timeout(DELAI, self.transport.send(message)).await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(erreur)) => anyhow::bail!("courriel non envoyé : {}", raison(&erreur)),
            Err(_) => anyhow::bail!("courriel non envoyé : délai dépassé"),
        }
    }

    /// Au démarrage : une faute dans les réglages se voit dans le journal, pas à la première
    /// inscription.
    pub async fn essayer(&self) {
        match timeout(DELAI, self.transport.test_connection()).await {
            Ok(Ok(true)) => tracing::info!("courriel : le compte répond"),
            Ok(Err(erreur)) => tracing::error!("courriel : {}", raison(&erreur)),
            Ok(Ok(false)) | Err(_) => tracing::error!("courriel : pas de réponse"),
        }
    }
}
