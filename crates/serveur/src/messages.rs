//! Messages, réactions, lecture et recherche. Une conversation privée est un salon sans serveur.

use crate::{
    App,
    base::{Action, Cible, existe, liste, maintenant, un},
    comptes::Moi,
    echec::{Resultat, introuvable, refus},
    serveurs::{exiger, role},
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use protocole::{
    limites::{EPINGLES_PAR_SALON, MESSAGE_MAX, cle_pseudo, gif_valide},
    *,
};
use serde::Deserialize;
use sqlx::SqliteConnection;
use std::{collections::BTreeSet, time::Duration};

const PAGE: i64 = 50;
const PAGE_MAX: i64 = 100;
const PIECES_MAX: usize = 10;
const SYMBOLES_MAX: i64 = 20;
const VIDE: StatusCode = StatusCode::NO_CONTENT;

/// Vérifie que la personne lit ce salon texte. Rend le serveur, vide pour une conversation.
async fn exiger_lecture(cx: &mut SqliteConnection, salon: i64, moi: i64) -> Resultat<Option<i64>> {
    let trouve: Option<Option<i64>> = sqlx::query_scalar(
        "SELECT a.serveur FROM acces a JOIN salons s ON s.id = a.salon
         WHERE a.utilisateur = ? AND a.salon = ? AND json_extract(s.genre, '$.type') = 'texte'",
    )
    .bind(moi)
    .bind(salon)
    .fetch_optional(cx)
    .await?;
    trouve.map_or_else(introuvable, Ok)
}

/// Un blocage ferme la conversation des deux côtés, sans dire pourquoi à la personne bloquée.
pub async fn exiger_ecriture(
    cx: &mut SqliteConnection,
    salon: i64,
    moi: i64,
) -> Resultat<Option<i64>> {
    let serveur = exiger_lecture(cx, salon, moi).await?;
    let bloque = "SELECT 1 FROM conversations c JOIN relations r
         ON (r.utilisateur, r.autre) IN ((c.a, c.b), (c.b, c.a))
         WHERE c.salon = ? AND r.etat = 'bloque'";
    if serveur.is_none() && existe(cx, bloque, &[salon]).await? {
        return refus(CodeErreur::Interdit, "Tu ne peux pas écrire à cette personne.");
    }
    Ok(serveur)
}

async fn publier(a: &mut Action, salon: i64, contenu: &ContenuEvenement) -> Resultat<()> {
    let sql = "SELECT serveur FROM salons WHERE id = ?";
    let serveur: Option<i64> = sqlx::query_scalar(sql).bind(salon).fetch_one(&mut **a).await?;
    let cibles = match serveur {
        Some(serveur) => vec![Cible::Serveur(serveur)],
        None => lecteurs(a, salon).await?.into_iter().map(Cible::Personne).collect(),
    };
    for cible in cibles {
        a.publier(cible, contenu).await?;
    }
    Ok(())
}

pub async fn lecteurs(cx: &mut SqliteConnection, salon: i64) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar("SELECT utilisateur FROM acces WHERE salon = ?")
        .bind(salon)
        .fetch_all(cx)
        .await
}

async fn lire_message(cx: &mut SqliteConnection, id: i64) -> Resultat<Message> {
    match un(cx, "SELECT json FROM messages_json WHERE id = ?", &[id]).await? {
        Some(message) => Ok(message),
        None => introuvable(),
    }
}

/// Avance la lecture, jamais en arrière, et l'annonce aux autres appareils de la personne.
async fn avancer_lecture(
    a: &mut Action,
    moi: i64,
    serveur: Option<i64>,
    salon: i64,
    message: i64,
) -> Resultat<()> {
    let change = sqlx::query(
        "INSERT INTO lectures (utilisateur, salon, dernier_lu) VALUES (?, ?, ?)
         ON CONFLICT DO UPDATE SET dernier_lu = excluded.dernier_lu
         WHERE excluded.dernier_lu > dernier_lu",
    )
    .bind(moi)
    .bind(salon)
    .bind(message)
    .execute(&mut **a)
    .await?;
    let sql = "SELECT json FROM lectures_json WHERE utilisateur = ? AND salon = ?";
    if change.rows_affected() > 0
        && let Some(lecture) = un(a, sql, &[moi, salon]).await?
    {
        let cible = serveur.map_or(Cible::Personne(moi), |s| Cible::Membre(s, moi));
        a.publier(cible, &ContenuEvenement::LectureChangee { lecture }).await?;
    }
    Ok(())
}

fn texte_valide(texte: &str, vide_permis: bool) -> Resultat<&str> {
    let texte = texte.trim();
    if texte.chars().count() > MESSAGE_MAX {
        return refus(
            CodeErreur::Invalide,
            format!("Un message a {MESSAGE_MAX} caractères au plus."),
        );
    }
    if texte.is_empty() && !vide_permis {
        return refus(CodeErreur::Invalide, "Le message est vide.");
    }
    Ok(texte)
}

/// Range les `<@identifiant>` du texte qui désignent un lecteur du salon.
async fn ranger_mentions(a: &mut Action, message: i64, salon: i64, texte: &str) -> Resultat<()> {
    sqlx::query("DELETE FROM mentions WHERE message = ?").bind(message).execute(&mut **a).await?;
    let lecteurs = lecteurs(a, salon).await?;
    let nommes: BTreeSet<i64> = texte
        .split("<@")
        .skip(1)
        .filter_map(|reste| reste.split_once('>')?.0.parse().ok())
        .filter(|id| lecteurs.contains(id))
        .collect();
    for id in nommes {
        sqlx::query("INSERT INTO mentions (message, utilisateur) VALUES (?, ?)")
            .bind(message)
            .bind(id)
            .execute(&mut **a)
            .await?;
    }
    Ok(())
}

/// Nom et fichier de cet autocollant : du serveur du salon, ou d'un des miens en privé.
async fn autocollant_permis(
    cx: &mut SqliteConnection,
    id: i64,
    serveur: Option<i64>,
    moi: i64,
) -> Resultat<(String, String)> {
    let trouve: Option<(String, String)> = sqlx::query_as(
        "SELECT a.nom, a.fichier FROM autocollants a JOIN membres m ON m.serveur = a.serveur
         WHERE a.id = ? AND m.utilisateur = ? AND a.serveur = coalesce(?, a.serveur)",
    )
    .bind(id)
    .bind(moi)
    .bind(serveur)
    .fetch_optional(cx)
    .await?;
    match trouve {
        Some(trouve) => Ok(trouve),
        None => refus(CodeErreur::Invalide, "Cet autocollant n'est plus là. Choisis-en un autre."),
    }
}

pub async fn envoyer(
    State(etat): App,
    moi: Moi,
    Path(salon): Path<i64>,
    Json(demande): Json<EnvoiMessage>,
) -> Resultat<Json<Message>> {
    if demande.cle.is_empty() || demande.cle.len() > 64 {
        return refus(CodeErreur::Invalide, "La clé du message doit avoir de 1 à 64 caractères.");
    }
    if demande.pieces_jointes.len() > PIECES_MAX {
        return refus(CodeErreur::Invalide, format!("{PIECES_MAX} fichiers au plus par message."));
    }
    if demande.gif.as_ref().is_some_and(|gif| !gif_valide(gif)) {
        return refus(CodeErreur::Invalide, "Ce GIF ne vient pas de KLIPY. Choisis-en un autre.");
    }
    let sans_texte = !demande.pieces_jointes.is_empty()
        || demande.gif.is_some()
        || demande.autocollant.is_some();
    let texte = texte_valide(&demande.texte, sans_texte)?;
    let mut a = etat.base.ecrire().await?;
    let serveur = exiger_ecriture(&mut a, salon, moi.id).await?;

    let deja: Option<(i64, i64)> =
        sqlx::query_as("SELECT id, salon FROM messages WHERE auteur = ? AND cle = ?")
            .bind(moi.id)
            .bind(&demande.cle)
            .fetch_optional(&mut *a)
            .await?;
    match deja {
        Some((id, s)) if s == salon => return Ok(Json(lire_message(&mut a, id).await?)),
        Some(_) => return refus(CodeErreur::Invalide, "Cette clé sert déjà dans un autre salon."),
        None => {}
    }
    etat.limites_membres.compter(format!("message {}", moi.id), 30, Duration::from_secs(10))?;
    if let Some(reponse) = demande.reponse_a
        && !existe(&mut a, "SELECT 1 FROM messages WHERE id = ? AND salon = ?", &[reponse.0, salon])
            .await?
    {
        return refus(CodeErreur::Invalide, "Le message auquel tu réponds n'existe plus.");
    }
    let autocollant = match demande.autocollant {
        Some(id) => Some(autocollant_permis(&mut a, id.0, serveur, moi.id).await?),
        None => None,
    };
    let (autocollant_nom, autocollant_fichier) = autocollant.unzip();
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO messages (salon, auteur, texte, cherchable, reponse_a, gif, autocollant_nom,
            autocollant_fichier, envoye_le, cle)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(salon)
    .bind(moi.id)
    .bind(texte)
    .bind(cle_pseudo(texte))
    .bind(demande.reponse_a.map(|r| r.0))
    .bind(demande.gif.map(sqlx::types::Json))
    .bind(autocollant_nom)
    .bind(autocollant_fichier)
    .bind(maintenant())
    .bind(&demande.cle)
    .fetch_one(&mut *a)
    .await?;
    for (rang, fichier) in demande.pieces_jointes.iter().enumerate() {
        let ajout = sqlx::query(
            "INSERT INTO pieces_jointes (message, rang, fichier, nom)
             SELECT ?, ?, fichier, nom FROM envois WHERE fichier = ? AND utilisateur = ?",
        )
        .bind(id)
        .bind(i64::try_from(rang)?)
        .bind(&fichier.0)
        .bind(moi.id)
        .execute(&mut *a)
        .await?;
        if ajout.rows_affected() == 0 {
            return refus(
                CodeErreur::Invalide,
                "Un fichier joint n'est plus là. Envoie-le encore.",
            );
        }
    }
    ranger_mentions(&mut a, id, salon, texte).await?;
    let message = lire_message(&mut a, id).await?;
    publier(&mut a, salon, &ContenuEvenement::MessageCree { message: message.clone() }).await?;
    avancer_lecture(&mut a, moi.id, serveur, salon, id).await?;
    a.valider().await?;
    Ok(Json(message))
}

/// Le message, s'il est dans un salon où la personne peut encore écrire.
async fn exiger_message(cx: &mut SqliteConnection, id: i64, moi: Moi) -> Resultat<Message> {
    let message = lire_message(cx, id).await?;
    exiger_ecriture(cx, message.salon.0, moi.id).await?;
    Ok(message)
}

async fn publier_modification(a: &mut Action, id: i64) -> Resultat<()> {
    let message = lire_message(a, id).await?;
    let salon = message.salon.0;
    publier(a, salon, &ContenuEvenement::MessageModifie { message }).await
}

pub async fn modifier(
    State(etat): App,
    moi: Moi,
    Path(id): Path<i64>,
    Json(demande): Json<ModificationMessage>,
) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    let message = exiger_message(&mut a, id, moi).await?;
    if message.auteur.0 != moi.id {
        return refus(CodeErreur::Interdit, "Seul son auteur peut modifier un message.");
    }
    let sans_texte = !message.pieces_jointes.is_empty()
        || message.gif.is_some()
        || message.autocollant.is_some();
    let texte = texte_valide(&demande.texte, sans_texte)?;
    sqlx::query("UPDATE messages SET texte = ?, cherchable = ?, modifie_le = ? WHERE id = ?")
        .bind(texte)
        .bind(cle_pseudo(texte))
        .bind(maintenant())
        .bind(id)
        .execute(&mut *a)
        .await?;
    ranger_mentions(&mut a, id, message.salon.0, texte).await?;
    publier_modification(&mut a, id).await?;
    a.valider().await?;
    Ok(VIDE)
}

pub async fn supprimer(State(etat): App, moi: Moi, Path(id): Path<i64>) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    let message = lire_message(&mut a, id).await?;
    let (salon, auteur) = (message.salon.0, message.auteur.0);
    // Effacer ses propres mots reste possible après un blocage.
    let serveur = exiger_lecture(&mut a, salon, moi.id).await?;
    if auteur != moi.id {
        let (le_mien, le_sien) = match serveur {
            Some(s) => (role(&mut a, s, moi.id).await?, role(&mut a, s, auteur).await?),
            None => (None, None),
        };
        if le_mien < Some(Role::Administrateur) || le_sien >= le_mien {
            return refus(CodeErreur::Interdit, "Tu ne peux pas supprimer ce message.");
        }
    }
    sqlx::query("DELETE FROM messages WHERE id = ?").bind(id).execute(&mut *a).await?;
    let contenu = ContenuEvenement::MessageSupprime { salon: message.salon, message: message.id };
    publier(&mut a, salon, &contenu).await?;
    a.valider().await?;
    Ok(VIDE)
}

pub async fn epingler(etat: App, moi: Moi, id: Path<i64>) -> Resultat<StatusCode> {
    changer_epingle(etat, moi, id, true).await
}

pub async fn desepingler(etat: App, moi: Moi, id: Path<i64>) -> Resultat<StatusCode> {
    changer_epingle(etat, moi, id, false).await
}

async fn changer_epingle(
    State(etat): App,
    moi: Moi,
    Path(id): Path<i64>,
    epingle: bool,
) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    let message = lire_message(&mut a, id).await?;
    let salon = message.salon.0;
    let Some(serveur) = exiger_lecture(&mut a, salon, moi.id).await? else {
        return refus(CodeErreur::Interdit, "On n'épingle pas dans une conversation privée.");
    };
    exiger(&mut a, serveur, moi, Role::Administrateur).await?;
    if message.epingle == epingle {
        return Ok(VIDE);
    }
    if epingle {
        let sql = "SELECT count(*) FROM messages WHERE salon = ? AND epingle";
        let combien: i64 = sqlx::query_scalar(sql).bind(salon).fetch_one(&mut *a).await?;
        if combien >= i64::try_from(EPINGLES_PAR_SALON)? {
            return refus(
                CodeErreur::Invalide,
                format!("Ce salon a déjà {EPINGLES_PAR_SALON} messages épinglés. Retires-en un."),
            );
        }
    }
    sqlx::query("UPDATE messages SET epingle = ? WHERE id = ?")
        .bind(epingle)
        .bind(id)
        .execute(&mut *a)
        .await?;
    publier_modification(&mut a, id).await?;
    a.valider().await?;
    Ok(VIDE)
}

/// Du plus ancien au plus récent.
pub async fn epingles(
    State(etat): App,
    moi: Moi,
    Path(salon): Path<i64>,
) -> Resultat<Json<PageMessages>> {
    let mut cx = etat.base.lire().await?;
    exiger_lecture(&mut cx, salon, moi.id).await?;
    let sql = "SELECT json FROM messages_json
         WHERE id IN (SELECT id FROM messages WHERE salon = ? AND epingle) ORDER BY id";
    let messages = liste(&mut cx, sql, &[salon]).await?;
    Ok(Json(PageMessages { messages, reste_avant: false }))
}

pub async fn reagir(
    State(etat): App,
    moi: Moi,
    Path((id, symbole)): Path<(i64, String)>,
) -> Resultat<StatusCode> {
    if symbole.is_empty() || symbole.len() > 64 || symbole.contains(char::is_control) {
        return refus(CodeErreur::Invalide, "Cette réaction n'est pas valable.");
    }
    etat.limites_membres.compter(format!("reaction {}", moi.id), 60, Duration::from_secs(10))?;
    let mut a = etat.base.ecrire().await?;
    exiger_message(&mut a, id, moi).await?;
    let autres: i64 = sqlx::query_scalar(
        "SELECT count(DISTINCT symbole) FROM reactions WHERE message = ? AND symbole <> ?",
    )
    .bind(id)
    .bind(&symbole)
    .fetch_one(&mut *a)
    .await?;
    if autres >= SYMBOLES_MAX {
        return refus(
            CodeErreur::Invalide,
            format!("{SYMBOLES_MAX} réactions au plus par message."),
        );
    }
    let ajout = sqlx::query(
        "INSERT OR IGNORE INTO reactions (message, symbole, utilisateur) VALUES (?, ?, ?)",
    )
    .bind(id)
    .bind(symbole)
    .bind(moi.id)
    .execute(&mut *a)
    .await?;
    if ajout.rows_affected() > 0 {
        publier_modification(&mut a, id).await?;
    }
    a.valider().await?;
    Ok(VIDE)
}

pub async fn retirer_reaction(
    State(etat): App,
    moi: Moi,
    Path((id, symbole)): Path<(i64, String)>,
) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    exiger_message(&mut a, id, moi).await?;
    let retrait =
        sqlx::query("DELETE FROM reactions WHERE message = ? AND symbole = ? AND utilisateur = ?")
            .bind(id)
            .bind(symbole)
            .bind(moi.id)
            .execute(&mut *a)
            .await?;
    if retrait.rows_affected() > 0 {
        publier_modification(&mut a, id).await?;
    }
    a.valider().await?;
    Ok(VIDE)
}

pub async fn lire(
    State(etat): App,
    moi: Moi,
    Path((salon, message)): Path<(i64, i64)>,
) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    let serveur = exiger_lecture(&mut a, salon, moi.id).await?;
    if !existe(&mut a, "SELECT 1 FROM messages WHERE id = ? AND salon = ?", &[message, salon])
        .await?
    {
        return introuvable();
    }
    avancer_lecture(&mut a, moi.id, serveur, salon, message).await?;
    a.valider().await?;
    Ok(VIDE)
}

/// L'application cherche elle-même : les règles de KLIPY interdisent de passer par le serveur.
pub async fn cle_gifs(State(etat): App, moi: Moi) -> Resultat<Json<CleGifs>> {
    etat.limites_membres.compter(format!("clé gif {}", moi.id), 30, Duration::from_secs(60))?;
    match &etat.reglages.klipy {
        Some(cle) => Ok(Json(CleGifs { cle: Secret(cle.clone()) })),
        None => refus(
            CodeErreur::PasDisponible,
            "La recherche de GIF n'est pas activée sur ce serveur.",
        ),
    }
}

#[derive(Deserialize)]
pub struct DemandePage {
    avant: Option<i64>,
    limite: Option<i64>,
}

/// `messages` vient du plus récent au plus ancien, avec un de trop s'il en reste.
fn page(mut messages: Vec<Message>, limite: i64) -> Json<PageMessages> {
    let limite = usize::try_from(limite).unwrap_or_default();
    let reste_avant = messages.len() > limite;
    messages.truncate(limite);
    messages.reverse();
    Json(PageMessages { messages, reste_avant })
}

pub async fn messages(
    State(etat): App,
    moi: Moi,
    Path(salon): Path<i64>,
    Query(q): Query<DemandePage>,
) -> Resultat<Json<PageMessages>> {
    let limite = q.limite.unwrap_or(PAGE).clamp(1, PAGE_MAX);
    let mut cx = etat.base.lire().await?;
    exiger_lecture(&mut cx, salon, moi.id).await?;
    let sql = "SELECT json FROM messages_json WHERE salon = ? AND id < ? ORDER BY id DESC LIMIT ?";
    let parametres = [salon, q.avant.unwrap_or(i64::MAX), limite + 1];
    Ok(page(liste(&mut cx, sql, &parametres).await?, limite))
}

#[derive(Deserialize)]
pub struct DemandeRecherche {
    texte: String,
    serveur: Option<i64>,
    salon: Option<i64>,
    avant: Option<i64>,
}

// shortcut: parcourt tous les messages accessibles. Index plein texte au-delà de quelques centaines
// de milliers de messages.
pub async fn rechercher(
    State(etat): App,
    moi: Moi,
    Query(q): Query<DemandeRecherche>,
) -> Resultat<Json<PageMessages>> {
    let texte = cle_pseudo(q.texte.trim());
    if texte.is_empty() || texte.chars().count() > 200 {
        return refus(CodeErreur::Invalide, "Écris de 1 à 200 caractères à chercher.");
    }
    etat.limites_membres.compter(format!("recherche {}", moi.id), 30, Duration::from_secs(10))?;
    let mut cx = etat.base.lire().await?;
    let trouves: Vec<sqlx::types::Json<Message>> = sqlx::query_scalar(
        "SELECT json FROM messages_json WHERE id IN (
            SELECT m.id FROM messages m JOIN acces a ON a.salon = m.salon AND a.utilisateur = ?1
            WHERE instr(m.cherchable, ?2) > 0 AND m.id < ?3
                AND (?4 IS NULL OR a.serveur = ?4) AND (?5 IS NULL OR m.salon = ?5)
            ORDER BY m.id DESC LIMIT ?6
         ) ORDER BY id DESC",
    )
    .bind(moi.id)
    .bind(texte)
    .bind(q.avant.unwrap_or(i64::MAX))
    .bind(q.serveur)
    .bind(q.salon)
    .bind(PAGE + 1)
    .fetch_all(&mut *cx)
    .await?;
    Ok(page(trouves.into_iter().map(|m| m.0).collect(), PAGE))
}
