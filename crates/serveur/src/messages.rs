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

/// Vérifie que la personne lit ce salon : texte, vocal ou conversation privée. Rend le serveur, vide
/// pour une conversation.
async fn exiger_lecture(cx: &mut SqliteConnection, salon: i64, moi: i64) -> Resultat<Option<i64>> {
    let trouve: Option<Option<i64>> =
        sqlx::query_scalar("SELECT serveur FROM acces WHERE utilisateur = ? AND salon = ?")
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

/// À ceux qui voient ce salon ou cette conversation.
pub async fn publier(a: &mut Action, salon: i64, contenu: &ContenuEvenement) -> Resultat<()> {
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

/// Range les personnes appelées par le texte, si elles lisent ce salon. `ici` : qui `<@ici>`
/// désigne ; ceux du moment s'il est vide.
async fn ranger_mentions(
    a: &mut Action,
    message: &Message,
    texte: &str,
    ici: Option<Vec<i64>>,
) -> Resultat<()> {
    let (salon, moi, message) = (message.salon.0, message.auteur.0, message.id.0);
    sqlx::query("DELETE FROM mentions WHERE message = ?").bind(message).execute(&mut **a).await?;
    let lecteurs = lecteurs(a, salon).await?;
    let mut nommes = BTreeSet::new();
    for nom in texte.split("<@").skip(1).filter_map(|reste| Some(reste.split_once('>')?.0)) {
        match nom {
            "tous" => nommes.extend(lecteurs.iter().copied().filter(|id| *id != moi)),
            "ici" => {
                let presents = match &ici {
                    Some(ici) => ici.clone(),
                    None => connectes(a).await?,
                };
                nommes.extend(presents.into_iter().filter(|id| *id != moi));
            }
            _ => nommes.extend(nom.parse::<i64>()),
        }
    }
    nommes.retain(|id| lecteurs.contains(id));
    for id in nommes {
        sqlx::query("INSERT INTO mentions (message, utilisateur) VALUES (?, ?)")
            .bind(message)
            .bind(id)
            .execute(&mut **a)
            .await?;
    }
    Ok(())
}

/// Sans les invisibles : les appeler dirait qu'ils sont là.
async fn connectes(cx: &mut SqliteConnection) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar("SELECT id FROM utilisateurs WHERE connecte AND presence <> 'invisible'")
        .fetch_all(cx)
        .await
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
    let message = lire_message(&mut a, id).await?;
    ranger_mentions(&mut a, &message, texte, None).await?;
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
    // Corriger une faute n'appelle pas ceux qui sont arrivés depuis.
    let ici = message.texte.contains("<@ici>");
    let ici = ici.then(|| message.mentions.iter().map(|m| m.0).collect());
    ranger_mentions(&mut a, &message, texte, ici).await?;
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

// shortcut: parcourt tous les messages accessibles. Index plein texte au-delà de quelques centaines
// de milliers de messages.
pub async fn rechercher(
    State(etat): App,
    moi: Moi,
    Query(q): Query<Recherche>,
) -> Resultat<Json<PageMessages>> {
    let texte = cle_pseudo(q.texte.trim());
    let filtre = q.salon.is_some()
        || q.auteur.is_some()
        || q.mentionne.is_some()
        || q.contient.is_some()
        || q.depuis.is_some()
        || q.jusqu_a.is_some()
        || q.epingle.is_some();
    if (texte.is_empty() && !filtre) || texte.chars().count() > 200 {
        return refus(CodeErreur::Invalide, "Écris de 1 à 200 caractères à chercher.");
    }
    etat.limites_membres.compter(format!("recherche {}", moi.id), 30, Duration::from_secs(10))?;
    let mut cx = etat.base.lire().await?;
    let trouves: Vec<sqlx::types::Json<Message>> = sqlx::query_scalar(
        "SELECT json FROM messages_json WHERE id IN (
            SELECT m.id FROM messages m JOIN acces a ON a.salon = m.salon AND a.utilisateur = ?1
            WHERE (?2 = '' OR instr(m.cherchable, ?2) > 0) AND m.id < ?3
                AND (?4 IS NULL OR a.serveur = ?4) AND (?5 IS NULL OR m.salon = ?5)
                AND (?7 IS NULL OR m.auteur = ?7)
                AND (?8 IS NULL OR EXISTS (
                    SELECT 1 FROM mentions n WHERE n.message = m.id AND n.utilisateur = ?8))
                AND (?9 IS NULL OR m.envoye_le >= ?9) AND (?10 IS NULL OR m.envoye_le <= ?10)
                AND (?11 IS NULL OR m.epingle = ?11)
                AND CASE ?12
                    WHEN 'lien' THEN m.texte LIKE '%http://%' OR m.texte LIKE '%https://%'
                    WHEN 'image' THEN m.gif IS NOT NULL OR EXISTS (SELECT 1 FROM pieces_jointes p
                        JOIN fichiers f ON f.empreinte = p.fichier
                        WHERE p.message = m.id AND f.type_mime LIKE 'image/%')
                    WHEN 'video' THEN EXISTS (SELECT 1 FROM pieces_jointes p
                        JOIN fichiers f ON f.empreinte = p.fichier
                        WHERE p.message = m.id AND f.type_mime LIKE 'video/%')
                    -- Tout ce qui se télécharge au lieu de s'afficher.
                    WHEN 'fichier' THEN EXISTS (SELECT 1 FROM pieces_jointes p
                        JOIN fichiers f ON f.empreinte = p.fichier WHERE p.message = m.id
                        AND f.type_mime NOT LIKE 'image/%' AND f.type_mime NOT LIKE 'video/%')
                    ELSE 1 END
            ORDER BY m.id DESC LIMIT ?6
         ) ORDER BY id DESC",
    )
    .bind(moi.id)
    .bind(texte)
    .bind(q.avant.map_or(i64::MAX, |m| m.0))
    .bind(q.serveur.map(|s| s.0))
    .bind(q.salon.map(|s| s.0))
    .bind(PAGE + 1)
    .bind(q.auteur.map(|u| u.0))
    .bind(q.mentionne.map(|u| u.0))
    .bind(q.depuis)
    .bind(q.jusqu_a)
    .bind(q.epingle)
    .bind(q.contient.as_ref().map(crate::base::texte).transpose()?)
    .fetch_all(&mut *cx)
    .await?;
    Ok(page(trouves.into_iter().map(|m| m.0).collect(), PAGE))
}
