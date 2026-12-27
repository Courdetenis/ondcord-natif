//! Soundboard : ajout, suppression, et diffusion à ceux qui sont dans le salon vocal.

use crate::{
    App, Etat,
    base::{Cible, existe, texte, un},
    comptes::Moi,
    conversion::{Decoupe, FIN_MAX_MS},
    direct::diffuser,
    echec::{Echec, Resultat, echec, introuvable, refus},
    fichiers::{self, Usage},
    serveurs::{exiger, nom_valide},
};
use axum::{
    Json,
    extract::{Multipart, Path, State, multipart::MultipartRejection},
    http::StatusCode,
};
use protocole::{
    limites::{SON_DUREE_MAX_MS, SON_INTERVALLE_MS, SON_VOLUME_MAX, SONS_PAR_SERVEUR},
    *,
};
use sqlx::SqliteConnection;
use std::time::Duration;
use tokio::time::timeout;

const INFOS_DELAI: Duration = Duration::from_secs(5);
const INFOS_MAX: usize = 4096;
const ICONE_MAX: usize = 40;

async fn exiger_place(cx: &mut SqliteConnection, serveur: i64) -> Resultat<()> {
    let combien: i64 = sqlx::query_scalar("SELECT count(*) FROM sons WHERE serveur = ?")
        .bind(serveur)
        .fetch_one(cx)
        .await?;
    if combien >= i64::try_from(SONS_PAR_SERVEUR)? {
        return refus(
            CodeErreur::SoundboardPleine,
            format!("La soundboard a déjà ses {SONS_PAR_SERVEUR} sons. Supprimes-en un."),
        );
    }
    Ok(())
}

fn envoi_illisible<E>(_: E) -> Echec {
    echec(CodeErreur::Invalide, "L'envoi du son est incomplet. Réessaie.")
}

/// `infos` arrive avant `fichier` : une découpe refusée n'attend pas la fin de l'envoi.
async fn lire_infos(envoi: &mut Multipart) -> Resultat<AjoutSon> {
    let partie = envoi.next_field().await.map_err(envoi_illisible)?;
    let Some(mut partie) = partie.filter(|p| p.name() == Some("infos")) else {
        return Err(envoi_illisible(()));
    };
    let mut octets = Vec::new();
    while let Some(morceau) = partie.chunk().await.map_err(envoi_illisible)? {
        octets.extend_from_slice(&morceau);
        if octets.len() > INFOS_MAX {
            return Err(envoi_illisible(()));
        }
    }
    let mut infos: AjoutSon = serde_json::from_slice(&octets).map_err(envoi_illisible)?;
    infos.nom = nom_valide(&infos.nom)?;
    let lettres = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if !(1..=ICONE_MAX).contains(&infos.icone.len()) || !infos.icone.chars().all(lettres) {
        return refus(CodeErreur::Invalide, "Cette icône n'existe pas.");
    }
    if infos.fin_ms > FIN_MAX_MS {
        return refus(CodeErreur::Invalide, "Choisis un passage dans les 10 premières minutes.");
    }
    if infos.fin_ms <= infos.debut_ms || infos.fin_ms - infos.debut_ms > SON_DUREE_MAX_MS {
        return refus(CodeErreur::Invalide, "Un son dure 10 secondes au plus.");
    }
    if !(0.0..=SON_VOLUME_MAX).contains(&infos.volume) {
        return refus(CodeErreur::Invalide, "Le volume d'un son va de 0 à 150 %.");
    }
    Ok(infos)
}

pub async fn ajouter(
    State(etat): App,
    moi: Moi,
    Path(serveur): Path<i64>,
    envoi: Result<Multipart, MultipartRejection>,
) -> Resultat<Json<Son>> {
    // Avant de recevoir quoi que ce soit : lire un en-tête sans fin coûte cher au processeur.
    etat.limites_membres.compter(
        format!("ajout de son {}", moi.id),
        30,
        Duration::from_secs(60),
    )?;
    {
        let mut cx = etat.base.lire().await?;
        exiger(&mut cx, serveur, moi, Role::Membre).await?;
        exiger_place(&mut cx, serveur).await?;
    }
    let mut envoi = envoi.map_err(envoi_illisible)?;
    let infos = timeout(INFOS_DELAI, lire_infos(&mut envoi)).await.map_err(envoi_illisible)??;
    let partie = envoi.next_field().await.map_err(envoi_illisible)?;
    let Some(partie) = partie.filter(|p| p.name() == Some("fichier")) else {
        return Err(envoi_illisible(()));
    };
    let usage = Usage::Son(Decoupe {
        debut_ms: infos.debut_ms,
        fin_ms: infos.fin_ms,
        volume: infos.volume,
    });
    let (recu, controle) = fichiers::recevoir(&etat, moi, partie, usage).await?;

    let mut a = etat.base.ecrire().await?;
    // Le droit a pu se perdre et la place se prendre pendant la conversion.
    exiger(&mut a, serveur, moi, Role::Membre).await?;
    exiger_place(&mut a, serveur).await?;
    let fichier = fichiers::ranger(&etat, &mut a, moi, recu, controle, infos.nom.clone()).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO sons (serveur, nom, icone, couleur, position, duree_ms, fichier, ajoute_par)
         SELECT ?1, ?2, ?3, ?4, coalesce(max(position) + 1, 0), ?5, ?6, ?7
         FROM sons WHERE serveur = ?1 RETURNING id",
    )
    .bind(serveur)
    .bind(infos.nom)
    .bind(infos.icone)
    .bind(texte(&infos.couleur)?)
    .bind(fichier.duree_ms)
    .bind(fichier.fichier.0)
    .bind(moi.id)
    .fetch_one(&mut *a)
    .await?;
    let son = lire_son(&mut a, id).await?;
    a.publier(Cible::Serveur(serveur), &ContenuEvenement::SonChange { son: son.clone() }).await?;
    a.valider().await?;
    Ok(Json(son))
}

async fn lire_son(cx: &mut SqliteConnection, id: i64) -> Resultat<Son> {
    match un(cx, "SELECT json FROM sons_json WHERE id = ?", &[id]).await? {
        Some(son) => Ok(son),
        None => introuvable(),
    }
}

pub async fn supprimer(State(etat): App, moi: Moi, Path(id): Path<i64>) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    let son = lire_son(&mut a, id).await?;
    let minimum = if son.ajoute_par.0 == moi.id { Role::Membre } else { Role::Administrateur };
    exiger(&mut a, son.serveur.0, moi, minimum).await?;
    sqlx::query("DELETE FROM sons WHERE id = ?").bind(id).execute(&mut *a).await?;
    let contenu = ContenuEvenement::SonSupprime { serveur: son.serveur, son: son.id };
    a.publier(Cible::Serveur(son.serveur.0), &contenu).await?;
    a.valider().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Diffuse aux présents, auteur compris. Le serveur n'envoie que le numéro : chacun a le fichier.
pub async fn jouer(etat: &Etat, moi: Moi, son: IdSon) -> Resultat<()> {
    let mut cx = etat.base.lire().await?;
    let membre = "SELECT 1 FROM sons s JOIN membres m ON m.serveur = s.serveur
         WHERE s.id = ? AND m.utilisateur = ?";
    if !existe(&mut cx, membre, &[son.0, moi.id]).await? {
        return introuvable();
    }
    let salon: Option<i64> = sqlx::query_scalar(
        "SELECT v.salon FROM vocaux v JOIN salons s ON s.id = v.salon
         JOIN sons n ON n.serveur = s.serveur WHERE n.id = ? AND v.utilisateur = ?",
    )
    .bind(son.0)
    .bind(moi.id)
    .fetch_optional(&mut *cx)
    .await?;
    let Some(salon) = salon else {
        return refus(
            CodeErreur::Interdit,
            "Rejoins un salon vocal de ce serveur pour jouer un son.",
        );
    };
    // Qui vient d'être exclu n'entend plus rien, même si LiveKit ne l'a pas encore sorti.
    let presents: Vec<i64> = sqlx::query_scalar(
        "SELECT utilisateur FROM vocaux WHERE salon = ?1 AND utilisateur IN
         (SELECT utilisateur FROM acces WHERE salon = ?1)",
    )
    .bind(salon)
    .fetch_all(&mut *cx)
    .await?;
    let intervalle = Duration::from_millis(SON_INTERVALLE_MS);
    if etat.limites_membres.compter(format!("son {}", moi.id), 1, intervalle).is_err() {
        return refus(CodeErreur::TropRapide, "Un son par seconde au plus.");
    }
    let par = IdUtilisateur(moi.id);
    diffuser(etat, presents, Ephemere::SonJoue { salon: IdSalon(salon), son, par })
}
