//! Portail ScreenCast : le bureau montre lui-même les écrans et les fenêtres.

use std::{os::fd::OwnedFd, sync::mpsc};

use anyhow::{Context, Result, bail};
use ashpd::{
    Error as Ashpd, PortalError,
    desktop::{
        PersistMode, ResponseError,
        screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType},
    },
    zbus::{self, fdo},
};
use futures_lite::{StreamExt, future};
use media_api::{ErreurMedia, GenreSource};
use pipewire::channel::Sender;

use crate::{identite, pw::Ordre};

/// Une demande d'accès à PipeWire, avec la capture à prévenir si le partage prend fin.
type Demande = (mpsc::Sender<Result<OwnedFd>>, Sender<Ordre>);

/// Le choix de la personne. La lâcher ferme le partage du côté du bureau.
pub struct Session {
    pub noeud: u32,
    pub genre: GenreSource,
    demandes: async_channel::Sender<Demande>,
}

impl Session {
    /// Ouvre la fenêtre du bureau et attend la réponse.
    pub fn choisir(curseur: bool) -> Result<Self> {
        let (dire, reponse) = mpsc::channel();
        let (demandes, recues) = async_channel::unbounded();
        std::thread::Builder::new().name("ondcord-portail".into()).spawn(move || {
            zbus::block_on(async {
                if let Err(e) = tenir(curseur, &dire, recues).await {
                    let _ = dire.send(Err(e));
                }
            });
        })?;
        let (noeud, genre) = reponse.recv().context("le portail s'est arrêté")??;
        Ok(Self { noeud, genre, demandes })
    }

    /// Un accès neuf à PipeWire, limité par le bureau à la source choisie.
    pub fn acces(&self, capture: Sender<Ordre>) -> Result<OwnedFd> {
        let (dire, reponse) = mpsc::channel();
        // Le fil du portail s'arrête quand le partage prend fin.
        self.demandes.send_blocking((dire, capture)).map_err(|_| ErreurMedia::Introuvable)?;
        reponse.recv().map_err(|_| ErreurMedia::Introuvable)?
    }
}

async fn tenir(
    curseur: bool,
    dire: &mpsc::Sender<Result<(u32, GenreSource)>>,
    demandes: async_channel::Receiver<Demande>,
) -> Result<()> {
    let connexion = identite::connexion().await?;
    let portail = Screencast::with_connection(connexion).await.map_err(traduire)?;
    let session = portail.create_session(Default::default()).await.map_err(traduire)?;
    let choix = SelectSourcesOptions::default()
        .set_cursor_mode(if curseur { CursorMode::EMBEDDED } else { CursorMode::HIDDEN })
        .set_sources(SourceType::MONITOR | SourceType::WINDOW)
        .set_multiple(false)
        .set_persist_mode(PersistMode::DoNot);
    portail.select_sources(&session, choix).await.map_err(traduire)?;
    let reponse = portail
        .start(&session, None, Default::default())
        .await
        .and_then(|r| r.response())
        .map_err(traduire)?;
    let Some(flux) = reponse.streams().first() else { bail!(ErreurMedia::Annule) };
    let genre = match flux.source_type() {
        Some(SourceType::WINDOW) => GenreSource::Fenetre { processus: None },
        _ => GenreSource::Ecran,
    };
    let mut fermee = std::pin::pin!(session.receive_closed().await.map_err(traduire)?);
    let _ = dire.send(Ok((flux.pipe_wire_node_id(), genre)));

    let mut capture: Option<Sender<Ordre>> = None;
    loop {
        let demande = future::or(async { Some(demandes.recv().await) }, async {
            fermee.next().await;
            None
        });
        match demande.await {
            Some(Ok((dire, nouvelle))) => {
                let acces = portail.open_pipe_wire_remote(&session, Default::default()).await;
                let _ = dire.send(acces.map_err(traduire));
                capture = Some(nouvelle);
            }
            // Plus personne ne tient la session : arrêt demandé par OndCord.
            Some(Err(_)) => return session.close().await.map_err(traduire),
            None => {
                if let Some(capture) = capture {
                    let _ = capture.send(Ordre::Terminer);
                }
                return Ok(());
            }
        }
    }
}

/// Distingue un refus de la personne d'un bureau qui ne sait pas faire.
pub fn traduire(e: Ashpd) -> anyhow::Error {
    let absent = |e: &dyn std::fmt::Display| {
        ErreurMedia::NonPrisEnCharge(format!("le bureau ne propose pas ce portail ({e})"))
    };
    match &e {
        Ashpd::Response(ResponseError::Cancelled) => ErreurMedia::Annule.into(),
        Ashpd::Response(ResponseError::Other) | Ashpd::Portal(PortalError::NotAllowed(_)) => {
            ErreurMedia::Refuse.into()
        }
        Ashpd::PortalNotFound(_)
        | Ashpd::RequiresVersion(..)
        | Ashpd::Zbus(zbus::Error::InterfaceNotFound)
        | Ashpd::Portal(PortalError::ZBus(zbus::Error::InterfaceNotFound)) => absent(&e).into(),
        Ashpd::Zbus(zbus::Error::FDO(f)) => match **f {
            fdo::Error::ServiceUnknown(_)
            | fdo::Error::UnknownInterface(_)
            | fdo::Error::UnknownMethod(_)
            | fdo::Error::UnknownProperty(_) => absent(&e).into(),
            _ => e.into(),
        },
        _ => e.into(),
    }
}
