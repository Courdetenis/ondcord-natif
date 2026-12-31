use crate::Echec;
use protocole::{
    CodeErreur, Erreur, Secret, VERSION, limites::PIECE_JOINTE_MAX_OCTETS, routes::PREFIXE,
};
use reqwest::{
    Client, Method, Response, StatusCode, Upgraded, Url,
    header::{self, HeaderMap, HeaderName},
    multipart, redirect,
};
use serde::{
    Serialize,
    de::{DeserializeOwned, IgnoredAny},
};
use std::{error::Error, fmt::Display, sync::OnceLock, time::Duration};
use tokio_tungstenite::{
    WebSocketStream,
    tungstenite::{
        handshake::{client::generate_key, derive_accept_key},
        protocol::{Role, WebSocketConfig},
    },
};

const JSON_MAX: u64 = 16 * 1024 * 1024;
const MESSAGE_WS_MAX: usize = 4 * 1024 * 1024;
const DELAI_CONNEXION: Duration = Duration::from_secs(10);
/// 25 Mo sur une ligne montante d'un demi-mégabit par seconde.
const DELAI_FICHIER: Duration = Duration::from_secs(420);

pub fn hors_ligne(message: impl Into<String>) -> Echec {
    Echec { code: None, message: message.into() }
}

pub fn refus(code: CodeErreur, message: &str) -> Echec {
    Echec { code: Some(code), message: message.into() }
}

fn illisible() -> Echec {
    hors_ligne("Réponse illisible. Vérifie que cette adresse est celle d'un serveur OndCord.")
}

/// Ne garde que l'origine : le chemin d'un lien collé en entier ne gêne pas.
pub fn adresse(saisie: &str) -> Result<Url, Echec> {
    let invalide =
        || refus(CodeErreur::Invalide, "Cette adresse n'est pas valide. Exemple : ondcord.fr");
    let saisie = saisie.trim();
    let est_locale = |url: &Url| matches!(url.host_str(), Some("localhost" | "127.0.0.1"));
    let mut url = if saisie.contains("://") {
        Url::parse(saisie).map_err(|_| invalide())?
    } else {
        let url = Url::parse(&format!("https://{saisie}")).map_err(|_| invalide())?;
        if est_locale(&url) {
            Url::parse(&format!("http://{saisie}")).map_err(|_| invalide())?
        } else {
            url
        }
    };
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(invalide());
    }
    if url.scheme() == "http" && !est_locale(&url) {
        return Err(refus(
            CodeErreur::Invalide,
            "Cette adresse n'est pas protégée. Elle doit commencer par https://",
        ));
    }
    url.set_path("/");
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

#[derive(Clone)]
enum Corps {
    Vide,
    Json(Vec<u8>),
    Octets(Vec<u8>),
    Son { infos: String, fichier: Vec<u8> },
}

/// Une requête de la table des routes.
#[derive(Clone)]
pub struct Appel {
    methode: Method,
    chemin: Vec<String>,
    parametres: Vec<(&'static str, String)>,
    corps: Corps,
    delai: Option<Duration>,
    reponse_max: u64,
}

impl Appel {
    pub fn new(methode: Method, chemin: &[&dyn Display]) -> Self {
        Self {
            methode,
            chemin: chemin.iter().map(ToString::to_string).collect(),
            parametres: Vec::new(),
            corps: Corps::Vide,
            delai: None,
            reponse_max: JSON_MAX,
        }
    }

    pub fn parametre(mut self, nom: &'static str, valeur: Option<impl Display>) -> Self {
        self.parametres.extend(valeur.map(|v| (nom, v.to_string())));
        self
    }

    pub fn json(mut self, corps: &impl Serialize) -> Self {
        // Les types du protocole s'écrivent toujours en JSON.
        self.corps = Corps::Json(serde_json::to_vec(corps).unwrap_or_default());
        self
    }

    pub fn octets(mut self, octets: Vec<u8>) -> Self {
        self.corps = Corps::Octets(octets);
        self.delai(DELAI_FICHIER)
    }

    pub fn son(mut self, infos: &impl Serialize, fichier: Vec<u8>) -> Self {
        self.corps =
            Corps::Son { infos: serde_json::to_string(infos).unwrap_or_default(), fichier };
        self.delai(DELAI_FICHIER)
    }

    pub fn telecharge(mut self) -> Self {
        self.reponse_max = PIECE_JOINTE_MAX_OCTETS;
        self.delai(DELAI_FICHIER)
    }

    pub fn delai(mut self, delai: Duration) -> Self {
        self.delai = Some(delai);
        self
    }
}

pub struct Http {
    client: OnceLock<Client>,
    delai: Duration,
}

impl Http {
    pub fn new(delai: Duration) -> Self {
        Self { client: OnceLock::new(), delai }
    }

    /// Construit au premier appel, sur le fil réseau : lire les certificats du système prend du temps.
    fn client(&self) -> Result<&Client, Echec> {
        if let Some(client) = self.client.get() {
            return Ok(client);
        }
        let client = Client::builder()
            .user_agent(concat!("OndCord/", env!("CARGO_PKG_VERSION")))
            // Le serveur refuse une autre version avant de lire la demande.
            .default_headers(HeaderMap::from_iter([(
                HeaderName::from_static(protocole::ENTETE_VERSION),
                VERSION.into(),
            )]))
            // Une redirection emporterait le jeton ailleurs ; l'API n'en fait aucune.
            .redirect(redirect::Policy::none())
            .no_proxy()
            // Le WebSocket passe par le même client et demande HTTP/1.1.
            .http1_only()
            .connect_timeout(DELAI_CONNEXION)
            .build()
            .map_err(|e| {
                tracing::error!("client HTTP : {e}");
                hors_ligne("Les connexions sécurisées ne fonctionnent pas sur cet ordinateur.")
            })?;
        Ok(self.client.get_or_init(|| client))
    }

    pub async fn envoyer(
        &self,
        base: &Url,
        jeton: Option<&Secret>,
        appel: Appel,
    ) -> Result<Vec<u8>, Echec> {
        let url = route(base, &appel.chemin);
        let mut requete =
            self.client()?.request(appel.methode, url).timeout(appel.delai.unwrap_or(self.delai));
        if !appel.parametres.is_empty() {
            requete = requete.query(&appel.parametres);
        }
        if let Some(jeton) = jeton {
            requete = requete.bearer_auth(&jeton.0);
        }
        requete = match appel.corps {
            Corps::Vide => requete,
            Corps::Json(json) => {
                requete.header(header::CONTENT_TYPE, "application/json").body(json)
            }
            Corps::Octets(octets) => {
                requete.header(header::CONTENT_TYPE, "application/octet-stream").body(octets)
            }
            Corps::Son { infos, fichier } => requete.multipart(
                multipart::Form::new()
                    .text("infos", infos)
                    .part("fichier", multipart::Part::bytes(fichier).file_name("son")),
            ),
        };
        let reponse = requete.send().await.map_err(panne)?;
        if !reponse.status().is_success() {
            return Err(refuse(reponse).await);
        }
        lire(reponse, appel.reponse_max).await
    }

    pub async fn appeler<T: DeserializeOwned>(
        &self,
        base: &Url,
        jeton: Option<&Secret>,
        appel: Appel,
    ) -> Result<T, Echec> {
        let octets = self.envoyer(base, jeton, appel).await?;
        // `()` se lit depuis « null ».
        let json = if octets.is_empty() { b"null" } else { octets.as_slice() };
        serde_json::from_slice(json).map_err(|_| match serde_json::from_slice::<IgnoredAny>(json) {
            // Du JSON, mais pas le nôtre : un serveur d'avant n'annonce pas sa version.
            Ok(_) => refus(
                CodeErreur::VersionIncompatible,
                "Ce serveur est plus ancien que ton application. Demande à la personne qui l'héberge de \
                 le mettre à jour.",
            ),
            Err(_) => illisible(),
        })
    }

    pub async fn websocket(
        &self,
        base: &Url,
        jeton: &Secret,
    ) -> Result<WebSocketStream<Upgraded>, Echec> {
        let cle = generate_key();
        let requete = self
            .client()?
            .get(route(base, &["ws".into()]))
            .bearer_auth(&jeton.0)
            .header(header::CONNECTION, "Upgrade")
            .header(header::UPGRADE, "websocket")
            .header(header::SEC_WEBSOCKET_VERSION, "13")
            .header(header::SEC_WEBSOCKET_KEY, &cle);
        let reponse = tokio::time::timeout(self.delai, requete.send())
            .await
            .map_err(|_| trop_lent())?
            .map_err(panne)?;
        if reponse.status() != StatusCode::SWITCHING_PROTOCOLS {
            return Err(refuse(reponse).await);
        }
        let accord = reponse.headers().get(header::SEC_WEBSOCKET_ACCEPT);
        if accord.is_none_or(|a| a != derive_accept_key(cle.as_bytes()).as_str()) {
            return Err(illisible());
        }
        let flux = reponse.upgrade().await.map_err(panne)?;
        let limites = WebSocketConfig::default()
            .max_message_size(Some(MESSAGE_WS_MAX))
            .max_frame_size(Some(MESSAGE_WS_MAX));
        Ok(WebSocketStream::from_raw_socket(flux, Role::Client, Some(limites)).await)
    }
}

fn route(base: &Url, chemin: &[String]) -> Url {
    let mut url = base.clone();
    url.set_path(PREFIXE);
    if let Ok(mut segments) = url.path_segments_mut() {
        segments.extend(chemin);
    }
    url
}

async fn lire(mut reponse: Response, max: u64) -> Result<Vec<u8>, Echec> {
    let trop_gros = || hors_ligne("La réponse du serveur est trop grosse. Réessaie plus tard.");
    if reponse.content_length().is_some_and(|taille| taille > max) {
        return Err(trop_gros());
    }
    let mut octets = Vec::new();
    while let Some(morceau) = reponse.chunk().await.map_err(panne)? {
        if (octets.len() + morceau.len()) as u64 > max {
            return Err(trop_gros());
        }
        octets.extend_from_slice(&morceau);
    }
    Ok(octets)
}

async fn refuse(reponse: Response) -> Echec {
    let statut = reponse.status();
    let corps = tokio::time::timeout(DELAI_CONNEXION, lire(reponse, 64 * 1024)).await;
    if let Ok(Ok(corps)) = corps
        && let Ok(Erreur { code, message }) = serde_json::from_slice(&corps)
    {
        return Echec { code: Some(code), message };
    }
    match statut.as_u16() {
        300..400 => hors_ligne("Cette adresse renvoie vers une autre. Vérifie-la."),
        // 520 à 530 : le tunnel Cloudflare répond, pas le serveur derrière lui.
        502..=504 | 520..=530 => eteint(),
        _ => illisible(),
    }
}

fn eteint() -> Echec {
    hors_ligne("Le serveur est éteint ou injoignable. Réessaie dans un moment.")
}

fn trop_lent() -> Echec {
    hors_ligne("Le serveur met trop de temps à répondre. Réessaie dans un moment.")
}

fn panne(erreur: reqwest::Error) -> Echec {
    // L'adresse complète peut contenir une recherche ou un code d'invitation.
    let erreur = erreur.without_url();
    let mut causes = String::new();
    let mut cause: Option<&dyn Error> = Some(&erreur);
    while let Some(e) = cause {
        causes.push_str(&format!("{e} ; "));
        cause = e.source();
    }
    tracing::debug!("requête échouée : {causes}");
    // reqwest ne donne pas ces causes autrement ; les tests vérifient ces textes.
    if causes.contains("dns error") {
        hors_ligne("Adresse introuvable. Vérifie-la, ainsi que ta connexion à Internet.")
    } else if causes.contains("certificate") {
        hors_ligne(
            "Le certificat de ce serveur est refusé : la connexion ne serait pas sûre. \
             Vérifie l'adresse et l'heure de ton ordinateur.",
        )
    } else if erreur.is_connect() {
        eteint()
    } else if erreur.is_timeout() {
        trop_lent()
    } else {
        hors_ligne("La connexion a été coupée. Vérifie ta connexion, puis réessaie.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresses() {
        for (saisie, attendue) in [
            ("ondcord.exemple.fr", "https://ondcord.exemple.fr/"),
            (" https://ondcord.exemple.fr/invitation/abc?x=1#y ", "https://ondcord.exemple.fr/"),
            ("exemple.fr:8443", "https://exemple.fr:8443/"),
            ("localhost:8080", "http://localhost:8080/"),
            ("http://127.0.0.1:8080", "http://127.0.0.1:8080/"),
            ("https://localhost", "https://localhost/"),
        ] {
            assert_eq!(adresse(saisie).unwrap().as_str(), attendue);
        }
        for refusee in [
            "",
            "https://",
            "http://exemple.fr",
            "http://127.0.0.1.exemple.fr",
            "http://localhost@exemple.fr",
            "localhost@exemple.fr",
            "ftp://exemple.fr",
            "file:///etc/passwd",
            "a b",
        ] {
            assert!(adresse(refusee).is_err(), "{refusee:?}");
        }
    }

    #[test]
    fn chemins_echappes() {
        let base = adresse("exemple.fr").unwrap();
        let url = route(&base, &["reactions".into(), "../a?b#c".into()]);
        assert_eq!(url.as_str(), "https://exemple.fr/api/v1/reactions/..%2Fa%3Fb%23c");
    }
}
