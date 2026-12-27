//! Autocollants d'un serveur : ajout et suppression. L'envoi passe par `messages`.

use crate::{
    App,
    base::{Cible, un},
    comptes::Moi,
    echec::{Resultat, introuvable, refus},
    fichiers::{self, Usage},
    serveurs::{exiger, nom_valide},
};
use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State},
    http::StatusCode,
};
use protocole::{limites::AUTOCOLLANTS_PAR_SERVEUR, *};
use serde::Deserialize;
use sqlx::SqliteConnection;

async fn exiger_place(cx: &mut SqliteConnection, serveur: i64) -> Resultat<()> {
    let combien: i64 = sqlx::query_scalar("SELECT count(*) FROM autocollants WHERE serveur = ?")
        .bind(serveur)
        .fetch_one(cx)
        .await?;
    if combien >= i64::try_from(AUTOCOLLANTS_PAR_SERVEUR)? {
        return refus(
            CodeErreur::Invalide,
            format!(
                "Ce serveur a déjà ses {AUTOCOLLANTS_PAR_SERVEUR} autocollants. Supprimes-en un."
            ),
        );
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct DemandeAjout {
    nom: String,
}

pub async fn ajouter(
    State(etat): App,
    moi: Moi,
    Path(serveur): Path<i64>,
    Query(q): Query<DemandeAjout>,
    corps: Body,
) -> Resultat<Json<Autocollant>> {
    // Avant de recevoir quoi que ce soit.
    {
        let mut cx = etat.base.lire().await?;
        exiger(&mut cx, serveur, moi, Role::Membre).await?;
        exiger_place(&mut cx, serveur).await?;
    }
    let nom = nom_valide(&q.nom)?;
    let (recu, controle) =
        fichiers::recevoir(&etat, moi, corps.into_data_stream(), Usage::Autocollant).await?;

    let mut a = etat.base.ecrire().await?;
    // Le droit a pu se perdre et la place se prendre pendant l'envoi.
    exiger(&mut a, serveur, moi, Role::Membre).await?;
    exiger_place(&mut a, serveur).await?;
    let fichier = fichiers::ranger(&etat, &mut a, moi, recu, controle, nom.clone()).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO autocollants (serveur, nom, fichier, ajoute_par) VALUES (?, ?, ?, ?)
         RETURNING id",
    )
    .bind(serveur)
    .bind(nom)
    .bind(fichier.fichier.0)
    .bind(moi.id)
    .fetch_one(&mut *a)
    .await?;
    let autocollant = lire(&mut a, id).await?;
    let contenu = ContenuEvenement::AutocollantChange { autocollant: autocollant.clone() };
    a.publier(Cible::Serveur(serveur), &contenu).await?;
    a.valider().await?;
    Ok(Json(autocollant))
}

async fn lire(cx: &mut SqliteConnection, id: i64) -> Resultat<Autocollant> {
    match un(cx, "SELECT json FROM autocollants_json WHERE id = ?", &[id]).await? {
        Some(autocollant) => Ok(autocollant),
        None => introuvable(),
    }
}

/// Les messages qui le montrent ont leur propre copie du nom et gardent le fichier.
pub async fn supprimer(State(etat): App, moi: Moi, Path(id): Path<i64>) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    let autocollant = lire(&mut a, id).await?;
    let le_mien = autocollant.ajoute_par.0 == moi.id;
    let minimum = if le_mien { Role::Membre } else { Role::Administrateur };
    let serveur = autocollant.serveur;
    exiger(&mut a, serveur.0, moi, minimum).await?;
    sqlx::query("DELETE FROM autocollants WHERE id = ?").bind(id).execute(&mut *a).await?;
    let contenu = ContenuEvenement::AutocollantSupprime { serveur, autocollant: autocollant.id };
    a.publier(Cible::Serveur(serveur.0), &contenu).await?;
    a.valider().await?;
    Ok(StatusCode::NO_CONTENT)
}
