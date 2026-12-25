//! Prototype de la phase 1 : délivre des jetons LiveKit et sert la page de diagnostic.

use std::{
    env,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicI64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, ensure};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use livekit_api::{
    access_token::{AccessToken, TokenVerifier, VideoGrants},
    webhooks::{WebhookError, WebhookReceiver},
};
use protocole::{AccesVocal, CodeErreur, Erreur, IdSalon, Secret, routes::PREFIXE};
use subtle::ConstantTimeEq;

const DUREE_JETON: Duration = Duration::from_secs(600);
const FENETRE: Duration = Duration::from_secs(60);
const ECHECS_MAX: u32 = 10;
const CODE_MIN: usize = 16;
const SECRET_MIN: usize = 32;
const WEBHOOK_MAX_OCTETS: usize = 64 * 1024;

struct Reglages {
    code_acces: String,
    url_livekit: String,
    cle: String,
    secret: String,
}

impl Reglages {
    fn lire(variable: impl Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        let lire = |nom: &str| {
            variable(nom).filter(|v| !v.is_empty()).with_context(|| format!("{nom} est vide"))
        };
        let reglages = Self {
            code_acces: lire("ONDCORD_CODE_ACCES")?,
            url_livekit: lire("LIVEKIT_URL_PUBLIQUE")?,
            cle: lire("LIVEKIT_CLE")?,
            secret: lire("LIVEKIT_SECRET")?,
        };
        ensure!(
            reglages.code_acces.len() >= CODE_MIN,
            "ONDCORD_CODE_ACCES : {CODE_MIN} caractères au minimum"
        );
        ensure!(
            reglages.secret.len() >= SECRET_MIN,
            "LIVEKIT_SECRET : {SECRET_MIN} caractères au minimum"
        );
        ensure!(
            ["wss://", "ws://"].iter().any(|prefixe| {
                let Some(hote) = reglages.url_livekit.strip_prefix(prefixe) else { return false };
                hote.parse::<axum::http::uri::Authority>().is_ok_and(|a| {
                    !a.host().is_empty()
                        && !hote.contains('@')
                        && hote.bytes().all(|c| c.is_ascii_alphanumeric() || b".-:[]".contains(&c))
                        && (hote == a.host() || a.port_u16().is_some())
                })
            }),
            "LIVEKIT_URL_PUBLIQUE doit être une origine wss:// (ou ws:// pour un essai local), sans chemin"
        );
        Ok(reglages)
    }
}

struct Etat {
    reglages: Reglages,
    webhooks: WebhookReceiver,
    // shortcut: compteur commun à tout Internet, car le tunnel cache l'adresse du client. Des échecs
    // répétés bloquent donc tout le monde une minute ; à refaire par compte dans crates/serveur.
    echecs: Mutex<(Instant, u32)>,
    prochaine_identite: AtomicI64,
}

fn echec(code: CodeErreur, message: &str) -> Response {
    let statut = StatusCode::from_u16(code.statut_http()).unwrap_or(StatusCode::BAD_REQUEST);
    (statut, Json(Erreur { code, message: message.into() })).into_response()
}

impl Etat {
    fn verifier_code(&self, entetes: &HeaderMap) -> Result<(), CodeErreur> {
        let mut echecs = self.echecs.lock().unwrap_or_else(PoisonError::into_inner);
        if echecs.0.elapsed() >= FENETRE {
            *echecs = (Instant::now(), 0);
        }
        // Même un bon code attend, sinon la limite ne gênerait pas quelqu'un qui devine.
        if echecs.1 >= ECHECS_MAX {
            return Err(CodeErreur::TropRapide);
        }
        let recu = entetes
            .get(header::AUTHORIZATION)
            .and_then(|v| v.as_bytes().strip_prefix(b"Bearer "))
            .unwrap_or_default();
        if bool::from(recu.ct_eq(self.reglages.code_acces.as_bytes())) {
            return Ok(());
        }
        echecs.1 += 1;
        Err(CodeErreur::NonConnecte)
    }

    fn jeton(&self, salon: IdSalon) -> anyhow::Result<String> {
        // Choisie ici : deux personnes avec la même identité s'expulseraient l'une l'autre.
        let identite = self.prochaine_identite.fetch_add(1, Ordering::Relaxed);
        Ok(AccessToken::with_api_key(&self.reglages.cle, &self.reglages.secret)
            .with_identity(&identite.to_string())
            .with_ttl(DUREE_JETON)
            .with_grants(VideoGrants {
                room_join: true,
                room: salon.0.to_string(),
                ..Default::default()
            })
            .to_jwt()?)
    }
}

/// Même route et même réponse que le contrat, avec le code d'accès à la place du jeton de session.
async fn rejoindre_vocal(
    State(etat): State<Arc<Etat>>,
    Path(salon): Path<i64>,
    entetes: HeaderMap,
) -> Response {
    match etat.verifier_code(&entetes) {
        Ok(()) => {}
        Err(code @ CodeErreur::TropRapide) => {
            return echec(code, "Trop d'essais. Réessaie dans une minute.");
        }
        Err(code) => return echec(code, "Code d'accès refusé."),
    }
    if salon <= 0 {
        return echec(CodeErreur::Introuvable, "Ce salon n'existe pas.");
    }
    match etat.jeton(IdSalon(salon)) {
        Ok(jeton) => (
            [(header::CACHE_CONTROL, "no-store")],
            Json(AccesVocal { url: etat.reglages.url_livekit.clone(), jeton: Secret(jeton) }),
        )
            .into_response(),
        Err(erreur) => {
            tracing::error!(%erreur, "jeton non délivré");
            echec(CodeErreur::Interne, "Le serveur n'a pas pu créer le jeton.")
        }
    }
}

async fn webhook(State(etat): State<Arc<Etat>>, entetes: HeaderMap, corps: String) -> StatusCode {
    let signature = entetes.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok());
    match etat.webhooks.receive(&corps, signature.unwrap_or_default()) {
        Ok(evenement) => {
            tracing::info!(
                genre = evenement.event,
                salon = evenement.room.map(|s| s.name),
                participant = evenement.participant.map(|p| p.identity),
                "webhook vérifié"
            );
            StatusCode::OK
        }
        // La signature est contrôlée avant la lecture : renvoyer le message ne servirait à rien.
        Err(WebhookError::InvalidData(erreur)) => {
            tracing::warn!(%erreur, "webhook signé mais illisible");
            StatusCode::OK
        }
        Err(_) => StatusCode::UNAUTHORIZED,
    }
}

fn application(reglages: Reglages) -> anyhow::Result<Router> {
    let ws = &reglages.url_livekit;
    let politique = HeaderValue::try_from(format!(
        "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; \
         script-src 'self' https://cdn.jsdelivr.net/npm/livekit-client@2.26.3/; \
         connect-src 'self' {ws} {}",
        ws.replacen("ws", "http", 1)
    ))
    .context("LIVEKIT_URL_PUBLIQUE est invalide")?;
    let page = move || {
        let politique = politique.clone();
        async move {
            ([(header::CONTENT_SECURITY_POLICY, politique)], Html(include_str!("diagnostic.html")))
        }
    };
    let script = || async {
        ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], include_str!("diagnostic.js"))
    };
    let maintenant = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let etat = Etat {
        webhooks: WebhookReceiver::new(TokenVerifier::with_api_key(
            &reglages.cle,
            &reglages.secret,
        )),
        reglages,
        echecs: Mutex::new((Instant::now(), 0)),
        prochaine_identite: AtomicI64::new(i64::try_from(maintenant)?),
    };
    Ok(Router::new()
        .route("/", get(page))
        .route("/diagnostic.js", get(script))
        .route("/sante", get(|| async { "ok" }))
        .route(&format!("{PREFIXE}/salons/{{id}}/vocal"), post(rejoindre_vocal))
        .route("/webhooks/livekit", post(webhook))
        .layer(DefaultBodyLimit::max(WEBHOOK_MAX_OCTETS))
        .with_state(Arc::new(etat)))
}

/// L'image finale n'a ni shell ni curl : le binaire interroge lui-même le serveur.
fn sante(adresse: SocketAddr) -> anyhow::Result<()> {
    let delai = Duration::from_secs(3);
    let mut flux = TcpStream::connect_timeout(&adresse, delai)?;
    flux.set_read_timeout(Some(delai))?;
    flux.write_all(b"GET /sante HTTP/1.1\r\nHost: local\r\nConnection: close\r\n\r\n")?;
    let mut reponse = String::new();
    flux.read_to_string(&mut reponse)?;
    ensure!(reponse.starts_with("HTTP/1.1 200"), "réponse inattendue");
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> anyhow::Result<()> {
    let adresse: SocketAddr = env::var("ONDCORD_ECOUTE")
        .unwrap_or_else(|_| "127.0.0.1:8080".into())
        .parse()
        .context("ONDCORD_ECOUTE est invalide")?;
    if env::args().nth(1).as_deref() == Some("sante") {
        return sante(adresse);
    }
    tracing_subscriber::fmt().with_ansi(false).init();
    let application = application(Reglages::lire(|nom| env::var(nom).ok())?)?;
    let ecoute = tokio::net::TcpListener::bind(adresse).await?;
    tracing::info!(%adresse, "prototype prêt");
    axum::serve(ecoute, application).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use base64::prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD, Engine};
    use hmac::{Hmac, KeyInit, Mac};
    use sha2::{Digest, Sha256};
    use tower::ServiceExt;

    const CODE: &str = "code-de-test-0123456789";
    const SECRET: &str = "secret-de-test-0123456789-0123456789";
    const EVENEMENT: &str = r#"{"event":"participant_joined","id":"EV_1","createdAt":"1"}"#;

    fn variable(nom: &str) -> Option<String> {
        let valeur = match nom {
            "ONDCORD_CODE_ACCES" => CODE,
            "LIVEKIT_URL_PUBLIQUE" => "wss://voix.exemple.fr",
            "LIVEKIT_CLE" => "ondcord",
            "LIVEKIT_SECRET" => SECRET,
            _ => return None,
        };
        Some(valeur.into())
    }

    fn serveur() -> Router {
        application(Reglages::lire(variable).unwrap()).unwrap()
    }

    async fn envoyer(
        serveur: &Router,
        chemin: &str,
        autorisation: Option<&str>,
        corps: &str,
    ) -> (StatusCode, String) {
        let mut requete = Request::post(chemin);
        if let Some(valeur) = autorisation {
            requete = requete.header(header::AUTHORIZATION, valeur);
        }
        let reponse =
            serveur.clone().oneshot(requete.body(Body::from(corps.to_owned())).unwrap()).await;
        let reponse = reponse.unwrap();
        let statut = reponse.status();
        let octets = axum::body::to_bytes(reponse.into_body(), usize::MAX).await.unwrap();
        (statut, String::from_utf8(octets.to_vec()).unwrap())
    }

    async fn demander(serveur: &Router, code: Option<&str>) -> (StatusCode, String) {
        let autorisation = code.map(|c| format!("Bearer {c}"));
        envoyer(serveur, "/api/v1/salons/3/vocal", autorisation.as_deref(), "").await
    }

    fn signature(secret: &str, corps: &str, validite: Duration) -> String {
        AccessToken::with_api_key("ondcord", secret)
            .with_ttl(validite)
            .with_sha256(&BASE64_STANDARD.encode(Sha256::digest(corps)))
            .to_jwt()
            .unwrap()
    }

    /// Re-signe le jeton comme s'il avait expiré il y a deux minutes : la vérification tolère une
    /// minute de décalage d'horloge.
    fn perimer(jeton: &str) -> String {
        let (entete, reste) = jeton.split_once('.').unwrap();
        let charge = BASE64_URL_SAFE_NO_PAD.decode(reste.split_once('.').unwrap().0).unwrap();
        let mut droits: serde_json::Value = serde_json::from_slice(&charge).unwrap();
        let maintenant = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        droits["exp"] = (maintenant - 120).into();
        let signe = format!("{entete}.{}", BASE64_URL_SAFE_NO_PAD.encode(droits.to_string()));
        let mut hmac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
        hmac.update(signe.as_bytes());
        format!("{signe}.{}", BASE64_URL_SAFE_NO_PAD.encode(hmac.finalize().into_bytes()))
    }

    #[test]
    fn refuse_de_demarrer_sans_reglages_surs() {
        for (nom, valeur) in [
            ("ONDCORD_CODE_ACCES", None),
            ("ONDCORD_CODE_ACCES", Some("")),
            ("ONDCORD_CODE_ACCES", Some("court")),
            ("LIVEKIT_SECRET", Some("court")),
            ("LIVEKIT_URL_PUBLIQUE", Some("https://voix.exemple.fr")),
            ("LIVEKIT_URL_PUBLIQUE", Some("ws")),
            ("LIVEKIT_URL_PUBLIQUE", Some("wss://a@b")),
            ("LIVEKIT_URL_PUBLIQUE", Some("wss://a; script-src *")),
            ("LIVEKIT_URL_PUBLIQUE", Some("wss://a?access_token=test")),
        ] {
            let lu =
                Reglages::lire(|n| if n == nom { valeur.map(str::to_owned) } else { variable(n) });
            assert!(lu.is_err(), "{nom} = {valeur:?}");
        }
    }

    #[tokio::test]
    async fn sante_repond() {
        let requete = Request::get("/sante").body(Body::empty()).unwrap();
        assert_eq!(serveur().oneshot(requete).await.unwrap().status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn code_absent_ou_faux_refuse() {
        let serveur = serveur();
        for code in
            [None, Some(""), Some("faux"), Some(&CODE[1..]), Some("code-de-test-012345678X")]
        {
            let (statut, corps) = demander(&serveur, code).await;
            assert_eq!(statut, StatusCode::UNAUTHORIZED, "{code:?}");
            assert!(!corps.contains("jeton"));
        }
    }

    #[tokio::test]
    async fn essais_limites() {
        let serveur = serveur();
        for _ in 0..ECHECS_MAX {
            assert_eq!(demander(&serveur, Some("faux")).await.0, StatusCode::UNAUTHORIZED);
        }
        assert_eq!(demander(&serveur, Some(CODE)).await.0, StatusCode::TOO_MANY_REQUESTS);
    }

    #[tokio::test]
    async fn jeton_limite_au_salon_et_a_dix_minutes() {
        let serveur = serveur();
        let verificateur = TokenVerifier::with_api_key("ondcord", SECRET);
        let mut identites = Vec::new();
        for _ in 0..2 {
            let (statut, corps) = demander(&serveur, Some(CODE)).await;
            assert_eq!(statut, StatusCode::OK);
            let acces: AccesVocal = serde_json::from_str(&corps).unwrap();
            assert_eq!(acces.url, "wss://voix.exemple.fr");
            let droits = verificateur.verify(&acces.jeton.0).unwrap();
            let maintenant = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
            let reste = droits.exp as u64 - maintenant;
            assert!((590..=600).contains(&reste), "{reste} s");
            assert!(droits.video.room_join);
            assert_eq!(droits.video.room, "3");
            assert!(!droits.video.room_admin && !droits.video.room_create);
            assert!(!droits.video.room_list && !droits.video.room_record);
            assert!(verificateur.verify(&perimer(&acces.jeton.0)).is_err());
            identites.push(droits.sub);
        }
        assert_ne!(identites[0], identites[1]);
    }

    #[tokio::test]
    async fn salon_invalide_refuse() {
        let serveur = serveur();
        let code = format!("Bearer {CODE}");
        for salon in ["0", "-1", "abc", "3%2F4"] {
            let chemin = format!("/api/v1/salons/{salon}/vocal");
            let (statut, _) = envoyer(&serveur, &chemin, Some(&code), "").await;
            assert!(statut.is_client_error(), "{salon}");
        }
    }

    #[tokio::test]
    async fn webhook_verifie() {
        let serveur = serveur();
        let heure = Duration::from_secs(3600);
        let bonne = signature(SECRET, EVENEMENT, heure);
        let jeton_de_salon = {
            let (_, corps) = demander(&serveur, Some(CODE)).await;
            serde_json::from_str::<AccesVocal>(&corps).unwrap().jeton.0
        };
        let autre_secret = signature("un-autre-secret-0123456789-0123456789", EVENEMENT, heure);
        let expiree = perimer(&bonne);
        for (signature, corps, attendu) in [
            (Some(bonne.as_str()), EVENEMENT, StatusCode::OK),
            (Some(&bonne), r#"{"event":"room_finished"}"#, StatusCode::UNAUTHORIZED),
            (Some(&autre_secret), EVENEMENT, StatusCode::UNAUTHORIZED),
            (Some(&jeton_de_salon), EVENEMENT, StatusCode::UNAUTHORIZED),
            (Some(&expiree), EVENEMENT, StatusCode::UNAUTHORIZED),
            (Some("n'importe quoi"), EVENEMENT, StatusCode::UNAUTHORIZED),
            (None, EVENEMENT, StatusCode::UNAUTHORIZED),
        ] {
            let (statut, _) = envoyer(&serveur, "/webhooks/livekit", signature, corps).await;
            assert_eq!(statut, attendu, "{signature:?} {corps}");
        }
    }
}
