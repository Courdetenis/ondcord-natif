//! WebSocket : événements numérotés, reprise après coupure, et présence.
//!
//! La base est la seule file d'attente. Chaque écriture réveille les connexions, qui lisent la suite
//! de ce que leur personne a le droit de voir : une reprise et le direct sont la même lecture.

use crate::{
    App, Etat,
    base::{dernier_numero, maintenant},
    comptes::{self, Moi},
    echec::{Echec, Resultat, echec, version_refusee},
    limites::Ip,
    messages, sons, vocal,
};
use axum::{
    extract::{
        State, WebSocketUpgrade,
        ws::{Message as Trame, WebSocket},
    },
    response::Response,
};
use protocole::{
    CodeErreur, Ephemere, IdSalon, IdUtilisateur, MessageClient, MessageServeur, VERSION,
};
use std::{
    sync::{
        Arc, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{sync::broadcast::error::RecvError, time::timeout};

const TRAME_MAX: usize = 8 * 1024;
const ACTIVITE_MAX: usize = 128;

/// Personne ne joue sept jours de suite : l'heure est fausse.
const ACTIVITE_ANCIENNE: i64 = 7 * 24 * 3600 * 1000;
const CONNEXIONS_PAR_PERSONNE: u32 = 10;
const ATTENTES_MAX: usize = 200;
const ATTENTES_PAR_ADRESSE: usize = 10;
const ATTENTE_BONJOUR: Duration = Duration::from_secs(10);
/// Au-delà, le client ne lit plus : il reprendra plus tard.
const ATTENTE_ENVOI: Duration = Duration::from_secs(20);
const BATTEMENT: Duration = Duration::from_secs(25);
/// Une coupure courte ne fait pas clignoter la présence.
pub const SURSIS: Duration = Duration::from_secs(8);
const PAR_LECTURE: i64 = 200;

/// Diffusé en mémoire : à qui, et le message prêt à envoyer.
pub type Diffusion = Arc<(Vec<i64>, String)>;

/// Ce qu'un appareil a dit de son activité.
pub struct Annonce {
    /// La connexion qui l'a dit.
    connexion: u64,
    activite: String,
    depuis: Option<i64>,
}

/// Une connexion qui n'a pas encore dit bonjour : n'importe qui peut en ouvrir.
struct Attente {
    etat: Arc<Etat>,
    ip: String,
}

impl Attente {
    fn prendre(etat: &Arc<Etat>, ip: String) -> Resultat<Self> {
        let mut attentes = etat.attentes.lock().unwrap_or_else(PoisonError::into_inner);
        let siennes = attentes.iter().filter(|a| **a == ip).count();
        if attentes.len() >= ATTENTES_MAX || siennes >= ATTENTES_PAR_ADRESSE {
            return Err(echec(
                CodeErreur::TropRapide,
                "Trop de connexions en attente. Réessaie dans un instant.",
            ));
        }
        attentes.push(ip.clone());
        Ok(Self { etat: etat.clone(), ip })
    }
}

impl Drop for Attente {
    fn drop(&mut self) {
        let mut attentes = self.etat.attentes.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(rang) = attentes.iter().position(|a| *a == self.ip) {
            attentes.swap_remove(rang);
        }
    }
}

pub async fn ouvrir(State(etat): App, Ip(ip): Ip, demande: WebSocketUpgrade) -> Resultat<Response> {
    let attente = Attente::prendre(&etat, ip)?;
    Ok(demande.max_message_size(TRAME_MAX).max_frame_size(TRAME_MAX).on_upgrade(
        async move |mut prise| {
            let accueil = timeout(ATTENTE_BONJOUR, accueillir(&etat, &mut prise)).await;
            if let Ok(Ok(Some((moi, _)))) = &accueil {
                etat.retenir_adresse(moi.id, &attente.ip);
            }
            drop(attente);
            let fin = match accueil {
                Ok(Ok(Some((moi, dernier)))) => suivre(&etat, &mut prise, moi, dernier).await,
                Ok(Ok(None)) | Err(_) => Ok(()),
                Ok(Err(refus)) => Err(refus),
            };
            if let Err(Echec(erreur)) = fin {
                envoyer(&mut prise, &MessageServeur::Erreur { erreur }).await;
            }
            let _ = timeout(ATTENTE_ENVOI, prise.send(Trame::Close(None))).await;
        },
    ))
}

async fn envoyer_texte(prise: &mut WebSocket, texte: String) -> bool {
    matches!(timeout(ATTENTE_ENVOI, prise.send(Trame::Text(texte.into()))).await, Ok(Ok(())))
}

async fn envoyer(prise: &mut WebSocket, message: &MessageServeur) -> bool {
    match serde_json::to_string(message) {
        Ok(texte) => envoyer_texte(prise, texte).await,
        Err(_) => false,
    }
}

fn session_perdue() -> Echec {
    echec(CodeErreur::NonConnecte, "Ta session a expiré. Reconnecte-toi.")
}

fn illisible() -> Echec {
    echec(CodeErreur::Invalide, "Message illisible.")
}

/// Attend `Bonjour`. Rend la personne et son dernier numéro, ou rien si la connexion se ferme là.
async fn accueillir(etat: &Etat, prise: &mut WebSocket) -> Resultat<Option<(Moi, i64)>> {
    let Some(Ok(Trame::Text(trame))) = prise.recv().await else { return Ok(None) };
    // La version d'abord : un autre client peut écrire son Bonjour autrement.
    let version = serde_json::from_str::<serde_json::Value>(&trame).map_err(|_| illisible())?;
    if version["type"] == "bonjour" && version["version"] != VERSION {
        return Err(version_refusee(version["version"].as_u64()));
    }
    let Ok(MessageClient::Bonjour { jeton, dernier_evenement, .. }) = serde_json::from_str(&trame)
    else {
        return Err(illisible());
    };
    let (moi, dernier, reprise) = {
        let mut cx = etat.base.lire().await?;
        let moi = Moi::trouver(&mut cx, &jeton.0).await?.ok_or_else(session_perdue)?;
        let actuel = dernier_numero(&mut cx).await?;
        let premier = comptes::premier_numero(&mut cx).await?;
        // Un numéro trop grand vient d'avant une restauration.
        let dernier = dernier_evenement.map_or(actuel, |n| i64::try_from(n).unwrap_or(i64::MAX));
        (moi, dernier, (premier..=actuel).contains(&dernier))
    };
    if !reprise {
        envoyer(prise, &MessageServeur::Resynchroniser).await;
        return Ok(None);
    }
    comptes::prolonger_session(etat, moi).await?;
    Ok(envoyer(prise, &MessageServeur::Bienvenue).await.then_some((moi, dernier)))
}

/// Compte les connexions d'une personne. La dernière à partir annonce son absence.
struct Connexion {
    etat: Arc<Etat>,
    moi: Moi,
    numero: u64,
}

impl Connexion {
    async fn ouvrir(etat: &Arc<Etat>, moi: Moi) -> Resultat<Self> {
        static SUIVANT: AtomicU64 = AtomicU64::new(0);
        let id = moi.id;
        {
            let mut connectes = etat.connectes.lock().unwrap_or_else(PoisonError::into_inner);
            let nombre = connectes.entry(id).or_default();
            if *nombre >= CONNEXIONS_PAR_PERSONNE {
                return Err(echec(CodeErreur::TropRapide, "Trop d'appareils connectés à la fois."));
            }
            *nombre += 1;
        }
        let numero = SUIVANT.fetch_add(1, Ordering::Relaxed);
        let connexion = Self { etat: etat.clone(), moi, numero };
        comptes::annoncer_connexion(etat, id, true).await?;
        Ok(connexion)
    }
}

impl Drop for Connexion {
    fn drop(&mut self) {
        tokio::spawn(oublier_activite(self.etat.clone(), self.moi, self.numero));
        let mut connectes = self.etat.connectes.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(nombre) = connectes.get_mut(&self.moi.id) {
            *nombre -= 1;
            if *nombre == 0 {
                connectes.remove(&self.moi.id);
                tokio::spawn(annoncer_absence(self.etat.clone(), self.moi.id, SURSIS));
            }
        }
    }
}

/// L'appareil parti n'a plus d'activité, sauf s'il est revenu la dire.
async fn oublier_activite(etat: Arc<Etat>, moi: Moi, numero: u64) {
    tokio::time::sleep(SURSIS).await;
    let partie = {
        let mut activites = etat.activites.lock().unwrap_or_else(PoisonError::into_inner);
        let sienne = activites.get(&moi).is_some_and(|a| a.connexion == numero);
        sienne && activites.remove(&moi).is_some()
    };
    if partie {
        let _ = publier_activite(&etat, moi.id).await;
    }
}

/// Plusieurs appareils : l'activité commencée en dernier.
async fn publier_activite(etat: &Etat, id: i64) -> Resultat<()> {
    let mut a = etat.base.ecrire().await?;
    let (activite, depuis) = {
        let activites = etat.activites.lock().unwrap_or_else(PoisonError::into_inner);
        let siennes = activites.iter().filter(|(m, _)| m.id == id).map(|(_, a)| a);
        siennes.max_by_key(|a| a.depuis).map(|a| (a.activite.clone(), a.depuis)).unzip()
    };
    let avant = a.vues().await?;
    sqlx::query("UPDATE utilisateurs SET activite = ?, activite_depuis = ? WHERE id = ?")
        .bind(activite)
        .bind(depuis.flatten())
        .bind(id)
        .execute(&mut *a)
        .await?;
    a.publier_vues(&avant).await?;
    Ok(a.valider().await?)
}

pub async fn annoncer_absence(etat: Arc<Etat>, id: i64, sursis: Duration) {
    tokio::time::sleep(sursis).await;
    let parti = || {
        let connectes = etat.connectes.lock().unwrap_or_else(PoisonError::into_inner);
        !connectes.contains_key(&id)
    };
    if parti() && comptes::annoncer_connexion(&etat, id, false).await.is_ok() && !parti() {
        // Revenue pendant l'écriture : son arrivée a pu passer avant son départ.
        let _ = comptes::annoncer_connexion(&etat, id, true).await;
    }
}

async fn suivre(
    etat: &Arc<Etat>,
    prise: &mut WebSocket,
    moi: Moi,
    mut dernier: i64,
) -> Resultat<()> {
    // Abonné avant la première lecture : rien ne tombe entre les deux.
    let mut reveil = etat.base.suivre();
    let mut ephemeres = etat.ephemeres.subscribe();
    let connexion = Connexion::ouvrir(etat, moi).await?;
    let mut battement = tokio::time::interval(BATTEMENT);
    let mut silence = 0;
    let mut a_livrer = true;
    loop {
        if a_livrer && !livrer(etat, prise, moi, &mut dernier).await? {
            return Ok(());
        }
        a_livrer = false;
        tokio::select! {
            change = reveil.changed() => {
                change?;
                a_livrer = true;
            }
            ephemere = ephemeres.recv() => match ephemere {
                Ok(e) if e.0.contains(&moi.id) => {
                    if !envoyer_texte(prise, e.1.clone()).await {
                        return Ok(());
                    }
                }
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return Ok(()),
            },
            trame = prise.recv() => {
                silence = 0;
                match trame {
                    Some(Ok(Trame::Text(trame))) => {
                        let cle = format!("direct {}", moi.session);
                        etat.limites_membres.compter(cle, 100, Duration::from_secs(10))?;
                        let message = serde_json::from_str(&trame).map_err(|_| illisible())?;
                        if let Err(Echec(erreur)) = traiter(&connexion, message).await
                            && !envoyer(prise, &MessageServeur::Erreur { erreur }).await
                        {
                            return Ok(());
                        }
                    }
                    Some(Ok(Trame::Ping(_) | Trame::Pong(_))) => {}
                    Some(Ok(Trame::Binary(_))) => return Err(illisible()),
                    Some(Ok(Trame::Close(_)) | Err(_)) | None => return Ok(()),
                }
            }
            _ = battement.tick() => {
                silence += 1;
                let ping = Trame::Ping(axum::body::Bytes::new());
                if silence > 3 || !matches!(timeout(ATTENTE_ENVOI, prise.send(ping)).await, Ok(Ok(()))) {
                    return Ok(());
                }
                // Une commande d'administration ferme des sessions sans pouvoir réveiller personne.
                a_livrer = true;
            }
        }
    }
}

/// Envoie la suite des événements. Rend faux si le client ne reçoit plus.
async fn livrer(etat: &Etat, prise: &mut WebSocket, moi: Moi, dernier: &mut i64) -> Resultat<bool> {
    loop {
        let (evenements, actuel) = {
            let mut cx = etat.base.lire().await?;
            if !moi.encore_valide(&mut cx).await? {
                return Err(session_perdue());
            }
            // Les droits se jugent maintenant, pas au moment de l'événement.
            let evenements: Vec<(i64, String)> = sqlx::query_as(
                "SELECT numero, contenu FROM evenements e
                 WHERE numero > ?1 AND (utilisateur IS NULL OR utilisateur = ?2)
                    AND (serveur IS NULL OR EXISTS (SELECT 1 FROM membres m
                        WHERE m.serveur = e.serveur AND m.utilisateur = ?2 AND e.numero > m.depuis))
                    AND (salon IS NULL OR salon IN (SELECT salon FROM acces WHERE utilisateur = ?2))
                 ORDER BY numero LIMIT ?3",
            )
            .bind(*dernier)
            .bind(moi.id)
            .bind(PAR_LECTURE)
            .fetch_all(&mut *cx)
            .await?;
            (evenements, dernier_numero(&mut cx).await?)
        };
        let complet = evenements.len() < PAR_LECTURE as usize;
        for (numero, contenu) in evenements {
            let texte = format!(r#"{{"type":"evenement","numero":{numero},"contenu":{contenu}}}"#);
            if !envoyer_texte(prise, texte).await {
                return Ok(false);
            }
            *dernier = numero;
        }
        if complet {
            *dernier = actuel;
            return Ok(true);
        }
    }
}

async fn traiter(connexion: &Connexion, message: MessageClient) -> Resultat<()> {
    let (etat, moi) = (&*connexion.etat, connexion.moi);
    match message {
        MessageClient::Bonjour { .. } => Err(illisible()),
        MessageClient::EntrainDEcrire { salon } => ecrit(etat, moi, salon).await,
        MessageClient::EtatVocal { etat: nouveau } => {
            vocal::changer_etat(etat, moi.id, nouveau).await
        }
        MessageClient::RefuserAppel { salon } => vocal::refuser_appel(etat, moi, salon).await,
        MessageClient::JouerSon { son } => sons::jouer(etat, moi, son).await,
        MessageClient::Geste { geste } => vocal::faire_geste(etat, moi, geste).await,
        MessageClient::Activite { activite, activite_depuis } => {
            let activite = activite.map(|a| a.trim().to_owned()).filter(|a| !a.is_empty());
            if activite
                .as_ref()
                .is_some_and(|a| a.chars().count() > ACTIVITE_MAX || a.contains(char::is_control))
            {
                return Err(echec(CodeErreur::Invalide, "Cette activité n'est pas valable."));
            }
            // L'horloge du client n'est pas sûre.
            let maintenant = maintenant();
            let depuis = activite_depuis
                .map(|d| d.min(maintenant))
                .filter(|d| *d >= maintenant - ACTIVITE_ANCIENNE);
            {
                let mut activites = etat.activites.lock().unwrap_or_else(PoisonError::into_inner);
                match activite {
                    Some(activite) => {
                        let annonce = Annonce { connexion: connexion.numero, activite, depuis };
                        activites.insert(moi, annonce);
                    }
                    None => _ = activites.remove(&moi),
                }
            }
            publier_activite(etat, moi.id).await
        }
    }
}

async fn ecrit(etat: &Etat, moi: Moi, salon: IdSalon) -> Resultat<()> {
    let pour = {
        let mut cx = etat.base.lire().await?;
        messages::exiger_ecriture(&mut cx, salon.0, moi.id).await?;
        messages::lecteurs(&mut cx, salon.0).await?
    };
    let pour = pour.into_iter().filter(|id| *id != moi.id).collect();
    diffuser(etat, pour, Ephemere::Ecrit { salon, utilisateur: IdUtilisateur(moi.id) })
}

pub fn diffuser(etat: &Etat, pour: Vec<i64>, contenu: Ephemere) -> Resultat<()> {
    let message = serde_json::to_string(&MessageServeur::Ephemere { contenu })?;
    // Personne à l'écoute : rien à faire.
    let _ = etat.ephemeres.send(Arc::new((pour, message)));
    Ok(())
}
