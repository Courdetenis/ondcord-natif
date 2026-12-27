//! Accès aux salons vocaux et présence, d'après LiveKit.
//!
//! LiveKit est seul à savoir qui est vraiment là. Ses webhooks donnent la présence tout de suite ;
//! [`reconcilier`] la compare à sa liste, corrige ce qui a été manqué et sort qui n'a plus le droit.

use crate::{
    App, Etat,
    base::{Action, Cible, existe, texte, un},
    comptes::{Moi, porteur},
    echec::{Resultat, introuvable, refus},
    limites::Ip,
};
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
};
use livekit_api::{
    access_token::{AccessToken, VideoGrants},
    services::room::RemoveParticipantOptions,
    webhooks::WebhookError,
};
use livekit_protocol::ParticipantInfo;
use protocole::{limites::PERSONNES_EN_VOCAL, *};
use std::{collections::HashSet, sync::atomic::Ordering, time::Duration};
use subtle::ConstantTimeEq;

const DUREE_JETON: Duration = Duration::from_secs(600);
const VRAI: &str = "salon-";
/// Salons du logiciel d'essais de la porte 1 : jamais ceux de l'application.
const ESSAI: &str = "essai-";

fn acces(etat: &Etat, chambre: String, identite: i64) -> Resultat<Json<AccesVocal>> {
    let reglages = &etat.reglages;
    let jeton = AccessToken::with_api_key(&reglages.cle, &reglages.secret)
        .with_identity(&identite.to_string())
        .with_ttl(DUREE_JETON)
        .with_grants(VideoGrants { room_join: true, room: chambre, ..Default::default() })
        .to_jwt()?;
    Ok(Json(AccesVocal { url: reglages.url_livekit.clone(), jeton: Secret(jeton) }))
}

const SESSION_EXPIREE: &str = "Ta session a expiré. Reconnecte-toi.";

/// Le code se devine, contrairement à un jeton de session : ses essais sont comptés.
fn acces_essai(etat: &Etat, ip: &str, salon: i64, jeton: &str) -> Resultat<Json<AccesVocal>> {
    let cle = format!("vocal {ip}");
    etat.limites.compter(cle.clone(), 20, Duration::from_secs(60))?;
    let code = etat.reglages.code_acces.as_ref();
    if !code.is_some_and(|c| jeton.as_bytes().ct_eq(c.as_bytes()).into()) {
        return refus(CodeErreur::NonConnecte, SESSION_EXPIREE);
    }
    etat.limites.rendre(&cle);
    if salon <= 0 {
        return introuvable();
    }
    let identite = etat.identite_essai.fetch_add(1, Ordering::Relaxed);
    acces(etat, format!("{ESSAI}{salon}"), identite)
}

pub async fn demander_acces(
    State(etat): App,
    Ip(ip): Ip,
    Path(salon): Path<i64>,
    entetes: HeaderMap,
) -> Resultat<Json<AccesVocal>> {
    let jeton = porteur(&entetes);
    let Some(moi) = Moi::trouver(&mut *etat.base.lire().await?, jeton).await? else {
        return acces_essai(&etat, &ip, salon, jeton);
    };
    let mut a = etat.base.ecrire().await?;
    if !moi.encore_valide(&mut a).await? {
        return refus(CodeErreur::NonConnecte, SESSION_EXPIREE);
    }
    let sql = "SELECT s.genre AS json FROM salons s JOIN acces a ON a.salon = s.id
         WHERE s.id = ? AND a.utilisateur = ?";
    match un(&mut a, sql, &[salon, moi.id]).await? {
        Some(GenreSalon::Vocal { .. }) => {}
        Some(GenreSalon::Texte) => {
            return refus(CodeErreur::Invalide, "Ce n'est pas un salon vocal.");
        }
        None => return introuvable(),
    }
    let presents: i64 =
        sqlx::query_scalar("SELECT count(*) FROM vocaux WHERE salon = ? AND utilisateur <> ?")
            .bind(salon)
            .bind(moi.id)
            .fetch_one(&mut *a)
            .await?;
    // LiveKit impose la même limite, pour deux arrivées simultanées.
    if presents >= i64::try_from(PERSONNES_EN_VOCAL)? {
        return refus(CodeErreur::SalonPlein, "Ce salon est plein : 10 personnes au plus.");
    }
    sqlx::query("UPDATE utilisateurs SET vocal_session = ? WHERE id = ?")
        .bind(moi.session)
        .bind(moi.id)
        .execute(&mut *a)
        .await?;
    a.valider().await?;
    acces(&etat, format!("{VRAI}{salon}"), moi.id)
}

async fn publier(a: &mut Action, salon: i64, contenu: &ContenuEvenement) -> Resultat<()> {
    let serveur: i64 = sqlx::query_scalar("SELECT serveur FROM salons WHERE id = ?")
        .bind(salon)
        .fetch_one(&mut **a)
        .await?;
    a.publier(Cible::Serveur(serveur), contenu).await
}

const PRESENCE: &str = "SELECT json FROM vocaux_json WHERE utilisateur = ?";

struct Arrivee {
    utilisateur: i64,
    salon: i64,
    sid: String,
    depuis: i64,
}

/// Une connexion vue par LiveKit. Déjà connue, elle ne change rien.
async fn arrivee(etat: &Etat, arrivee: &Arrivee) -> Resultat<()> {
    let Arrivee { utilisateur, salon, sid, depuis } = arrivee;
    let (utilisateur, salon) = (*utilisateur, *salon);
    let mut a = etat.base.ecrire().await?;
    let droit = "SELECT 1 FROM droits_vocaux WHERE utilisateur = ? AND salon = ?";
    if !existe(&mut a, droit, &[utilisateur, salon]).await? {
        drop(a);
        return expulser(etat, salon, utilisateur, true).await;
    }
    let ancienne: Option<(i64, String, i64)> =
        sqlx::query_as("SELECT salon, sid, depuis FROM vocaux WHERE utilisateur = ?")
            .bind(utilisateur)
            .fetch_optional(&mut *a)
            .await?;
    let mut a_quitter = None;
    if let Some((ancien_salon, ancien_sid, ancien_depuis)) = ancienne {
        if ancien_sid == *sid {
            return Ok(());
        }
        let (perimee, change) = (ancien_depuis > *depuis, ancien_salon != salon);
        if perimee {
            drop(a);
            return if change { expulser(etat, salon, utilisateur, false).await } else { Ok(()) };
        }
        if change {
            a_quitter = Some(ancien_salon);
            let contenu = ContenuEvenement::VocalQuitte {
                salon: IdSalon(ancien_salon),
                utilisateur: IdUtilisateur(utilisateur),
            };
            publier(&mut a, ancien_salon, &contenu).await?;
        }
    }
    sqlx::query(
        "INSERT OR REPLACE INTO vocaux (utilisateur, salon, sid, depuis) VALUES (?, ?, ?, ?)",
    )
    .bind(utilisateur)
    .bind(salon)
    .bind(sid)
    .bind(depuis)
    .execute(&mut *a)
    .await?;
    if let Some(presence) = un(&mut a, PRESENCE, &[utilisateur]).await? {
        publier(&mut a, salon, &ContenuEvenement::VocalRejoint { presence }).await?;
    }
    a.valider().await?;
    match a_quitter {
        Some(ancien) => expulser(etat, ancien, utilisateur, false).await,
        None => Ok(()),
    }
}

async fn depart(etat: &Etat, utilisateur: i64, sid: &str) -> Resultat<()> {
    let mut a = etat.base.ecrire().await?;
    let salon: Option<i64> =
        sqlx::query_scalar("DELETE FROM vocaux WHERE utilisateur = ? AND sid = ? RETURNING salon")
            .bind(utilisateur)
            .bind(sid)
            .fetch_optional(&mut *a)
            .await?;
    let Some(salon) = salon else { return Ok(()) };
    sqlx::query(
        "UPDATE utilisateurs SET etat_vocal = json_set(
            etat_vocal, '$.partage', json('false'), '$.camera', json('false')) WHERE id = ?",
    )
    .bind(utilisateur)
    .execute(&mut *a)
    .await?;
    let contenu = ContenuEvenement::VocalQuitte {
        salon: IdSalon(salon),
        utilisateur: IdUtilisateur(utilisateur),
    };
    publier(&mut a, salon, &contenu).await?;
    Ok(a.valider().await?)
}

/// `revoquer` : ses jetons encore valables ne servent plus. Sinon, la personne a seulement changé de
/// salon et peut revenir avec le jeton qu'elle vient de demander.
async fn expulser(etat: &Etat, salon: i64, utilisateur: i64, revoquer: bool) -> Resultat<()> {
    // En secondes, quoi qu'en dise livekit-api, et à moins d'une minute de l'heure de LiveKit.
    let revoke_token_ts = crate::base::maintenant() / 1000 - if revoquer { 0 } else { 50 };
    let sortie = etat
        .livekit
        .remove_participant_with_options(
            &format!("{VRAI}{salon}"),
            &utilisateur.to_string(),
            RemoveParticipantOptions { revoke_token_ts },
        )
        .await;
    // Déjà parti : rien à faire. Le passage suivant réessaie les autres échecs.
    if let Err(erreur) = sortie {
        tracing::info!(salon, utilisateur, %erreur, "expulsion vocale sans effet");
    }
    Ok(())
}

/// À appeler après tout ce qui retire un droit, et de temps en temps.
pub async fn reconcilier(etat: &Etat) {
    let _un_seul = etat.reconciliation.lock().await;
    // L'échec est déjà dans le journal, et le passage suivant réessaie.
    let _ = comparer(etat).await;
}

async fn comparer(etat: &Etat) -> Resultat<()> {
    let sans_droit: Vec<(i64, String)> = sqlx::query_as(
        "SELECT utilisateur, sid FROM vocaux
         WHERE (utilisateur, salon) NOT IN (SELECT utilisateur, salon FROM droits_vocaux)",
    )
    .fetch_all(&mut *etat.base.lire().await?)
    .await?;
    for (utilisateur, sid) in sans_droit {
        depart(etat, utilisateur, &sid).await?;
    }
    // Lues avant la liste de LiveKit : une arrivée entre les deux n'est pas prise pour un départ.
    let connus: Vec<(i64, String)> = sqlx::query_as("SELECT utilisateur, sid FROM vocaux")
        .fetch_all(&mut *etat.base.lire().await?)
        .await?;
    let mut presents = Vec::new();
    for chambre in etat.livekit.list_rooms(Vec::new()).await? {
        let Some(salon) = numero(&chambre.name) else { continue };
        for p in etat.livekit.list_participants(&chambre.name).await? {
            presents.extend(lire_participant(salon, &p));
        }
    }
    presents.sort_by_key(|p| p.depuis);
    for present in &presents {
        arrivee(etat, present).await?;
    }
    let presents: HashSet<&str> = presents.iter().map(|p| p.sid.as_str()).collect();
    for (utilisateur, sid) in connus {
        if !presents.contains(sid.as_str()) {
            depart(etat, utilisateur, &sid).await?;
        }
    }
    Ok(())
}

fn numero(chambre: &str) -> Option<i64> {
    chambre.strip_prefix(VRAI)?.parse().ok()
}

/// Une identité vient toujours d'un de nos jetons : l'identifiant de l'utilisateur.
fn lire_participant(salon: i64, p: &ParticipantInfo) -> Option<Arrivee> {
    Some(Arrivee {
        utilisateur: p.identity.parse().ok()?,
        salon,
        sid: p.sid.clone(),
        depuis: p.joined_at_ms.max(p.joined_at.saturating_mul(1000)),
    })
}

pub async fn webhook(State(etat): App, entetes: HeaderMap, corps: String) -> Resultat<StatusCode> {
    let signature = entetes.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok());
    let evenement = match etat.webhooks.receive(&corps, signature.unwrap_or_default()) {
        Ok(evenement) => evenement,
        // La signature est contrôlée avant la lecture : renvoyer le message ne servirait à rien.
        Err(WebhookError::InvalidData(erreur)) => {
            tracing::warn!(%erreur, "webhook signé mais illisible");
            return Ok(StatusCode::OK);
        }
        Err(_) => return refus(CodeErreur::NonConnecte, "Signature refusée."),
    };
    let salon = evenement.room.as_ref().and_then(|c| numero(&c.name));
    let participant = salon.zip(evenement.participant.as_ref());
    if let Some(p) = participant.and_then(|(salon, p)| lire_participant(salon, p)) {
        match evenement.event.as_str() {
            "participant_joined" => arrivee(&etat, &p).await?,
            "participant_left" | "participant_connection_aborted" => {
                depart(&etat, p.utilisateur, &p.sid).await?;
            }
            _ => {}
        }
    }
    Ok(StatusCode::OK)
}

/// Micro, sourdine, partage… Gardé même hors d'un salon : le client peut l'annoncer avant que
/// LiveKit ne signale son arrivée.
pub async fn changer_etat(etat: &Etat, id: i64, nouveau: EtatVocal) -> Resultat<()> {
    let mut a = etat.base.ecrire().await?;
    let change =
        sqlx::query("UPDATE utilisateurs SET etat_vocal = ?1 WHERE id = ?2 AND etat_vocal <> ?1")
            .bind(texte(&nouveau)?)
            .bind(id)
            .execute(&mut *a)
            .await?;
    if change.rows_affected() == 0 {
        return Ok(());
    }
    let presence: Option<PresenceVocale> = un(&mut a, PRESENCE, &[id]).await?;
    if let Some(presence) = presence {
        publier(&mut a, presence.salon.0, &ContenuEvenement::VocalChange { presence }).await?;
    }
    Ok(a.valider().await?)
}
