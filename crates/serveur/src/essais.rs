//! Essais sur le vrai routeur et la vraie base. LiveKit manque : ses webhooks sont signés ici.

use crate::{
    Etat, admin, application,
    base::{maintenant, texte},
    comptes, direct,
    limites::hacher_maintenant,
    reglages::Reglages,
};
use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use base64::prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD, Engine};
use client_reseau::{Client, Liaison, Nouvelle, Trousseau};
use futures_util::{SinkExt, StreamExt, stream::BoxStream};
use hmac::{Hmac, KeyInit, Mac};
use livekit_api::access_token::{AccessToken, Claims, TokenVerifier};
use protocole::*;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::Message as Trame;
use tower::ServiceExt;

mod inscription;
mod migration;
mod personnes;
mod salons;
mod v8;

const CODE: &str = "code-de-test-0123456789";
const SECRET: &str = "secret-de-test-0123456789-0123456789";

fn variable(nom: &str) -> Option<String> {
    let valeur = match nom {
        "ONDCORD_CODE_ACCES" => CODE,
        "LIVEKIT_URL_PUBLIQUE" => "wss://voix.exemple.fr",
        "LIVEKIT_CLE" => "ondcord",
        "LIVEKIT_SECRET" => SECRET,
        // Personne n'écoute là : les expulsions échouent sans bloquer.
        "LIVEKIT_URL_INTERNE" => "http://127.0.0.1:9",
        _ => return None,
    };
    Some(valeur.into())
}

struct Essai {
    etat: Arc<Etat>,
    routes: Router,
    donnees: PathBuf,
}

impl Drop for Essai {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.donnees);
    }
}

#[derive(Clone)]
struct Personne {
    id: i64,
    jeton: String,
}

type Reponse = (StatusCode, Value);

/// Une seconde de note tenue.
const SON: &[u8] = include_bytes!("../essais/son.mp3");

fn infos_son() -> Value {
    json!({"nom": "Fanfare", "icone": "music-note", "couleur": "ciel", "debut_ms": 0, "fin_ms": 500})
}

fn reglage(genre: &str, id: i64) -> Value {
    json!({"cible": {"type": genre, "id": id}, "niveau": "mentions", "silence_jusqu_a": null,
        "ignorer_tous": false})
}

fn lu<T: DeserializeOwned>(reponse: Reponse) -> T {
    assert!(reponse.0.is_success(), "{reponse:?}");
    serde_json::from_value(reponse.1).unwrap()
}

fn refuse(reponse: Reponse, code: CodeErreur) {
    assert_eq!(reponse.0.as_u16(), code.statut_http(), "{reponse:?}");
    assert_eq!(serde_json::from_value::<Erreur>(reponse.1).unwrap().code, code);
}

fn reussi(reponse: Reponse) {
    assert!(reponse.0.is_success(), "{reponse:?}");
}

impl Essai {
    async fn nouveau() -> Self {
        Self::avec(variable).await
    }

    async fn avec(variable: impl Fn(&str) -> Option<String>) -> Self {
        // Montre le journal du serveur quand un essai échoue.
        let _ = tracing_subscriber::fmt().with_test_writer().try_init();
        let alea = crate::limites::hexa(&crate::limites::alea::<8>().unwrap());
        let donnees = std::env::temp_dir().join(format!("ondcord-essai-{alea}"));
        let mut reglages = Reglages::lire(variable).unwrap();
        reglages.donnees = donnees.clone();
        reglages.libre_min = 0;
        let etat = Etat::ouvrir(reglages).await.unwrap();
        Self { routes: application(etat.clone()).unwrap(), etat, donnees }
    }

    async fn personne(&self, pseudo: &str) -> Personne {
        let mut a = self.etat.base.ecrire().await.unwrap();
        let id = comptes::creer(&mut a, pseudo, "inutilisable", None).await.unwrap();
        let session = comptes::ouvrir_session(&mut a, id).await.unwrap();
        a.valider().await.unwrap();
        Personne { id, jeton: session.jeton.0 }
    }

    async fn brut(
        &self,
        methode: Method,
        chemin: &str,
        jeton: &str,
        corps: Vec<u8>,
    ) -> (StatusCode, Vec<u8>) {
        let requete = Request::builder()
            .method(methode)
            .uri(format!("/api/v1{chemin}"))
            .header(protocole::ENTETE_VERSION, VERSION)
            .header(header::AUTHORIZATION, format!("Bearer {jeton}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(corps))
            .unwrap();
        let reponse = self.routes.clone().oneshot(requete).await.unwrap();
        let statut = reponse.status();
        let octets = axum::body::to_bytes(reponse.into_body(), usize::MAX).await.unwrap();
        (statut, octets.to_vec())
    }

    async fn jeton(&self, methode: &str, chemin: &str, jeton: &str, corps: Value) -> Reponse {
        let methode = methode.parse().unwrap();
        let (statut, octets) = self.brut(methode, chemin, jeton, corps.to_string().into()).await;
        (statut, serde_json::from_slice(&octets).unwrap_or(Value::Null))
    }

    async fn faire(&self, qui: &Personne, methode: &str, chemin: &str, corps: Value) -> Reponse {
        self.jeton(methode, chemin, &qui.jeton, corps).await
    }

    async fn lire<T: DeserializeOwned>(&self, qui: &Personne, chemin: &str) -> T {
        lu(self.faire(qui, "GET", chemin, Value::Null).await)
    }

    async fn etat_de(&self, qui: &Personne) -> EtatComplet {
        self.lire(qui, "/etat").await
    }

    /// Un serveur, son salon texte et son salon vocal.
    async fn serveur(&self, qui: &Personne) -> (i64, i64, i64) {
        let demande =
            json!({"nom": "Raclette", "image": "fromage", "ambiance": "cassis", "inviter": []});
        let serveur: Serveur = lu(self.faire(qui, "POST", "/serveurs", demande).await);
        let salons = self.etat_de(qui).await.salons;
        let ici = |texte| {
            let salon = salons
                .iter()
                .find(|s| s.serveur == serveur.id && (s.genre == GenreSalon::Texte) == texte);
            salon.unwrap().id.0
        };
        (serveur.id.0, ici(true), ici(false))
    }

    async fn inviter(&self, par: &Personne, serveur: i64, qui: &Personne) {
        let demande = json!({"utilisations": 1, "duree_s": 60});
        let chemin = format!("/serveurs/{serveur}/invitations");
        let invitation: Invitation = lu(self.faire(par, "POST", &chemin, demande).await);
        let chemin = format!("/invitations/{}", invitation.code);
        reussi(self.faire(qui, "POST", &chemin, Value::Null).await);
    }

    async fn ajouter_son(
        &self,
        qui: &Personne,
        serveur: i64,
        infos: Value,
        fichier: Vec<u8>,
    ) -> Reponse {
        let mut corps =
            format!("--limite\r\nContent-Disposition: form-data; name=\"infos\"\r\n\r\n{infos}\r\n--limite\r\nContent-Disposition: form-data; name=\"fichier\"; filename=\"son\"\r\n\r\n")
                .into_bytes();
        corps.extend(fichier);
        corps.extend(b"\r\n--limite--\r\n");
        let requete = Request::post(format!("/api/v1/serveurs/{serveur}/sons"))
            .header(protocole::ENTETE_VERSION, VERSION)
            .header(header::AUTHORIZATION, format!("Bearer {}", qui.jeton))
            .header(header::CONTENT_TYPE, "multipart/form-data; boundary=limite")
            .body(Body::from(corps))
            .unwrap();
        let reponse = self.routes.clone().oneshot(requete).await.unwrap();
        let statut = reponse.status();
        let octets = axum::body::to_bytes(reponse.into_body(), usize::MAX).await.unwrap();
        (statut, serde_json::from_slice(&octets).unwrap())
    }

    async fn coller(&self, qui: &Personne, serveur: i64, nom: &str, image: Vec<u8>) -> Reponse {
        let chemin = format!("/serveurs/{serveur}/autocollants?nom={nom}");
        let (statut, corps) = self.brut(Method::POST, &chemin, &qui.jeton, image).await;
        (statut, serde_json::from_slice(&corps).unwrap())
    }

    async fn ecrire(&self, qui: &Personne, salon: i64, cle: &str, texte: &str) -> Reponse {
        let demande = json!({"cle": cle, "texte": texte, "reponse_a": null, "pieces_jointes": []});
        self.faire(qui, "POST", &format!("/salons/{salon}/messages"), demande).await
    }

    async fn amis(&self, a: &Personne, b: &Personne, pseudo_b: &str) {
        reussi(self.faire(a, "POST", "/amis", json!({"pseudo": pseudo_b})).await);
        reussi(self.faire(b, "PUT", &format!("/amis/{}", a.id), Value::Null).await);
    }

    async fn webhook(&self, genre: &str, salon: &str, qui: i64, sid: &str, depuis: i64) {
        let corps = json!({
            "event": genre, "id": "EV_1", "createdAt": "1", "room": {"name": salon},
            "participant": {"identity": qui.to_string(), "sid": sid, "joinedAtMs": depuis.to_string()},
        })
        .to_string();
        let signature = signer(SECRET, &corps, Duration::from_secs(60));
        assert_eq!(self.signe(&corps, Some(&signature)).await, StatusCode::OK);
    }

    async fn signe(&self, corps: &str, signature: Option<&str>) -> StatusCode {
        let mut requete = Request::post("/webhooks/livekit");
        if let Some(signature) = signature {
            requete = requete.header(header::AUTHORIZATION, signature);
        }
        let requete = requete.body(Body::from(corps.to_owned())).unwrap();
        self.routes.clone().oneshot(requete).await.unwrap().status()
    }

    /// Trois jours et deux ménages plus tard.
    async fn vieillir(&self) {
        let mut a = self.etat.base.ecrire().await.unwrap();
        sqlx::query("UPDATE envois SET envoye_le = 0").execute(&mut *a).await.unwrap();
        a.valider().await.unwrap();
        for _ in 0..2 {
            for f in fs::read_dir(self.donnees.join("fichiers")).unwrap().flatten() {
                let vieux = std::time::SystemTime::now() - Duration::from_secs(3 * 24 * 3600);
                fs::File::open(f.path()).unwrap().set_modified(vieux).unwrap();
            }
            crate::nettoyer(&self.etat).await.unwrap();
        }
    }

    /// Les fichiers sur le disque.
    fn ranges(&self) -> Vec<String> {
        let dossier = fs::read_dir(self.donnees.join("fichiers")).unwrap();
        let mut noms: Vec<_> =
            dossier.map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        noms.sort();
        noms
    }

    /// Sert les mêmes routes sur un vrai port, pour les WebSockets.
    async fn adresse(&self) -> String {
        let ecoute = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let adresse = ecoute.local_addr().unwrap();
        let routes = self.routes.clone();
        tokio::spawn(crate::ecouter(ecoute, routes));
        format!("ws://{adresse}/api/v1/ws")
    }
}

fn signer(secret: &str, corps: &str, validite: Duration) -> String {
    AccessToken::with_api_key("ondcord", secret)
        .with_ttl(validite)
        .with_sha256(&BASE64_STANDARD.encode(Sha256::digest(corps)))
        .to_jwt()
        .unwrap()
}

struct Direct(
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
);

impl Direct {
    async fn ouvrir(adresse: &str, jeton: &str, dernier: Option<u64>) -> Self {
        let (prise, _) = tokio_tungstenite::connect_async(adresse).await.unwrap();
        let mut direct = Self(prise);
        let bonjour = json!({"type": "bonjour", "version": VERSION, "jeton": jeton, "dernier_evenement": dernier});
        direct.envoyer(bonjour).await;
        direct
    }

    async fn envoyer(&mut self, message: Value) {
        self.0.send(Trame::Text(message.to_string().into())).await.unwrap();
    }

    /// Rien si la connexion se ferme, ou si rien n'arrive en une seconde.
    async fn recevoir(&mut self) -> Option<MessageServeur> {
        loop {
            let trame =
                tokio::time::timeout(Duration::from_secs(1), self.0.next()).await.ok()??;
            match trame.ok()? {
                Trame::Text(texte) => return Some(serde_json::from_str(&texte).unwrap()),
                Trame::Close(_) => return None,
                _ => {}
            }
        }
    }

    async fn evenements(&mut self) -> Vec<Evenement> {
        let mut recus = Vec::new();
        while let Some(message) = self.recevoir().await {
            match message {
                MessageServeur::Evenement(e) => recus.push(e),
                MessageServeur::Bienvenue => {}
                autre => panic!("{autre:?}"),
            }
        }
        assert!(recus.is_sorted_by_key(|e| e.numero));
        recus
    }
}

#[test]
fn refuse_de_demarrer_sans_reglages_surs() {
    assert!(Reglages::lire(|n| variable(n).filter(|_| n != "ONDCORD_CODE_ACCES")).is_ok());
    for (nom, valeur) in [
        ("ONDCORD_CODE_ACCES", Some("court")),
        ("KLIPY_CLE", Some("a/../b")),
        ("LIVEKIT_SECRET", None),
        ("LIVEKIT_SECRET", Some("court")),
        ("LIVEKIT_URL_PUBLIQUE", Some("https://voix.exemple.fr")),
        ("LIVEKIT_URL_PUBLIQUE", Some("ws")),
        ("LIVEKIT_URL_PUBLIQUE", Some("wss://a@b")),
        ("LIVEKIT_URL_PUBLIQUE", Some("wss://a; script-src *")),
        ("LIVEKIT_URL_PUBLIQUE", Some("wss://a?access_token=test")),
        ("SMTP_HOTE", Some("smtp.exemple.fr")),
        ("SMTP_MOT_DE_PASSE", Some("seul")),
    ] {
        let lu = Reglages::lire(|n| if n == nom { valeur.map(str::to_owned) } else { variable(n) });
        assert!(lu.is_err(), "{nom} = {valeur:?}");
    }
}

/// Toutes les routes du contrat : un inconnu est refusé, un non-membre n'apprend rien.
#[tokio::test]
async fn droits_de_chaque_route() {
    let e = Essai::nouveau().await;
    let (alice, bob, mallory) =
        (e.personne("alice").await, e.personne("bob").await, e.personne("mallory").await);
    let (serveur, texte, vocal) = e.serveur(&alice).await;
    e.inviter(&alice, serveur, &bob).await;
    let message: Message = lu(e.ecrire(&alice, texte, "1", "un secret de fromage").await);
    let m = message.id.0;
    let chemin = format!("/serveurs/{serveur}/invitations");
    let invitation: Invitation =
        lu(e.faire(&alice, "POST", &chemin, json!({"utilisations": null, "duree_s": null})).await);
    let (statut, piece) =
        e.brut(Method::POST, "/fichiers?nom=a.txt", &alice.jeton, b"contenu".to_vec()).await;
    assert_eq!(statut, StatusCode::OK);
    let piece: PieceJointe = serde_json::from_slice(&piece).unwrap();
    let fichier = piece.fichier.0;
    let demande = json!({"cle": "2", "texte": "", "reponse_a": null, "pieces_jointes": [fichier]});
    reussi(e.faire(&alice, "POST", &format!("/salons/{texte}/messages"), demande).await);
    let prive: ConversationPrivee =
        lu(e.faire(&alice, "PUT", &format!("/conversations/{}", bob.id), Value::Null).await);
    let p = prive.salon.0;
    let mot: Message = lu(e.ecrire(&alice, p, "3", "entre nous").await);
    let mot = mot.id.0;
    let (a, b) = (alice.id, bob.id);
    let son: Son = lu(e.ajouter_son(&alice, serveur, infos_son(), SON.into()).await);
    let (son, son_fichier) = (son.id.0, son.fichier.0);

    let colle: Autocollant =
        lu(e.coller(&alice, serveur, "Joie", image(image::ImageFormat::Png)).await);
    let (colle, colle_fichier) = (colle.id.0, colle.fichier.0);

    let envoi = json!({"cle": "x", "texte": "x", "reponse_a": null, "pieces_jointes": []});
    let salon = json!({"nom": "x", "genre": {"type": "texte"}});
    let invit = json!({"utilisations": null, "duree_s": null});
    let categorie: Categorie = lu(e
        .faire(&alice, "POST", &format!("/serveurs/{serveur}/categories"), json!({"nom": "Jeux"}))
        .await);
    let categorie = categorie.id.0;
    let interdites = [
        ("GET", format!("/utilisateurs/{a}"), Value::Null),
        ("PUT", format!("/amis/{a}"), Value::Null),
        ("DELETE", format!("/amis/{a}"), Value::Null),
        ("PUT", format!("/blocages/{a}"), Value::Null),
        ("PUT", format!("/conversations/{a}"), Value::Null),
        ("PATCH", format!("/serveurs/{serveur}"), json!({"nom": "x"})),
        ("DELETE", format!("/serveurs/{serveur}"), Value::Null),
        ("POST", format!("/serveurs/{serveur}/invitations"), invit),
        ("GET", format!("/serveurs/{serveur}/invitations"), Value::Null),
        ("DELETE", format!("/invitations/{}", invitation.code), Value::Null),
        ("PATCH", format!("/serveurs/{serveur}/membres/{b}"), json!({"role": "administrateur"})),
        ("DELETE", format!("/serveurs/{serveur}/membres/{b}"), Value::Null),
        ("POST", format!("/serveurs/{serveur}/salons"), salon),
        (
            "PUT",
            format!("/serveurs/{serveur}/salons/ordre"),
            json!({"groupes": [{"categorie": null, "salons": [vocal, texte]}]}),
        ),
        ("PATCH", format!("/salons/{texte}"), json!({"nom": "x"})),
        ("POST", format!("/serveurs/{serveur}/categories"), json!({"nom": "x"})),
        ("PATCH", format!("/categories/{categorie}"), json!({"nom": "x"})),
        ("DELETE", format!("/categories/{categorie}"), Value::Null),
        ("PUT", format!("/serveurs/{serveur}/proprietaire"), json!({"utilisateur": b})),
        ("GET", format!("/serveurs/{serveur}/bannis"), Value::Null),
        ("PUT", format!("/serveurs/{serveur}/bannis/{b}"), Value::Null),
        ("DELETE", format!("/serveurs/{serveur}/bannis/{b}"), Value::Null),
        ("PUT", format!("/utilisateurs/{a}/note"), json!({"note": "x"})),
        ("PUT", "/reglages".into(), reglage("serveur", serveur)),
        ("PUT", "/reglages".into(), reglage("salon", texte)),
        ("PUT", "/reglages".into(), reglage("salon", p)),
        ("POST", format!("/salons/{p}/vocal"), Value::Null),
        ("DELETE", format!("/salons/{vocal}"), Value::Null),
        ("GET", format!("/salons/{texte}/messages"), Value::Null),
        ("GET", format!("/salons/{p}/messages"), Value::Null),
        ("POST", format!("/salons/{texte}/messages"), envoi.clone()),
        ("POST", format!("/salons/{p}/messages"), envoi),
        ("PATCH", format!("/messages/{m}"), json!({"texte": "x"})),
        ("PATCH", format!("/messages/{mot}"), json!({"texte": "x"})),
        ("DELETE", format!("/messages/{m}"), Value::Null),
        ("DELETE", format!("/messages/{mot}"), Value::Null),
        ("PUT", format!("/messages/{m}/reactions/x"), Value::Null),
        ("DELETE", format!("/messages/{m}/reactions/x"), Value::Null),
        ("PUT", format!("/messages/{m}/epingle"), Value::Null),
        ("DELETE", format!("/messages/{m}/epingle"), Value::Null),
        ("PUT", format!("/messages/{mot}/epingle"), Value::Null),
        ("GET", format!("/salons/{texte}/epingles"), Value::Null),
        ("GET", format!("/salons/{p}/epingles"), Value::Null),
        ("PUT", format!("/salons/{texte}/lecture/{m}"), Value::Null),
        ("PUT", format!("/salons/{p}/lecture/{mot}"), Value::Null),
        ("GET", format!("/fichiers/{fichier}"), Value::Null),
        ("POST", format!("/salons/{vocal}/vocal"), Value::Null),
        ("POST", format!("/serveurs/{serveur}/sons"), Value::Null),
        ("DELETE", format!("/sons/{son}"), Value::Null),
        ("GET", format!("/fichiers/{son_fichier}"), Value::Null),
        ("POST", format!("/serveurs/{serveur}/autocollants?nom=x"), Value::Null),
        ("DELETE", format!("/autocollants/{colle}"), Value::Null),
        ("GET", format!("/fichiers/{colle_fichier}"), Value::Null),
    ];
    let sans_objet = [
        ("DELETE", "/session".into(), Value::Null),
        ("GET", "/etat".into(), Value::Null),
        ("PATCH", "/moi".into(), json!({})),
        ("PUT", "/moi/mot-de-passe".into(), json!({"ancien": "x", "nouveau": "x"})),
        ("PUT", "/moi/photo".into(), Value::Null),
        ("DELETE", "/moi/photo".into(), Value::Null),
        ("POST", "/amis".into(), json!({"pseudo": "alice"})),
        ("DELETE", format!("/blocages/{a}"), Value::Null),
        ("POST", "/serveurs".into(), Value::Null),
        ("POST", format!("/invitations/{}", invitation.code), Value::Null),
        ("GET", "/recherche?texte=secret".into(), Value::Null),
        ("POST", "/fichiers?nom=x".into(), Value::Null),
        ("GET", "/gifs/cle".into(), Value::Null),
    ];
    for (methode, chemin, corps) in interdites.iter().chain(&sans_objet) {
        for jeton in ["", "faux", &"0".repeat(64)] {
            let reponse = e.jeton(methode, chemin, jeton, corps.clone()).await;
            assert_eq!(reponse.0, StatusCode::UNAUTHORIZED, "{methode} {chemin} {reponse:?}");
        }
    }
    for (methode, chemin, corps) in interdites {
        let reponse = e.faire(&mallory, methode, &chemin, corps).await;
        assert_eq!(reponse.0, StatusCode::NOT_FOUND, "{methode} {chemin} {reponse:?}");
    }
    let trouve: PageMessages = e.lire(&mallory, "/recherche?texte=secret").await;
    assert!(trouve.messages.is_empty());
    let etat = e.etat_de(&mallory).await;
    assert_eq!(etat.utilisateurs.len(), 1);
    assert!(etat.serveurs.is_empty() && etat.membres.is_empty() && etat.salons.is_empty());
    assert!(etat.sons.is_empty() && etat.autocollants.is_empty());
    assert!(etat.conversations.is_empty() && etat.lectures.is_empty() && etat.relations.is_empty());

    // Le membre, lui, lit tout, sauf la conversation des autres.
    let page: PageMessages = e.lire(&bob, &format!("/salons/{texte}/messages")).await;
    assert_eq!(page.messages.len(), 2);
    assert_eq!(
        e.brut(Method::GET, &format!("/fichiers/{fichier}"), &bob.jeton, vec![]).await.1,
        b"contenu"
    );
    let trouve: PageMessages = e.lire(&bob, "/recherche?texte=SECRET").await;
    assert_eq!(trouve.messages[0].id.0, m);
    // Un inconnu ne liste pas les comptes sans invitation.
    refuse(
        e.jeton("GET", "/pseudos/alice?invitation=faux", "", Value::Null).await,
        CodeErreur::InvitationInvalide,
    );
    refuse(
        e.jeton("GET", "/invitations/faux", "", Value::Null).await,
        CodeErreur::InvitationInvalide,
    );
    // Même les refus d'Axum suivent le protocole.
    refuse(e.faire(&bob, "GET", "/nulle-part", Value::Null).await, CodeErreur::Introuvable);
    refuse(e.faire(&bob, "GET", "/salons/abc/messages", Value::Null).await, CodeErreur::Invalide);
    refuse(e.faire(&bob, "POST", "/serveurs", json!({"nom": 3})).await, CodeErreur::Invalide);
    refuse(
        e.faire(&bob, "POST", "/serveurs", json!("x".repeat(70_000))).await,
        CodeErreur::TropGros,
    );
}

/// Chaque genre d'événement part vers les membres, et aucun vers un non-membre.
#[tokio::test]
async fn evenements_reserves_aux_membres() {
    let e = Essai::nouveau().await;
    let adresse = e.adresse().await;
    let (alice, bob, mallory) =
        (e.personne("alice").await, e.personne("bob").await, e.personne("mallory").await);
    let (serveur, texte, vocal) = e.serveur(&alice).await;
    e.inviter(&alice, serveur, &bob).await;
    // Mallory connaît Alice : elle voit sa présence, et rien d'autre.
    e.amis(&mallory, &alice, "alice").await;
    let depart = e.etat_de(&bob).await.dernier_evenement;
    let mut chez_bob = Direct::ouvrir(&adresse, &bob.jeton, Some(depart)).await;
    let mut chez_mallory = Direct::ouvrir(&adresse, &mallory.jeton, Some(depart)).await;
    chez_bob.evenements().await;
    chez_mallory.evenements().await;

    let message: Message = lu(e.ecrire(&alice, texte, "1", "coucou").await);
    let m = message.id.0;
    reussi(e.faire(&alice, "PUT", &format!("/messages/{m}/reactions/👍"), Value::Null).await);
    reussi(e.faire(&alice, "PATCH", &format!("/messages/{m}"), json!({"texte": "salut"})).await);
    let mut chez_alice = Direct::ouvrir(&adresse, &alice.jeton, None).await;
    assert_eq!(chez_alice.recevoir().await, Some(MessageServeur::Bienvenue));
    chez_alice.envoyer(json!({"type": "entrain_d_ecrire", "salon": texte})).await;
    let chemin = format!("/salons/{vocal}/vocal");
    reussi(e.faire(&alice, "POST", &chemin, Value::Null).await);
    let chambre = format!("salon-{vocal}");
    e.webhook("participant_joined", &chambre, alice.id, "PA_1", maintenant()).await;
    let etat = json!({"micro_coupe": true, "sourdine": false, "sur_enceintes": false, "partage": false, "camera": false});
    chez_alice.envoyer(json!({"type": "etat_vocal", "etat": etat})).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    e.webhook("participant_left", &chambre, alice.id, "PA_1", maintenant()).await;
    let salon: Salon = lu(e
        .faire(
            &alice,
            "POST",
            &format!("/serveurs/{serveur}/salons"),
            json!({"nom": "clips", "genre": {"type": "texte"}}),
        )
        .await);
    let ordre = json!({"groupes": [{"categorie": null, "salons": [vocal, salon.id, texte]}]});
    reussi(e.faire(&alice, "PUT", &format!("/serveurs/{serveur}/salons/ordre"), ordre).await);
    reussi(e.faire(&alice, "DELETE", &format!("/salons/{}", salon.id.0), Value::Null).await);
    reussi(
        e.faire(&alice, "PATCH", &format!("/serveurs/{serveur}"), json!({"nom": "Fondue"})).await,
    );
    let role = json!({"role": "administrateur"});
    reussi(
        e.faire(&alice, "PATCH", &format!("/serveurs/{serveur}/membres/{}", bob.id), role).await,
    );
    reussi(e.faire(&alice, "DELETE", &format!("/messages/{m}"), Value::Null).await);
    let son: Son = lu(e.ajouter_son(&alice, serveur, infos_son(), SON.into()).await);
    reussi(e.faire(&alice, "DELETE", &format!("/sons/{}", son.id.0), Value::Null).await);
    let colle: Autocollant =
        lu(e.coller(&alice, serveur, "Joie", image(image::ImageFormat::Png)).await);
    let chemin = format!("/autocollants/{}", colle.id.0);
    reussi(e.faire(&alice, "DELETE", &chemin, Value::Null).await);
    let prive: ConversationPrivee =
        lu(e.faire(&alice, "PUT", &format!("/conversations/{}", bob.id), Value::Null).await);
    reussi(e.ecrire(&alice, prive.salon.0, "2", "entre nous").await);
    reussi(e.faire(&alice, "DELETE", &format!("/serveurs/{serveur}"), Value::Null).await);

    let mut genres = std::collections::BTreeSet::new();
    let mut ephemere = false;
    while let Some(recu) = chez_bob.recevoir().await {
        match recu {
            MessageServeur::Evenement(e) => {
                genres.insert(serde_json::to_value(&e.contenu).unwrap()["genre"].to_string());
            }
            MessageServeur::Ephemere { contenu } => {
                let utilisateur = IdUtilisateur(alice.id);
                assert_eq!(contenu, Ephemere::Ecrit { salon: IdSalon(texte), utilisateur });
                ephemere = true;
            }
            autre => panic!("{autre:?}"),
        }
    }
    assert!(ephemere);
    for attendu in [
        "message_cree",
        "message_modifie",
        "message_supprime",
        "conversation_ouverte",
        "utilisateur_change",
        "serveur_change",
        "serveur_retire",
        "membre_change",
        "salon_change",
        "salon_supprime",
        "son_change",
        "son_supprime",
        "autocollant_change",
        "autocollant_supprime",
        "vocal_rejoint",
        "vocal_change",
        "vocal_quitte",
    ] {
        assert!(genres.contains(&format!("\"{attendu}\"")), "{attendu} manque : {genres:?}");
    }
    for recu in chez_mallory.evenements().await {
        let ContenuEvenement::UtilisateurChange { utilisateur } = recu.contenu else {
            panic!("reçu par un non-membre : {:?}", recu.contenu);
        };
        assert_eq!(utilisateur.id.0, alice.id);
    }
}

#[tokio::test]
async fn exclusion_coupe_aussi_ce_qui_attendait() {
    let e = Essai::nouveau().await;
    let adresse = e.adresse().await;
    let (alice, bob) = (e.personne("alice").await, e.personne("bob").await);
    let (serveur, texte, vocal) = e.serveur(&alice).await;
    e.inviter(&alice, serveur, &bob).await;
    let chemin = format!("/serveurs/{serveur}/invitations");
    let sienne: Invitation =
        lu(e.faire(&bob, "POST", &chemin, json!({"utilisations": null, "duree_s": null})).await);
    reussi(e.faire(&bob, "POST", &format!("/salons/{vocal}/vocal"), Value::Null).await);
    let chambre = format!("salon-{vocal}");
    e.webhook("participant_joined", &chambre, bob.id, "PA_1", maintenant()).await;
    assert_eq!(e.etat_de(&alice).await.vocaux.len(), 1);
    let depart = e.etat_de(&bob).await.dernier_evenement;
    reussi(e.ecrire(&alice, texte, "1", "lu trop tard").await);
    let membre = format!("/serveurs/{serveur}/membres/{}", bob.id);
    reussi(e.faire(&alice, "DELETE", &membre, Value::Null).await);
    reussi(e.ecrire(&alice, texte, "2", "sans lui").await);

    let recus = Direct::ouvrir(&adresse, &bob.jeton, Some(depart)).await.evenements().await;
    assert!(recus.iter().any(|r| matches!(r.contenu, ContenuEvenement::ServeurRetire { .. })));
    for recu in &recus {
        let permis = matches!(
            recu.contenu,
            ContenuEvenement::ServeurRetire { .. } | ContenuEvenement::UtilisateurChange { .. }
        );
        assert!(permis, "{recu:?}");
    }
    // Sorti du vocal, et un jeton encore valable ne l'y ramène pas.
    assert!(e.etat_de(&alice).await.vocaux.is_empty());
    e.webhook("participant_joined", &chambre, bob.id, "PA_2", maintenant()).await;
    assert!(e.etat_de(&alice).await.vocaux.is_empty());
    let retour = format!("/invitations/{}", sienne.code);
    refuse(e.faire(&bob, "POST", &retour, Value::Null).await, CodeErreur::InvitationInvalide);

    // De retour, il ne reçoit pas ce qui s'est dit sans lui comme une nouveauté.
    e.inviter(&alice, serveur, &bob).await;
    let recus = Direct::ouvrir(&adresse, &bob.jeton, Some(depart)).await.evenements().await;
    assert!(!recus.iter().any(|r| matches!(r.contenu, ContenuEvenement::MessageCree { .. })));
    assert!(recus.iter().any(|r| matches!(r.contenu, ContenuEvenement::SalonChange { .. })));
    assert!(e.etat_de(&bob).await.lectures.iter().all(|l| l.non_lus == 0));
}

#[tokio::test]
async fn reprise_sans_perte_ni_doublon() {
    let e = Essai::nouveau().await;
    let adresse = e.adresse().await;
    let alice = e.personne("alice").await;
    let (_, texte, _) = e.serveur(&alice).await;
    let depart = e.etat_de(&alice).await.dernier_evenement;
    let mut premier = Direct::ouvrir(&adresse, &alice.jeton, Some(depart)).await;
    assert_eq!(premier.recevoir().await, Some(MessageServeur::Bienvenue));
    let textes = |recus: &[Evenement]| -> Vec<String> {
        let messages = recus.iter().filter_map(|r| match &r.contenu {
            ContenuEvenement::MessageCree { message } => Some(message.texte.clone()),
            _ => None,
        });
        messages.collect()
    };
    reussi(e.ecrire(&alice, texte, "0", "0").await);
    let recus = premier.evenements().await;
    assert_eq!(textes(&recus), ["0"]);
    let dernier = recus.last().unwrap().numero;
    drop(premier);
    // Plus que ce qu'une lecture rend.
    let mut a = e.etat.base.ecrire().await.unwrap();
    let lecture = Lecture { salon: IdSalon(texte), dernier_lu: None, non_lus: 0, mentions: 0 };
    for _ in 0..450 {
        let contenu = ContenuEvenement::LectureChangee { lecture: lecture.clone() };
        a.publier(crate::base::Cible::Personne(alice.id), &contenu).await.unwrap();
    }
    a.valider().await.unwrap();
    reussi(e.ecrire(&alice, texte, "1", "1").await);
    let mut second = Direct::ouvrir(&adresse, &alice.jeton, Some(dernier)).await;
    reussi(e.ecrire(&alice, texte, "2", "2").await);
    let recus = second.evenements().await;
    assert_eq!(textes(&recus), ["1", "2"]);
    assert!(recus.len() >= 452);

    let actuel = e.etat_de(&alice).await.dernier_evenement;
    sqlx::query("DELETE FROM evenements WHERE numero <= ?")
        .bind(i64::try_from(dernier).unwrap() + 1)
        .execute(&mut *e.etat.base.ecrire().await.unwrap())
        .await
        .unwrap();
    // La transaction ci-dessus n'est pas validée : rien n'a changé.
    let mut encore = Direct::ouvrir(&adresse, &alice.jeton, Some(dernier)).await;
    assert_eq!(encore.recevoir().await, Some(MessageServeur::Bienvenue));
    let mut a = e.etat.base.ecrire().await.unwrap();
    sqlx::query("DELETE FROM evenements WHERE numero < ?")
        .bind(i64::try_from(actuel).unwrap())
        .execute(&mut *a)
        .await
        .unwrap();
    a.valider().await.unwrap();
    for (numero, attendu) in [
        (Some(dernier), MessageServeur::Resynchroniser),
        (Some(actuel + 100), MessageServeur::Resynchroniser),
        (Some(u64::MAX), MessageServeur::Resynchroniser),
        (Some(actuel), MessageServeur::Bienvenue),
    ] {
        let mut direct = Direct::ouvrir(&adresse, &alice.jeton, numero).await;
        assert_eq!(direct.recevoir().await, Some(attendu), "{numero:?}");
    }
}

#[tokio::test]
async fn direct_refuse_et_se_ferme() {
    let e = Essai::nouveau().await;
    let adresse = e.adresse().await;
    let alice = e.personne("alice").await;
    let code = |message: Option<MessageServeur>| match message {
        Some(MessageServeur::Erreur { erreur }) => erreur.code,
        autre => panic!("{autre:?}"),
    };
    let mut faux = Direct::ouvrir(&adresse, "faux", None).await;
    assert_eq!(code(faux.recevoir().await), CodeErreur::NonConnecte);
    assert_eq!(faux.recevoir().await, None);

    let (prise, _) = tokio_tungstenite::connect_async(&adresse).await.unwrap();
    let mut autre = Direct(prise);
    autre.envoyer(json!({"type": "bonjour", "version": 99, "jeton": alice.jeton})).await;
    assert_eq!(code(autre.recevoir().await), CodeErreur::VersionIncompatible);

    // Rien sans Bonjour, et pas de trame géante.
    let (prise, _) = tokio_tungstenite::connect_async(&adresse).await.unwrap();
    let mut presse = Direct(prise);
    presse.envoyer(json!({"type": "activite", "activite": "x"})).await;
    assert_eq!(code(presse.recevoir().await), CodeErreur::Invalide);
    let mut bavard = Direct::ouvrir(&adresse, &alice.jeton, None).await;
    assert_eq!(bavard.recevoir().await, Some(MessageServeur::Bienvenue));
    bavard.envoyer(json!({"type": "activite", "activite": "x".repeat(20_000)})).await;
    while let Some(recu) = bavard.recevoir().await {
        assert!(matches!(recu, MessageServeur::Evenement(_)), "{recu:?}");
    }

    let mut direct = Direct::ouvrir(&adresse, &alice.jeton, None).await;
    assert_eq!(direct.recevoir().await, Some(MessageServeur::Bienvenue));
    direct.evenements().await;
    reussi(e.faire(&alice, "DELETE", "/session", Value::Null).await);
    assert_eq!(code(direct.recevoir().await), CodeErreur::NonConnecte);
    refuse(e.faire(&alice, "GET", "/etat", Value::Null).await, CodeErreur::NonConnecte);
}

#[tokio::test]
async fn connexion_et_inscription() {
    let e = Essai::nouveau().await;
    let mot_de_passe = crate::limites::hexa(&crate::limites::alea::<8>().unwrap());
    let mut a = e.etat.base.ecrire().await.unwrap();
    let hache = hacher_maintenant(mot_de_passe.as_bytes()).unwrap();
    assert!(hache.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
    comptes::creer(&mut a, "Zélie", &hache, None).await.unwrap();
    a.valider().await.unwrap();
    let connexion = |pseudo: &str, mdp: &str| json!({"pseudo": pseudo, "mot_de_passe": mdp});

    let session: Session =
        lu(e.jeton("POST", "/connexion", "", connexion("ZELIE", &mot_de_passe)).await);
    assert_eq!(session.utilisateur.pseudo, "Zélie");
    let zelie = Personne { id: session.utilisateur.id.0, jeton: session.jeton.0.clone() };
    // Le jeton n'est rangé que haché.
    let traces: i64 =
        sqlx::query_scalar("SELECT count(*) FROM sessions WHERE instr(hex(empreinte), upper(?))")
            .bind(&session.jeton.0)
            .fetch_one(&mut *e.etat.base.lire().await.unwrap())
            .await
            .unwrap();
    assert_eq!(traces, 0);

    let mauvais = e.jeton("POST", "/connexion", "", connexion("zelie", "mauvais-mdp")).await;
    let inconnu = e.jeton("POST", "/connexion", "", connexion("personne", "mauvais-mdp")).await;
    assert_eq!(mauvais, inconnu);
    refuse(mauvais, CodeErreur::IdentifiantsRefuses);

    let (serveur, _, _) = e.serveur(&zelie).await;
    let chemin = format!("/serveurs/{serveur}/invitations");
    let demande = json!({"utilisations": 1, "duree_s": 3600});
    let invitation: Invitation = lu(e.faire(&zelie, "POST", &chemin, demande).await);
    let apercu: ApercuInvitation =
        lu(e.jeton("GET", &format!("/invitations/{}", invitation.code), "", Value::Null).await);
    assert_eq!(
        (apercu.par.as_str(), apercu.serveur.as_str(), apercu.membres),
        ("Zélie", "Raclette", 1)
    );
    // Tapé en minuscules et sans tiret, le code marche aussi.
    let code = invitation.code.replace('-', "").to_lowercase();
    let libre = |pseudo: &str| format!("/pseudos/{pseudo}?invitation={code}");
    let reponse: DisponibilitePseudo = lu(e.jeton("GET", &libre("zelie"), "", Value::Null).await);
    assert!(!reponse.libre);
    let reponse: DisponibilitePseudo = lu(e.jeton("GET", &libre("nono"), "", Value::Null).await);
    assert!(reponse.libre);
    let inscription = |pseudo: &str, mdp: &str, code: &str| json!({"invitation": code, "pseudo": pseudo, "mot_de_passe": mdp, "email": null});
    for (demande, refus) in [
        (inscription("nono", &mot_de_passe, "ABCD-EFGH-JKLM"), CodeErreur::InvitationInvalide),
        (inscription("no no", &mot_de_passe, &code), CodeErreur::Invalide),
        (inscription("nono", "court", &code), CodeErreur::Invalide),
        (inscription("ZÉLIE", &mot_de_passe, &code), CodeErreur::PseudoPris),
    ] {
        refuse(e.jeton("POST", "/inscription", "", demande).await, refus);
    }
    let reponse =
        lu(e.jeton("POST", "/inscription", "", inscription("nono", &mot_de_passe, &code)).await);
    let ReponseInscription::Session(session) = reponse else { panic!("{reponse:?}") };
    let nono = Personne { id: session.utilisateur.id.0, jeton: session.jeton.0 };
    let etat = e.etat_de(&nono).await;
    assert_eq!((etat.serveurs.len(), etat.membres.len(), etat.utilisateurs.len()), (1, 2, 2));
    // Une seule utilisation.
    let encore = inscription("kiwi", &mot_de_passe, &code);
    refuse(e.jeton("POST", "/inscription", "", encore).await, CodeErreur::InvitationInvalide);

    // Changer de mot de passe ferme les autres sessions, pas celle-ci.
    let autre: Session =
        lu(e.jeton("POST", "/connexion", "", connexion("zelie", &mot_de_passe)).await);
    let nouveau = format!("{mot_de_passe}-2");
    let demande = |ancien: &str| json!({"ancien": ancien, "nouveau": nouveau});
    refuse(
        e.faire(&zelie, "PUT", "/moi/mot-de-passe", demande("faux")).await,
        CodeErreur::IdentifiantsRefuses,
    );
    reussi(e.faire(&zelie, "PUT", "/moi/mot-de-passe", demande(&mot_de_passe)).await);
    reussi(e.faire(&zelie, "GET", "/etat", Value::Null).await);
    refuse(e.jeton("GET", "/etat", &autre.jeton.0, Value::Null).await, CodeErreur::NonConnecte);
    refuse(
        e.jeton("POST", "/connexion", "", connexion("zelie", &mot_de_passe)).await,
        CodeErreur::IdentifiantsRefuses,
    );
    reussi(e.jeton("POST", "/connexion", "", connexion("zelie", &nouveau)).await);

    // Après dix échecs, même le bon mot de passe attend.
    for _ in 0..7 {
        let essai = e.jeton("POST", "/connexion", "", connexion("zelie", "mauvais-mdp")).await;
        refuse(essai, CodeErreur::IdentifiantsRefuses);
    }
    refuse(
        e.jeton("POST", "/connexion", "", connexion("zelie", &nouveau)).await,
        CodeErreur::TropRapide,
    );
}

/// Le temps de réponse ne dit pas si un pseudo existe.
#[tokio::test]
async fn pseudo_inconnu_aussi_lent_que_connu() {
    let hacheur = crate::limites::Hacheur::new().unwrap();
    let connu = hacher_maintenant(b"un-mot-de-passe").unwrap();
    let mut durees = [Duration::MAX; 2];
    for _ in 0..3 {
        for (i, empreinte) in [Some(connu.clone()), None].into_iter().enumerate() {
            let debut = std::time::Instant::now();
            assert!(!hacheur.verifier(Secret("faux".into()), empreinte).await.unwrap());
            durees[i] = durees[i].min(debut.elapsed());
        }
    }
    let rapport = durees[0].as_secs_f64() / durees[1].as_secs_f64();
    assert!((0.7..1.4).contains(&rapport), "{durees:?}");
}

#[tokio::test]
async fn roles() {
    let e = Essai::nouveau().await;
    let (chef, admin, admin2, membre) = (
        e.personne("chef").await,
        e.personne("admin").await,
        e.personne("admin2").await,
        e.personne("membre").await,
    );
    let (serveur, texte, vocal) = e.serveur(&chef).await;
    for qui in [&admin, &admin2, &membre] {
        e.inviter(&chef, serveur, qui).await;
    }
    let sur = |qui: &Personne| format!("/serveurs/{serveur}/membres/{}", qui.id);
    let role = |role: &str| json!({"role": role});
    for qui in [&admin, &admin2] {
        reussi(e.faire(&chef, "PATCH", &sur(qui), role("administrateur")).await);
    }
    // Seul le propriétaire nomme ; personne ne touche à un égal ou à un supérieur.
    for (qui, methode, cible) in [
        (&admin, "PATCH", &membre),
        (&admin, "PATCH", &admin),
        (&admin, "PATCH", &chef),
        (&membre, "PATCH", &membre),
        (&chef, "PATCH", &chef),
        (&admin, "DELETE", &admin2),
        (&admin, "DELETE", &chef),
        (&membre, "DELETE", &admin),
        (&chef, "DELETE", &chef),
    ] {
        let reponse = e.faire(qui, methode, &sur(cible), role("administrateur")).await;
        refuse(reponse, CodeErreur::Interdit);
    }
    // Un simple membre ne change rien au serveur.
    for (methode, chemin, corps) in [
        ("PATCH", format!("/serveurs/{serveur}"), json!({"nom": "x"})),
        ("DELETE", format!("/serveurs/{serveur}"), Value::Null),
        (
            "POST",
            format!("/serveurs/{serveur}/salons"),
            json!({"nom": "x", "genre": {"type": "texte"}}),
        ),
        ("PATCH", format!("/salons/{texte}"), json!({"nom": "x"})),
        ("DELETE", format!("/salons/{vocal}"), Value::Null),
        (
            "PUT",
            format!("/serveurs/{serveur}/salons/ordre"),
            json!({"groupes": [{"categorie": null, "salons": [vocal, texte]}]}),
        ),
    ] {
        let reponse = e.faire(&membre, methode, &chemin, corps).await;
        refuse(reponse, CodeErreur::Interdit);
    }
    refuse(
        e.faire(&admin, "DELETE", &format!("/serveurs/{serveur}"), Value::Null).await,
        CodeErreur::Interdit,
    );
    refuse(
        e.faire(&admin, "DELETE", &format!("/salons/{texte}"), Value::Null).await,
        CodeErreur::Interdit,
    );
    // Messages des autres : seulement ceux d'un rôle inférieur.
    let du_chef: Message = lu(e.ecrire(&chef, texte, "1", "a").await);
    let du_membre: Message = lu(e.ecrire(&membre, texte, "1", "b").await);
    let effacer = |m: &Message| format!("/messages/{}", m.id.0);
    refuse(e.faire(&admin, "DELETE", &effacer(&du_chef), Value::Null).await, CodeErreur::Interdit);
    refuse(e.faire(&membre, "DELETE", &effacer(&du_chef), Value::Null).await, CodeErreur::Interdit);
    let corps = json!({"texte": "x"});
    refuse(e.faire(&chef, "PATCH", &effacer(&du_membre), corps).await, CodeErreur::Interdit);
    reussi(e.faire(&admin, "DELETE", &effacer(&du_membre), Value::Null).await);

    // Donner la propriété, puis partir.
    reussi(e.faire(&chef, "PATCH", &sur(&admin), role("proprietaire")).await);
    let membres = e.etat_de(&membre).await.membres;
    let role_de = |qui: &Personne| membres.iter().find(|m| m.utilisateur.0 == qui.id).unwrap().role;
    assert_eq!((role_de(&admin), role_de(&chef)), (Role::Proprietaire, Role::Administrateur));
    reussi(e.faire(&chef, "DELETE", &sur(&chef), Value::Null).await);
    let etat = e.etat_de(&chef).await;
    assert!(etat.serveurs.is_empty());
    // L'auteur parti garde un nom chez ceux qui lisent ses messages, sans sa présence.
    let vu = e.etat_de(&membre).await.utilisateurs;
    assert!(vu.iter().any(|u| u.id.0 == chef.id && u.presence == Presence::HorsLigne));
}

#[tokio::test]
async fn salons_et_messages() {
    let e = Essai::nouveau().await;
    let (alice, bob) = (e.personne("alice").await, e.personne("bob").await);
    let (serveur, texte, vocal) = e.serveur(&alice).await;
    reussi(e.ecrire(&alice, texte, "0", "avant Bob").await);
    e.inviter(&alice, serveur, &bob).await;

    let mention = format!("Été à Noël, <@{}> <@{}> <@999> <@x>", bob.id, bob.id);
    let premier: Message = lu(e.ecrire(&alice, texte, "1", &mention).await);
    let encore: Message = lu(e.ecrire(&alice, texte, "1", &mention).await);
    assert_eq!(premier, encore);
    assert_eq!(premier.mentions, [IdUtilisateur(bob.id)]);
    let lecture = |etat: EtatComplet| {
        let l = etat.lectures.into_iter().find(|l| l.salon.0 == texte).unwrap();
        (l.non_lus, l.mentions)
    };
    assert_eq!(lecture(e.etat_de(&bob).await), (1, 1));
    assert_eq!(lecture(e.etat_de(&alice).await), (0, 0));
    let lire = format!("/salons/{texte}/lecture/{}", premier.id.0);
    reussi(e.faire(&bob, "PUT", &lire, Value::Null).await);
    assert_eq!(lecture(e.etat_de(&bob).await), (0, 0));

    for (texte_, code) in
        [("   ".to_owned(), CodeErreur::Invalide), ("é".repeat(4001), CodeErreur::Invalide)]
    {
        refuse(e.ecrire(&bob, texte, "x", &texte_).await, code);
    }
    for i in 0..5 {
        reussi(e.ecrire(&bob, texte, &format!("b{i}"), &format!("n° {i}")).await);
    }
    let page: PageMessages = e.lire(&bob, &format!("/salons/{texte}/messages?limite=3")).await;
    assert!(page.reste_avant);
    let textes: Vec<_> = page.messages.iter().map(|m| m.texte.as_str()).collect();
    assert_eq!(textes, ["n° 2", "n° 3", "n° 4"]);
    let avant = page.messages[0].id.0;
    let page: PageMessages = e.lire(&bob, &format!("/salons/{texte}/messages?avant={avant}")).await;
    assert_eq!((page.messages.len(), page.reste_avant), (4, false));

    // Accents et majuscules ne comptent pas ; `%` et `_` sont des caractères comme les autres.
    for (cherche, combien) in [("ETE", 1), ("noel", 1), ("%25", 0), ("n_", 0), ("n%C2%B0", 5)] {
        let page: PageMessages = e.lire(&bob, &format!("/recherche?texte={cherche}")).await;
        assert_eq!(page.messages.len(), combien, "{cherche}");
    }
    let page: PageMessages = e.lire(&bob, "/recherche?texte=noel&serveur=999").await;
    assert!(page.messages.is_empty());

    let id = premier.id.0;
    for qui in [&bob, &alice, &bob] {
        reussi(e.faire(qui, "PUT", &format!("/messages/{id}/reactions/🧀"), Value::Null).await);
    }
    reussi(e.faire(&alice, "PUT", &format!("/messages/{id}/reactions/heart"), Value::Null).await);
    let relu = || async {
        let page: PageMessages = e.lire(&bob, &format!("/salons/{texte}/messages")).await;
        page.messages.into_iter().find(|m| m.id.0 == id)
    };
    let reactions = relu().await.unwrap().reactions;
    assert_eq!(reactions[0].symbole, "🧀");
    assert_eq!(reactions[0].par, [IdUtilisateur(bob.id), IdUtilisateur(alice.id)]);
    assert_eq!(reactions.len(), 2);
    reussi(e.faire(&bob, "DELETE", &format!("/messages/{id}/reactions/🧀"), Value::Null).await);
    reussi(e.faire(&alice, "PATCH", &format!("/messages/{id}"), json!({"texte": "corrigé"})).await);
    let relu_ = relu().await.unwrap();
    assert_eq!((relu_.texte.as_str(), relu_.mentions.len()), ("corrigé", 0));
    assert!(relu_.modifie_le.is_some());

    // Une réponse survit au message effacé, et son contenu quitte aussi le journal des événements.
    let demande = json!({"cle": "r", "texte": "réponse", "reponse_a": id, "pieces_jointes": []});
    let reponse: Message =
        lu(e.faire(&bob, "POST", &format!("/salons/{texte}/messages"), demande).await);
    assert_eq!(reponse.reponse_a, Some(premier.id));
    reussi(e.faire(&alice, "DELETE", &format!("/messages/{id}"), Value::Null).await);
    assert!(relu().await.is_none());
    let traces: i64 =
        sqlx::query_scalar("SELECT count(*) FROM evenements WHERE instr(contenu, 'corrigé')")
            .fetch_one(&mut *e.etat.base.lire().await.unwrap())
            .await
            .unwrap();
    assert_eq!(traces, 0);

    let ordre = format!("/serveurs/{serveur}/salons/ordre");
    for mauvais in [json!([texte]), json!([texte, texte]), json!([texte, vocal, 99])] {
        let reponse = e
            .faire(
                &alice,
                "PUT",
                &ordre,
                json!({"groupes": [{"categorie": null, "salons": mauvais}]}),
            )
            .await;
        refuse(reponse, CodeErreur::Invalide);
    }
    reussi(
        e.faire(
            &alice,
            "PUT",
            &ordre,
            json!({"groupes": [{"categorie": null, "salons": [vocal, texte]}]}),
        )
        .await,
    );
    let salons = e.etat_de(&bob).await.salons;
    assert_eq!(salons.iter().map(|s| s.id.0).collect::<Vec<_>>(), [vocal, texte]);
    let decor = json!({"decor": "campement"});
    reussi(e.faire(&alice, "PATCH", &format!("/salons/{vocal}"), decor.clone()).await);
    let reponse = e.faire(&alice, "PATCH", &format!("/salons/{texte}"), decor).await;
    refuse(reponse, CodeErreur::Invalide);
}

#[tokio::test]
async fn presence_et_invisible() {
    let e = Essai::nouveau().await;
    let adresse = e.adresse().await;
    let (alice, bob) = (e.personne("alice").await, e.personne("bob").await);
    e.amis(&alice, &bob, "bob").await;
    let vue =
        |etat: EtatComplet| etat.utilisateurs.into_iter().find(|u| u.id.0 == alice.id).unwrap();
    assert_eq!(vue(e.etat_de(&bob).await).presence, Presence::HorsLigne);
    let mut chez_bob = Direct::ouvrir(&adresse, &bob.jeton, None).await;
    chez_bob.evenements().await;
    let mut chez_alice = Direct::ouvrir(&adresse, &alice.jeton, None).await;
    let recus = chez_bob.evenements().await;
    assert!(
        matches!(&recus[..], [Evenement { contenu: ContenuEvenement::UtilisateurChange { utilisateur }, .. }]
        if utilisateur.presence == Presence::EnLigne)
    );

    reussi(e.faire(&alice, "PATCH", "/moi", json!({"presence": "invisible"})).await);
    let vu = vue(e.etat_de(&bob).await);
    assert_eq!(vu.presence, Presence::HorsLigne);
    assert!(vu.vu_le.is_some());
    assert_eq!(vue(e.etat_de(&alice).await).presence, Presence::Invisible);
    assert_eq!(chez_bob.evenements().await.len(), 1);
    // Une activité ou un départ ne trahissent pas une personne invisible.
    chez_alice.envoyer(json!({"type": "activite", "activite": "Un jeu"})).await;
    assert!(chez_bob.evenements().await.is_empty());
    assert_eq!(vue(e.etat_de(&alice).await).activite.as_deref(), Some("Un jeu"));
    drop(chez_alice);
    tokio::time::sleep(direct::SURSIS + Duration::from_millis(500)).await;
    assert!(chez_bob.evenements().await.is_empty());
    assert_eq!(vue(e.etat_de(&bob).await), vu);
    refuse(
        e.faire(&alice, "PATCH", "/moi", json!({"presence": "hors_ligne"})).await,
        CodeErreur::Invalide,
    );
    refuse(
        e.faire(&alice, "PATCH", "/moi", json!({"pseudo": "BOB"})).await,
        CodeErreur::PseudoPris,
    );
}

#[tokio::test]
async fn jeu_en_cours_et_duree() {
    let e = Essai::nouveau().await;
    let adresse = e.adresse().await;
    let (alice, bob) = (e.personne("alice").await, e.personne("bob").await);
    e.amis(&alice, &bob, "bob").await;
    let mut chez_alice = Direct::ouvrir(&adresse, &alice.jeton, None).await;
    let mut chez_bob = Direct::ouvrir(&adresse, &bob.jeton, None).await;
    chez_bob.evenements().await;
    let vu = |recus: Vec<Evenement>| match recus.last().map(|e| &e.contenu) {
        Some(ContenuEvenement::UtilisateurChange { utilisateur: u }) => {
            (u.activite.clone(), u.activite_depuis)
        }
        autre => panic!("{autre:?}"),
    };
    let jeu = |depuis: Value| json!({"type": "activite", "activite": "Joue à Ferme", "activite_depuis": depuis});
    let nom = Some("Joue à Ferme".to_owned());
    let debut = maintenant() - 42 * 60_000;
    chez_alice.envoyer(jeu(json!(debut))).await;
    assert_eq!(vu(chez_bob.evenements().await), (nom.clone(), Some(debut)));
    // Une horloge en avance : le jeu commence maintenant.
    chez_alice.envoyer(jeu(json!(maintenant() + 3_600_000))).await;
    let (_, depuis) = vu(chez_bob.evenements().await);
    assert!((maintenant() - 5000..=maintenant()).contains(&depuis.unwrap()));
    chez_alice.envoyer(jeu(json!(maintenant() - 8 * 24 * 3_600_000))).await;
    assert_eq!(vu(chez_bob.evenements().await), (nom.clone(), None));
    // L'Alpha 0.6 n'envoie pas de date.
    chez_alice.envoyer(jeu(json!(debut))).await;
    chez_bob.evenements().await;
    chez_alice.envoyer(json!({"type": "activite", "activite": "Joue à Ferme"})).await;
    assert_eq!(vu(chez_bob.evenements().await), (nom, None));
    // Une date sans activité ne dit rien à personne.
    chez_alice
        .envoyer(json!({"type": "activite", "activite": null, "activite_depuis": debut}))
        .await;
    assert_eq!(vu(chez_bob.evenements().await), (None, None));

    // Invisible, puis déconnectée : ni le jeu, ni sa date.
    chez_alice.envoyer(jeu(json!(debut))).await;
    chez_bob.evenements().await;
    reussi(e.faire(&alice, "PATCH", "/moi", json!({"presence": "invisible"})).await);
    assert_eq!(vu(chez_bob.evenements().await), (None, None));
    chez_alice.envoyer(jeu(json!(debut + 1))).await;
    assert!(chez_bob.evenements().await.is_empty());
    reussi(e.faire(&alice, "PATCH", "/moi", json!({"presence": "en_ligne"})).await);
    assert_eq!(vu(chez_bob.evenements().await).1, Some(debut + 1));
    drop(chez_alice);
    tokio::time::sleep(direct::SURSIS + Duration::from_millis(500)).await;
    assert_eq!(vu(chez_bob.evenements().await), (None, None));
    let mut chez_alice = Direct::ouvrir(&adresse, &alice.jeton, None).await;
    assert_eq!(vu(chez_bob.evenements().await), (None, None));
    chez_alice.evenements().await;
    chez_alice.envoyer(json!({"type": "activite", "activite": "Joue\nà"})).await;
    assert!(matches!(
        chez_alice.recevoir().await,
        Some(MessageServeur::Erreur { erreur }) if erreur.code == CodeErreur::Invalide
    ));
}

/// Un portable ouvert à côté ne touche pas au jeu du PC, et le jeu part avec le PC.
#[tokio::test]
async fn jeu_sur_deux_appareils() {
    let e = Essai::nouveau().await;
    let adresse = e.adresse().await;
    let alice = e.personne("alice").await;
    let portable = {
        let mut a = e.etat.base.ecrire().await.unwrap();
        let session = comptes::ouvrir_session(&mut a, alice.id).await.unwrap();
        a.valider().await.unwrap();
        session.jeton.0
    };
    let mut chez_pc = Direct::ouvrir(&adresse, &alice.jeton, None).await;
    let mut chez_portable = Direct::ouvrir(&adresse, &portable, None).await;
    let debut = maintenant() - 60_000;
    let jeu = |nom: Value, depuis: i64| json!({"type": "activite", "activite": nom, "activite_depuis": depuis});
    chez_pc.envoyer(jeu(json!("Joue à Ferme"), debut)).await;
    chez_pc.evenements().await;
    chez_portable.envoyer(jeu(Value::Null, 0)).await;
    chez_portable.evenements().await;
    let activite = async || {
        let moi = e.etat_de(&alice).await.utilisateurs.into_iter().find(|u| u.id.0 == alice.id);
        moi.unwrap().activite
    };
    assert_eq!(activite().await.as_deref(), Some("Joue à Ferme"));
    // Le dernier commencé passe devant, puis rend la place.
    chez_portable.envoyer(jeu(json!("Joue à Mots"), debut + 1)).await;
    chez_portable.evenements().await;
    assert_eq!(activite().await.as_deref(), Some("Joue à Mots"));
    chez_portable.envoyer(jeu(Value::Null, 0)).await;
    chez_portable.evenements().await;
    assert_eq!(activite().await.as_deref(), Some("Joue à Ferme"));
    // Une coupure courte ne l'efface pas.
    drop(chez_pc);
    let mut chez_pc = Direct::ouvrir(&adresse, &alice.jeton, None).await;
    chez_pc.envoyer(jeu(json!("Joue à Ferme"), debut)).await;
    tokio::time::sleep(direct::SURSIS + Duration::from_millis(500)).await;
    assert_eq!(activite().await.as_deref(), Some("Joue à Ferme"));
    drop(chez_pc);
    tokio::time::sleep(direct::SURSIS + Duration::from_millis(500)).await;
    assert_eq!(activite().await, None);
}

#[tokio::test]
async fn amis_blocages_et_prives() {
    let e = Essai::nouveau().await;
    let (alice, bob, carl) =
        (e.personne("alice").await, e.personne("bob").await, e.personne("carl").await);
    let relation = |etat: EtatComplet| etat.relations.first().map(|r| r.etat);
    reussi(e.faire(&alice, "POST", "/amis", json!({"pseudo": "BOB"})).await);
    assert_eq!(relation(e.etat_de(&alice).await), Some(EtatRelation::DemandeEnvoyee));
    assert_eq!(relation(e.etat_de(&bob).await), Some(EtatRelation::DemandeRecue));
    // Celui qui demande ne s'accepte pas lui-même, et ne peut pas encore écrire.
    let vers_bob = format!("/amis/{}", bob.id);
    refuse(e.faire(&alice, "PUT", &vers_bob, Value::Null).await, CodeErreur::Introuvable);
    let prive = format!("/conversations/{}", bob.id);
    refuse(e.faire(&alice, "PUT", &prive, Value::Null).await, CodeErreur::Interdit);
    reussi(e.faire(&bob, "PUT", &format!("/amis/{}", alice.id), Value::Null).await);
    let conversation: ConversationPrivee = lu(e.faire(&alice, "PUT", &prive, Value::Null).await);
    let salon = conversation.salon.0;
    let retour = format!("/conversations/{}", alice.id);
    let la_meme: ConversationPrivee = lu(e.faire(&bob, "PUT", &retour, Value::Null).await);
    assert_eq!((la_meme.salon.0, la_meme.avec.0), (salon, alice.id));
    let message: Message = lu(e.ecrire(&bob, salon, "1", "coucou").await);
    assert_eq!(e.etat_de(&alice).await.lectures[0].non_lus, 1);
    let profil: Profil = e.lire(&alice, &format!("/utilisateurs/{}", bob.id)).await;
    assert!(profil.amis_depuis.is_some());
    // Une conversation n'a pas de réglages de serveur.
    let chemin = format!("/salons/{salon}");
    refuse(e.faire(&alice, "DELETE", &chemin, Value::Null).await, CodeErreur::Introuvable);
    let chemin = format!("/messages/{}", message.id.0);
    refuse(e.faire(&alice, "DELETE", &chemin, Value::Null).await, CodeErreur::Interdit);

    // Un serveur ne s'ouvre qu'avec des amis.
    let demande = |qui: &Personne| json!({"nom": "x", "image": "feu", "ambiance": "caramel", "inviter": [qui.id]});
    refuse(e.faire(&alice, "POST", "/serveurs", demande(&carl)).await, CodeErreur::Interdit);
    assert!(e.etat_de(&alice).await.serveurs.is_empty());

    let blocage = format!("/blocages/{}", bob.id);
    reussi(e.faire(&alice, "PUT", &blocage, Value::Null).await);
    assert_eq!(relation(e.etat_de(&alice).await), Some(EtatRelation::Bloque));
    assert_eq!(relation(e.etat_de(&bob).await), None);
    for qui in [&alice, &bob] {
        refuse(e.ecrire(qui, salon, "2", "x").await, CodeErreur::Interdit);
    }
    // La demande de la personne bloquée semble partie, mais n'arrive pas.
    reussi(e.faire(&bob, "POST", "/amis", json!({"pseudo": "alice"})).await);
    assert_eq!(relation(e.etat_de(&bob).await), Some(EtatRelation::DemandeEnvoyee));
    assert_eq!(relation(e.etat_de(&alice).await), Some(EtatRelation::Bloque));
    reussi(e.faire(&alice, "DELETE", &blocage, Value::Null).await);
    assert!(
        relation(e.etat_de(&alice).await).is_none() && relation(e.etat_de(&bob).await).is_none()
    );
    reussi(e.ecrire(&bob, salon, "3", "x").await);
}

#[tokio::test]
async fn vocal() {
    let e = Essai::nouveau().await;
    let (alice, bob) = (e.personne("alice").await, e.personne("bob").await);
    let (serveur, texte, vocal) = e.serveur(&alice).await;
    let corps = json!({"nom": "Autre", "genre": {"type": "vocal", "decor": "campement"}});
    let chemin = format!("/serveurs/{serveur}/salons");
    let autre: Salon = lu(e.faire(&alice, "POST", &chemin, corps).await);
    let autre = autre.id.0;
    let chemin = |salon: i64| format!("/salons/{salon}/vocal");
    let droits = |acces: AccesVocal| -> Claims {
        assert_eq!(acces.url, "wss://voix.exemple.fr");
        TokenVerifier::with_api_key("ondcord", SECRET).verify(&acces.jeton.0).unwrap()
    };

    let d = droits(lu(e.faire(&alice, "POST", &chemin(vocal), Value::Null).await));
    assert_eq!(
        (d.sub.as_str(), d.video.room),
        (alice.id.to_string().as_str(), format!("salon-{vocal}"))
    );
    let reste = d.exp as i64 - maintenant() / 1000;
    assert!((590..=600).contains(&reste), "{reste} s");
    assert!(d.video.room_join && !d.video.room_admin && !d.video.room_create);
    assert!(!d.video.room_list && !d.video.room_record);
    refuse(e.faire(&alice, "POST", &chemin(texte), Value::Null).await, CodeErreur::Invalide);
    refuse(e.faire(&bob, "POST", &chemin(vocal), Value::Null).await, CodeErreur::Introuvable);

    // Le logiciel d'essais : d'autres salons, une identité neuve, et rien dans la présence.
    let d1 = droits(lu(e.jeton("POST", &chemin(vocal), CODE, Value::Null).await));
    let d2 = droits(lu(e.jeton("POST", &chemin(vocal), CODE, Value::Null).await));
    for droits in [&d1, &d2] {
        assert_eq!(droits.video.room, format!("essai-{vocal}"));
        assert!(droits.video.room_join);
        assert!(!droits.video.room_admin && !droits.video.room_create);
        assert!(!droits.video.room_list && !droits.video.room_record);
        assert!((590..=600).contains(&(droits.exp as i64 - maintenant() / 1000)));
    }
    assert_ne!(d1.sub, d2.sub);
    refuse(e.jeton("POST", &chemin(0), CODE, Value::Null).await, CodeErreur::Introuvable);
    refuse(e.jeton("GET", "/etat", CODE, Value::Null).await, CodeErreur::NonConnecte);
    e.webhook("participant_joined", &format!("essai-{vocal}"), alice.id, "PA_0", 1).await;
    assert!(e.etat_de(&alice).await.vocaux.is_empty());

    let ici = |etat: EtatComplet| etat.vocaux.iter().map(|v| v.salon.0).collect::<Vec<_>>();
    let (a, b) = (format!("salon-{vocal}"), format!("salon-{autre}"));
    e.webhook("participant_joined", &a, alice.id, "PA_1", 1000).await;
    assert_eq!(ici(e.etat_de(&alice).await), [vocal]);
    // Changer de salon : une seule présence, quel que soit l'ordre des webhooks.
    e.webhook("participant_joined", &b, alice.id, "PA_2", 2000).await;
    e.webhook("participant_left", &a, alice.id, "PA_1", 1000).await;
    e.webhook("participant_joined", &a, alice.id, "PA_1", 1000).await;
    assert_eq!(ici(e.etat_de(&alice).await), [autre]);
    // Se déconnecter fait quitter le salon et perdre le droit d'y revenir.
    let encore = {
        let mut a = e.etat.base.ecrire().await.unwrap();
        let session = comptes::ouvrir_session(&mut a, alice.id).await.unwrap();
        a.valider().await.unwrap();
        Personne { id: alice.id, jeton: session.jeton.0 }
    };
    reussi(e.faire(&alice, "DELETE", "/session", Value::Null).await);
    assert!(ici(e.etat_de(&encore).await).is_empty());
    e.webhook("participant_joined", &b, alice.id, "PA_3", 3000).await;
    assert!(ici(e.etat_de(&encore).await).is_empty());
    // Une personne qui n'a rien demandé n'entre pas non plus.
    e.webhook("participant_joined", &b, bob.id, "PA_4", 3000).await;
    assert!(ici(e.etat_de(&encore).await).is_empty());

    // Dix personnes au plus.
    let mut a = e.etat.base.ecrire().await.unwrap();
    for i in 0..10 {
        let id = comptes::creer(&mut a, &format!("figurant{i}"), "x", None).await.unwrap();
        sqlx::query("INSERT INTO vocaux VALUES (?, ?, 'x', 0)")
            .bind(id)
            .bind(vocal)
            .execute(&mut *a)
            .await
            .unwrap();
    }
    a.valider().await.unwrap();
    refuse(e.faire(&encore, "POST", &chemin(vocal), Value::Null).await, CodeErreur::SalonPlein);
    reussi(e.faire(&encore, "POST", &chemin(autre), Value::Null).await);

    for _ in 0..20 {
        let essai = e.jeton("POST", &chemin(vocal), "code-de-test-012345678X", Value::Null).await;
        refuse(essai, CodeErreur::NonConnecte);
    }
    refuse(e.jeton("POST", &chemin(vocal), CODE, Value::Null).await, CodeErreur::TropRapide);
}

#[tokio::test]
async fn webhook_verifie() {
    /// Re-signe comme si le jeton avait expiré il y a deux minutes : la vérification tolère une
    /// minute de décalage d'horloge.
    fn perimer(jeton: &str) -> String {
        let (entete, reste) = jeton.split_once('.').unwrap();
        let charge = BASE64_URL_SAFE_NO_PAD.decode(reste.split_once('.').unwrap().0).unwrap();
        let mut droits: Value = serde_json::from_slice(&charge).unwrap();
        droits["exp"] = (maintenant() / 1000 - 120).into();
        let signe = format!("{entete}.{}", BASE64_URL_SAFE_NO_PAD.encode(droits.to_string()));
        let mut hmac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
        hmac.update(signe.as_bytes());
        format!("{signe}.{}", BASE64_URL_SAFE_NO_PAD.encode(hmac.finalize().into_bytes()))
    }
    let e = Essai::nouveau().await;
    let evenement = r#"{"event":"participant_joined","id":"EV_1","createdAt":"1"}"#;
    let heure = Duration::from_secs(3600);
    let bonne = signer(SECRET, evenement, heure);
    let acces: AccesVocal = lu(e.jeton("POST", "/salons/1/vocal", CODE, Value::Null).await);
    let autre_secret = signer("un-autre-secret-0123456789-0123456789", evenement, heure);
    let expiree = perimer(&bonne);
    for (signature, corps, attendu) in [
        (Some(bonne.as_str()), evenement, StatusCode::OK),
        (Some(&bonne), r#"{"event":"room_finished"}"#, StatusCode::UNAUTHORIZED),
        (Some(&autre_secret), evenement, StatusCode::UNAUTHORIZED),
        (Some(&acces.jeton.0), evenement, StatusCode::UNAUTHORIZED),
        (Some(&expiree), evenement, StatusCode::UNAUTHORIZED),
        (Some("n'importe quoi"), evenement, StatusCode::UNAUTHORIZED),
        (None, evenement, StatusCode::UNAUTHORIZED),
    ] {
        assert_eq!(e.signe(corps, signature).await, attendu, "{signature:?} {corps}");
    }
}

#[tokio::test]
async fn page_de_diagnostic_seulement_avec_le_code() {
    let lire = async |routes: Router, chemin: &str| {
        let requete = Request::get(chemin).body(Body::empty()).unwrap();
        routes.oneshot(requete).await.unwrap().status()
    };
    let e = Essai::nouveau().await;
    assert_eq!(lire(e.routes.clone(), "/sante").await, StatusCode::OK);
    assert_eq!(lire(e.routes.clone(), "/").await, StatusCode::OK);
    let mut reglages =
        Reglages::lire(|n| variable(n).filter(|_| n != "ONDCORD_CODE_ACCES")).unwrap();
    reglages.donnees = e.donnees.join("autre");
    let sans = application(Etat::ouvrir(reglages).await.unwrap()).unwrap();
    assert_eq!(lire(sans.clone(), "/").await, StatusCode::NOT_FOUND);
    assert_eq!(lire(sans, "/sante").await, StatusCode::OK);
}

fn image(format: image::ImageFormat) -> Vec<u8> {
    let mut octets = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_fn(40, 20, |x, y| image::Rgb([x as u8 * 6, y as u8 * 12, 90]))
        .write_to(&mut octets, format)
        .unwrap();
    octets.into_inner()
}

#[tokio::test]
async fn fichiers() {
    let e = Essai::nouveau().await;
    let (alice, bob) = (e.personne("alice").await, e.personne("bob").await);
    let (serveur, texte, _) = e.serveur(&alice).await;
    e.inviter(&alice, serveur, &bob).await;
    let envoyer = async |nom: &str, octets: Vec<u8>| -> Reponse {
        let chemin = format!("/fichiers?nom={nom}");
        let (statut, corps) = e.brut(Method::POST, &chemin, &alice.jeton, octets).await;
        (statut, serde_json::from_slice(&corps).unwrap())
    };
    let relire = async |qui: &Personne, piece: &PieceJointe| {
        let chemin = format!("/fichiers/{}", piece.fichier.0);
        e.brut(Method::GET, &chemin, &qui.jeton, vec![]).await
    };

    // Une image perd tout ce qui n'est pas une image.
    let mut piegee = image(image::ImageFormat::Png);
    piegee.extend_from_slice(b"<script>charge cachee</script>");
    let piece: PieceJointe = lu(envoyer("..%2F..%2Fetc%2Fphoto.exe", piegee).await);
    assert_eq!((piece.nom.as_str(), piece.type_mime.as_str()), ("photo.exe", "image/png"));
    assert_eq!((piece.largeur, piece.hauteur), (Some(40), Some(20)));
    let (_, octets) = relire(&alice, &piece).await;
    assert_eq!(octets.len() as u64, piece.octets);
    assert!(!octets.windows(6).any(|m| m == b"script"));
    assert_eq!(crate::limites::hexa(&Sha256::digest(&octets)), piece.fichier.0);
    let jpeg: PieceJointe = lu(envoyer("a.png", image(image::ImageFormat::Jpeg)).await);
    assert_eq!(jpeg.type_mime, "image/jpeg");
    let webp: PieceJointe = lu(envoyer("a.webp", image(image::ImageFormat::WebP)).await);
    assert_eq!((webp.type_mime.as_str(), webp.largeur), ("image/jpeg", Some(40)));

    // Un GIF reste animé, à l'identique.
    let mut gif = Vec::new();
    let mut encodeur = gif::Encoder::new(&mut gif, 4, 4, &[255, 0, 0, 0, 0, 255]).unwrap();
    encodeur.set_repeat(gif::Repeat::Infinite).unwrap();
    for i in 0..3_u8 {
        let pixels = (0..16).map(|p| (p + i) % 2).collect::<Vec<_>>();
        let mut image = gif::Frame::from_indexed_pixels(4, 4, pixels, None);
        image.delay = 7;
        encodeur.write_frame(&image).unwrap();
    }
    encodeur.write_raw_extension(gif::Extension::Comment.into(), &[b"commentaire"]).unwrap();
    drop(encodeur);
    let piece_gif: PieceJointe = lu(envoyer("a.gif", gif.clone()).await);
    assert_eq!(piece_gif.type_mime, "image/gif");
    let (_, octets) = relire(&alice, &piece_gif).await;
    assert!(!octets.windows(11).any(|m| m == b"commentaire"));
    let images = |octets: &[u8]| {
        let mut lecteur = gif::DecodeOptions::new().read_info(octets).unwrap();
        let mut images = Vec::new();
        while let Some(i) = lecteur.read_next_frame().unwrap() {
            images.push((i.delay, i.buffer.to_vec()));
        }
        (lecteur.repeat(), images)
    };
    assert_eq!(images(&octets), images(&gif));

    // Une fausse image, une bombe et un fichier trop gros.
    refuse(envoyer("a.png", b"\x89PNG\r\n\x1a\nrien".to_vec()).await, CodeErreur::FormatRefuse);
    let mut geante = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(12_001, 1).write_to(&mut geante, image::ImageFormat::Png).unwrap();
    refuse(envoyer("a.png", geante.into_inner()).await, CodeErreur::FormatRefuse);
    let mut etendu = Vec::new();
    let mut encodeur = gif::Encoder::new(&mut etendu, 12_001, 1, &[0; 6]).unwrap();
    let pixel = gif::Frame::from_indexed_pixels(1, 1, vec![0], None);
    encodeur.write_frame(&pixel).unwrap();
    drop(encodeur);
    refuse(envoyer("a.gif", etendu).await, CodeErreur::FormatRefuse);
    refuse(envoyer("a", vec![0; 25 * 1024 * 1024 + 1]).await, CodeErreur::TropGros);
    refuse(envoyer("a", vec![]).await, CodeErreur::Invalide);
    let page: PieceJointe = lu(envoyer("a.html", b"<html>".to_vec()).await);
    assert_eq!(page.type_mime, "application/octet-stream");
    let restes = fs::read_dir(e.donnees.join("fichiers")).unwrap();
    assert!(restes.flatten().all(|f| f.file_name().len() == 64));

    // Bob connaît l'empreinte : il ne lit ni ne joint ce qui n'est pas partagé avec lui.
    assert_eq!(relire(&bob, &piece).await.0, StatusCode::NOT_FOUND);
    let joindre = |f: &PieceJointe| json!({"cle": f.fichier.0, "texte": "", "reponse_a": null, "pieces_jointes": [f.fichier]});
    let chemin = format!("/salons/{texte}/messages");
    refuse(e.faire(&bob, "POST", &chemin, joindre(&piece)).await, CodeErreur::Invalide);
    let message: Message = lu(e.faire(&alice, "POST", &chemin, joindre(&piece)).await);
    assert_eq!(message.pieces_jointes, std::slice::from_ref(&piece));
    assert_eq!(relire(&bob, &piece).await.0, StatusCode::OK);
    // L'image d'un serveur se lit entre membres.
    let image_ = json!({"image": {"envoyee": jpeg.fichier}});
    let chemin = format!("/serveurs/{serveur}");
    reussi(e.faire(&alice, "PATCH", &chemin, image_).await);
    assert_eq!(relire(&bob, &jpeg).await.0, StatusCode::OK);
    refuse(
        e.faire(&alice, "PATCH", &chemin, json!({"image": {"envoyee": page.fichier}})).await,
        CodeErreur::Invalide,
    );
    let sortie = format!("/serveurs/{serveur}/membres/{}", bob.id);
    reussi(e.faire(&bob, "DELETE", &sortie, Value::Null).await);
    for perdue in [&piece, &jpeg] {
        assert_eq!(relire(&bob, perdue).await.0, StatusCode::NOT_FOUND);
    }

    // Un jour plus tard, ce qui ne sert pas s'efface : la base d'abord, le disque au passage suivant.
    e.vieillir().await;
    let restes = e.ranges();
    let mut attendus = vec![piece.fichier.0, jpeg.fichier.0];
    attendus.sort();
    assert_eq!(restes, attendus);
}

#[tokio::test]
async fn photo_de_profil() {
    let e = Essai::nouveau().await;
    let (alice, bob, mallory) =
        (e.personne("alice").await, e.personne("bob").await, e.personne("mallory").await);
    let (serveur, ..) = e.serveur(&alice).await;
    e.inviter(&alice, serveur, &bob).await;
    let poser = async |octets: Vec<u8>| -> Reponse {
        let (statut, corps) = e.brut(Method::PUT, "/moi/photo", &alice.jeton, octets).await;
        (statut, serde_json::from_slice(&corps).unwrap())
    };
    let relire = async |qui: &Personne, photo: &str| {
        e.brut(Method::GET, &format!("/fichiers/{photo}"), &qui.jeton, vec![]).await
    };
    let photo_chez = async |qui: &Personne| {
        let vus = e.etat_de(qui).await.utilisateurs;
        vus.into_iter().find(|u| u.id.0 == alice.id).unwrap().photo.map(|p| p.0)
    };

    // Recadrée au centre, réduite, et ramenée à une image sans rien d'autre.
    let mut grande = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_fn(1600, 900, |x, _| match x {
        350..1250 => image::Rgb([0, 200, 0]),
        _ => image::Rgb([200, 0, 0]),
    })
    .write_to(&mut grande, image::ImageFormat::Png)
    .unwrap();
    let mut grande = grande.into_inner();
    grande.extend_from_slice(b"<script>");
    let adresse = e.adresse().await;
    let depart = e.etat_de(&bob).await.dernier_evenement;
    let vu: Utilisateur = lu(poser(grande).await);
    let photo = vu.photo.unwrap().0;
    let (statut, octets) = relire(&bob, &photo).await;
    assert_eq!(statut, StatusCode::OK);
    let relue = image::load_from_memory(&octets).unwrap().into_rgb8();
    assert_eq!(relue.dimensions(), (512, 512));
    assert!(relue.pixels().all(|p| p.0[0] < 40 && p.0[1] > 160));
    assert!(!octets.windows(8).any(|m| m == b"<script>"));
    // Bob l'apprend tout de suite. Mallory ne la voit pas.
    let mut chez_bob = Direct::ouvrir(&adresse, &bob.jeton, Some(depart)).await;
    assert!(chez_bob.evenements().await.iter().any(|e| matches!(
        &e.contenu,
        ContenuEvenement::UtilisateurChange { utilisateur: u }
            if u.id.0 == alice.id && u.photo.as_ref().is_some_and(|p| p.0 == photo)
    )));
    assert_eq!(photo_chez(&bob).await, Some(photo.clone()));
    assert_eq!(relire(&mallory, &photo).await.0, StatusCode::NOT_FOUND);

    // Une petite image n'est pas agrandie. L'ancienne n'est plus montrée à personne d'autre.
    let vu: Utilisateur = lu(poser(image(image::ImageFormat::Jpeg)).await);
    let petite = vu.photo.unwrap().0;
    let (_, octets) = relire(&bob, &petite).await;
    let relue = image::load_from_memory(&octets).unwrap();
    assert_eq!((relue.width(), relue.height()), (20, 20));
    assert_eq!(relire(&bob, &photo).await.0, StatusCode::NOT_FOUND);
    for refusee in [b"\x89PNG\r\n\x1a\nrien".to_vec(), b"GIF89a".to_vec(), b"texte".to_vec()] {
        refuse(poser(refusee).await, CodeErreur::FormatRefuse);
    }
    refuse(poser(vec![]).await, CodeErreur::Invalide);
    assert_eq!(photo_chez(&bob).await, Some(petite.clone()));

    e.vieillir().await;
    assert_eq!(e.ranges(), [petite.as_str()]);
    let vu: Utilisateur = lu(e.faire(&alice, "DELETE", "/moi/photo", Value::Null).await);
    assert_eq!((vu.photo, photo_chez(&bob).await), (None, None));
    assert_eq!(relire(&bob, &petite).await.0, StatusCode::NOT_FOUND);
    e.vieillir().await;
    assert!(e.ranges().is_empty());
}

#[tokio::test]
async fn soundboard() {
    let e = Essai::nouveau().await;
    let (alice, bob, chloe) =
        (e.personne("alice").await, e.personne("bob").await, e.personne("chloe").await);
    let (serveur, _, vocal) = e.serveur(&alice).await;
    for qui in [&bob, &chloe] {
        e.inviter(&alice, serveur, qui).await;
    }
    let effacer = async |qui: &Personne, son: &Son| {
        e.faire(qui, "DELETE", &format!("/sons/{}", son.id.0), Value::Null).await
    };

    // Un simple membre ajoute. Le son est converti, et chacun peut le lire.
    let son: Son = lu(e.ajouter_son(&bob, serveur, infos_son(), SON.into()).await);
    assert_eq!((son.nom.as_str(), son.duree_ms, son.position), ("Fanfare", 500, 0));
    assert_eq!(son.ajoute_par.0, bob.id);
    let chemin = format!("/fichiers/{}", son.fichier.0);
    let (statut, octets) = e.brut(Method::GET, &chemin, &chloe.jeton, vec![]).await;
    assert_eq!((statut, &octets[..4]), (StatusCode::OK, &b"OggS"[..]));
    assert_eq!(e.etat_de(&chloe).await.sons, std::slice::from_ref(&son));

    for (champ, valeur) in [
        ("nom", json!(" ")),
        ("icone", json!("../x")),
        ("couleur", json!("rose")),
        ("fin_ms", json!(0)),
        ("fin_ms", json!(10_001)),
        ("debut_ms", json!(600)),
    ] {
        let mut infos = infos_son();
        infos[champ] = valeur;
        let reponse = e.ajouter_son(&bob, serveur, infos, SON.into()).await;
        refuse(reponse, CodeErreur::Invalide);
    }
    for volume in [-0.1, 1.6] {
        let mut infos = infos_son();
        infos["volume"] = json!(volume);
        let reponse = e.ajouter_son(&bob, serveur, infos, SON.into()).await;
        refuse(reponse, CodeErreur::Invalide);
    }
    let loin = json!({"nom": "x", "icone": "x", "couleur": "ciel", "debut_ms": 700_000, "fin_ms": 700_100});
    refuse(e.ajouter_son(&bob, serveur, loin, SON.into()).await, CodeErreur::Invalide);
    for faux in [&b"du texte"[..], b"\x89PNG\r\n\x1a\n", b"ID3", &[0xFF, 0xFB, 0, 0]] {
        let reponse = e.ajouter_son(&bob, serveur, infos_son(), faux.into()).await;
        refuse(reponse, CodeErreur::FormatRefuse);
    }

    // L'auteur ou un administrateur supprime, pas un autre membre.
    let autre: Son = lu(e.ajouter_son(&chloe, serveur, infos_son(), SON.into()).await);
    assert_eq!((autre.position, &autre.fichier), (1, &son.fichier));
    refuse(effacer(&chloe, &son).await, CodeErreur::Interdit);
    reussi(effacer(&chloe, &autre).await);
    refuse(effacer(&chloe, &autre).await, CodeErreur::Introuvable);
    let autre: Son = lu(e.ajouter_son(&chloe, serveur, infos_son(), SON.into()).await);
    reussi(effacer(&alice, &autre).await);
    e.vieillir().await;
    assert_eq!(e.ranges(), [son.fichier.0.as_str()]);

    // Trente-deux au plus.
    let mut a = e.etat.base.ecrire().await.unwrap();
    for _ in 1..32 {
        sqlx::query("INSERT INTO sons (serveur, nom, icone, couleur, position, duree_ms, fichier, ajoute_par)
            SELECT serveur, nom, icone, couleur, position, duree_ms, fichier, ajoute_par FROM sons LIMIT 1")
            .execute(&mut *a).await.unwrap();
    }
    a.valider().await.unwrap();
    let reponse = e.ajouter_son(&alice, serveur, infos_son(), SON.into()).await;
    refuse(reponse, CodeErreur::SoundboardPleine);

    // Jouer : seulement dans un salon vocal de ce serveur, une fois par seconde, aux présents.
    let (ailleurs, _, vocal_ailleurs) = e.serveur(&bob).await;
    let etranger: Son = lu(e.ajouter_son(&bob, ailleurs, infos_son(), SON.into()).await);
    let adresse = e.adresse().await;
    let mut chez = Vec::new();
    for qui in [&alice, &bob, &chloe] {
        let mut direct = Direct::ouvrir(&adresse, &qui.jeton, None).await;
        direct.evenements().await;
        chez.push(direct);
    }
    let [chez_alice, chez_bob, chez_chloe] = &mut chez[..] else { panic!() };
    let entrer = async |qui: &Personne, salon: i64, sid: &str| {
        reussi(e.faire(qui, "POST", &format!("/salons/{salon}/vocal"), Value::Null).await);
        let quand = maintenant();
        e.webhook("participant_joined", &format!("salon-{salon}"), qui.id, sid, quand).await;
    };
    async fn suite(direct: &mut Direct) -> Vec<MessageServeur> {
        let mut recus = Vec::new();
        while let Some(message) = direct.recevoir().await {
            if !matches!(message, MessageServeur::Evenement(_)) {
                recus.push(message);
            }
        }
        recus
    }
    let code = |recus: Vec<MessageServeur>| match &recus[..] {
        [MessageServeur::Erreur { erreur }] => erreur.code,
        autre => panic!("{autre:?}"),
    };
    let jouer = |son: &Son| json!({"type": "jouer_son", "son": son.id});
    chez_bob.envoyer(jouer(&son)).await;
    assert_eq!(code(suite(chez_bob).await), CodeErreur::Interdit);
    entrer(&bob, vocal_ailleurs, "PA_1").await;
    chez_bob.envoyer(jouer(&son)).await;
    assert_eq!(code(suite(chez_bob).await), CodeErreur::Interdit);
    chez_chloe.envoyer(jouer(&etranger)).await;
    assert_eq!(code(suite(chez_chloe).await), CodeErreur::Introuvable);
    entrer(&bob, vocal, "PA_2").await;
    entrer(&alice, vocal, "PA_3").await;
    suite(chez_alice).await;
    suite(chez_bob).await;
    suite(chez_chloe).await;
    chez_bob.envoyer(jouer(&son)).await;
    chez_bob.envoyer(jouer(&son)).await;
    let joue = MessageServeur::Ephemere {
        contenu: Ephemere::SonJoue {
            salon: IdSalon(vocal),
            son: son.id,
            par: IdUtilisateur(bob.id),
        },
    };
    let recus = suite(chez_bob).await;
    assert_eq!(recus.iter().filter(|m| **m == joue).count(), 1);
    let refus = recus.into_iter().filter(|m| *m != joue).collect();
    assert_eq!(code(refus), CodeErreur::TropRapide);
    assert_eq!(suite(chez_alice).await, std::slice::from_ref(&joue));
    assert!(suite(chez_chloe).await.is_empty());
    chez_bob.envoyer(jouer(&son)).await;
    assert_eq!(suite(chez_bob).await, [joue]);
}

#[tokio::test]
async fn messages_epingles() {
    let e = Essai::nouveau().await;
    let (alice, bob) = (e.personne("alice").await, e.personne("bob").await);
    let (serveur, texte, _) = e.serveur(&alice).await;
    e.inviter(&alice, serveur, &bob).await;
    let un: Message = lu(e.ecrire(&alice, texte, "1", "le code du portail").await);
    let deux: Message = lu(e.ecrire(&bob, texte, "2", "la date").await);
    assert!(!un.epingle);
    let changer = async |qui: &Personne, methode, m: &Message| {
        e.faire(qui, methode, &format!("/messages/{}/epingle", m.id.0), Value::Null).await
    };
    let liste = format!("/salons/{texte}/epingles");

    // Un membre lit la liste, un administrateur la tient. Recommencer ne change rien.
    refuse(changer(&bob, "PUT", &un).await, CodeErreur::Interdit);
    for message in [&deux, &un, &un] {
        reussi(changer(&alice, "PUT", message).await);
    }
    refuse(changer(&bob, "DELETE", &deux).await, CodeErreur::Interdit);
    let page: PageMessages = e.lire(&bob, &liste).await;
    let ids: Vec<_> = page.messages.iter().map(|m| (m.id, m.epingle)).collect();
    assert_eq!(ids, [(un.id, true), (deux.id, true)]);
    reussi(changer(&alice, "DELETE", &deux).await);
    let page: PageMessages = e.lire(&bob, &liste).await;
    assert_eq!(page.messages.len(), 1);

    // Pas dans une conversation privée.
    let prive: ConversationPrivee =
        lu(e.faire(&alice, "PUT", &format!("/conversations/{}", bob.id), Value::Null).await);
    let mot: Message = lu(e.ecrire(&alice, prive.salon.0, "3", "entre nous").await);
    refuse(changer(&alice, "PUT", &mot).await, CodeErreur::Interdit);

    // Cinquante au plus.
    let mut a = e.etat.base.ecrire().await.unwrap();
    for n in 0..49 {
        sqlx::query(
            "INSERT INTO messages (salon, auteur, texte, cherchable, envoye_le, cle, epingle)
             VALUES (?, ?, 'x', 'x', 1, ?, 1)",
        )
        .bind(texte)
        .bind(alice.id)
        .bind(format!("p{n}"))
        .execute(&mut *a)
        .await
        .unwrap();
    }
    a.valider().await.unwrap();
    refuse(changer(&alice, "PUT", &deux).await, CodeErreur::Invalide);
    reussi(changer(&alice, "DELETE", &un).await);
    reussi(changer(&alice, "PUT", &deux).await);
}

#[tokio::test]
async fn autocollants() {
    let e = Essai::nouveau().await;
    let (alice, bob, chloe, zoe) = (
        e.personne("alice").await,
        e.personne("bob").await,
        e.personne("chloe").await,
        e.personne("zoe").await,
    );
    let (serveur, texte, _) = e.serveur(&alice).await;
    for qui in [&bob, &chloe] {
        e.inviter(&alice, serveur, qui).await;
    }
    let png = || image(image::ImageFormat::Png);
    let effacer = async |qui: &Personne, a: &Autocollant| {
        e.faire(qui, "DELETE", &format!("/autocollants/{}", a.id.0), Value::Null).await
    };
    let relire = async |qui: &Personne, fichier: &IdFichier| {
        e.brut(Method::GET, &format!("/fichiers/{}", fichier.0), &qui.jeton, vec![]).await.0
    };

    // Un simple membre ajoute ; ceux qui arrivent ensuite l'ont aussi.
    let colle: Autocollant = lu(e.coller(&bob, serveur, "Joie", png()).await);
    assert_eq!((colle.nom.as_str(), colle.largeur, colle.hauteur), ("Joie", 40, 20));
    assert_eq!(colle.ajoute_par.0, bob.id);
    assert_eq!(e.etat_de(&chloe).await.autocollants, std::slice::from_ref(&colle));
    assert_eq!(relire(&chloe, &colle.fichier).await, StatusCode::OK);
    assert_eq!(relire(&zoe, &colle.fichier).await, StatusCode::NOT_FOUND);

    // PNG, WebP ou GIF, 512 pixels et 1 Mo au plus, avec un nom.
    refuse(e.coller(&bob, serveur, "%20", png()).await, CodeErreur::Invalide);
    let jpeg = image(image::ImageFormat::Jpeg);
    for faux in [jpeg, b"du texte".to_vec(), b"\x89PNG\r\n\x1a\nrien".to_vec()] {
        refuse(e.coller(&bob, serveur, "x", faux).await, CodeErreur::FormatRefuse);
    }
    let taille = |l, h| {
        let mut octets = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(l, h).write_to(&mut octets, image::ImageFormat::Png).unwrap();
        octets.into_inner()
    };
    refuse(e.coller(&bob, serveur, "x", taille(513, 1)).await, CodeErreur::FormatRefuse);
    let limite: Autocollant = lu(e.coller(&bob, serveur, "x", taille(1, 512)).await);
    reussi(effacer(&bob, &limite).await);
    let lourd = vec![0; 1024 * 1024 + 1];
    refuse(e.coller(&bob, serveur, "x", lourd).await, CodeErreur::TropGros);

    // Envoyé sans texte. Seulement dans son serveur, ou en privé par un de ses membres.
    let envoi = |cle: &str, id: i64| json!({"cle": cle, "texte": "", "reponse_a": null, "pieces_jointes": [], "autocollant": id});
    let ici = format!("/salons/{texte}/messages");
    let envoye: Message = lu(e.faire(&chloe, "POST", &ici, envoi("1", colle.id.0)).await);
    let montre = envoye.autocollant.clone().unwrap();
    assert_eq!((&montre.nom, &montre.fichier, montre.largeur), (&colle.nom, &colle.fichier, 40));
    refuse(e.faire(&chloe, "POST", &ici, envoi("2", 999)).await, CodeErreur::Invalide);
    let (_, ailleurs, _) = e.serveur(&bob).await;
    let ailleurs = format!("/salons/{ailleurs}/messages");
    refuse(e.faire(&bob, "POST", &ailleurs, envoi("3", colle.id.0)).await, CodeErreur::Invalide);
    e.amis(&zoe, &bob, "bob").await;
    let prive: ConversationPrivee =
        lu(e.faire(&bob, "PUT", &format!("/conversations/{}", zoe.id), Value::Null).await);
    let prive = format!("/salons/{}/messages", prive.salon.0);
    refuse(e.faire(&zoe, "POST", &prive, envoi("4", colle.id.0)).await, CodeErreur::Invalide);
    reussi(e.faire(&bob, "POST", &prive, envoi("5", colle.id.0)).await);
    assert_eq!(relire(&zoe, &colle.fichier).await, StatusCode::OK);

    // L'auteur ou un administrateur supprime, pas un autre membre.
    refuse(effacer(&chloe, &colle).await, CodeErreur::Interdit);
    reussi(effacer(&alice, &colle).await);
    refuse(effacer(&alice, &colle).await, CodeErreur::Introuvable);
    assert!(e.etat_de(&chloe).await.autocollants.is_empty());
    refuse(e.faire(&bob, "POST", &ici, envoi("6", colle.id.0)).await, CodeErreur::Invalide);

    // Les anciens messages le montrent toujours, même après le ménage, et se modifient sans texte.
    e.vieillir().await;
    let page: PageMessages = e.lire(&alice, &ici).await;
    assert_eq!(page.messages[0].autocollant.as_ref(), Some(&montre));
    assert_eq!(relire(&alice, &colle.fichier).await, StatusCode::OK);
    let chemin = format!("/messages/{}", envoye.id.0);
    reussi(e.faire(&chloe, "PATCH", &chemin, json!({"texte": ""})).await);

    // Cinquante au plus.
    lu::<Autocollant>(e.coller(&bob, serveur, "x", png()).await);
    let mut a = e.etat.base.ecrire().await.unwrap();
    for _ in 1..50 {
        sqlx::query(
            "INSERT INTO autocollants (serveur, nom, fichier, ajoute_par)
             SELECT serveur, nom, fichier, ajoute_par FROM autocollants LIMIT 1",
        )
        .execute(&mut *a)
        .await
        .unwrap();
    }
    a.valider().await.unwrap();
    refuse(e.coller(&bob, serveur, "x", png()).await, CodeErreur::Invalide);

    // Plus rien ne le montre : le fichier part. Les deux copies vivent dans deux messages.
    let suppression = json!({"nom": "Raclette"});
    reussi(e.faire(&alice, "DELETE", &format!("/serveurs/{serveur}"), suppression).await);
    e.vieillir().await;
    assert_eq!(e.ranges(), [colle.fichier.0.as_str()]);
    let page: PageMessages = e.lire(&zoe, &prive).await;
    let dernier = page.messages[0].id.0;
    reussi(e.faire(&bob, "DELETE", &format!("/messages/{dernier}"), Value::Null).await);
    e.vieillir().await;
    assert!(e.ranges().is_empty());
}

#[tokio::test]
async fn gifs_de_klipy() {
    let mut e = Essai::nouveau().await;
    let (alice, bob, zoe) =
        (e.personne("alice").await, e.personne("bob").await, e.personne("zoe").await);
    refuse(e.faire(&alice, "GET", "/gifs/cle", Value::Null).await, CodeErreur::PasDisponible);
    let mut reglages = Reglages::lire(variable).unwrap();
    reglages.donnees = e.donnees.clone();
    reglages.klipy = Some("cle-d-essai".into());
    e.etat = Etat::ouvrir(reglages).await.unwrap();
    e.routes = application(e.etat.clone()).unwrap();
    for i in 0..31 {
        let reponse = e.faire(&alice, "GET", "/gifs/cle", Value::Null).await;
        if i == 30 {
            refuse(reponse, CodeErreur::TropRapide);
        } else {
            assert_eq!(lu::<CleGifs>(reponse).cle.0, "cle-d-essai");
        }
    }

    let (serveur, texte, _) = e.serveur(&alice).await;
    e.inviter(&alice, serveur, &bob).await;
    let salon = format!("/salons/{texte}/messages");
    let gif = json!({"adresse": "https://static.klipy.com/ii/a.gif", "apercu": "https://static2.klipy.com/b.gif",
        "description": "Chat", "largeur": 498, "hauteur": 280});
    let envoi = |cle: &str, texte: &str, gif: &Value| json!({"cle": cle, "texte": texte, "reponse_a": null, "pieces_jointes": [], "gif": gif});
    // Le serveur contrôle chaque champ : les autres chargeraient l'adresse telle quelle.
    for (champ, valeur) in [
        ("adresse", json!("https://exemple.fr/pisteur.gif")),
        ("apercu", json!("http://static.klipy.com/a.gif")),
        ("adresse", json!("https://static.klipy.com@127.0.0.1/a.gif")),
        ("description", json!("x".repeat(101))),
        ("largeur", json!(0)),
        ("hauteur", json!(5000)),
    ] {
        let mut mauvais = gif.clone();
        mauvais[champ] = valeur;
        refuse(
            e.faire(&alice, "POST", &salon, envoi("x", "", &mauvais)).await,
            CodeErreur::Invalide,
        );
    }
    refuse(
        e.faire(&alice, "POST", &salon, envoi("x", "", &Value::Null)).await,
        CodeErreur::Invalide,
    );
    refuse(e.faire(&zoe, "POST", &salon, envoi("x", "", &gif)).await, CodeErreur::Introuvable);

    let envoye: Message = lu(e.faire(&alice, "POST", &salon, envoi("1", "", &gif)).await);
    assert_eq!(serde_json::to_value(&envoye.gif).unwrap(), gif);
    let sans: Message = lu(e.faire(&alice, "POST", &salon, envoi("2", "a", &Value::Null)).await);
    assert_eq!(sans.gif, None);
    let page: PageMessages = e.lire(&bob, &salon).await;
    assert_eq!(page.messages, [envoye.clone(), sans.clone()]);
    refuse(e.faire(&zoe, "GET", &salon, Value::Null).await, CodeErreur::Introuvable);

    // Le GIF survit à une modification, et permet encore un texte vide.
    let modifier = async |id: IdMessage, texte: &str| {
        e.faire(&alice, "PATCH", &format!("/messages/{}", id.0), json!({"texte": texte})).await
    };
    reussi(modifier(envoye.id, "regarde").await);
    reussi(modifier(envoye.id, "").await);
    refuse(modifier(sans.id, "").await, CodeErreur::Invalide);
    let page: PageMessages = e.lire(&bob, &salon).await;
    assert_eq!(page.messages[0].gif, envoye.gif);
}

#[tokio::test]
async fn sauvegarde_puis_restauration() {
    let mut e = Essai::nouveau().await;
    let alice = e.personne("alice").await;
    let (_, salon, _) = e.serveur(&alice).await;
    let (_, piece) =
        e.brut(Method::POST, "/fichiers?nom=a", &alice.jeton, b"garde-moi".to_vec()).await;
    let piece: PieceJointe = serde_json::from_slice(&piece).unwrap();
    let demande =
        json!({"cle": "1", "texte": "avant", "reponse_a": null, "pieces_jointes": [piece.fichier]});
    let chemin = format!("/salons/{salon}/messages");
    reussi(e.faire(&alice, "POST", &chemin, demande).await);

    let dossier = e.donnees.join("sauvegardes");
    fs::create_dir_all(dossier.join("2020-01-01-000000")).unwrap();
    let nom = admin::sauvegarder(&e.donnees).await.unwrap();
    assert!(!dossier.join("2020-01-01-000000").exists());
    let apres: Message = lu(e.ecrire(&alice, salon, "2", "après").await);
    let numero = e.etat_de(&alice).await.dernier_evenement;

    // Serveur en marche, ou nom qui sort du dossier : refus, sans rien toucher.
    let verrou = admin::verrouiller(&e.donnees).unwrap();
    assert!(admin::restaurer(&e.donnees, &nom).await.is_err());
    drop(verrou);
    assert!(admin::restaurer(&e.donnees, "../..").await.is_err());
    fs::remove_file(e.donnees.join("fichiers").join(&piece.fichier.0)).unwrap();
    admin::restaurer(&e.donnees, &nom).await.unwrap();

    let mut reglages = Reglages::lire(variable).unwrap();
    reglages.donnees = e.donnees.clone();
    e.etat = Etat::ouvrir(reglages).await.unwrap();
    e.routes = application(e.etat.clone()).unwrap();
    // Les anciennes sessions sont fermées.
    refuse(e.faire(&alice, "GET", "/etat", Value::Null).await, CodeErreur::NonConnecte);
    let mut a = e.etat.base.ecrire().await.unwrap();
    let session = comptes::ouvrir_session(&mut a, alice.id).await.unwrap();
    a.valider().await.unwrap();
    let alice = Personne { id: alice.id, jeton: session.jeton.0 };
    let page: PageMessages = e.lire(&alice, &chemin).await;
    assert_eq!(page.messages.iter().map(|m| m.texte.as_str()).collect::<Vec<_>>(), ["avant"]);
    let (_, relu) =
        e.brut(Method::GET, &format!("/fichiers/{}", piece.fichier.0), &alice.jeton, vec![]).await;
    assert_eq!(relu, b"garde-moi");
    // Aucun numéro ne resert, et un client en avance est renvoyé à l'état complet.
    let nouveau: Message = lu(e.ecrire(&alice, salon, "3", "ensuite").await);
    assert!(nouveau.id > apres.id);
    let adresse = e.adresse().await;
    let mut direct = Direct::ouvrir(&adresse, &alice.jeton, Some(numero)).await;
    assert_eq!(direct.recevoir().await, Some(MessageServeur::Resynchroniser));
}

/// Le texte rangé dans la base est celui du protocole.
#[test]
fn enumerations_en_texte() {
    assert_eq!(texte(&Role::Proprietaire).unwrap(), "proprietaire");
    assert_eq!(texte(&Presence::HorsLigne).unwrap(), "hors_ligne");
    assert_eq!(texte(&EtatRelation::DemandeEnvoyee).unwrap(), "demande_envoyee");
}

impl Essai {
    /// Une requête sans session, vue comme venant de cette adresse.
    async fn depuis(&self, ip: &str, methode: &str, chemin: &str, corps: Value) -> Reponse {
        let requete = Request::builder()
            .method(methode)
            .uri(format!("/api/v1{chemin}"))
            .header(protocole::ENTETE_VERSION, VERSION)
            .extension(axum::extract::ConnectInfo(std::net::SocketAddr::from((
                [127, 0, 0, 1],
                8080,
            ))))
            .header("x-forwarded-for", ip)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(corps.to_string()))
            .unwrap();
        let reponse = self.routes.clone().oneshot(requete).await.unwrap();
        let statut = reponse.status();
        let octets = axum::body::to_bytes(reponse.into_body(), usize::MAX).await.unwrap();
        (statut, serde_json::from_slice(&octets).unwrap_or(Value::Null))
    }
}

#[tokio::test]
async fn bonjour_en_attente_par_adresse() {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let e = Essai::nouveau().await;
    let adresse = e.adresse().await;
    let ouvrir = async |ip: &str| {
        let mut demande = adresse.as_str().into_client_request().unwrap();
        demande.headers_mut().insert("x-forwarded-for", ip.parse().unwrap());
        tokio_tungstenite::connect_async(demande).await.map(|(prise, _)| prise)
    };
    let mut muettes = Vec::new();
    for _ in 0..10 {
        muettes.push(ouvrir("192.0.2.1").await.unwrap());
    }
    assert!(ouvrir("192.0.2.1").await.is_err());
    assert!(ouvrir("192.0.2.2").await.is_ok());
    // Une connexion fermée rend sa place.
    muettes.pop().unwrap().close(None).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(ouvrir("192.0.2.1").await.is_ok());
}

#[tokio::test]
async fn codes_d_invitation() {
    let e = Essai::nouveau().await;
    let (chef, bob, carl) =
        (e.personne("chef").await, e.personne("bob").await, e.personne("carl").await);
    let (serveur, _, _) = e.serveur(&chef).await;
    e.inviter(&chef, serveur, &bob).await;
    e.inviter(&chef, serveur, &carl).await;
    let chemin = format!("/serveurs/{serveur}/invitations");
    let demande = json!({"utilisations": null, "duree_s": null});
    let du_chef: Invitation = lu(e.faire(&chef, "POST", &chemin, demande.clone()).await);
    let de_carl: Invitation = lu(e.faire(&carl, "POST", &chemin, demande.clone()).await);
    // Un simple membre ne voit que les siens.
    let vus: Vec<Invitation> = e.lire(&carl, &chemin).await;
    assert_eq!(vus.iter().map(|i| &i.code).collect::<Vec<_>>(), [&de_carl.code]);
    assert!(e.lire::<Vec<Invitation>>(&bob, &chemin).await.is_empty());
    assert_eq!(e.lire::<Vec<Invitation>>(&chef, &chemin).await.len(), 2);

    // Partir de soi-même ne touche pas aux codes.
    reussi(
        e.faire(&carl, "DELETE", &format!("/serveurs/{serveur}/membres/{}", carl.id), Value::Null)
            .await,
    );
    assert_eq!(e.lire::<Vec<Invitation>>(&chef, &chemin).await.len(), 2);
    // Une exclusion les ferme tous.
    reussi(
        e.faire(&chef, "DELETE", &format!("/serveurs/{serveur}/membres/{}", bob.id), Value::Null)
            .await,
    );
    for code in [&du_chef.code, &de_carl.code] {
        let retour = e.faire(&bob, "POST", &format!("/invitations/{code}"), Value::Null).await;
        refuse(retour, CodeErreur::InvitationInvalide);
    }
}

#[tokio::test]
async fn place_des_fichiers() {
    let e = Essai::nouveau().await;
    let alice = e.personne("alice").await;
    let envoyer = async |essai: &Essai, octets: &[u8]| -> Reponse {
        let envoi = essai.brut(Method::POST, "/fichiers?nom=a", &alice.jeton, octets.to_vec());
        let (statut, corps) = envoi.await;
        (statut, serde_json::from_slice(&corps).unwrap())
    };
    let mut a = e.etat.base.ecrire().await.unwrap();
    for sql in [
        "INSERT INTO fichiers (empreinte, type_mime, octets) VALUES ('gros', 'x', 2147483638)",
        "INSERT INTO envois SELECT 'gros', id, 'gros', 0 FROM utilisateurs",
    ] {
        sqlx::query(sql).execute(&mut *a).await.unwrap();
    }
    a.valider().await.unwrap();
    // Dix octets de reste, et renvoyer le même fichier ne compte pas deux fois.
    reussi(envoyer(&e, b"0123456789").await);
    reussi(envoyer(&e, b"0123456789").await);
    refuse(envoyer(&e, b"x").await, CodeErreur::TropGros);

    // Disque presque plein : refus avant de recevoir quoi que ce soit.
    let mut reglages = Reglages::lire(variable).unwrap();
    assert_eq!(reglages.libre_min, 5 * 1024 * 1024 * 1024);
    reglages.donnees = e.donnees.clone();
    reglages.libre_min = u64::MAX;
    let etat = Etat::ouvrir(reglages).await.unwrap();
    let plein =
        Essai { routes: application(etat.clone()).unwrap(), etat, donnees: e.donnees.join("x") };
    refuse(envoyer(&plein, b"0123456789").await, CodeErreur::TropGros);
}

/// Les échecs des autres ne ferment pas la porte à qui est déjà venu de cette adresse.
#[tokio::test]
async fn compte_attaque() {
    let e = Essai::nouveau().await;
    let mdp = crate::limites::hexa(&crate::limites::alea::<8>().unwrap());
    let mut a = e.etat.base.ecrire().await.unwrap();
    let hache = hacher_maintenant(mdp.as_bytes()).unwrap();
    comptes::creer(&mut a, "alice", &hache, None).await.unwrap();
    a.valider().await.unwrap();
    let essai = async |ip: &str, mdp: &str| {
        let corps = json!({"pseudo": "alice", "mot_de_passe": mdp});
        e.depuis(ip, "POST", "/connexion", corps).await
    };
    reussi(essai("192.0.2.1", &mdp).await);
    // Les /64 d'un même abonné comptent ensemble.
    for i in 0..10 {
        refuse(essai(&format!("2001:db8:0:{i}::1"), "faux").await, CodeErreur::IdentifiantsRefuses);
    }
    refuse(essai("2001:db8:0:99::1", "faux").await, CodeErreur::TropRapide);
    for i in 0..90 {
        let ip = format!("198.51.100.{}", i / 10);
        refuse(essai(&ip, "faux").await, CodeErreur::IdentifiantsRefuses);
    }
    refuse(essai("203.0.113.1", &mdp).await, CodeErreur::TropRapide);
    reussi(essai("192.0.2.1", &mdp).await);
}

#[tokio::test]
async fn cinquante_comptes_au_plus() {
    let e = Essai::nouveau().await;
    let mut a = e.etat.base.ecrire().await.unwrap();
    for i in 0..50 {
        comptes::creer(&mut a, &format!("compte{i}"), "x", None).await.unwrap();
    }
    let refus = comptes::creer(&mut a, "de-trop", "x", None).await.unwrap_err();
    assert_eq!(refus.0.code, CodeErreur::Interdit);
}

// ---------- De bout en bout, avec le vrai client ----------

/// Range la session en mémoire, comme le ferait le trousseau du système.
#[derive(Default)]
struct Memoire(Mutex<HashMap<String, String>>);

impl Trousseau for Memoire {
    fn lire(&self, cle: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(cle).cloned())
    }
    fn ecrire(&self, cle: &str, secret: &str) -> Result<(), String> {
        self.0.lock().unwrap().insert(cle.into(), secret.into());
        Ok(())
    }
    fn effacer(&self, cle: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(cle);
        Ok(())
    }
}

/// Un relais devant le serveur : `couper` ferme tout ce qui passe et ne laisse plus rien entrer.
struct Relais {
    adresse: String,
    passe: watch::Sender<bool>,
}

impl Relais {
    async fn vers(serveur: String) -> Self {
        let ecoute = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let adresse = format!("http://{}", ecoute.local_addr().unwrap());
        let passe = watch::Sender::new(true);
        let suivre = passe.clone();
        tokio::spawn(async move {
            while let Ok((mut client, _)) = ecoute.accept().await {
                let (mut etat, serveur) = (suivre.subscribe(), serveur.clone());
                tokio::spawn(async move {
                    let relayer = async {
                        let mut vers = tokio::net::TcpStream::connect(serveur).await.unwrap();
                        client.set_nodelay(true).unwrap();
                        vers.set_nodelay(true).unwrap();
                        let _ = tokio::io::copy_bidirectional(&mut client, &mut vers).await;
                    };
                    tokio::select! {
                        _ = relayer => {}
                        _ = etat.wait_for(|passe| !passe) => {}
                    }
                });
            }
        });
        Self { adresse, passe }
    }
}

struct Poste {
    client: Client,
    nouvelles: BoxStream<'static, Nouvelle>,
}

impl Poste {
    fn ouvrir(dossier: PathBuf, trousseau: Arc<Memoire>) -> Self {
        let (client, nouvelles) = Client::demarrer_avec(dossier, trousseau).unwrap();
        Self { client, nouvelles: nouvelles.boxed() }
    }

    /// La première nouvelle qui convient ; les autres passent.
    async fn attendre<T>(&mut self, mut choix: impl FnMut(Nouvelle) -> Option<T>) -> T {
        let recherche = async {
            loop {
                if let Some(trouve) = choix(self.nouvelles.next().await.unwrap()) {
                    return trouve;
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(40), recherche).await.expect("rien reçu")
    }

    async fn etat(&mut self) -> EtatComplet {
        self.attendre(|n| match n {
            Nouvelle::Etat(etat) => Some(*etat),
            _ => None,
        })
        .await
    }

    async fn liaison(&mut self, attendue: Liaison) {
        self.attendre(|n| matches!(n, Nouvelle::Liaison(l) if l == attendue).then_some(())).await;
    }

    async fn message(&mut self) -> String {
        self.attendre(|n| match n {
            Nouvelle::Evenement(ContenuEvenement::MessageCree { message }) => Some(message.texte),
            Nouvelle::Etat(_) => panic!("resynchronisation inattendue"),
            _ => None,
        })
        .await
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn de_bout_en_bout_avec_le_vrai_client() {
    let e = Essai::nouveau().await;
    let ws = e.adresse().await;
    let serveur = ws.trim_start_matches("ws://").split('/').next().unwrap().to_owned();
    let relais = Relais::vers(serveur).await;
    let adresse = relais.adresse.as_str();
    let mdp = Secret(crate::limites::hexa(&crate::limites::alea::<8>().unwrap()));
    let mut a = e.etat.base.ecrire().await.unwrap();
    let hache = hacher_maintenant(mdp.0.as_bytes()).unwrap();
    comptes::creer(&mut a, "alice", &hache, None).await.unwrap();
    a.valider().await.unwrap();

    let trousseau = Arc::new(Memoire::default());
    let mut alice = Poste::ouvrir(e.donnees.join("alice"), trousseau.clone());
    let connexion =
        |mdp: &str| Connexion { pseudo: "alice".into(), mot_de_passe: Secret(mdp.into()) };
    let refus = alice.client.connexion(adresse, connexion("mauvais-mdp")).await.unwrap_err();
    assert_eq!(refus.code, Some(CodeErreur::IdentifiantsRefuses));
    alice.client.connexion(adresse, connexion(&mdp.0)).await.unwrap();
    assert!(alice.etat().await.serveurs.is_empty());

    // Un serveur avec ses salons écrits et vocaux.
    let demande = CreationServeur {
        nom: "Raclette".into(),
        image: ImageServeur::Fromage,
        ambiance: Ambiance::Cassis,
        inviter: vec![],
    };
    let ici = alice.client.creer_serveur(demande).await.unwrap();
    let demande = |nom: &str, genre| CreationSalon {
        nom: nom.into(),
        genre,
        categorie: None,
        reserve_a: None,
        places: None,
    };
    let texte = alice.client.creer_salon(ici.id, demande("clips", GenreSalon::Texte));
    let texte = texte.await.unwrap().id;
    let genre = GenreSalon::Vocal { decor: Decor::Campement };
    let vocal = alice.client.creer_salon(ici.id, demande("Feu", genre)).await.unwrap().id;
    let demande = CreationInvitation { utilisations: Some(1), duree_s: Some(3600) };
    let invitation = alice.client.creer_invitation(ici.id, demande).await.unwrap();

    // Un ami crée son compte avec le code.
    let mut bob = Poste::ouvrir(e.donnees.join("bob"), Arc::default());
    let code = &invitation.code;
    assert_eq!(bob.client.apercu_invitation(adresse, code).await.unwrap().serveur, "Raclette");
    assert!(!bob.client.pseudo_libre(adresse, "Alice", Some(code)).await.unwrap().libre);
    assert!(bob.client.pseudo_libre(adresse, "bob", Some(code)).await.unwrap().libre);
    let demande = Inscription {
        invitation: Some(code.clone()),
        pseudo: "bob".into(),
        mot_de_passe: mdp.clone(),
        email: None,
    };
    bob.client.inscription(adresse, demande).await.unwrap();
    let etat = bob.etat().await;
    assert_eq!((etat.serveurs.len(), etat.salons.len()), (1, 4));
    bob.liaison(Liaison::EnLigne).await;

    let envoi = |cle: &str, texte: &str| EnvoiMessage {
        cle: cle.into(),
        texte: texte.into(),
        reponse_a: None,
        pieces_jointes: vec![],
        gif: None,
        autocollant: None,
    };
    let debut = std::time::Instant::now();
    let message = alice.client.envoyer_message(texte, envoi("1", "coucou")).await.unwrap();
    assert_eq!(bob.message().await, "coucou");
    // Sans TCP_NODELAY, un message en attendrait 40.
    println!("message reçu {:?} après l'envoi", debut.elapsed());
    bob.client.reagir(message.id, "🧀", true).await.unwrap();
    bob.client.lire(texte, message.id).await.unwrap();
    let vu = |n| match n {
        Nouvelle::Evenement(ContenuEvenement::MessageModifie { message }) => {
            Some(message.reactions.len())
        }
        _ => None,
    };
    assert_eq!(alice.attendre(vu).await, 1);
    bob.client.signaler(MessageClient::EntrainDEcrire { salon: texte });
    alice.attendre(|n| matches!(n, Nouvelle::Ephemere(_)).then_some(())).await;
    let acces = bob.client.acces_vocal(vocal).await.unwrap();
    assert_eq!(acces.url, "wss://voix.exemple.fr");
    let trouve = bob
        .client
        .rechercher(Recherche {
            texte: "COUCOU".into(),
            serveur: Some(ici.id),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(trouve.messages.len(), 1);
    let photo = image(image::ImageFormat::Png);
    let piece = alice.client.envoyer_fichier("photo d'été.png", photo).await.unwrap();
    assert_eq!((piece.nom.as_str(), piece.largeur), ("photo d'été.png", Some(40)));
    let mut avec = envoi("2", "");
    avec.pieces_jointes.push(piece.fichier.clone());
    alice.client.envoyer_message(texte, avec).await.unwrap();
    assert_eq!(bob.message().await, "");
    assert_eq!(bob.client.fichier(&piece.fichier).await.unwrap().len() as u64, piece.octets);
    assert_eq!(
        bob.client.modifier_profil(ModificationProfil::default()).await.unwrap().pseudo,
        "bob"
    );

    // Coupure des deux côtés : chacun reprend là où il en était, sans perte ni doublon.
    relais.passe.send_replace(false);
    alice.liaison(Liaison::Reconnexion).await;
    bob.liaison(Liaison::Reconnexion).await;
    let retenu = alice.client.envoyer_message(texte, envoi("3", "pendant la coupure"));
    // Écrit par une session qui n'est pas coupée.
    let mut a = e.etat.base.ecrire().await.unwrap();
    let directe = comptes::ouvrir_session(&mut a, message.auteur.0).await.unwrap();
    a.valider().await.unwrap();
    let directe = Personne { id: message.auteur.0, jeton: directe.jeton.0 };
    for i in 0..5 {
        reussi(e.ecrire(&directe, texte.0, &format!("d{i}"), &format!("manqué {i}")).await);
    }
    relais.passe.send_replace(true);
    retenu.await.unwrap();
    let mut recus = Vec::new();
    for _ in 0..6 {
        recus.push(bob.message().await);
    }
    recus.sort();
    let mut attendus: Vec<_> = (0..5).map(|i| format!("manqué {i}")).collect();
    attendus.push("pendant la coupure".into());
    assert_eq!(recus, attendus);

    // Fermer puis rouvrir l'application garde la session.
    drop(alice);
    let mut alice = Poste::ouvrir(e.donnees.join("alice"), trousseau);
    assert!(alice.client.session_gardee());
    alice.liaison(Liaison::EnLigne).await;
    assert_eq!(alice.client.messages(texte, None, 50).await.unwrap().messages.len(), 8);

    // Exclu, Bob perd le serveur tout de suite.
    alice.client.retirer_membre(ici.id, etat.moi).await.unwrap();
    bob.attendre(|n| {
        matches!(n, Nouvelle::Evenement(ContenuEvenement::ServeurRetire { .. })).then_some(())
    })
    .await;
    let refus = bob.client.acces_vocal(vocal).await.unwrap_err();
    assert_eq!(refus.code, Some(CodeErreur::Introuvable));
    bob.client.deconnexion().await.unwrap();
    assert!(!bob.client.session_gardee());
}
