//! Amis, blocages, conversations privées et profils.

use crate::{
    App,
    base::{Action, Cible, existe, liste, maintenant, texte, un},
    comptes::{Moi, vu_par},
    echec::{Resultat, introuvable, refus},
    vocal,
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use protocole::{
    limites::{NOTE_MAX, cle_pseudo},
    *,
};
use sqlx::SqliteConnection;
use std::time::Duration;

const VIDE: StatusCode = StatusCode::NO_CONTENT;

async fn relation(cx: &mut SqliteConnection, de: i64, vers: i64) -> Resultat<Option<Relation>> {
    let sql = "SELECT json FROM relations_json WHERE utilisateur = ? AND autre = ?";
    Ok(un(cx, sql, &[de, vers]).await?)
}

async fn poser(a: &mut Action, de: i64, vers: i64, etat: EtatRelation) -> Resultat<()> {
    sqlx::query(
        "INSERT OR REPLACE INTO relations (utilisateur, autre, etat, depuis) VALUES (?, ?, ?, ?)",
    )
    .bind(de)
    .bind(vers)
    .bind(texte(&etat)?)
    .bind(maintenant())
    .execute(&mut **a)
    .await?;
    Ok(())
}

/// Efface la relation de `de` vers `vers` si elle est dans un de ces états.
async fn oter(a: &mut Action, de: i64, vers: i64, etats: &[EtatRelation]) -> Resultat<bool> {
    if !relation(a, de, vers).await?.is_some_and(|r| etats.contains(&r.etat)) {
        return Ok(false);
    }
    sqlx::query("DELETE FROM relations WHERE utilisateur = ? AND autre = ?")
        .bind(de)
        .bind(vers)
        .execute(&mut **a)
        .await?;
    let contenu = ContenuEvenement::RelationSupprimee { avec: IdUtilisateur(vers) };
    a.publier(Cible::Personne(de), &contenu).await?;
    Ok(true)
}

/// Annonce les profils devenus visibles, puis la relation elle-même.
async fn annoncer(
    a: &mut Action,
    avant: &crate::base::Vues,
    paires: &[(i64, i64)],
) -> Resultat<()> {
    a.publier_vues(avant).await?;
    for (de, vers) in paires {
        if let Some(relation) = relation(a, *de, *vers).await? {
            a.publier(Cible::Personne(*de), &ContenuEvenement::RelationChangee { relation })
                .await?;
        }
    }
    Ok(())
}

const SANS_BLOCAGE: [EtatRelation; 3] =
    [EtatRelation::Ami, EtatRelation::DemandeEnvoyee, EtatRelation::DemandeRecue];

pub async fn demander(
    State(etat): App,
    moi: Moi,
    Json(demande): Json<DemandeAmi>,
) -> Resultat<Json<Relation>> {
    etat.limites_membres.compter(format!("ami {}", moi.id), 30, Duration::from_secs(300))?;
    let mut a = etat.base.ecrire().await?;
    let trouve: Option<i64> = sqlx::query_scalar("SELECT id FROM utilisateurs WHERE cle = ?")
        .bind(cle_pseudo(demande.pseudo.trim()))
        .fetch_optional(&mut *a)
        .await?;
    let Some(id) = trouve else {
        return refus(CodeErreur::Introuvable, "Personne ne porte ce pseudo.");
    };
    if id == moi.id {
        return refus(CodeErreur::Invalide, "C'est ton propre pseudo.");
    }
    let avant = a.vues().await?;
    match relation(&mut a, moi.id, id).await?.map(|r| r.etat) {
        Some(EtatRelation::Bloque) => {
            return refus(CodeErreur::Invalide, "Débloque d'abord cette personne.");
        }
        Some(EtatRelation::Ami | EtatRelation::DemandeEnvoyee) => {}
        Some(EtatRelation::DemandeRecue) => {
            devenir_amis(&mut a, moi.id, id, &avant).await?;
        }
        None => {
            poser(&mut a, moi.id, id, EtatRelation::DemandeEnvoyee).await?;
            let mut paires = vec![(moi.id, id)];
            // Bloqué par l'autre : la demande semble partie, mais n'arrive jamais.
            if relation(&mut a, id, moi.id).await?.is_none() {
                poser(&mut a, id, moi.id, EtatRelation::DemandeRecue).await?;
                paires.push((id, moi.id));
            }
            annoncer(&mut a, &avant, &paires).await?;
        }
    }
    let Some(relation) = relation(&mut a, moi.id, id).await? else { return introuvable() };
    a.valider().await?;
    Ok(Json(relation))
}

async fn devenir_amis(
    a: &mut Action,
    moi: i64,
    id: i64,
    avant: &crate::base::Vues,
) -> Resultat<()> {
    poser(a, moi, id, EtatRelation::Ami).await?;
    poser(a, id, moi, EtatRelation::Ami).await?;
    annoncer(a, avant, &[(moi, id), (id, moi)]).await
}

pub async fn accepter(State(etat): App, moi: Moi, Path(id): Path<i64>) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    match relation(&mut a, moi.id, id).await?.map(|r| r.etat) {
        Some(EtatRelation::DemandeRecue) => {}
        Some(EtatRelation::Ami) => return Ok(VIDE),
        _ => return refus(CodeErreur::Introuvable, "Cette demande n'existe plus."),
    }
    let avant = a.vues().await?;
    devenir_amis(&mut a, moi.id, id, &avant).await?;
    a.valider().await?;
    Ok(VIDE)
}

/// Refuser, annuler sa demande ou retirer un ami.
pub async fn retirer(State(etat): App, moi: Moi, Path(id): Path<i64>) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    let avant = a.vues().await?;
    if !oter(&mut a, moi.id, id, &SANS_BLOCAGE).await? {
        return introuvable();
    }
    oter(&mut a, id, moi.id, &SANS_BLOCAGE).await?;
    a.publier_vues(&avant).await?;
    a.valider().await?;
    // Leur appel s'arrête s'ils n'ont plus de serveur en commun.
    vocal::reconcilier(&etat).await;
    Ok(VIDE)
}

pub async fn bloquer(State(etat): App, moi: Moi, Path(id): Path<i64>) -> Resultat<StatusCode> {
    if id == moi.id {
        return refus(CodeErreur::Invalide, "Tu ne peux pas te bloquer toi-même.");
    }
    let mut a = etat.base.ecrire().await?;
    let avant = a.vues().await?;
    if !avant.contains_key(&(moi.id, id)) {
        return introuvable();
    }
    if relation(&mut a, moi.id, id).await?.is_some_and(|r| r.etat == EtatRelation::Bloque) {
        return Ok(VIDE);
    }
    poser(&mut a, moi.id, id, EtatRelation::Bloque).await?;
    // L'autre voit une amitié retirée, rien de plus.
    oter(&mut a, id, moi.id, &SANS_BLOCAGE).await?;
    annoncer(&mut a, &avant, &[(moi.id, id)]).await?;
    a.valider().await?;
    vocal::reconcilier(&etat).await;
    Ok(VIDE)
}

pub async fn debloquer(State(etat): App, moi: Moi, Path(id): Path<i64>) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    let avant = a.vues().await?;
    if oter(&mut a, moi.id, id, &[EtatRelation::Bloque]).await? {
        // Une demande faite pendant le blocage n'est jamais arrivée : l'autre pourra la refaire.
        oter(&mut a, id, moi.id, &[EtatRelation::DemandeEnvoyee]).await?;
        a.publier_vues(&avant).await?;
        a.valider().await?;
    }
    Ok(VIDE)
}

pub async fn conversation(
    State(etat): App,
    moi: Moi,
    Path(id): Path<i64>,
) -> Resultat<Json<ConversationPrivee>> {
    let mut a = etat.base.ecrire().await?;
    let sql = "SELECT json FROM conversations_json
         WHERE moi = ? AND json_extract(json, '$.avec') = ?";
    if let Some(conversation) = un(&mut a, sql, &[moi.id, id]).await? {
        return Ok(Json(conversation));
    }
    if id == moi.id {
        return refus(CodeErreur::Invalide, "Choisis quelqu'un d'autre que toi.");
    }
    if vu_par(&mut a, moi.id, id).await?.is_none() {
        return introuvable();
    }
    let proches = "SELECT 1 FROM proches WHERE moi = ? AND autre = ?";
    let bloque = "SELECT 1 FROM relations WHERE etat = 'bloque'
         AND ((utilisateur = ?1 AND autre = ?2) OR (utilisateur = ?2 AND autre = ?1))";
    if !existe(&mut a, proches, &[moi.id, id]).await?
        || existe(&mut a, bloque, &[moi.id, id]).await?
    {
        return refus(CodeErreur::Interdit, "Tu ne peux pas écrire à cette personne.");
    }
    let genre = serde_json::to_string(&GenreSalon::Texte)?;
    let salon: i64 = sqlx::query_scalar(
        "INSERT INTO salons (nom, genre, position) VALUES ('', ?, 0) RETURNING id",
    )
    .bind(genre)
    .fetch_one(&mut *a)
    .await?;
    let avant = a.vues().await?;
    sqlx::query("INSERT INTO conversations (salon, a, b) VALUES (?, ?, ?)")
        .bind(salon)
        .bind(moi.id.min(id))
        .bind(moi.id.max(id))
        .execute(&mut *a)
        .await?;
    a.publier_vues(&avant).await?;
    let salon = IdSalon(salon);
    for (pour, avec) in [(id, moi.id), (moi.id, id)] {
        let conversation = ConversationPrivee { salon, avec: IdUtilisateur(avec) };
        let contenu = ContenuEvenement::ConversationOuverte { conversation };
        a.publier(Cible::Personne(pour), &contenu).await?;
    }
    a.valider().await?;
    Ok(Json(ConversationPrivee { salon, avec: IdUtilisateur(id) }))
}

pub async fn profil(State(etat): App, moi: Moi, Path(id): Path<i64>) -> Resultat<Json<Profil>> {
    let mut cx = etat.base.lire().await?;
    let Some(utilisateur) = vu_par(&mut cx, moi.id, id).await? else { return introuvable() };
    let communs =
        "SELECT CAST(x.serveur AS TEXT) FROM membres x JOIN membres y ON y.serveur = x.serveur
         WHERE x.utilisateur = ? AND y.utilisateur = ? ORDER BY x.serveur";
    let relation = relation(&mut cx, moi.id, id).await?;
    let note: Option<String> =
        sqlx::query_scalar("SELECT note FROM notes WHERE utilisateur = ? AND autre = ?")
            .bind(moi.id)
            .bind(id)
            .fetch_optional(&mut *cx)
            .await?;
    Ok(Json(Profil {
        utilisateur,
        serveurs_en_commun: liste(&mut cx, communs, &[moi.id, id]).await?,
        amis_depuis: relation.filter(|r| r.etat == EtatRelation::Ami).map(|r| r.depuis),
        note: note.unwrap_or_default(),
    }))
}

/// Pour soi seul : personne d'autre n'en apprend rien, pas même qu'elle existe.
pub async fn noter(
    State(etat): App,
    moi: Moi,
    Path(id): Path<i64>,
    Json(demande): Json<ModificationNote>,
) -> Resultat<StatusCode> {
    let note = demande.note.trim();
    if note.chars().count() > NOTE_MAX {
        return refus(CodeErreur::Invalide, format!("Une note a {NOTE_MAX} caractères au plus."));
    }
    let mut a = etat.base.ecrire().await?;
    if vu_par(&mut a, moi.id, id).await?.is_none() {
        return introuvable();
    }
    let sql = if note.is_empty() {
        "DELETE FROM notes WHERE utilisateur = ? AND autre = ?"
    } else {
        "INSERT OR REPLACE INTO notes (utilisateur, autre, note) VALUES (?, ?, ?)"
    };
    let mut requete = sqlx::query(sql).bind(moi.id).bind(id);
    if !note.is_empty() {
        requete = requete.bind(note);
    }
    requete.execute(&mut *a).await?;
    a.valider().await?;
    Ok(VIDE)
}
