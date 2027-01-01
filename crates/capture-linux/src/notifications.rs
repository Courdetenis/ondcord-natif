//! Notifications du bureau, par `org.freedesktop.Notifications` : tous les bureaux l'ont, même sans
//! portail, et chaque notification y porte un numéro qui permet de la remplacer.

use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use anyhow::{Context, Result};
use ashpd::zbus::{self, Connection, Proxy, wire::Variant};
use futures_lite::{StreamExt as _, future};
use media_api::{
    Clic, ErreurMedia, Fenetre, Notification, Notifications, RecepteurClics, Resultat,
};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};
use wayland_backend::client::{Backend, ObjectId};
use wayland_client::{
    Connection as Wayland, Dispatch, Proxy as _, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_registry::WlRegistry, wl_surface::WlSurface},
};
use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;

use crate::identite::{self, APPLICATION};

enum Demande {
    Afficher(Notification),
    Retirer(String),
}

enum Recu {
    Demande(Demande),
    Signal(zbus::Message),
}

/// Rien ne démarre avant la première notification. Un fil fait le travail : l'interface n'attend
/// jamais le bureau.
#[derive(Default)]
pub struct Bulles {
    demandes: Option<async_channel::Sender<Demande>>,
    clics: Arc<Mutex<Option<RecepteurClics>>>,
}

impl Notifications for Bulles {
    fn sur_clic(&mut self, recepteur: RecepteurClics) {
        *self.clics.lock().unwrap_or_else(PoisonError::into_inner) = Some(recepteur);
    }

    fn afficher(&mut self, notification: Notification) -> Resultat<()> {
        // Fermé : le fil s'est arrêté sur une erreur, on retente.
        if self.demandes.as_ref().is_none_or(|d| d.is_closed()) {
            let (envoi, demandes) = async_channel::unbounded();
            let clics = self.clics.clone();
            std::thread::Builder::new()
                .name("ondcord-notifications".into())
                .spawn(move || {
                    if let Err(e) = zbus::block_on(tenir(demandes, &clics)) {
                        tracing::warn!("notifications : {e:#}");
                    }
                })
                .map_err(|e| ErreurMedia::Systeme(e.to_string()))?;
            self.demandes = Some(envoi);
        }
        if let Some(demandes) = &self.demandes {
            let _ = demandes.send_blocking(Demande::Afficher(notification));
        }
        Ok(())
    }

    fn retirer(&mut self, cle: &str) {
        if let Some(demandes) = &self.demandes {
            let _ = demandes.send_blocking(Demande::Retirer(cle.to_owned()));
        }
    }

    fn mettre_devant(&self, fenetre: &dyn Fenetre, jeton: &str) -> bool {
        activer(fenetre, jeton).unwrap_or_else(|e| {
            tracing::warn!("fenêtre devant : {e:#}");
            false
        })
    }
}

/// Wayland ne laisse passer devant que sur présentation du jeton donné par le clic, et GPUI ne sait
/// présenter que les siens. Faux hors de Wayland.
fn activer(fenetre: &dyn Fenetre, jeton: &str) -> Result<bool> {
    let (RawDisplayHandle::Wayland(affichage), RawWindowHandle::Wayland(surface)) =
        (fenetre.display_handle()?.as_raw(), fenetre.window_handle()?.as_raw())
    else {
        return Ok(false);
    };
    // SAFETY: `fenetre` garde sa connexion ouverte pendant tout l'appel ; empruntée, elle n'est pas
    // fermée en partant.
    let fond = unsafe { Backend::from_foreign_display(affichage.display.as_ptr().cast()) };
    let connexion = Wayland::from_backend(fond);
    // SAFETY: la surface de cette même fenêtre, vivante pendant l'appel ; son type est vérifié.
    let id = unsafe { ObjectId::from_ptr(WlSurface::interface(), surface.surface.as_ptr().cast()) }
        .context("surface")?;
    let surface = WlSurface::from_id(&connexion, id).context("surface")?;
    let (globaux, file) = registry_queue_init::<Rien>(&connexion).context("registre")?;
    let activation: XdgActivationV1 =
        globaux.bind(&file.handle(), 1..=1, ()).context("xdg_activation_v1")?;
    activation.activate(jeton.to_owned(), &surface);
    activation.destroy();
    connexion.flush().context("envoi")?;
    Ok(true)
}

/// Le bureau Wayland propose-t-il ce protocole ?
pub(crate) fn protocole_wayland(nom: &str) -> Result<bool> {
    let connexion = Wayland::connect_to_env().context("Wayland")?;
    let (globaux, _file) = registry_queue_init::<Rien>(&connexion).context("registre")?;
    Ok(globaux.contents().with_list(|liste| liste.iter().any(|g| g.interface == nom)))
}

/// Aucun événement à traiter : la liste des protocoles suffit.
struct Rien;

impl Dispatch<WlRegistry, GlobalListContents> for Rien {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as wayland_client::Proxy>::Event,
        _: &GlobalListContents,
        _: &Wayland,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<XdgActivationV1, ()> for Rien {
    fn event(
        _: &mut Self,
        _: &XdgActivationV1,
        _: <XdgActivationV1 as wayland_client::Proxy>::Event,
        _: &(),
        _: &Wayland,
        _: &QueueHandle<Self>,
    ) {
    }
}

async fn tenir(
    demandes: async_channel::Receiver<Demande>,
    clics: &Mutex<Option<RecepteurClics>>,
) -> Result<()> {
    identite::installer();
    let connexion = Connection::session().await.context("bus de session")?;
    let nom = "org.freedesktop.Notifications";
    let bureau = Proxy::new(&connexion, nom, "/org/freedesktop/Notifications", nom).await?;
    let sait: Vec<String> = bureau.call("GetCapabilities", &()).await?;
    let balises = sait.iter().any(|s| s == "body-markup");
    // shortcut: un bureau relancé recommence ses numéros, et un ancien pourrait désigner la
    // notification d'une autre application. À couvrir par le signal de fermeture si cela se voit.
    let mut numeros: HashMap<String, u32> = HashMap::new();
    let mut signaux = bureau.receive_all_signals().await.context("signaux du bureau")?;
    // Le bureau donne le jeton juste avant l'action.
    let mut jeton = None;
    loop {
        let demande = async { demandes.recv().await.ok().map(Recu::Demande) };
        let signal = async { signaux.next().await.map(Recu::Signal) };
        let Some(recu) = future::or(demande, signal).await else { break };
        let demande = match recu {
            Recu::Demande(demande) => demande,
            Recu::Signal(signal) => {
                let (entete, corps) = (signal.header(), signal.body());
                match entete.member().map(|m| m.as_str()) {
                    Some("ActivationToken") => jeton = corps.deserialize::<(u32, String)>().ok(),
                    Some("ActionInvoked") => {
                        let Ok((numero, _)) = corps.deserialize::<(u32, String)>() else {
                            continue;
                        };
                        // Le bureau raconte aussi les clics sur les autres applications.
                        let cle = numeros.iter().find(|(_, n)| **n == numero);
                        if let Some((cle, _)) = cle
                            && let Some(recepteur) =
                                &mut *clics.lock().unwrap_or_else(PoisonError::into_inner)
                        {
                            let jeton = jeton.take().filter(|(n, _)| *n == numero).map(|(_, j)| j);
                            recepteur(Clic { cle: cle.clone(), jeton });
                        }
                    }
                    _ => {}
                }
                continue;
            }
        };
        match demande {
            Demande::Afficher(n) => {
                let corps = if balises { echapper(&n.corps) } else { n.corps.as_str().into() };
                let indices = HashMap::from([
                    ("desktop-entry", Variant::from(APPLICATION)),
                    ("category", Variant::from("im.received")),
                ]);
                let ancien = numeros.get(&n.cle).copied().unwrap_or(0);
                // `default` : un clic n'importe où dessus.
                let actions = ["default", "Ouvrir"];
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
