//! Réglages de notification, suivis d'un ordinateur à l'autre. Seule la personne les reçoit ; c'est
//! son application qui les applique.

use crate::{
    App,
    base::{Cible, existe, texte},
    comptes::Moi,
    echec::{Resultat, introuvable},
};
use axum::{Json, extract::State, http::StatusCode};
use protocole::{Cible as Ou, ContenuEvenement, ReglageNotification};

pub async fn regler(
    State(etat): App,
    moi: Moi,
    Json(reglage): Json<ReglageNotification>,
) -> Resultat<StatusCode> {
    let (serveur, salon, visible) = match reglage.cible {
        Ou::Serveur(s) => {
            (Some(s.0), None, "SELECT 1 FROM membres WHERE serveur = ? AND utilisateur = ?")
        }
        Ou::Salon(s) => {
            (None, Some(s.0), "SELECT 1 FROM acces WHERE salon = ? AND utilisateur = ?")
        }
    };
    let mut a = etat.base.ecrire().await?;
    let cible = serveur.or(salon).unwrap_or_default();
    if !existe(&mut a, visible, &[cible, moi.id]).await? {
        return introuvable();
    }
    sqlx::query("DELETE FROM reglages WHERE utilisateur = ?1 AND (serveur = ?2 OR salon = ?3)")
        .bind(moi.id)
        .bind(serveur)
        .bind(salon)
        .execute(&mut *a)
        .await?;
    // Tout vide : le réglage de départ, sans ligne.
    if reglage.niveau.is_some() || reglage.silence_jusqu_a.is_some() || reglage.ignorer_tous {
        sqlx::query(
            "INSERT INTO reglages (utilisateur, serveur, salon, niveau, silence_jusqu_a,
                ignorer_tous) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(moi.id)
        .bind(serveur)
        .bind(salon)
        .bind(reglage.niveau.as_ref().map(texte).transpose()?)
        .bind(reglage.silence_jusqu_a)
        .bind(reglage.ignorer_tous)
        .execute(&mut *a)
        .await?;
    }
    a.publier(Cible::Personne(moi.id), &ContenuEvenement::ReglageChange { reglage }).await?;
    a.valider().await?;
    Ok(StatusCode::NO_CONTENT)
}
