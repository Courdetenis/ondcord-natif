//! Serveur OndCord : API, WebSocket, base et fichiers. Les routes sont décrites dans
//! `protocole::routes`, les commandes d'administration dans [`admin`].

mod admin;
mod autocollants;
mod base;
mod comptes;
mod conversion;
mod courriel;
mod direct;
mod echec;
#[cfg(test)]
mod essais;
mod fichiers;
mod inscription;
mod limites;
mod messages;
mod notifications;
mod reglages;
mod relations;
mod salons;
mod serveurs;
mod sons;
mod vocal;

use crate::{
    base::{Base, maintenant},
    courriel::Courriel,
    echec::Resultat,
    limites::{Hacheur, Limites},
    reglages::Reglages,
};
use anyhow::{Context, ensure};
use axum::{
    Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderValue, header},
    middleware::from_fn,
    response::Html,
    routing::{delete, get, patch, post, put},
    serve::ListenerExt,
};
use livekit_api::{
    access_token::TokenVerifier, services::room::RoomClient, webhooks::WebhookReceiver,
};
use protocole::{limites::PIECE_JOINTE_MAX_OCTETS, routes::PREFIXE};
use std::{
    collections::{HashMap, HashSet},
    env, fs,
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    sync::{Arc, Mutex, PoisonError, atomic::AtomicI64},
    time::Duration,
};
use tokio::{
    net::TcpListener,
    sync::{Semaphore, broadcast},
};

const CORPS_MAX: usize = 64 * 1024;
/// Un fichier trop gros est refusé par son contenu, avec un message clair, avant cette limite.
const SON_CORPS_MAX: usize = PIECE_JOINTE_MAX_OCTETS as usize + 1024 * 1024;
const SEMAINE_MS: i64 = 7 * 24 * 3600 * 1000;

pub type App = State<Arc<Etat>>;

pub struct Etat {
    base: Base,
    reglages: Reglages,
    /// Par adresse, avant de savoir qui demande.
    limites: Limites,
    /// Par personne connectée : des inconnus ne peuvent pas remplir cette table.
    limites_membres: Limites,
    /// Adresses où une personne a déjà prouvé qui elle est, depuis le démarrage.
    adresses_connues: Mutex<HashSet<(i64, String)>>,
    hacheur: Hacheur,
    courriel: Option<Courriel>,
    /// Une image à la fois : le réencodage prend un cœur entier.
    images: Arc<Semaphore>,
    /// Adresses des WebSockets qui n'ont pas encore dit bonjour.
    attentes: Mutex<Vec<String>>,
    connectes: Mutex<HashMap<i64, u32>>,
    activites: Mutex<HashMap<comptes::Moi, direct::Annonce>>,
    ephemeres: broadcast::Sender<direct::Diffusion>,
    livekit: RoomClient,
    webhooks: WebhookReceiver,
    reconciliation: tokio::sync::Mutex<()>,
    identite_essai: AtomicI64,
}

impl Etat {
    async fn ouvrir(reglages: Reglages) -> anyhow::Result<Arc<Self>> {
        fs::create_dir_all(reglages.donnees.join(fichiers::DOSSIER))
            .with_context(|| format!("dossier {} non accessible", reglages.donnees.display()))?;
        Ok(Arc::new(Self {
            base: Base::ouvrir(&reglages.donnees).await?,
            limites: Limites::default(),
            limites_membres: Limites::default(),
            adresses_connues: Mutex::default(),
            hacheur: Hacheur::new()?,
            courriel: reglages.smtp.as_ref().map(Courriel::new).transpose()?,
            images: Arc::new(Semaphore::new(1)),
            attentes: Mutex::default(),
            connectes: Mutex::default(),
            activites: Mutex::default(),
            ephemeres: broadcast::channel(256).0,
            livekit: RoomClient::with_api_key(
                &reglages.url_interne,
                &reglages.cle,
                &reglages.secret,
            )
            .with_failover(false)
            .with_request_timeout(Duration::from_secs(3)),
            webhooks: WebhookReceiver::new(TokenVerifier::with_api_key(
                &reglages.cle,
                &reglages.secret,
            )),
            reconciliation: tokio::sync::Mutex::default(),
            // Deux personnes avec la même identité s'expulseraient l'une l'autre.
            identite_essai: AtomicI64::new(maintenant()),
            reglages,
        }))
    }

    fn retenir_adresse(&self, id: i64, ip: &str) {
        let mut connues = self.adresses_connues.lock().unwrap_or_else(PoisonError::into_inner);
        connues.insert((id, ip.to_owned()));
    }

    fn adresse_connue(&self, id: i64, ip: &str) -> bool {
        let connues = self.adresses_connues.lock().unwrap_or_else(PoisonError::into_inner);
        connues.contains(&(id, ip.to_owned()))
    }
}

/// Page de diagnostic de la porte 1, seulement avec le code d'accès.
fn diagnostic(url_livekit: &str) -> anyhow::Result<Router<Arc<Etat>>> {
    let politique = HeaderValue::try_from(format!(
        "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; \
         script-src 'self' https://cdn.jsdelivr.net/npm/livekit-client@2.26.3/; \
         connect-src 'self' {url_livekit} {}",
        url_livekit.replacen("ws", "http", 1)
    ))?;
    let page =
        ([(header::CONTENT_SECURITY_POLICY, politique)], Html(include_str!("diagnostic.html")));
    let script =
        ([(header::CONTENT_TYPE, "text/javascript; charset=utf-8")], include_str!("diagnostic.js"));
    Ok(Router::new()
        .route("/", get(async move || page))
        .route("/diagnostic.js", get(async move || script)))
}

fn application(etat: Arc<Etat>) -> anyhow::Result<Router> {
    let api = Router::new()
        .route(
            "/invitations/{code}",
            get(serveurs::apercu).post(serveurs::rejoindre).delete(serveurs::supprimer_invitation),
        )
        .route("/pseudos/{pseudo}", get(inscription::disponibilite))
        .route("/inscription", post(inscription::inscrire))
        .route("/inscription/options", get(inscription::options))
        .route("/inscription/confirmation", post(inscription::confirmer))
        .route("/inscription/renvoi", post(inscription::renvoyer))
        .route("/connexion", post(comptes::connexion))
        .route("/session", delete(comptes::deconnexion))
        .route("/etat", get(comptes::etat_complet))
        .route("/moi", patch(comptes::modifier_profil))
        .route("/moi/mot-de-passe", put(comptes::changer_mot_de_passe))
        .route("/moi/photo", put(comptes::changer_photo).delete(comptes::retirer_photo))
        .route("/utilisateurs/{id}", get(relations::profil))
        .route("/utilisateurs/{id}/note", put(relations::noter))
        .route("/reglages", put(notifications::regler))
        .route("/amis", post(relations::demander))
        .route("/amis/{id}", put(relations::accepter).delete(relations::retirer))
        .route("/blocages/{id}", put(relations::bloquer).delete(relations::debloquer))
        .route("/conversations/{id}", put(relations::conversation))
        .route("/serveurs", post(serveurs::creer_serveur))
        .route(
            "/serveurs/{id}",
            patch(serveurs::modifier_serveur).delete(serveurs::supprimer_serveur),
        )
        .route(
            "/serveurs/{id}/invitations",
            post(serveurs::creer_invitation).get(serveurs::invitations),
        )
        .route(
            "/serveurs/{id}/membres/{utilisateur}",
            patch(serveurs::changer_role).delete(serveurs::retirer_membre),
        )
        .route("/serveurs/{id}/proprietaire", put(serveurs::donner_propriete))
        .route("/serveurs/{id}/bannis", get(serveurs::bannis))
        .route(
            "/serveurs/{id}/bannis/{utilisateur}",
            put(serveurs::bannir).delete(serveurs::debannir),
        )
        .route("/serveurs/{id}/categories", post(salons::creer_categorie))
        .route(
            "/categories/{id}",
            patch(salons::renommer_categorie).delete(salons::supprimer_categorie),
        )
        .route("/serveurs/{id}/salons", post(salons::creer_salon))
        .route("/serveurs/{id}/salons/ordre", put(salons::ordonner_salons))
        .route(
            "/serveurs/{id}/sons",
            post(sons::ajouter).layer(DefaultBodyLimit::max(SON_CORPS_MAX)),
        )
        .route("/sons/{id}", delete(sons::supprimer))
        .route("/serveurs/{id}/autocollants", post(autocollants::ajouter))
        .route("/autocollants/{id}", delete(autocollants::supprimer))
        .route("/salons/{id}", patch(salons::modifier_salon).delete(salons::supprimer_salon))
        .route("/salons/{id}/messages", get(messages::messages).post(messages::envoyer))
        .route("/salons/{id}/lecture/{message}", put(messages::lire))
        .route("/messages/{id}", patch(messages::modifier).delete(messages::supprimer))
        .route("/messages/{id}/epingle", put(messages::epingler).delete(messages::desepingler))
        .route("/salons/{id}/epingles", get(messages::epingles))
        .route(
            "/messages/{id}/reactions/{symbole}",
            put(messages::reagir).delete(messages::retirer_reaction),
        )
        .route("/recherche", get(messages::rechercher))
        .route("/fichiers", post(fichiers::envoyer))
        .route("/fichiers/{empreinte}", get(fichiers::lire))
        .route("/gifs/cle", get(messages::cle_gifs))
        .route_layer(from_fn(echec::meme_version))
        // Ces deux-là contrôlent la version eux-mêmes : l'une dans son Bonjour, l'autre seulement
        // avec une session, car le logiciel d'essais n'a que son code d'accès.
        .route("/ws", get(direct::ouvrir))
        .route("/salons/{id}/vocal", post(vocal::demander_acces));
    let mut routes = Router::new()
        .nest(PREFIXE, api)
        .route("/sante", get(async || "ok"))
        .route("/webhooks/livekit", post(vocal::webhook));
    if etat.reglages.code_acces.is_some() {
        routes = routes.merge(diagnostic(&etat.reglages.url_livekit)?);
    }
    Ok(routes
        .layer(DefaultBodyLimit::max(CORPS_MAX))
        .layer(from_fn(echec::encadrer))
        .with_state(etat))
}

/// Toutes les heures : ce qui a expiré et ce que plus rien n'utilise.
async fn nettoyer(etat: &Etat) -> Resultat<()> {
    let mut a = etat.base.ecrire().await?;
    let instant = maintenant();
    sqlx::query("DELETE FROM evenements WHERE cree_le < ?")
        .bind(instant - SEMAINE_MS)
        .execute(&mut *a)
        .await?;
    sqlx::query("DELETE FROM sessions WHERE expire_le < ?").bind(instant).execute(&mut *a).await?;
    sqlx::query("DELETE FROM inscriptions WHERE expire_le < ?")
        .bind(instant)
        .execute(&mut *a)
        .await?;
    sqlx::query("DELETE FROM invitations WHERE code NOT IN (SELECT code FROM invitations_json)")
        .execute(&mut *a)
        .await?;
    a.valider().await?;
    fichiers::nettoyer(etat).await
}

async fn servir(adresse: SocketAddr) -> anyhow::Result<()> {
    let etat = Etat::ouvrir(Reglages::lire(|nom| env::var(nom).ok())?).await?;
    let _verrou = admin::verrouiller(&etat.reglages.donnees)?;
    // Ceux qui étaient là avant l'arrêt ont une minute pour revenir.
    let connectes: Vec<i64> = sqlx::query_scalar("SELECT id FROM utilisateurs WHERE connecte")
        .fetch_all(&mut *etat.base.lire().await?)
        .await?;
    for id in connectes {
        tokio::spawn(direct::annoncer_absence(etat.clone(), id, Duration::from_secs(60)));
    }
    tokio::spawn({
        let etat = etat.clone();
        async move {
            let mut demi_minute = tokio::time::interval(Duration::from_secs(30));
            for tour in (0..120).cycle() {
                demi_minute.tick().await;
                let _ = comptes::terminer_presences(&etat).await;
                vocal::reconcilier(&etat).await;
                if tour == 0 {
                    // L'échec est déjà dans le journal.
                    let _ = nettoyer(&etat).await;
                }
            }
        }
    });
    tokio::spawn({
        let etat = etat.clone();
        async move {
            match &etat.courriel {
                Some(courriel) => courriel.essayer().await,
                None => tracing::info!("courriel non réglé : inscription avec une invitation"),
            }
        }
    });
    let ecoute = TcpListener::bind(adresse).await?;
    tracing::info!(%adresse, protocole = protocole::VERSION, "serveur prêt");
    Ok(ecouter(ecoute, application(etat)?).await?)
}

async fn ecouter(ecoute: TcpListener, routes: Router) -> std::io::Result<()> {
    // Sans cela, un petit message attend parfois 40 ms le suivant.
    let ecoute = ecoute.tap_io(|prise| {
        if let Err(erreur) = prise.set_nodelay(true) {
            tracing::warn!(%erreur, "TCP_NODELAY refusé");
        }
    });
    axum::serve(ecoute, routes.into_make_service_with_connect_info::<SocketAddr>()).await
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
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(std::io::stderr)
        // Symphonia commente chaque fichier qu'il lit.
        .with_env_filter("info,symphonia=off")
        .init();
    let arguments: Vec<String> = env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => servir(adresse).await,
        ["sante"] => sante(adresse),
        [conversion::COMMANDE] => conversion::enfant(),
        ref commande => admin::lancer(commande, &reglages::donnees(|n| env::var(n).ok())).await,
    }
}
