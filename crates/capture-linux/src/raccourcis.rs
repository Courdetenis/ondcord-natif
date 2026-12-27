//! Raccourcis globaux par le portail GlobalShortcuts : le bureau les montre, la personne accepte ou
//! change les touches, et nous ne recevons que celles-là.

use std::{collections::BTreeSet, sync::mpsc, thread::JoinHandle, time::Duration};

use anyhow::{Context, Result, anyhow, bail};
use ashpd::{
    desktop::global_shortcuts::{Activated, Deactivated, GlobalShortcuts, NewShortcut},
    zbus,
};
use futures_lite::{StreamExt, future};
use media_api::{EtatTouche, Raccourci, RaccourcisGlobaux, RecepteurTouches, Resultat};

use crate::{erreur, identite, portail::traduire};

#[derive(Default)]
pub struct Raccourcis(Option<Veille>);

impl RaccourcisGlobaux for Raccourcis {
    fn enregistrer(
        &mut self,
        raccourcis: Vec<Raccourci>,
        recepteur: RecepteurTouches,
    ) -> Resultat<()> {
        // Une session n'accepte qu'une liste : l'ancienne se ferme avant que la nouvelle s'ouvre.
        self.0 = None;
        if !raccourcis.is_empty() {
            self.0 = Some(Veille::lancer(raccourcis, recepteur).map_err(erreur)?);
        }
        Ok(())
    }
}

/// Le fil qui écoute le portail. Le lâcher relâche les touches et ferme la session.
struct Veille {
    arret: async_channel::Sender<()>,
    fil: Option<JoinHandle<()>>,
}

impl Veille {
    /// Rend la main dès que le bureau accepte une session, sans attendre la réponse de la personne.
    fn lancer(raccourcis: Vec<Raccourci>, recepteur: RecepteurTouches) -> Result<Self> {
        let (dire, reponse) = mpsc::channel();
        let (arret, arrete) = async_channel::bounded::<()>(1);
        let fil =
            std::thread::Builder::new().name("ondcord-raccourcis".into()).spawn(move || {
                let touches = Touches { recepteur, appuyees: BTreeSet::new() };
                zbus::block_on(async {
                    if let Err(e) = ecouter(&raccourcis, touches, &dire, &arrete).await {
                        tracing::warn!("raccourcis globaux : {e:#}");
                        let _ = dire.send(Err(e));
                    }
                });
            })?;
        let veille = Self { arret, fil: Some(fil) };
        reponse
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| anyhow!("le portail ne répond pas"))??;
        Ok(veille)
    }
}

impl Drop for Veille {
    fn drop(&mut self) {
        self.arret.close();
        if let Some(fil) = self.fil.take() {
            let _ = fil.join();
        }
    }
}

struct Touches {
    recepteur: RecepteurTouches,
    appuyees: BTreeSet<String>,
}

impl Touches {
    /// La répétition du clavier ne compte pas pour un nouvel appui.
    fn changer(&mut self, id: &str, etat: EtatTouche) {
        let nouveau = match etat {
            EtatTouche::Appuyee => self.appuyees.insert(id.to_owned()),
            EtatTouche::Relachee => self.appuyees.remove(id),
        };
        if nouveau {
            (self.recepteur)(id, etat);
        }
    }
}

/// Une session fermée touche enfoncée ne donnera jamais le relâchement : le micro resterait ouvert.
impl Drop for Touches {
    fn drop(&mut self) {
        for id in std::mem::take(&mut self.appuyees) {
            (self.recepteur)(&id, EtatTouche::Relachee);
        }
    }
}

/// `None` dès que l'arrêt est demandé, même pendant que le portail nous fait attendre.
async fn arret<T>(arrete: &async_channel::Receiver<()>) -> Result<Option<T>> {
    let _ = arrete.recv().await;
    Ok(None)
}

async fn ecouter(
    raccourcis: &[Raccourci],
    mut touches: Touches,
    dire: &mpsc::Sender<Result<()>>,
    arrete: &async_channel::Receiver<()>,
) -> Result<()> {
    let ouvrir = async {
        let connexion = identite::connexion().await?;
        let portail = GlobalShortcuts::with_connection(connexion).await.map_err(traduire)?;
        let session = portail.create_session(Default::default()).await.map_err(traduire)?;
        Ok::<_, anyhow::Error>(Some((portail, session)))
    };
    let Some((portail, session)) = future::or(ouvrir, arret(arrete)).await? else { return Ok(()) };
    // Un seul flux pour l'appui et le relâchement, afin de garder leur ordre. Cette connexion n'a
    // qu'une session : tout ce qui arrive est pour nous.
    let mut signaux = portail.receive_all_signals().await.context("signaux du portail")?;
    let mut fermee = std::pin::pin!(session.receive_closed().await.map_err(traduire)?);
    let mut parti = portail.receive_owner_changed().await.context("suivi du portail")?;
    let _ = dire.send(Ok(()));

    let voulus: Vec<_> = raccourcis
        .iter()
        .map(|r| {
            NewShortcut::new(&r.id, &r.description)
                .preferred_trigger(declencheur(&r.touches).as_deref())
        })
        .collect();
    let lier = async {
        let demande = portail.bind_shortcuts(&session, &voulus, None, Default::default()).await;
        Ok(Some(demande.and_then(|d| d.response()).map_err(traduire)?))
    };
    match future::or(lier, arret(arrete)).await {
        Ok(Some(lies)) => tracing::info!("{} raccourcis globaux acceptés", lies.shortcuts().len()),
        Ok(None) => return session.close().await.map_err(traduire),
        Err(e) => {
            let _ = session.close().await;
            return Err(e);
        }
    }

    loop {
        // Les touches d'abord : ce que le portail a dit avant de disparaître compte encore.
        let signal = future::or(async { Ok(signaux.next().await) }, async {
            fermee.next().await;
            Ok(None)
        });
        let signal = future::or(signal, async {
            parti.next().await;
            // Rien à fermer : la session est partie avec lui. `touches` relâche tout.
            bail!("le portail du bureau s'est arrêté")
        });
        let Some(message) = future::or(signal, arret(arrete)).await? else { break };
        let (entete, corps) = (message.header(), message.body());
        match entete.member().map(|m| m.as_str()) {
            Some("Activated") => {
                let signal: Activated = corps.deserialize()?;
                touches.changer(signal.shortcut_id(), EtatTouche::Appuyee);
            }
            Some("Deactivated") => {
                let signal: Deactivated = corps.deserialize()?;
                touches.changer(signal.shortcut_id(), EtatTouche::Relachee);
            }
            _ => {}
        }
    }
    drop(touches);
    // Sans effet si le bureau l'a déjà fermée.
    let _ = session.close().await;
    Ok(())
}

/// Écriture de GPUI vers celle des portails : `alt-shift-m` donne `ALT+SHIFT+m`. Rien quand la
/// touche n'a pas de nom sûr : la personne la choisit alors dans la fenêtre du bureau.
fn declencheur(touches: &str) -> Option<String> {
    let (mut morceaux, mut reste) = (Vec::new(), touches);
    while let Some((modificateur, suite)) = reste.split_once('-') {
        morceaux.push(match modificateur {
            "ctrl" | "secondary" => "CTRL",
            "alt" => "ALT",
            "shift" => "SHIFT",
            "cmd" | "super" | "win" => "LOGO",
            // La touche elle-même est un tiret.
            "" => break,
            _ => return None,
        });
        reste = suite;
    }
    let mut signes = reste.chars();
    let touche = match (signes.next()?, signes.next()) {
        (c, None) if c.is_ascii_alphanumeric() => c.to_ascii_lowercase().to_string(),
        // Les autres signes par leur code : libxkbcommon l'accepte à la place d'un nom.
        (c, None) => format!("U{:04X}", c as u32),
        _ => match reste {
            "enter" => "Return".into(),
            "pageup" => "Page_Up".into(),
            "pagedown" => "Page_Down".into(),
            "backspace" => "BackSpace".into(),
            "space" => "space".into(),
            // `f13`, `scroll_lock` : la majuscule de chaque mot suffit. Les touches multimédia de
            // XFree86 ne suivent pas cette règle.
            nom if nom.starts_with("xf86") => return None,
            nom => nom
                .split('_')
                .map(|mot| {
                    let mut signes = mot.chars();
                    let premier = signes.next().map(|c| c.to_ascii_uppercase());
                    premier.into_iter().chain(signes).collect::<String>()
                })
                .collect::<Vec<_>>()
                .join("_"),
        },
    };
    morceaux.push(&touche);
    Some(morceaux.join("+"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traduit_les_touches_de_gpui() {
        for (gpui, portail) in [
            ("alt-1", "ALT+1"),
            ("ctrl-shift-m", "CTRL+SHIFT+m"),
            ("cmd-enter", "LOGO+Return"),
            ("ctrl--", "CTRL+U002D"),
            ("-", "U002D"),
            ("alt-é", "ALT+U00E9"),
            ("f13", "F13"),
            ("scroll_lock", "Scroll_Lock"),
            ("pagedown", "Page_Down"),
            ("é__a", "é__A"),
        ] {
            assert_eq!(declencheur(gpui).as_deref(), Some(portail), "{gpui}");
        }
        for refuse in ["", "ctrl-", "fn-a", "alt-xf86audioplay"] {
            assert_eq!(declencheur(refuse), None, "{refuse}");
        }
    }
}
