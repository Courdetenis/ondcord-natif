//! Un faux serveur derrière un relais TCP qui coupe, se tait ou s'éteint.

use crate::{
    Client, Echec, Liaison, Nouvelle, Trousseau,
    gifs::{self, Klipy},
    session::Delais,
};
use axum::{
    Json, Router,
    body::Bytes,
    extract::{
        Path, Query, State, WebSocketUpgrade,
        ws::{Message as Trame, WebSocket},
    },
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    serve::ListenerExt,
};
use futures::{StreamExt, channel::mpsc::UnboundedReceiver};
use protocole::*;
use rand::RngExt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{ConnectOptions, Connection, sqlite::SqliteConnectOptions};
use std::{
    collections::{BTreeMap, HashMap},
    net::SocketAddr,
    path::PathBuf,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    io::copy_bidirectional,
    net::{TcpListener, TcpStream},
    sync::watch,
    time::{sleep, timeout},
};
use tokio_rustls::rustls;

const SALON: IdSalon = IdSalon(7);
const LIMITE: Duration = Duration::from_secs(60);

// ---------- Faux serveur ----------

#[derive(Default)]
struct Donnees {
    jetons: HashMap<String, i64>,
    messages: Vec<Message>,
    evenements: Vec<Evenement>,
    recus: Vec<MessageClient>,
    sessions_fermees: usize,
    cles_demandees: usize,
}

struct Faux {
    donnees: Mutex<Donnees>,
    dernier: watch::Sender<u64>,
    /// Plus ancien numéro encore renvoyé.
    conserve_depuis: AtomicU64,
    /// Une version trop récente pour ce client.
    trop_recent: AtomicBool,
    /// Un serveur d'avant la V8 : il ignore la version et rend des bonshommes d'un autre format.
    trop_ancien: AtomicBool,
    fichier: Vec<u8>,
}

type Etat = State<Arc<Faux>>;

fn refuser(code: CodeErreur) -> Response {
    let statut = StatusCode::from_u16(code.statut_http()).unwrap();
    (statut, Json(Erreur { code, message: "Refus du faux serveur.".into() })).into_response()
}

fn utilisateur(id: i64) -> Utilisateur {
    Utilisateur {
        id: IdUtilisateur(id),
        pseudo: format!("personne{id}"),
        description: String::new(),
        bonhomme: Recette::default(),
        photo: None,
        presence: Presence::EnLigne,
        activite: Some("Essaie OndCord".into()),
        activite_depuis: None,
        statut: None,
        vu_le: None,
    }
}

impl Faux {
    fn qui(&self, entetes: &HeaderMap) -> Result<i64, Response> {
        assert_eq!(entetes[protocole::ENTETE_VERSION], VERSION.to_string());
        if self.trop_recent.load(Ordering::Relaxed) {
            return Err(refuser(CodeErreur::VersionIncompatible));
        }
        let jeton = entetes
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok()?.strip_prefix("Bearer "))
            .unwrap_or_default();
        let qui = self.donnees.lock().unwrap().jetons.get(jeton).copied();
        qui.ok_or_else(|| refuser(CodeErreur::NonConnecte))
    }

    fn publier(&self, donnees: &mut Donnees, contenu: ContenuEvenement) {
        // Des trous dans les numéros, comme le vrai.
        let numero = self.dernier.borrow().wrapping_add(rand::rng().random_range(1..4));
        donnees.evenements.push(Evenement { numero, contenu });
        self.dernier.send_replace(numero);
    }

    fn poster(&self, envoi: EnvoiMessage, auteur: i64) -> Message {
        let mut donnees = self.donnees.lock().unwrap();
        if let Some(deja) = donnees.messages.iter().find(|m| m.cle == envoi.cle) {
            return deja.clone();
        }
        let message = Message {
            id: IdMessage(donnees.messages.len() as i64 + 1),
            salon: SALON,
            auteur: IdUtilisateur(auteur),
            texte: envoi.texte,
            mentions: vec![],
            reponse_a: None,
            pieces_jointes: vec![],
            gif: envoi.gif,
            autocollant: None,
            reactions: vec![],
            envoye_le: 0,
            modifie_le: None,
            epingle: false,
            cle: envoi.cle,
        };
        donnees.messages.push(message.clone());
        self.publier(&mut donnees, ContenuEvenement::MessageCree { message: message.clone() });
        message
    }

    fn revoquer(&self) {
        self.donnees.lock().unwrap().jetons.clear();
        self.dernier.send_modify(|_| {});
    }
}

async fn connexion(State(faux): Etat, Json(demande): Json<Connexion>) -> Response {
    if demande.mot_de_passe.0 != "motdepasse" {
        return refuser(CodeErreur::IdentifiantsRefuses);
    }
    let id = demande.pseudo.trim_start_matches("personne").parse().unwrap();
    let jeton = format!("jeton-{}", rand::rng().random::<u64>());
    faux.donnees.lock().unwrap().jetons.insert(jeton.clone(), id);
    Json(Session { jeton: Secret(jeton), utilisateur: utilisateur(id) }).into_response()
}

async fn fermer(State(faux): Etat, entetes: HeaderMap) -> Result<StatusCode, Response> {
    faux.qui(&entetes)?;
    faux.donnees.lock().unwrap().sessions_fermees += 1;
    Ok(StatusCode::NO_CONTENT)
}

async fn etat(State(faux): Etat, entetes: HeaderMap) -> Result<Response, Response> {
    let moi = faux.qui(&entetes)?;
    let serveur = IdServeur(1);
    let etat = EtatComplet {
        bonhomme_converti: true,
        dernier_evenement: *faux.dernier.borrow(),
        moi: IdUtilisateur(moi),
        utilisateurs: vec![utilisateur(moi)],
        relations: vec![],
        serveurs: vec![],
        membres: vec![],
        categories: vec![],
        reglages: vec![],
        salons: vec![Salon {
            id: SALON,
            serveur,
            nom: "général".into(),
            genre: GenreSalon::Texte,
            position: 0,
            categorie: None,
            reserve_a: None,
            places: None,
        }],
        conversations: vec![],
        lectures: vec![],
        sons: vec![],
        autocollants: vec![],
        vocaux: vec![PresenceVocale {
            salon: IdSalon(8),
            utilisateur: IdUtilisateur(moi),
            depuis: 0,
            etat: EtatVocal::default(),
        }],
    };
    let mut json = json!(etat);
    if faux.trop_ancien.load(Ordering::Relaxed) {
        json["utilisateurs"][0]["bonhomme"] = ancien_bonhomme();
    }
    Ok(Json(json).into_response())
}

fn ancien_bonhomme() -> Value {
    json!({"corps": "corail", "joues": "peche", "regard": "grands", "accessoire": null,
        "couleur_accessoire": null, "bouche_animee": true})
}

async fn lire_messages(
    State(faux): Etat,
    Query(q): Query<BTreeMap<String, i64>>,
    entetes: HeaderMap,
) -> Result<Json<PageMessages>, Response> {
    faux.qui(&entetes)?;
    let avant = q.get("avant").copied().unwrap_or(i64::MAX);
    let donnees = faux.donnees.lock().unwrap();
    let tous: Vec<_> = donnees.messages.iter().filter(|m| m.id.0 < avant).cloned().collect();
    let debut = tous.len().saturating_sub(q["limite"] as usize);
    Ok(Json(PageMessages { messages: tous[debut..].to_vec(), reste_avant: debut > 0 }))
}

async fn poster(
    State(faux): Etat,
    entetes: HeaderMap,
    Json(envoi): Json<EnvoiMessage>,
) -> Result<Json<Message>, Response> {
    let qui = faux.qui(&entetes)?;
    Ok(Json(faux.poster(envoi, qui)))
}

async fn ws(State(faux): Etat, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(async move |mut ws| {
        let _ = servir(&faux, &mut ws).await;
    })
}

async fn dire(ws: &mut WebSocket, message: MessageServeur) -> Result<(), axum::Error> {
    ws.send(Trame::text(serde_json::to_string(&message).unwrap())).await
}

async fn servir(faux: &Faux, ws: &mut WebSocket) -> Result<(), axum::Error> {
    let Some(Ok(Trame::Text(texte))) = ws.recv().await else { return Ok(()) };
    let Ok(MessageClient::Bonjour { version, jeton, dernier_evenement: Some(mut dernier) }) =
        serde_json::from_str(&texte)
    else {
        panic!("le premier message doit être bonjour");
    };
    assert_eq!(version, VERSION);
    let valide = |jeton: &Secret| faux.donnees.lock().unwrap().jetons.contains_key(&jeton.0);
    let erreur = |code| MessageServeur::Erreur { erreur: Erreur { code, message: String::new() } };
    if faux.trop_recent.load(Ordering::Relaxed) {
        return dire(ws, erreur(CodeErreur::VersionIncompatible)).await;
    }
    if dernier < faux.conserve_depuis.load(Ordering::Relaxed) {
        return dire(ws, MessageServeur::Resynchroniser).await;
    }
    dire(ws, MessageServeur::Bienvenue).await?;
    let mut nouveaux = faux.dernier.subscribe();
    loop {
        if !valide(&jeton) {
            return dire(ws, erreur(CodeErreur::NonConnecte)).await;
        }
        let suite: Vec<_> = {
            let donnees = faux.donnees.lock().unwrap();
            donnees.evenements.iter().filter(|e| e.numero > dernier).cloned().collect()
        };
        for evenement in suite {
            dernier = evenement.numero;
            // Un serveur maladroit répète parfois.
            if rand::rng().random_bool(0.2) {
                dire(ws, MessageServeur::Evenement(evenement.clone())).await?;
            }
            dire(ws, MessageServeur::Evenement(evenement)).await?;
        }
        tokio::select! {
            change = nouveaux.changed() => if change.is_err() { return Ok(()) },
            recu = ws.recv() => match recu {
                Some(Ok(Trame::Text(texte))) => {
                    let message = serde_json::from_str(&texte).unwrap();
                    faux.donnees.lock().unwrap().recus.push(message);
                }
                Some(Ok(_)) => {}
                _ => return Ok(()),
            },
        }
    }
}

async fn fichier(State(faux): Etat, Path(id): Path<String>) -> Vec<u8> {
    let abime = id.starts_with('0');
    if abime { b"autre chose".to_vec() } else { faux.fichier.clone() }
}

async fn cle_gifs(State(faux): Etat, entetes: HeaderMap) -> Result<Json<CleGifs>, Response> {
    faux.qui(&entetes)?;
    faux.donnees.lock().unwrap().cles_demandees += 1;
    Ok(Json(CleGifs { cle: Secret(CLE_KLIPY.into()) }))
}

// ---------- Faux KLIPY ----------

const CLE_KLIPY: &str = "cle-secrete-de-klipy";

/// Adresse et en-têtes de chaque demande.
type Recues = Arc<Mutex<Vec<(String, String)>>>;

fn chiffrement(noms: &[&str]) -> (rustls::ServerConfig, rcgen::Certificate) {
    let noms: Vec<String> = noms.iter().map(ToString::to_string).collect();
    let certificat = rcgen::generate_simple_self_signed(noms).unwrap();
    let cle = certificat.signing_key.serialize_der().try_into().unwrap();
    #[expect(deprecated, reason = "le même chiffrement que reqwest suffit à l'essai")]
    let tls = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(vec![certificat.cert.der().clone()], cle)
    .unwrap();
    (tls, certificat.cert)
}

struct EcouteTls(TcpListener, tokio_rustls::TlsAcceptor);

impl axum::serve::Listener for EcouteTls {
    type Io = tokio_rustls::server::TlsStream<TcpStream>;
    type Addr = SocketAddr;
    async fn accept(&mut self) -> (Self::Io, SocketAddr) {
        loop {
            let (flux, adresse) = self.0.accept().await.unwrap();
            if let Ok(flux) = self.1.accept(flux).await {
                return (flux, adresse);
            }
        }
    }
    fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.0.local_addr()
    }
}

/// 4 × 4 pixels ; seul le début compte ici.
fn petit_gif() -> Vec<u8> {
    b"GIF89a\x04\0\x04\0reste".to_vec()
}

/// Au format de sa documentation, derrière les vraies adresses : seuls le DNS et le certificat
/// changent, les contrôles du client restent ceux de l'application.
async fn faux_klipy() -> (reqwest::Client, Recues) {
    let recues = Recues::default();
    let note = recues.clone();
    let repondre = async move |requete: axum::extract::Request| {
        let entetes = format!("{:?}", requete.headers()).to_lowercase();
        note.lock().unwrap().push((requete.uri().to_string(), entetes));
        let question = requete.uri().query().unwrap_or_default().to_owned();
        let media = |hote: &str, nom: &str| json!({"gif": {"url": format!("https://{hote}/{nom}"), "width": 220, "height": 120, "size": 1}});
        let gif = |titre: &str, md: Value, sm: Value| json!({"id": 1, "slug": "x", "title": titre, "type": "gif", "file": {"md": md, "sm": sm}, "tags": [], "blur_preview": "data:"});
        match requete.uri().path().rsplit('/').next().unwrap() {
            "search" if question.contains("q=panne") => StatusCode::BAD_GATEWAY.into_response(),
            // La vraie réponse de KLIPY à une clé inconnue.
            "search" if question.contains("q=cle") => StatusCode::NOT_FOUND.into_response(),
            "search" if question.contains("q=vite") => {
                StatusCode::TOO_MANY_REQUESTS.into_response()
            }
            "search" if question.contains("q=html") => "<html>".into_response(),
            "search" | "trending" => {
                let bon = media("static.klipy.com", "bon.gif?a=1&b=%20");
                let petit = media("static2.klipy.com", "petit.gif");
                let ailleurs = media("exemple.fr", "a.gif");
                let resultats = json!([
                    gif("Chat\u{7} qui danse", bon.clone(), petit.clone()),
                    {"type": "ad", "content": "<script>", "width": 1, "height": 1},
                    gif("Ailleurs", ailleurs.clone(), ailleurs),
                    gif("", bon, petit),
                ]);
                Json(json!({"result": true, "data": {"data": resultats, "current_page": 1, "per_page": 24, "has_next": true}})).into_response()
            }
            "bon.gif" => petit_gif().into_response(),
            "faux.gif" => "<script>alert(1)</script>".into_response(),
            "large.gif" => b"GIF89a\xff\xff\x04\0reste".into_response(),
            "detour.gif" => axum::response::Redirect::temporary("/bon.gif").into_response(),
            "absent.gif" => StatusCode::NOT_FOUND.into_response(),
            "sans-fin.gif" => {
                let morceaux = futures::stream::repeat_with(|| {
                    Ok::<_, std::io::Error>(Bytes::from(vec![b' '; 1 << 20]))
                });
                axum::body::Body::from_stream(morceaux).into_response()
            }
            autre => panic!("{autre}"),
        }
    };
    let hotes = ["api.klipy.com", "static.klipy.com", "static2.klipy.com"];
    let (tls, certificat) = chiffrement(&hotes);
    let (ecoute, adresse) = ecouter().await;
    let ecoute = EcouteTls(ecoute, Arc::new(tls).into());
    tokio::spawn(async { axum::serve(ecoute, Router::new().fallback(repondre)).await.unwrap() });
    let racine = reqwest::Certificate::from_der(certificat.der()).unwrap();
    let client = hotes
        .iter()
        .fold(gifs::reglages(), |client, hote| client.resolve(hote, adresse))
        .add_root_certificate(racine)
        .build()
        .unwrap();
    (client, recues)
}

// ---------- Relais ----------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Normal,
    /// Chaque connexion meurt au bout d'un temps tiré au sort, au milieu d'un message s'il le faut.
    Coupures,
    /// Plus rien ne passe, sans que la connexion se ferme : câble débranché, veille.
    Muet,
    Eteint,
}

async fn relayer(ecoute: TcpListener, vers: SocketAddr, mode: watch::Receiver<Mode>) {
    loop {
        let Ok((mut client, _)) = ecoute.accept().await else { return };
        let mut mode = mode.clone();
        tokio::spawn(async move {
            let actuel = *mode.borrow_and_update();
            if actuel == Mode::Eteint {
                return;
            }
            let Ok(mut serveur) = TcpStream::connect(vers).await else { return };
            // Sinon le noyau retient les petits paquets 40 ms, plus que la vie de la connexion.
            client.set_nodelay(true).unwrap();
            serveur.set_nodelay(true).unwrap();
            let vie = match actuel {
                Mode::Coupures => Duration::from_micros(rand::rng().random_range(200..25_000)),
                _ => Duration::from_secs(3600),
            };
            tokio::select! {
                _ = copy_bidirectional(&mut client, &mut serveur), if actuel != Mode::Muet => {}
                () = sleep(vie) => {}
                _ = mode.changed() => {
                    if *mode.borrow() == Mode::Muet {
                        // Garde les deux côtés ouverts sans rien transmettre.
                        sleep(Duration::from_secs(3600)).await;
                    }
                }
            }
        });
    }
}

// ---------- Banc ----------

#[derive(Default)]
struct TrousseauMemoire {
    secrets: Mutex<HashMap<String, String>>,
    absent: AtomicBool,
}

impl TrousseauMemoire {
    fn secrets(&self) -> Result<std::sync::MutexGuard<'_, HashMap<String, String>>, String> {
        if self.absent.load(Ordering::Relaxed) {
            return Err("absent".into());
        }
        Ok(self.secrets.lock().unwrap())
    }
}

impl Trousseau for TrousseauMemoire {
    fn lire(&self, cle: &str) -> Result<Option<String>, String> {
        Ok(self.secrets()?.get(cle).cloned())
    }
    fn ecrire(&self, cle: &str, secret: &str) -> Result<(), String> {
        self.secrets()?.insert(cle.into(), secret.into());
        Ok(())
    }
    fn effacer(&self, cle: &str) -> Result<(), String> {
        self.secrets()?.remove(cle);
        Ok(())
    }
}

struct Banc {
    faux: Arc<Faux>,
    mode: watch::Sender<Mode>,
    adresse: String,
    dossier: PathBuf,
    trousseau: Arc<TrousseauMemoire>,
    klipy: OnceLock<reqwest::Client>,
}

impl Drop for Banc {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dossier);
    }
}

async fn ecouter() -> (TcpListener, SocketAddr) {
    let ecoute = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let adresse = ecoute.local_addr().unwrap();
    (ecoute, adresse)
}

impl Banc {
    async fn new() -> Self {
        let faux = Arc::new(Faux {
            donnees: Mutex::default(),
            dernier: watch::Sender::new(0),
            conserve_depuis: AtomicU64::new(0),
            trop_recent: AtomicBool::new(false),
            trop_ancien: AtomicBool::new(false),
            fichier: (0..200_000u32).map(|i| i as u8).collect(),
        });
        let api = Router::new()
            .route("/connexion", post(connexion))
            .route("/session", delete(fermer))
            .route("/etat", get(etat))
            .route("/ws", get(ws))
            .route("/salons/{id}/messages", get(lire_messages).post(poster))
            .route("/fichiers/{id}", get(fichier))
            .route("/gifs/cle", get(cle_gifs))
            // Des réponses anormales, demandées comme des aperçus d'invitation.
            .route("/invitations/illisible", get(async || "<html>Bonjour</html>"))
            .route("/invitations/geante", get(async || Bytes::from(vec![b' '; 17 << 20])))
            .route(
                "/invitations/sans-fin",
                get(async || {
                    let morceaux = futures::stream::repeat_with(|| {
                        Ok::<_, std::io::Error>(Bytes::from(vec![b' '; 1 << 20]))
                    });
                    axum::body::Body::from_stream(morceaux)
                }),
            )
            .route("/invitations/lente", get(async || sleep(Duration::from_secs(60)).await))
            .route(
                "/invitations/ailleurs",
                get(async || (StatusCode::FOUND, [(header::LOCATION, "http://autre.test/")])),
            )
            .route("/invitations/tunnel", get(async || StatusCode::from_u16(530).unwrap()))
            .with_state(faux.clone());
        let (ecoute, vers) = ecouter().await;
        let app = Router::new().nest(routes::PREFIXE, api);
        tokio::spawn(async {
            axum::serve(ecoute.tap_io(|flux| flux.set_nodelay(true).unwrap()), app).await.unwrap()
        });
        let (ecoute, relais) = ecouter().await;
        let mode = watch::Sender::new(Mode::Normal);
        tokio::spawn(relayer(ecoute, vers, mode.subscribe()));
        Self {
            faux,
            mode,
            adresse: relais.to_string(),
            dossier: std::env::temp_dir()
                .join(format!("ondcord-reseau-{:016x}", rand::rng().random::<u64>())),
            trousseau: Arc::default(),
            klipy: OnceLock::new(),
        }
    }

    fn client(&self) -> (Client, UnboundedReceiver<Nouvelle>) {
        let delais = Delais {
            // Le temps de recevoir 16 Mio de trop sur un Mac de la CI déjà chargé.
            requete: Duration::from_secs(5),
            reprise_min: Duration::from_millis(5),
            reprise_max: Duration::from_millis(40),
            ping: Duration::from_millis(150),
            reponse_ping: Duration::from_millis(150),
            version: Duration::from_millis(100),
        };
        let klipy = Klipy { client: self.klipy.clone() };
        Client::demarrer_regle(self.dossier.clone(), self.trousseau.clone(), delais, klipy).unwrap()
    }

    async fn connecte(&self, id: i64) -> (Client, UnboundedReceiver<Nouvelle>) {
        let (client, mut nouvelles) = self.client();
        client.connexion(&self.adresse, identifiants(id)).await.unwrap();
        en_ligne(&mut nouvelles).await;
        (client, nouvelles)
    }

    fn comptes(&self) -> usize {
        std::fs::read_dir(&self.dossier).map_or(0, |d| d.count())
    }
}

fn identifiants(id: i64) -> Connexion {
    Connexion { pseudo: format!("personne{id}"), mot_de_passe: Secret("motdepasse".into()) }
}

fn envoi(n: usize) -> EnvoiMessage {
    EnvoiMessage {
        cle: format!("cle-{n}"),
        texte: format!("message {n}"),
        reponse_a: None,
        pieces_jointes: vec![],
        gif: None,
        autocollant: None,
    }
}

async fn suivante(nouvelles: &mut UnboundedReceiver<Nouvelle>) -> Nouvelle {
    timeout(Duration::from_secs(20), nouvelles.next()).await.expect("rien reçu").expect("arrêté")
}

async fn jusqua(nouvelles: &mut UnboundedReceiver<Nouvelle>, voulue: impl Fn(&Nouvelle) -> bool) {
    while !voulue(&suivante(nouvelles).await) {}
}

async fn en_ligne(nouvelles: &mut UnboundedReceiver<Nouvelle>) {
    jusqua(nouvelles, |n| matches!(n, Nouvelle::Liaison(Liaison::EnLigne))).await;
}

async fn bientot(condition: impl Fn() -> bool) {
    for _ in 0..500 {
        if condition() {
            return;
        }
        sleep(Duration::from_millis(10)).await;
    }
    panic!("condition jamais remplie");
}

// ---------- Essais ----------

#[tokio::test(flavor = "multi_thread")]
async fn les_futurs_marchent_sans_tokio() {
    let banc = Banc::new().await;
    let (client, nouvelles) = banc.client();
    let adresse = banc.adresse.clone();
    std::thread::spawn(move || {
        futures::executor::block_on(async move {
            let mut nouvelles = nouvelles;
            assert!(!client.session_gardee());
            let sans_session = client.creer_salon(
                IdServeur(1),
                CreationSalon {
                    nom: "x".into(),
                    genre: GenreSalon::Texte,
                    categorie: None,
                    reserve_a: None,
                    places: None,
                },
            );
            assert_eq!(sans_session.await.unwrap_err().code, Some(CodeErreur::NonConnecte));

            let mut faux = identifiants(1);
            faux.mot_de_passe = Secret("autre".into());
            let refus = client.connexion(&adresse, faux).await.unwrap_err();
            assert_eq!(refus.code, Some(CodeErreur::IdentifiantsRefuses));
            assert!(!client.session_gardee());

            client.connexion(&adresse, identifiants(1)).await.unwrap();
            assert!(client.session_gardee() && client.session_durable());
            assert!(matches!(nouvelles.next().await, Some(Nouvelle::Etat(e)) if e.moi.0 == 1));
            assert!(matches!(nouvelles.next().await, Some(Nouvelle::Liaison(Liaison::EnLigne))));
            let message = client.envoyer_message(SALON, envoi(1)).await.unwrap();
            assert!(matches!(
                nouvelles.next().await,
                Some(Nouvelle::Evenement(ContenuEvenement::MessageCree { message: recu }))
                    if recu == message
            ));
            drop(client);
            while nouvelles.next().await.is_some() {}
        });
    })
    .join()
    .unwrap();
}

/// Envois et réceptions pendant que toutes les connexions meurent au hasard.
#[tokio::test(flavor = "multi_thread")]
async fn coupures_aleatoires_sans_perte_ni_doublon() {
    const NOMBRE: usize = 1000;
    let banc = Banc::new().await;
    let (client, mut nouvelles) = banc.connecte(1).await;
    banc.mode.send_replace(Mode::Coupures);

    let ecrivain = tokio::spawn({
        let client = client.clone();
        async move {
            for n in 0..NOMBRE {
                // Comme la personne qui appuie sur « Réessayer » : la même clé.
                while client.envoyer_message(SALON, envoi(n)).await.is_err() {}
            }
        }
    });
    let mut recus = Vec::new();
    let mut coupures = 0;
    let debut = Instant::now();
    while recus.len() < NOMBRE {
        assert!(debut.elapsed() < LIMITE, "{} reçus", recus.len());
        match suivante(&mut nouvelles).await {
            Nouvelle::Evenement(ContenuEvenement::MessageCree { message }) => {
                recus.push(message.texte);
            }
            Nouvelle::Liaison(Liaison::Reconnexion) => coupures += 1,
            Nouvelle::Etat(_) => panic!("la reprise suffit, sans nouvel état"),
            _ => {}
        }
    }
    ecrivain.await.unwrap();
    let attendus: Vec<_> = (0..NOMBRE).map(|n| format!("message {n}")).collect();
    assert_eq!(recus, attendus);
    assert_eq!(banc.faux.donnees.lock().unwrap().messages.len(), NOMBRE);
    assert!(coupures > 10, "{coupures} coupures seulement");
    eprintln!("{NOMBRE} messages à travers {coupures} coupures");
    sleep(Duration::from_millis(300)).await;
    while let Ok(nouvelle) = nouvelles.try_recv() {
        assert!(!matches!(nouvelle, Nouvelle::Evenement(_)), "doublon");
    }
}

/// Le serveur oublie parfois la suite : l'état complet et la page récente la remplacent.
#[tokio::test(flavor = "multi_thread")]
async fn resynchronisation_sans_perte_ni_doublon() {
    const NOMBRE: usize = 200;
    let banc = Banc::new().await;
    let (client, mut nouvelles) = banc.connecte(1).await;
    banc.mode.send_replace(Mode::Coupures);
    let faux = banc.faux.clone();
    tokio::spawn(async move {
        for n in 0..NOMBRE {
            faux.poster(envoi(n), 2);
            if n % 20 == 0 {
                faux.conserve_depuis.store(*faux.dernier.borrow(), Ordering::Relaxed);
            }
            sleep(Duration::from_millis(3)).await;
        }
    });
    let mut affiches = BTreeMap::new();
    let mut etats = 0;
    let debut = Instant::now();
    while affiches.len() < NOMBRE {
        assert!(debut.elapsed() < LIMITE, "{} affichés", affiches.len());
        match suivante(&mut nouvelles).await {
            Nouvelle::Etat(_) => {
                etats += 1;
                affiches.clear();
                let page = loop {
                    if let Ok(page) = client.messages(SALON, None, 1000).await {
                        break page;
                    }
                };
                affiches.extend(page.messages.into_iter().map(|m| (m.id, m.texte)));
            }
            Nouvelle::Evenement(ContenuEvenement::MessageCree { message }) => {
                affiches.insert(message.id, message.texte);
            }
            _ => {}
        }
    }
    assert!(etats > 0, "aucune resynchronisation");
    assert!(affiches.into_values().eq((0..NOMBRE).map(|n| format!("message {n}"))));
}

#[tokio::test(flavor = "multi_thread")]
async fn reseau_muet_detecte_par_le_ping() {
    let banc = Banc::new().await;
    let (client, mut nouvelles) = banc.connecte(1).await;
    // Le ping garde la liaison ouverte quand tout va bien.
    sleep(Duration::from_millis(700)).await;
    assert!(nouvelles.try_recv().is_err(), "liaison instable");

    banc.mode.send_replace(Mode::Muet);
    jusqua(&mut nouvelles, |n| matches!(n, Nouvelle::Liaison(Liaison::Reconnexion))).await;
    let pendant = EtatVocal { micro_coupe: true, ..Default::default() };
    client.signaler(MessageClient::EntrainDEcrire { salon: SALON });
    client.signaler(MessageClient::EtatVocal { etat: EtatVocal::default() });
    client.signaler(MessageClient::EtatVocal { etat: pendant });
    banc.faux.poster(envoi(1), 2);
    banc.mode.send_replace(Mode::Normal);
    en_ligne(&mut nouvelles).await;
    jusqua(&mut nouvelles, |n| matches!(n, Nouvelle::Evenement(_))).await;
    bientot(|| !banc.faux.donnees.lock().unwrap().recus.is_empty()).await;
    sleep(Duration::from_millis(50)).await;
    let recus = std::mem::take(&mut banc.faux.donnees.lock().unwrap().recus);
    assert!(
        matches!(&recus[..], [MessageClient::EtatVocal { etat }] if *etat == pendant),
        "{recus:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn jeton_revoque() {
    let banc = Banc::new().await;
    // Vu par le WebSocket.
    let (client, mut nouvelles) = banc.connecte(1).await;
    banc.faux.revoquer();
    jusqua(&mut nouvelles, |n| matches!(n, Nouvelle::SessionPerdue)).await;
    assert!(!client.session_gardee());
    bientot(|| banc.comptes() == 0 && banc.trousseau.secrets.lock().unwrap().is_empty()).await;

    // Vu par une requête, une seule fois.
    client.connexion(&banc.adresse, identifiants(1)).await.unwrap();
    en_ligne(&mut nouvelles).await;
    banc.faux.donnees.lock().unwrap().jetons.clear();
    let refus = client.messages(SALON, None, 50).await.unwrap_err();
    assert_eq!(refus.code, Some(CodeErreur::NonConnecte));
    assert!(!client.session_gardee());
    jusqua(&mut nouvelles, |n| matches!(n, Nouvelle::SessionPerdue)).await;
    sleep(Duration::from_millis(100)).await;
    assert!(nouvelles.try_recv().is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn ouverture_hors_ligne_puis_deconnexion() {
    let banc = Banc::new().await;
    let (client, mut nouvelles) = banc.connecte(1).await;
    for n in 0..5 {
        banc.faux.poster(envoi(n), 2);
    }
    let salon = Salon {
        id: IdSalon(9),
        serveur: IdServeur(1),
        nom: "créé après".into(),
        genre: GenreSalon::Texte,
        position: 1,
        categorie: None,
        reserve_a: None,
        places: None,
    };
    let change = ContenuEvenement::SalonChange { salon: salon.clone() };
    banc.faux.publier(&mut banc.faux.donnees.lock().unwrap(), change);
    jusqua(&mut nouvelles, |n| {
        matches!(n, Nouvelle::Evenement(ContenuEvenement::SalonChange { .. }))
    })
    .await;
    assert_eq!(client.messages(SALON, None, 3).await.unwrap().messages.len(), 3);
    banc.faux.poster(envoi(5), 2);
    jusqua(&mut nouvelles, |n| matches!(n, Nouvelle::Evenement(_))).await;
    drop(client);
    while nouvelles.next().await.is_some() {}

    banc.mode.send_replace(Mode::Eteint);
    let debut = Instant::now();
    let (client, mut nouvelles) = banc.client();
    assert!(client.session_gardee());
    let Nouvelle::Etat(etat) = suivante(&mut nouvelles).await else { panic!("état attendu") };
    eprintln!("ouverture hors ligne en {:?}", debut.elapsed());
    assert!(etat.salons.contains(&salon));
    assert!(etat.vocaux.is_empty());
    assert_eq!(etat.utilisateurs[0].presence, Presence::HorsLigne);
    let page = client.messages(SALON, None, 50).await.unwrap();
    let ids: Vec<_> = page.messages.iter().map(|m| m.id.0).collect();
    assert_eq!(ids, [1, 2, 3, 4, 5, 6]);
    let page = client.messages(SALON, Some(IdMessage(5)), 2).await.unwrap();
    assert_eq!(page.messages.iter().map(|m| m.id.0).collect::<Vec<_>>(), [3, 4]);
    jusqua(&mut nouvelles, |n| matches!(n, Nouvelle::Liaison(Liaison::Reconnexion))).await;

    // Le serveur revient : l'état frais remplace celui du cache.
    banc.mode.send_replace(Mode::Normal);
    jusqua(&mut nouvelles, |n| matches!(n, Nouvelle::Etat(e) if !e.vocaux.is_empty())).await;
    en_ligne(&mut nouvelles).await;

    client.deconnexion().await.unwrap();
    assert!(!client.session_gardee());
    assert_eq!(banc.comptes(), 0);
    assert!(banc.trousseau.secrets.lock().unwrap().is_empty());
    assert_eq!(banc.faux.donnees.lock().unwrap().sessions_fermees, 1);
    drop(client);
    assert!(!banc.client().0.session_gardee());
}

#[tokio::test(flavor = "multi_thread")]
async fn deux_comptes_ne_se_melangent_pas() {
    let banc = Banc::new().await;
    let (client, mut nouvelles) = banc.connecte(1).await;
    banc.faux.poster(envoi(1), 1);
    client.messages(SALON, None, 50).await.unwrap();
    client.connexion(&banc.adresse, identifiants(2)).await.unwrap();
    jusqua(&mut nouvelles, |n| matches!(n, Nouvelle::Etat(e) if e.moi.0 == 2)).await;
    en_ligne(&mut nouvelles).await;
    assert_eq!(banc.comptes(), 1);
    banc.mode.send_replace(Mode::Eteint);
    assert!(client.messages(SALON, None, 50).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn trousseau_absent() {
    let banc = Banc::new().await;
    banc.trousseau.absent.store(true, Ordering::Relaxed);
    let (client, nouvelles) = banc.connecte(1).await;
    assert!(client.session_gardee());
    assert!(!client.session_durable());
    drop((client, nouvelles));
    // Rien à reprendre, et le cache orphelin disparaît.
    let (client, _nouvelles) = banc.client();
    assert!(!client.session_gardee());
    bientot(|| banc.comptes() == 0).await;
}

/// Un trousseau fermé un instant ne détruit pas la session gardée.
#[tokio::test(flavor = "multi_thread")]
async fn trousseau_ferme_au_demarrage() {
    let banc = Banc::new().await;
    drop(banc.connecte(1).await);
    banc.trousseau.absent.store(true, Ordering::Relaxed);
    let (client, mut nouvelles) = banc.client();
    jusqua(&mut nouvelles, |n| matches!(n, Nouvelle::SessionPerdue)).await;
    assert!(!client.session_gardee());
    drop(client);
    banc.trousseau.absent.store(false, Ordering::Relaxed);
    let (client, mut nouvelles) = banc.client();
    assert!(client.session_gardee());
    en_ligne(&mut nouvelles).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn version_incompatible() {
    let banc = Banc::new().await;
    banc.faux.trop_recent.store(true, Ordering::Relaxed);
    let (client, mut nouvelles) = banc.client();
    client.connexion(&banc.adresse, identifiants(1)).await.unwrap();
    jusqua(&mut nouvelles, |n| matches!(n, Nouvelle::Liaison(Liaison::VersionIncompatible))).await;
    assert!(client.session_gardee());
    let refus = client.messages(SALON, None, 50).await.unwrap_err();
    assert_eq!(refus.code, Some(CodeErreur::VersionIncompatible));
    banc.faux.trop_recent.store(false, Ordering::Relaxed);
    en_ligne(&mut nouvelles).await;

    // Le serveur se met à jour pendant que l'application tourne : le refus vient du Bonjour.
    banc.faux.trop_recent.store(true, Ordering::Relaxed);
    banc.mode.send_replace(Mode::Eteint);
    jusqua(&mut nouvelles, |n| matches!(n, Nouvelle::Liaison(Liaison::Reconnexion))).await;
    banc.mode.send_replace(Mode::Normal);
    jusqua(&mut nouvelles, |n| matches!(n, Nouvelle::Liaison(Liaison::VersionIncompatible))).await;
    banc.faux.trop_recent.store(false, Ordering::Relaxed);
    en_ligne(&mut nouvelles).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn les_essais_sont_annonces() {
    let banc = Banc::new().await;
    let (_client, mut nouvelles) = banc.connecte(1).await;
    banc.mode.send_replace(Mode::Eteint);
    let mut essais = Vec::new();
    while essais.len() < 3 {
        if let Nouvelle::ProchainEssai { essai, delai } = suivante(&mut nouvelles).await {
            // `reprise_max` du banc.
            assert!(!delai.is_zero() && delai <= Duration::from_millis(40), "{delai:?}");
            essais.push(essai);
        }
    }
    assert_eq!(essais, [1, 2, 3]);
}

/// L'application est à jour avant le serveur : c'est la version, pas une coupure.
#[tokio::test(flavor = "multi_thread")]
async fn serveur_trop_ancien() {
    let banc = Banc::new().await;
    banc.faux.trop_ancien.store(true, Ordering::Relaxed);
    let (client, mut nouvelles) = banc.client();
    client.connexion(&banc.adresse, identifiants(1)).await.unwrap();
    let Nouvelle::Liaison(liaison) = suivante(&mut nouvelles).await else { panic!("liaison") };
    assert_eq!(liaison, Liaison::VersionIncompatible);
    let Nouvelle::VersionRefusee(qui) = suivante(&mut nouvelles).await else { panic!("raison") };
    assert!(qui.starts_with("Ce serveur est plus ancien"), "{qui}");
    banc.faux.trop_ancien.store(false, Ordering::Relaxed);
    en_ligne(&mut nouvelles).await;
}

/// Un cache écrit par l'Alpha 0.5 n'empêche pas l'ouverture, même sans réseau.
#[tokio::test(flavor = "multi_thread")]
async fn cache_de_l_alpha_0_5() {
    let banc = Banc::new().await;
    let (client, mut nouvelles) = banc.connecte(1).await;
    banc.faux.poster(envoi(0), 2);
    jusqua(&mut nouvelles, |n| matches!(n, Nouvelle::Evenement(_))).await;
    assert_eq!(client.messages(SALON, None, 50).await.unwrap().messages.len(), 1);
    drop(client);
    while nouvelles.next().await.is_some() {}

    // Le créateur ne se propose pas depuis le cache : la réponse vient du serveur.
    banc.mode.send_replace(Mode::Eteint);
    let (client, mut nouvelles) = banc.client();
    let Nouvelle::Etat(etat) = suivante(&mut nouvelles).await else { panic!("état attendu") };
    assert!(!etat.bonhomme_converti);
    drop(client);
    while nouvelles.next().await.is_some() {}

    let compte = std::fs::read_dir(&banc.dossier).unwrap().next().unwrap().unwrap().path();
    let mut sql =
        SqliteConnectOptions::new().filename(compte.join("cache.sqlite")).connect().await.unwrap();
    sqlx::query("UPDATE etat SET json = json_set(json, '$.utilisateurs[0].bonhomme', json(?))")
        .bind(ancien_bonhomme().to_string())
        .execute(&mut sql)
        .await
        .unwrap();
    sql.close().await.unwrap();

    let (client, mut nouvelles) = banc.client();
    assert!(client.session_gardee());
    let premiere = suivante(&mut nouvelles).await;
    assert!(matches!(premiere, Nouvelle::Liaison(Liaison::Reconnexion)), "{premiere:?}");
    assert_eq!(client.messages(SALON, None, 50).await.unwrap().messages.len(), 1);
    banc.mode.send_replace(Mode::Normal);
    jusqua(&mut nouvelles, |n| matches!(n, Nouvelle::Etat(e) if e.bonhomme_converti)).await;
    en_ligne(&mut nouvelles).await;
}

/// Un geste part tout de suite. Fait pendant une coupure, il est périmé.
#[tokio::test(flavor = "multi_thread")]
async fn gestes() {
    let banc = Banc::new().await;
    let (client, mut nouvelles) = banc.connecte(1).await;
    let recus = || {
        let donnees = banc.faux.donnees.lock().unwrap();
        let gestes = donnees.recus.iter().filter_map(|m| match m {
            MessageClient::Geste { geste } => Some(*geste),
            _ => None,
        });
        gestes.collect::<Vec<_>>()
    };
    client.signaler(MessageClient::Geste { geste: Geste::Danse });
    bientot(|| recus() == [Geste::Danse]).await;
    banc.mode.send_replace(Mode::Eteint);
    jusqua(&mut nouvelles, |n| matches!(n, Nouvelle::Liaison(Liaison::Reconnexion))).await;
    client.signaler(MessageClient::Geste { geste: Geste::Rire });
    banc.mode.send_replace(Mode::Normal);
    en_ligne(&mut nouvelles).await;
    client.signaler(MessageClient::Geste { geste: Geste::Gg });
    bientot(|| recus().len() == 2).await;
    assert_eq!(recus(), [Geste::Danse, Geste::Gg]);
}

#[tokio::test(flavor = "multi_thread")]
async fn fichiers() {
    let banc = Banc::new().await;
    let (client, _nouvelles) = banc.connecte(1).await;
    let empreinte: String =
        Sha256::digest(&banc.faux.fichier).iter().map(|o| format!("{o:02x}")).collect();
    let id = IdFichier(empreinte);
    assert_eq!(&*client.fichier(&id).await.unwrap(), &banc.faux.fichier[..]);
    let compte = std::fs::read_dir(&banc.dossier).unwrap().next().unwrap().unwrap().path();
    let copie = compte.join("fichiers").join(&id.0);
    std::fs::write(&copie, b"copie incomplete").unwrap();
    assert_eq!(&*client.fichier(&id).await.unwrap(), &banc.faux.fichier[..]);
    assert!(client.fichier(&IdFichier("0".repeat(64))).await.is_err(), "contenu abîmé accepté");
    for mauvais in ["", "../../../etc/passwd", &format!("../{}", "a".repeat(61))] {
        let refus = client.fichier(&IdFichier(mauvais.into())).await.unwrap_err();
        assert_eq!(refus.code, Some(CodeErreur::Invalide));
    }
    banc.mode.send_replace(Mode::Eteint);
    assert_eq!(&*client.fichier(&id).await.unwrap(), &banc.faux.fichier[..]);
    let trop_gros = client.envoyer_fichier("film.mp4", vec![0; (25 << 20) + 1]).await;
    assert_eq!(trop_gros.unwrap_err().code, Some(CodeErreur::TropGros));
}

#[tokio::test(flavor = "multi_thread")]
async fn gifs_en_direct() {
    let mut banc = Banc::new().await;
    let (klipy, recues) = faux_klipy().await;
    banc.klipy = klipy.into();
    let (client, _nouvelles) = banc.connecte(1).await;

    // La publicité et l'adresse étrangère disparaissent, l'ordre et les adresses restent.
    let page = client.gifs(" Chat  DANSE", 1).await.unwrap();
    let gif = |description: &str| Gif {
        adresse: "https://static.klipy.com/bon.gif?a=1&b=%20".into(),
        apercu: "https://static2.klipy.com/petit.gif".into(),
        description: description.into(),
        largeur: 220,
        hauteur: 120,
    };
    assert_eq!(page.gifs, [gif("Chat qui danse"), gif("")]);
    assert!(page.reste_apres);
    // Déjà connue, jusqu'à la fin de la session.
    assert_eq!(client.gifs("chat danse", 1).await.unwrap(), page);
    assert_eq!(recues.lock().unwrap().len(), 1);
    client.gifs("chat danse", 2).await.unwrap();
    client.gifs("", 1).await.unwrap();
    assert_eq!(
        client.gifs(&"x".repeat(101), 1).await.unwrap_err().code,
        Some(CodeErreur::Invalide)
    );
    assert_eq!(&*client.image_gif(&page.gifs[0].adresse).await.unwrap(), petit_gif());
    assert_eq!(banc.faux.donnees.lock().unwrap().cles_demandees, 1);

    let recues = recues.lock().unwrap().clone();
    assert_eq!(recues.len(), 4);
    assert!(recues[0].0.starts_with(&format!("/api/v1/{CLE_KLIPY}/gifs/search?")));
    for attendu in ["q=chat+danse", "locale=fr_FR", "content_filter=medium", "page=1"] {
        assert!(recues[0].0.contains(attendu), "{}", recues[0].0);
    }
    assert!(recues[2].0.contains("/gifs/trending?") && !recues[2].0.contains("q="));
    assert_eq!(recues[3].0, "/bon.gif?a=1&b=%20");
    // Rien d'une personne ni de son ordinateur.
    for (adresse, entetes) in &recues {
        let tout = format!("{adresse}{entetes}").to_lowercase();
        for interdit in [
            "customer",
            "personne1",
            "jeton",
            "authorization",
            "cookie",
            "referer",
            "linux",
            "windows",
        ] {
            assert!(!tout.contains(interdit), "{interdit} : {tout}");
        }
    }

    // Rien sur le disque : ni image, ni recherche, ni clé.
    let mut dossiers = vec![banc.dossier.clone()];
    while let Some(dossier) = dossiers.pop() {
        for entree in std::fs::read_dir(dossier).unwrap() {
            let chemin = entree.unwrap().path();
            if chemin.is_dir() {
                dossiers.push(chemin);
                continue;
            }
            let octets = std::fs::read(&chemin).unwrap();
            for interdit in [&b"GIF89a"[..], CLE_KLIPY.as_bytes(), b"klipy.com"] {
                assert!(!octets.windows(interdit.len()).any(|o| o == interdit), "{chemin:?}");
            }
        }
    }
}

/// Garde tout ce qui s'écrit dans le journal.
#[derive(Clone, Default)]
struct Journal(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Journal {
    fn write(&mut self, octets: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(octets);
        Ok(octets.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Sur un seul fil : le journal de l'essai ne suit que le sien.
#[tokio::test]
async fn gifs_refuses_sans_montrer_la_cle() {
    let journal = Journal::default();
    let ecrit = journal.clone();
    let abonne = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || ecrit.clone())
        .finish();
    let _journal = tracing::subscriber::set_default(abonne);
    let (client, recues) = faux_klipy().await;
    let klipy = Klipy { client: client.into() };
    let cle = Secret(CLE_KLIPY.into());

    for (texte, code) in [
        ("panne", None),
        ("html", None),
        ("cle", Some(CodeErreur::PasDisponible)),
        ("vite", Some(CodeErreur::TropRapide)),
    ] {
        let echec = klipy.chercher(&cle, texte, 1).await.unwrap_err();
        assert_eq!(echec.code, code, "{echec}");
        assert!(!format!("{echec:?}").contains(CLE_KLIPY));
    }
    for (nom, code) in [
        ("faux.gif", None),
        ("large.gif", None),
        ("detour.gif", None),
        ("sans-fin.gif", None),
        ("absent.gif", Some(CodeErreur::Introuvable)),
    ] {
        let echec = klipy.image(&format!("https://static.klipy.com/{nom}")).await.unwrap_err();
        assert_eq!(echec.code, code, "{nom} : {echec}");
    }
    let avant = recues.lock().unwrap().len();
    for ailleurs in ["https://exemple.fr/a.gif", "http://static.klipy.com/bon.gif", "file:///a"] {
        let echec = klipy.image(ailleurs).await.unwrap_err();
        assert_eq!(echec.code, Some(CodeErreur::Invalide));
    }
    assert_eq!(recues.lock().unwrap().len(), avant);

    // Injoignable, puis un certificat que personne n'a signé.
    let (ecoute, libre) = ecouter().await;
    drop(ecoute);
    let (tls, _) = chiffrement(&["api.klipy.com"]);
    let (ecoute, faussaire) = ecouter().await;
    let ecoute = EcouteTls(ecoute, Arc::new(tls).into());
    tokio::spawn(async { axum::serve(ecoute, Router::new()).await.unwrap() });
    for adresse in [libre, faussaire] {
        let client = gifs::reglages().resolve("api.klipy.com", adresse).build().unwrap();
        let klipy = Klipy { client: client.into() };
        let echec = klipy.chercher(&cle, "confidentiel", 1).await.unwrap_err();
        assert!(echec.code.is_none() && !format!("{echec:?}").contains(CLE_KLIPY), "{echec}");
    }
    let journal = String::from_utf8(journal.0.lock().unwrap().clone()).unwrap();
    assert!(journal.contains("KLIPY : error sending request"), "{journal}");
    assert!(!journal.contains(CLE_KLIPY) && !journal.contains("confidentiel"), "{journal}");
}

#[tokio::test(flavor = "multi_thread")]
async fn pannes_expliquees() {
    let banc = Banc::new().await;
    let (client, _nouvelles) = banc.client();
    let echec = async |adresse: &str, code: &str| -> Echec {
        let echec = client.apercu_invitation(adresse, code).await.unwrap_err();
        eprintln!("{code} : {echec}");
        echec
    };
    for (code, attendu) in [
        ("illisible", "illisible"),
        ("geante", "trop grosse"),
        ("sans-fin", "trop grosse"),
        ("lente", "trop de temps"),
        ("ailleurs", "renvoie vers une autre"),
        ("tunnel", "éteint"),
        ("inconnue", "illisible"),
    ] {
        let echec = echec(&banc.adresse, code).await;
        assert!(echec.message.contains(attendu) && echec.code.is_none(), "{code} : {echec}");
    }
    let echec_dns = echec("ondcord.invalid", "dns").await;
    assert!(echec_dns.message.contains("introuvable"), "{echec_dns}");

    let (ecoute, libre) = ecouter().await;
    drop(ecoute);
    let refuse = echec(&libre.to_string(), "port fermé").await;
    // Windows insiste 2 s sur un port fermé : le délai court de l'essai passe avant.
    let lent = cfg!(windows) && refuse.message.contains("trop de temps");
    assert!(refuse.message.contains("éteint") || lent, "{refuse}");

    // Un certificat que personne n'a signé.
    let (tls, _) = chiffrement(&["localhost"]);
    let (ecoute, adresse) = ecouter().await;
    tokio::spawn(async move {
        let accepteur = tokio_rustls::TlsAcceptor::from(Arc::new(tls));
        while let Ok((flux, _)) = ecoute.accept().await {
            assert!(accepteur.accept(flux).await.is_err(), "certificat accepté");
        }
    });
    let inconnu = echec(&format!("https://localhost:{}", adresse.port()), "certificat").await;
    assert!(inconnu.message.contains("certificat"), "{inconnu}");
}
