//! Notifications du bureau, par `org.freedesktop.Notifications` : tous les bureaux l'ont, même sans
//! portail, et chaque notification y porte un numéro qui permet de la remplacer.

use std::{borrow::Cow, collections::HashMap};

use anyhow::{Context, Result};
use ashpd::zbus::{self, Connection, Proxy, wire::Variant};
use media_api::{ErreurMedia, Notification, Notifications, Resultat};

use crate::identite::{self, APPLICATION};

enum Demande {
    Afficher(Notification),
    Retirer(String),
}

/// Rien ne démarre avant la première notification. Un fil fait le travail : l'interface n'attend
/// jamais le bureau.
#[derive(Default)]
pub struct Bulles(Option<async_channel::Sender<Demande>>);

impl Notifications for Bulles {
    fn afficher(&mut self, notification: Notification) -> Resultat<()> {
        // Fermé : le fil s'est arrêté sur une erreur, on retente.
        if self.0.as_ref().is_none_or(|d| d.is_closed()) {
            let (envoi, demandes) = async_channel::unbounded();
            std::thread::Builder::new()
                .name("ondcord-notifications".into())
                .spawn(move || {
                    if let Err(e) = zbus::block_on(tenir(demandes)) {
                        tracing::warn!("notifications : {e:#}");
                    }
                })
                .map_err(|e| ErreurMedia::Systeme(e.to_string()))?;
            self.0 = Some(envoi);
        }
        if let Some(demandes) = &self.0 {
            let _ = demandes.send_blocking(Demande::Afficher(notification));
        }
        Ok(())
    }

    fn retirer(&mut self, cle: &str) {
        if let Some(demandes) = &self.0 {
            let _ = demandes.send_blocking(Demande::Retirer(cle.to_owned()));
        }
    }
}

async fn tenir(demandes: async_channel::Receiver<Demande>) -> Result<()> {
    identite::installer();
    let connexion = Connection::session().await.context("bus de session")?;
    let nom = "org.freedesktop.Notifications";
    let bureau = Proxy::new(&connexion, nom, "/org/freedesktop/Notifications", nom).await?;
    let sait: Vec<String> = bureau.call("GetCapabilities", &()).await?;
    let balises = sait.iter().any(|s| s == "body-markup");
    // shortcut: un bureau relancé recommence ses numéros, et un ancien pourrait désigner la
    // notification d'une autre application. À couvrir par le signal de fermeture si cela se voit.
    let mut numeros: HashMap<String, u32> = HashMap::new();
    while let Ok(demande) = demandes.recv().await {
        match demande {
            Demande::Afficher(n) => {
                let corps = if balises { echapper(&n.corps) } else { n.corps.as_str().into() };
                let indices = HashMap::from([
                    ("desktop-entry", Variant::from(APPLICATION)),
                    ("category", Variant::from("im.received")),
                ]);
                let ancien = numeros.get(&n.cle).copied().unwrap_or(0);
                let actions: [&str; 0] = [];
                // -1 : la durée choisie par la personne dans les réglages de son bureau.
                let message =
                    ("OndCord", ancien, APPLICATION, &n.titre, corps, &actions[..], indices, -1);
                let numero = bureau.call("Notify", &message).await?;
                numeros.insert(n.cle, numero);
            }
            Demande::Retirer(cle) => {
                if let Some(numero) = numeros.remove(&cle) {
                    // Le bureau répond par une erreur quand la personne l'a déjà fermée.
                    let _ = bureau.call_method("CloseNotification", &numero).await;
                }
            }
        }
    }
    Ok(())
}

/// Le message d'un ami n'est pas une mise en forme : ni lien, ni image à charger.
fn echapper(texte: &str) -> Cow<'_, str> {
    if !texte.contains(['&', '<', '>']) {
        return texte.into();
    }
    texte.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").into()
}
