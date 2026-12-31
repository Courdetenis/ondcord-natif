//! Toute réponse en échec contient une `Erreur` du protocole.

use axum::{
    Json,
    extract::Request,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use protocole::{CodeErreur, Erreur, VERSION};
use std::time::Duration;

pub type Resultat<T> = Result<T, Echec>;

#[derive(Debug)]
pub struct Echec(pub Erreur);

pub fn echec(code: CodeErreur, message: impl Into<String>) -> Echec {
    Echec(Erreur { code, message: message.into() })
}

pub fn refus<T>(code: CodeErreur, message: impl Into<String>) -> Resultat<T> {
    Err(echec(code, message))
}

/// Même réponse pour ce qui n'existe pas et pour ce que la personne n'a pas le droit de connaître.
pub fn introuvable<T>() -> Resultat<T> {
    refus(CodeErreur::Introuvable, "C'est introuvable, ou tu n'y as pas accès.")
}

/// Envoyé par l'application à chaque demande. L'Alpha 0.5 ne l'envoie pas.
const ENTETE_VERSION: &str = "ondcord-protocole";

/// L'Alpha 0.5 montre ce texte sur ses pages de connexion et d'inscription. Session ouverte, elle ne
/// regarde que le code, et affiche son propre bandeau.
pub fn version_refusee(version: Option<u64>) -> Echec {
    let message = if version.is_some_and(|v| v > u64::from(VERSION)) {
        "Ce serveur est plus ancien que ton application. Demande à la personne qui l'héberge de le \
         mettre à jour."
    } else {
        "Cette version d'OndCord est trop ancienne pour ce serveur. Télécharge la nouvelle : \
         https://github.com/Courdetenis/ondcord-natif/releases"
    };
    echec(CodeErreur::VersionIncompatible, message)
}

/// Avant tout le reste : une autre version ne saurait pas lire la réponse.
pub fn exiger_version(entetes: &HeaderMap) -> Resultat<()> {
    let version = entetes.get(ENTETE_VERSION).and_then(|v| v.to_str().ok()?.parse().ok());
    if version == Some(u64::from(VERSION)) { Ok(()) } else { Err(version_refusee(version)) }
}

pub async fn meme_version(requete: Request, suite: Next) -> Resultat<Response> {
    exiger_version(requete.headers())?;
    Ok(suite.run(requete).await)
}

/// Une panne, pas un refus : la cause va dans le journal, jamais dans la réponse.
impl<E: Into<anyhow::Error>> From<E> for Echec {
    fn from(cause: E) -> Self {
        let cause = cause.into();
        match cause.downcast_ref() {
            // Le détail citerait le contenu de la base, donc des messages.
            Some(sqlx::Error::ColumnDecode { index, .. }) => {
                tracing::error!("colonne {index} illisible");
            }
            _ => tracing::error!("{cause:#}"),
        }
        echec(CodeErreur::Interne, "Le serveur a rencontré un problème. Réessaie dans un instant.")
    }
}

impl IntoResponse for Echec {
    fn into_response(self) -> Response {
        let statut = StatusCode::from_u16(self.0.code.statut_http())
            .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        (statut, Json(self.0)).into_response()
    }
}

/// Une demande va jusqu'au bout même si le client raccroche : sinon, une écriture validée pourrait
/// ne réveiller personne. Une panique devient une erreur interne.
pub async fn encadrer(requete: Request, suite: Next) -> Response {
    let envoi = ["/fichiers", "/photo", "/sons", "/autocollants"]
        .iter()
        .any(|fin| requete.uri().path().ends_with(fin));
    let delai = Duration::from_secs(if envoi { 600 } else { 30 });
    let tache = tokio::spawn(async move { tokio::time::timeout(delai, suite.run(requete)).await });
    let mut reponse = match tache.await {
        Ok(Ok(reponse)) => reponse,
        Ok(Err(_)) => echec(CodeErreur::Invalide, "La demande a pris trop de temps. Réessaie.")
            .into_response(),
        Err(_) => echec(CodeErreur::Interne, "Le serveur a rencontré un problème.").into_response(),
    };
    let json = reponse
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|t| t.as_bytes().starts_with(b"application/json"));
    // Les refus d'Axum (chemin, méthode, corps) sont en texte et en anglais.
    if reponse.status().as_u16() >= 400 && !json {
        reponse = match reponse.status().as_u16() {
            404 | 405 => echec(CodeErreur::Introuvable, "Cette adresse n'existe pas."),
            413 => echec(CodeErreur::TropGros, "C'est trop gros pour le serveur."),
            500.. => echec(CodeErreur::Interne, "Le serveur a rencontré un problème."),
            _ => echec(CodeErreur::Invalide, "La demande est mal formée."),
        }
        .into_response();
    }
    reponse
        .headers_mut()
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    reponse
}
