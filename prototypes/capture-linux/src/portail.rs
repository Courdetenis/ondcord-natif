//! Portails du bureau : choix de l'écran et raccourcis globaux. Les deux demandent un clic humain.

use std::{os::fd::OwnedFd, time::Duration};

use anyhow::{Context, Result};
use ashpd::desktop::{
    PersistMode, Session,
    global_shortcuts::{GlobalShortcuts, NewShortcut},
    screencast::{CursorMode, Screencast, SelectSourcesOptions, SourceType},
};
use futures_util::StreamExt;

/// Le partage s'arrête quand cette valeur est détruite.
pub struct Partage {
    pub acces: Option<OwnedFd>,
    pub noeud: u32,
    _session: Session<Screencast>,
}

pub async fn choisir_ecran() -> Result<Partage> {
    let portail = Screencast::new().await.context("portail ScreenCast absent")?;
    let session = portail.create_session(Default::default()).await?;
    let choix = SelectSourcesOptions::default()
        .set_cursor_mode(CursorMode::EMBEDDED)
        .set_sources(SourceType::MONITOR | SourceType::WINDOW)
        .set_multiple(false)
        .set_persist_mode(PersistMode::DoNot);
    portail.select_sources(&session, choix).await?;
    eprintln!("portail : choisis un écran ou une fenêtre dans la fenêtre du bureau");
    let reponse = portail
        .start(&session, None, Default::default())
        .await?
        .response()
        .context("choix annulé ou refusé")?;
    let flux = reponse.streams().first().context("aucune source choisie")?;
    eprintln!(
        "portail : nœud {}, {:?}, taille {:?}",
        flux.pipe_wire_node_id(),
        flux.source_type(),
        flux.size()
    );
    let noeud = flux.pipe_wire_node_id();
    let acces = portail.open_pipe_wire_remote(&session, Default::default()).await?;
    Ok(Partage { acces: Some(acces), noeud, _session: session })
}

/// `demander` ouvre la fenêtre du bureau. Sans elle, l'essai se limite à ce que le portail annonce.
pub async fn raccourcis(app: Option<&str>, demander: bool, duree: Duration) -> Result<()> {
    if let Some(app) = app {
        // Hors Flatpak, le bureau range sinon les raccourcis sous le nom du terminal.
        match ashpd::register_host_app(app.try_into()?).await {
            Ok(()) => println!("application déclarée : {app}"),
            Err(e) => println!("application {app} refusée ({e}) : il faut {app}.desktop installé"),
        }
    }
    let portail = GlobalShortcuts::new().await.context("portail GlobalShortcuts absent")?;
    println!("GlobalShortcuts version {}", portail.version());
    if !demander && app.is_none() {
        return Ok(());
    }
    let session = portail.create_session(Default::default()).await?;
    let connus = portail.list_shortcuts(&session, Default::default()).await?.response()?;
    println!("session ouverte, raccourcis déjà connus : {:?}", connus.shortcuts());
    if !demander {
        return Ok(());
    }

    let mut appuis = std::pin::pin!(portail.receive_activated().await?);
    let mut relaches = std::pin::pin!(portail.receive_deactivated().await?);
    let voulus = [
        NewShortcut::new("parler", "Parler (maintenir)").preferred_trigger("CTRL+ALT+p"),
        NewShortcut::new("soundboard-1", "Jouer le son 1").preferred_trigger("CTRL+ALT+1"),
    ];
    let lies =
        portail.bind_shortcuts(&session, &voulus, None, Default::default()).await?.response()?;
    for r in lies.shortcuts() {
        println!("lié : {} = « {} »", r.id(), r.trigger_description());
    }
    println!("appuie, maintiens, relâche, y compris depuis un jeu en plein écran");
    let fin = tokio::time::sleep(duree);
    tokio::pin!(fin);
    let mut appui = None;
    loop {
        tokio::select! {
            Some(a) = appuis.next() => {
                println!("appui       {} à {:?}", a.shortcut_id(), a.timestamp());
                appui = Some(a.timestamp());
            }
            Some(r) = relaches.next() => {
                let tenu = appui.take().and_then(|a| r.timestamp().checked_sub(a));
                println!("relâchement {} à {:?}, tenu {tenu:?}", r.shortcut_id(), r.timestamp());
            }
            () = &mut fin => return Ok(()),
        }
    }
}
