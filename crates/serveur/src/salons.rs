//! Salons et catégories d'un serveur. Un salon privé n'existe pas pour qui ne le voit pas.

use crate::{
    App,
    base::{Action, Cible, existe, liste, un},
    comptes::Moi,
    echec::{Resultat, introuvable, refus},
    serveurs::{acces, exiger, nom_valide, publier_acces},
    vocal,
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use protocole::{
    limites::{CATEGORIES_PAR_SERVEUR, PERSONNES_EN_VOCAL},
    *,
};
use sqlx::SqliteConnection;
use std::collections::BTreeSet;

const SALONS_MAX: i64 = 100;
const VIDE: StatusCode = StatusCode::NO_CONTENT;

pub async fn lire_salon(cx: &mut SqliteConnection, id: i64) -> Resultat<Salon> {
    match un(cx, "SELECT json FROM salons_json WHERE id = ?", &[id]).await? {
        Some(salon) => Ok(salon),
        None => introuvable(),
    }
}

/// À ceux qui le voient.
pub async fn publier_salon(a: &mut Action, id: i64) -> Resultat<()> {
    let salon = lire_salon(a, id).await?;
    a.publier(Cible::Serveur(salon.serveur.0), &ContenuEvenement::SalonChange { salon }).await
}

/// À la fin de sa catégorie, sans rien annoncer. Le nom est déjà contrôlé.
pub async fn inserer_salon(a: &mut Action, serveur: i64, demande: &CreationSalon) -> Resultat<i64> {
    if let Some(categorie) = demande.categorie {
        let ici = "SELECT 1 FROM categories WHERE id = ? AND serveur = ?";
        if !existe(a, ici, &[categorie.0, serveur]).await? {
            return refus(CodeErreur::Invalide, "Cette catégorie n'existe plus.");
        }
    }
    exiger_places(demande.genre, demande.places)?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO salons (serveur, nom, genre, categorie, places, position)
         SELECT ?1, ?2, ?3, ?4, ?5, coalesce(max(position) + 1, 0) FROM salons WHERE serveur = ?1
         RETURNING id",
    )
    .bind(serveur)
    .bind(&demande.nom)
    .bind(serde_json::to_string(&demande.genre)?)
    .bind(demande.categorie.map(|c| c.0))
    .bind(demande.places)
    .fetch_one(&mut **a)
    .await?;
    reserver(a, serveur, id, demande.reserve_a.as_deref()).await?;
    Ok(id)
}

fn exiger_places(genre: GenreSalon, places: Option<u32>) -> Resultat<()> {
    let Some(places) = places else { return Ok(()) };
    if genre == GenreSalon::Texte {
        return refus(CodeErreur::Invalide, "Un salon texte n'a pas de places.");
    }
    if !(1..=u32::try_from(PERSONNES_EN_VOCAL)?).contains(&places) {
        return refus(
            CodeErreur::Invalide,
            format!("Un salon vocal a de 1 à {PERSONNES_EN_VOCAL} places."),
        );
    }
    Ok(())
}

/// Remplace la liste de ceux qui voient le salon. `None` : tout le serveur.
async fn reserver(
    a: &mut Action,
    serveur: i64,
    salon: i64,
    pour: Option<&[IdUtilisateur]>,
) -> Resultat<()> {
    sqlx::query("UPDATE salons SET prive = ? WHERE id = ?")
        .bind(pour.is_some())
        .bind(salon)
        .execute(&mut **a)
        .await?;
    sqlx::query("DELETE FROM salons_reserves WHERE salon = ?")
        .bind(salon)
        .execute(&mut **a)
        .await?;
    let pour: BTreeSet<i64> = pour.unwrap_or_default().iter().map(|i| i.0).collect();
    for id in pour {
        let ajout = sqlx::query(
            "INSERT INTO salons_reserves (salon, utilisateur)
             SELECT ?, utilisateur FROM membres WHERE serveur = ? AND utilisateur = ?",
        )
        .bind(salon)
        .bind(serveur)
        .bind(id)
        .execute(&mut **a)
        .await?;
        if ajout.rows_affected() == 0 {
            return refus(CodeErreur::Invalide, "Choisis des membres du serveur.");
        }
    }
    Ok(())
}

/// Le salon d'un serveur dont la personne est administratrice. « Interdit » trahirait un salon privé
/// à un membre qui ne le voit pas.
async fn exiger_salon(cx: &mut SqliteConnection, id: i64, moi: Moi) -> Resultat<Salon> {
    if !existe(cx, "SELECT 1 FROM acces WHERE salon = ? AND utilisateur = ?", &[id, moi.id]).await?
    {
        return introuvable();
    }
    let salon = lire_salon(cx, id).await?;
    exiger(cx, salon.serveur.0, moi, Role::Administrateur).await?;
    Ok(salon)
}

/// L'application s'ouvre sur un salon de discussion : chacun doit en voir un.
async fn garder_un_texte_ouvert(cx: &mut SqliteConnection, salon: &Salon) -> Resultat<()> {
    let autre = "SELECT 1 FROM salons WHERE serveur = ? AND id <> ? AND NOT prive
         AND json_extract(genre, '$.type') = 'texte'";
    if salon.genre == GenreSalon::Texte
        && salon.reserve_a.is_none()
        && !existe(cx, autre, &[salon.serveur.0, salon.id.0]).await?
    {
        return refus(
            CodeErreur::Interdit,
            "Garde au moins un salon de discussion ouvert à tout le serveur.",
        );
    }
    Ok(())
}

pub async fn creer_salon(
    State(etat): App,
    moi: Moi,
    Path(serveur): Path<i64>,
    Json(mut demande): Json<CreationSalon>,
) -> Resultat<Json<Salon>> {
    demande.nom = nom_valide(&demande.nom)?;
    let mut a = etat.base.ecrire().await?;
    exiger(&mut a, serveur, moi, Role::Administrateur).await?;
    let combien: i64 = sqlx::query_scalar("SELECT count(*) FROM salons WHERE serveur = ?")
        .bind(serveur)
        .fetch_one(&mut *a)
        .await?;
    if combien >= SALONS_MAX {
        return refus(CodeErreur::Invalide, format!("{SALONS_MAX} salons au plus par serveur."));
    }
    let id = inserer_salon(&mut a, serveur, &demande).await?;
    publier_salon(&mut a, id).await?;
    let salon = lire_salon(&mut a, id).await?;
    a.valider().await?;
    Ok(Json(salon))
}

pub async fn modifier_salon(
    State(etat): App,
    moi: Moi,
    Path(id): Path<i64>,
    Json(demande): Json<ModificationSalon>,
) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    let mut salon = exiger_salon(&mut a, id, moi).await?;
    if let Some(nom) = &demande.nom {
        salon.nom = nom_valide(nom)?;
    }
    match (&mut salon.genre, demande.decor) {
        (GenreSalon::Vocal { decor }, Some(nouveau)) => *decor = nouveau,
        (GenreSalon::Texte, Some(_)) => {
            return refus(CodeErreur::Invalide, "Un salon texte n'a pas de décor.");
        }
        (_, None) => {}
    }
    exiger_places(salon.genre, demande.places)?;
    sqlx::query("UPDATE salons SET nom = ?, genre = ?, places = coalesce(?, places) WHERE id = ?")
        .bind(&salon.nom)
        .bind(serde_json::to_string(&salon.genre)?)
        .bind(demande.places)
        .bind(id)
        .execute(&mut *a)
        .await?;
    let serveur = salon.serveur.0;
    if let Some(pour) = &demande.reserve_a {
        if pour.is_some() {
            garder_un_texte_ouvert(&mut a, &salon).await?;
        }
        let (vues, avant) = (a.vues().await?, acces(&mut a, serveur).await?);
        reserver(&mut a, serveur, id, pour.as_deref()).await?;
        a.publier_vues(&vues).await?;
        publier_acces(&mut a, serveur, &avant).await?;
    }
    publier_salon(&mut a, id).await?;
    a.valider().await?;
    if demande.reserve_a.is_some() {
        // Sort du vocal ceux qui ne voient plus le salon.
        vocal::reconcilier(&etat).await;
    }
    Ok(VIDE)
}

pub async fn supprimer_salon(
    State(etat): App,
    moi: Moi,
    Path(id): Path<i64>,
) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    let salon = exiger_salon(&mut a, id, moi).await?;
    garder_un_texte_ouvert(&mut a, &salon).await?;
    let serveur = salon.serveur.0;
    let cibles = if salon.reserve_a.is_some() {
        let lecteurs = crate::messages::lecteurs(&mut a, id).await?;
        lecteurs.into_iter().map(|l| Cible::Membre(serveur, l)).collect()
    } else {
        vec![Cible::Serveur(serveur)]
    };
    let vues = a.vues().await?;
    sqlx::query("DELETE FROM salons WHERE id = ?").bind(id).execute(&mut *a).await?;
    a.publier_vues(&vues).await?;
    let contenu = ContenuEvenement::SalonSupprime { serveur: salon.serveur, salon: salon.id };
    for cible in cibles {
        a.publier(cible, &contenu).await?;
    }
    a.valider().await?;
    vocal::reconcilier(&etat).await;
    Ok(VIDE)
}

// Catégories. Tout le serveur en voit le nom, même si leurs salons sont privés.

async fn lire_categorie(cx: &mut SqliteConnection, id: i64) -> Resultat<Categorie> {
    match un(cx, "SELECT json FROM categories_json WHERE id = ?", &[id]).await? {
        Some(categorie) => Ok(categorie),
        None => introuvable(),
    }
}

async fn publier_categorie(a: &mut Action, categorie: Categorie) -> Resultat<()> {
    let cible = Cible::Serveur(categorie.serveur.0);
    a.publier(cible, &ContenuEvenement::CategorieChange { categorie }).await
}

pub async fn creer_categorie(
    State(etat): App,
    moi: Moi,
    Path(serveur): Path<i64>,
    Json(demande): Json<NomCategorie>,
) -> Resultat<Json<Categorie>> {
    let nom = nom_valide(&demande.nom)?;
    let mut a = etat.base.ecrire().await?;
    exiger(&mut a, serveur, moi, Role::Administrateur).await?;
    let combien: i64 = sqlx::query_scalar("SELECT count(*) FROM categories WHERE serveur = ?")
        .bind(serveur)
        .fetch_one(&mut *a)
        .await?;
    if combien >= i64::try_from(CATEGORIES_PAR_SERVEUR)? {
        return refus(
            CodeErreur::Invalide,
            format!("{CATEGORIES_PAR_SERVEUR} catégories au plus par serveur."),
        );
    }
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO categories (serveur, nom, position)
         SELECT ?1, ?2, coalesce(max(position) + 1, 0) FROM categories WHERE serveur = ?1
         RETURNING id",
    )
    .bind(serveur)
    .bind(nom)
    .fetch_one(&mut *a)
    .await?;
    let categorie = lire_categorie(&mut a, id).await?;
    publier_categorie(&mut a, categorie.clone()).await?;
    a.valider().await?;
    Ok(Json(categorie))
}

pub async fn renommer_categorie(
    State(etat): App,
    moi: Moi,
    Path(id): Path<i64>,
    Json(demande): Json<NomCategorie>,
) -> Resultat<StatusCode> {
    let nom = nom_valide(&demande.nom)?;
    let mut a = etat.base.ecrire().await?;
    let mut categorie = lire_categorie(&mut a, id).await?;
    exiger(&mut a, categorie.serveur.0, moi, Role::Administrateur).await?;
    sqlx::query("UPDATE categories SET nom = ? WHERE id = ?")
        .bind(&nom)
        .bind(id)
        .execute(&mut *a)
        .await?;
    categorie.nom = nom;
    publier_categorie(&mut a, categorie).await?;
    a.valider().await?;
    Ok(VIDE)
}

pub async fn supprimer_categorie(
    State(etat): App,
    moi: Moi,
    Path(id): Path<i64>,
) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    let Categorie { id: categorie, serveur, .. } = lire_categorie(&mut a, id).await?;
    exiger(&mut a, serveur.0, moi, Role::Administrateur).await?;
    sqlx::query("DELETE FROM categories WHERE id = ?").bind(id).execute(&mut *a).await?;
    let contenu = ContenuEvenement::CategorieSupprimee { serveur, categorie };
    a.publier(Cible::Serveur(serveur.0), &contenu).await?;
    a.valider().await?;
    Ok(VIDE)
}

/// La place d'un salon se compte sur tout le serveur : son ordre dans sa catégorie en découle.
pub async fn ordonner_salons(
    State(etat): App,
    moi: Moi,
    Path(serveur): Path<i64>,
    Json(demande): Json<OrdreSalons>,
) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    exiger(&mut a, serveur, moi, Role::Administrateur).await?;
    let sql = "SELECT json FROM salons_json WHERE serveur = ?";
    let salons: Vec<Salon> = liste(&mut a, sql, &[serveur]).await?;
    let sql = "SELECT json FROM categories_json WHERE serveur = ?";
    let categories: Vec<Categorie> = liste(&mut a, sql, &[serveur]).await?;
    let groupes = &demande.groupes;
    let ordre: Vec<(IdSalon, Option<IdCategorie>)> =
        groupes.iter().flat_map(|g| g.salons.iter().map(|s| (*s, g.categorie))).collect();
    let rangs: Vec<IdCategorie> = groupes.iter().filter_map(|g| g.categorie).collect();
    let sans = groupes.iter().skip(1).any(|g| g.categorie.is_none());
    let mut a_changer = (Vec::new(), Vec::new());
    for salon in &salons {
        if let Some(place) = ordre.iter().position(|(s, _)| *s == salon.id) {
            a_changer.0.push((salon, u32::try_from(place)?, ordre[place].1));
        }
    }
    for categorie in &categories {
        if let Some(place) = rangs.iter().position(|c| *c == categorie.id) {
            a_changer.1.push((categorie, u32::try_from(place)?));
        }
    }
    // Autant de part et d'autre, et tous retrouvés : ni oubli, ni doublon, ni salon d'ailleurs.
    if sans
        || (ordre.len(), rangs.len()) != (salons.len(), categories.len())
        || (a_changer.0.len(), a_changer.1.len()) != (salons.len(), categories.len())
    {
        return refus(CodeErreur::Invalide, "La liste des salons a changé. Réessaie.");
    }
    for (categorie, place) in a_changer.1 {
        if categorie.position != place {
            sqlx::query("UPDATE categories SET position = ? WHERE id = ?")
                .bind(place)
                .bind(categorie.id.0)
                .execute(&mut *a)
                .await?;
            publier_categorie(&mut a, Categorie { position: place, ..categorie.clone() }).await?;
        }
    }
    for (salon, place, categorie) in a_changer.0 {
        if (salon.position, salon.categorie) != (place, categorie) {
            sqlx::query("UPDATE salons SET position = ?, categorie = ? WHERE id = ?")
                .bind(place)
                .bind(categorie.map(|c| c.0))
                .bind(salon.id.0)
                .execute(&mut *a)
                .await?;
            publier_salon(&mut a, salon.id.0).await?;
        }
    }
    a.valider().await?;
    Ok(VIDE)
}
