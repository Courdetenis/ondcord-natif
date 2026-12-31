use crate::{
    Echec, Liaison, Nouvelle, Trousseau,
    cache::Cache,
    gifs::{self, Klipy},
    http::{Appel, Http, adresse, hors_ligne, refus},
};
use futures::{
    SinkExt, StreamExt,
    channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded},
};
use protocole::*;
use reqwest::{Method, Upgraded, Url};
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    convert::Infallible,
    fs,
    hash::{BuildHasher, Hasher, RandomState},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::OnceCell,
    task::{AbortHandle, spawn_blocking},
    time::{Instant, sleep, sleep_until, timeout},
};
use tokio_tungstenite::{WebSocketStream, tungstenite::Message as Trame};

/// Dans le dossier d'un compte, l'adresse de son serveur. Sans ce fichier, la session est finie.
const MARQUE: &str = "adresse";
const PREFIXE_COMPTE: &str = "compte-";
/// Le système peut demander à la personne d'ouvrir son trousseau.
const DELAI_TROUSSEAU: Duration = Duration::from_secs(60);
const ESSAIS_ENVOI: u32 = 3;
const PAGES_GIFS_MAX: usize = 200;

#[derive(Clone)]
pub struct Delais {
    pub requete: Duration,
    /// Attente avant de se reconnecter : double à chaque échec, avec une part de hasard.
    pub reprise_min: Duration,
    pub reprise_max: Duration,
    /// Silence avant un ping, puis temps laissé pour y répondre.
    pub ping: Duration,
    pub reponse_ping: Duration,
    pub version: Duration,
}

impl Default for Delais {
    fn default() -> Self {
        Self {
            requete: Duration::from_secs(15),
            reprise_min: Duration::from_secs(1),
            reprise_max: Duration::from_secs(30),
            ping: Duration::from_secs(15),
            reponse_ping: Duration::from_secs(10),
            version: Duration::from_secs(300),
        }
    }
}

pub struct Session {
    base: Url,
    /// Aussi la clé du jeton dans le trousseau.
    nom: String,
    /// Un dossier par connexion : deux comptes ne peuvent pas se mélanger.
    dossier: PathBuf,
    jeton: OnceCell<Secret>,
    cache: Cache,
    volume_fichiers: Mutex<Option<u64>>,
    signaux: UnboundedSender<MessageClient>,
    suivi: OnceLock<AbortHandle>,
    /// Nombre d'états reçus du serveur.
    etats: AtomicU64,
    cle_gifs: OnceCell<Secret>,
    /// Recherches déjà faites : KLIPY en accepte peu par heure.
    gifs: Mutex<HashMap<(String, u32), PageGifs>>,
}

impl Session {
    fn new(racine: &Path, nom: String, base: Url) -> (Arc<Self>, UnboundedReceiver<MessageClient>) {
        let (signaux, reception) = unbounded();
        let dossier = racine.join(&nom);
        let session = Self {
            base,
            cache: Cache::new(&dossier),
            volume_fichiers: Mutex::default(),
            dossier,
            nom,
            jeton: OnceCell::new(),
            signaux,
            suivi: OnceLock::new(),
            etats: AtomicU64::new(0),
            cle_gifs: OnceCell::new(),
            gifs: Mutex::default(),
        };
        (Arc::new(session), reception)
    }

    fn fichier(&self, id: &IdFichier) -> PathBuf {
        self.dossier.join("fichiers").join(&id.0)
    }

    /// Hors du fil réseau. Un seul calcul initial, écritures sérialisées par compte.
    /// Une fois le budget atteint, continuer à servir les téléchargements sans les conserver.
    fn garder_copie(&self, chemin: &Path, octets: &[u8]) -> std::io::Result<()> {
        const BUDGET: u64 = 1024 * 1024 * 1024;
        let mut volume = self.volume_fichiers.lock().unwrap_or_else(PoisonError::into_inner);
        let mut utilise = match *volume {
            Some(n) => n,
            None => {
                let mut n = 0u64;
                for entree in fs::read_dir(self.dossier.join("fichiers"))? {
                    n = n.saturating_add(entree?.metadata()?.len());
                }
                *volume = Some(n);
                n
            }
        };
        if let Ok(meta) = chemin.symlink_metadata() {
            if !meta.is_file() {
                return Ok(());
            }
            utilise = utilise.saturating_sub(meta.len());
        }
        let total = utilise.saturating_add(octets.len() as u64);
        if total > BUDGET {
            return Ok(());
        }
        let provisoire = chemin.with_extension(format!("{:016x}", hasard()));
        let mut fichier = fs::File::create_new(&provisoire)?;
        let resultat = fichier.write_all(octets);
        drop(fichier);
        if let Err(e) = resultat.and_then(|()| fs::rename(&provisoire, chemin)) {
            let _ = fs::remove_file(provisoire);
            return Err(e);
        }
        *volume = Some(total);
        Ok(())
    }
}

fn conforme(octets: &[u8], id: &IdFichier) -> bool {
    Sha256::digest(octets).iter().map(|o| format!("{o:02x}")).collect::<String>() == id.0
}

fn lire_copie(chemin: &Path, id: &IdFichier) -> Option<Vec<u8>> {
    let max = limites::PIECE_JOINTE_MAX_OCTETS;
    let meta = chemin.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > max {
        return None;
    }
    let mut octets = Vec::with_capacity(meta.len() as usize);
    fs::File::open(chemin).ok()?.take(max + 1).read_to_end(&mut octets).ok()?;
    (octets.len() as u64 <= max && conforme(&octets, id)).then_some(octets)
}

pub struct Interieur {
    racine: PathBuf,
    trousseau: Arc<dyn Trousseau>,
    delais: Delais,
    http: Http,
    klipy: Klipy,
    nouvelles: UnboundedSender<Nouvelle>,
    courante: Mutex<Option<Arc<Session>>>,
    /// Une connexion à la fois.
    connexion: tokio::sync::Mutex<()>,
    /// Coupe l'attente avant le prochain essai.
    relier: tokio::sync::Notify,
    durable: AtomicBool,
}

/// Raison de la fin d'une liaison.
enum Fin {
    Coupure,
    Version(String),
    Perdue,
}

impl From<Echec> for Fin {
    fn from(echec: Echec) -> Self {
        match echec.code {
            Some(CodeErreur::NonConnecte) => Self::Perdue,
            Some(CodeErreur::VersionIncompatible) => Self::Version(echec.message),
            _ => Self::Coupure,
        }
    }
}

/// Ce qui survit d'une liaison à la suivante.
struct Suivi {
    /// Absent : à redemander. Son numéro est celui du dernier événement transmis.
    etat: Option<EtatComplet>,
    signaux: UnboundedReceiver<MessageClient>,
    vocal: Option<MessageClient>,
    activite: Option<MessageClient>,
    liaison: Option<Liaison>,
    essais: u32,
}

impl Interieur {
    pub fn new(
        racine: PathBuf,
        trousseau: Arc<dyn Trousseau>,
        delais: Delais,
        klipy: Klipy,
        nouvelles: UnboundedSender<Nouvelle>,
    ) -> Self {
        Self {
            racine,
            trousseau,
            http: Http::new(delais.requete),
            delais,
            klipy,
            nouvelles,
            courante: Mutex::new(None),
            connexion: tokio::sync::Mutex::new(()),
            relier: tokio::sync::Notify::new(),
            durable: AtomicBool::new(true),
        }
    }

    fn courante(&self) -> MutexGuard<'_, Option<Arc<Session>>> {
        self.courante.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn session_gardee(&self) -> bool {
        self.courante().is_some()
    }

    pub fn session_durable(&self) -> bool {
        self.durable.load(Ordering::Relaxed)
    }

    fn annoncer(&self, nouvelle: Nouvelle) {
        // L'interface peut être déjà fermée.
        let _ = self.nouvelles.unbounded_send(nouvelle);
    }

    /// Avant de lancer le fil : `session_gardee` répond dès le démarrage.
    pub fn reprendre(&self) -> Option<(Arc<Session>, UnboundedReceiver<MessageClient>)> {
        let (nom, base) = comptes(&self.racine).into_iter().find_map(|nom| {
            let base = fs::read_to_string(self.racine.join(&nom).join(MARQUE)).ok()?;
            Some((nom, adresse(&base).ok()?))
        })?;
        let (session, signaux) = Session::new(&self.racine, nom, base);
        *self.courante() = Some(session.clone());
        Some((session, signaux))
    }

    pub async fn ouvrir_session(self: Arc<Self>, lieu: String, appel: Appel) -> Result<(), Echec> {
        let base = adresse(&lieu)?;
        let _une_seule = self.connexion.lock().await;
        let ouverte: protocole::Session = self.http.appeler(&base, None, appel).await?;
        self.garder_session(base, ouverte).await
    }

    pub async fn inscrire(
        self: Arc<Self>,
        lieu: String,
        appel: Appel,
    ) -> Result<Option<ConfirmationAttendue>, Echec> {
        let base = adresse(&lieu)?;
        let _une_seule = self.connexion.lock().await;
        match self.http.appeler(&base, None, appel).await? {
            ReponseInscription::Session(ouverte) => {
                self.garder_session(base, ouverte).await.map(|()| None)
            }
            ReponseInscription::Confirmation(attendue) => Ok(Some(attendue)),
        }
    }

    /// À appeler avec le verrou `connexion`.
    async fn garder_session(
        self: &Arc<Self>,
        base: Url,
        ouverte: protocole::Session,
    ) -> Result<(), Echec> {
        let nom = format!("{PREFIXE_COMPTE}{:016x}", hasard());
        let (session, signaux) = Session::new(&self.racine, nom.clone(), base.clone());
        creer_dossier(&session.dossier.join("fichiers")).map_err(|e| {
            tracing::error!("dossier local : {e}");
            hors_ligne("Impossible d'écrire sur le disque. Vérifie qu'il reste de la place.")
        })?;
        let jeton = ouverte.jeton.0.clone();
        let range = self
            .au_trousseau(move |t| t.ecrire(&nom, &jeton))
            .await
            .and_then(|()| {
                fs::write(session.dossier.join(MARQUE), base.as_str()).map_err(|e| e.to_string())
            })
            .inspect_err(|e| tracing::warn!("session non gardée : {e}"));
        self.durable.store(range.is_ok(), Ordering::Relaxed);
        let _ = session.jeton.set(ouverte.jeton);

        let ancienne = self.courante().replace(session.clone());
        if let Some(ancienne) = ancienne {
            self.effacer(&ancienne).await;
        }
        self.clone().suivre_en_fond(session, signaux);
        tokio::spawn(self.clone().menage());
        Ok(())
    }

    pub fn suivre_en_fond(
        self: Arc<Self>,
        session: Arc<Session>,
        signaux: UnboundedReceiver<MessageClient>,
    ) {
        let tache = tokio::spawn(self.suivre(session.clone(), signaux));
        let _ = session.suivi.set(tache.abort_handle());
    }

    pub async fn deconnecter(self: Arc<Self>) -> Result<(), Echec> {
        let session = self.courante().take();
        if let Some(session) = session {
            let jeton = self.jeton(&session).await.cloned();
            self.effacer(&session).await;
            if let Ok(jeton) = jeton {
                let fin = Appel::new(Method::DELETE, &[&"session"]).delai(Duration::from_secs(5));
                // Sans réseau, le jeton reste valable côté serveur, mais plus personne ne l'a.
                let _ = self.http.envoyer(&session.base, Some(&jeton), fin).await;
            }
        }
        Ok(())
    }

    /// Le serveur ne veut plus de ce jeton.
    fn perdre(self: &Arc<Self>, session: &Arc<Session>) {
        if self.courante().take_if(|s| Arc::ptr_eq(s, session)).is_none() {
            return;
        }
        self.annoncer(Nouvelle::SessionPerdue);
        let (moi, session) = (self.clone(), session.clone());
        tokio::spawn(async move { moi.effacer(&session).await });
    }

    async fn effacer(&self, session: &Session) {
        if let Some(suivi) = session.suivi.get() {
            suivi.abort();
        }
        // D'abord la marque : si la suite échoue, le démarrage suivant finit le ménage.
        let _ = fs::remove_file(session.dossier.join(MARQUE));
        session.cache.fermer().await;
        let nom = session.nom.clone();
        if let Err(e) = self.au_trousseau(move |t| t.effacer(&nom)).await {
            tracing::warn!("jeton resté dans le trousseau : {e}");
        }
        let dossier = session.dossier.clone();
        if let Ok(Err(e)) = spawn_blocking(move || fs::remove_dir_all(dossier)).await {
            tracing::warn!("cache local resté sur le disque : {e}");
        }
    }

    /// Restes d'une fermeture brutale ou d'une session sans trousseau.
    pub async fn menage(self: Arc<Self>) {
        let _pas_pendant = self.connexion.lock().await;
        let garde = self.courante().as_ref().map(|s| s.nom.clone());
        for nom in comptes(&self.racine) {
            if garde.as_ref() == Some(&nom) {
                continue;
            }
            let dossier = self.racine.join(&nom);
            // Windows refuse d'effacer un fichier encore ouvert par une session qui se ferme.
            for _ in 0..20 {
                let dossier = dossier.clone();
                match spawn_blocking(move || fs::remove_dir_all(dossier)).await {
                    Ok(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                    _ => break,
                }
            }
            let _ = self.au_trousseau(move |t| t.effacer(&nom)).await;
        }
    }

    async fn au_trousseau<T: Send + 'static>(
        &self,
        action: impl FnOnce(&dyn Trousseau) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let trousseau = self.trousseau.clone();
        match timeout(DELAI_TROUSSEAU, spawn_blocking(move || action(&*trousseau))).await {
            Ok(Ok(resultat)) => resultat,
            _ => Err("aucune réponse".into()),
        }
    }

    async fn jeton<'a>(&self, session: &'a Session) -> Result<&'a Secret, Echec> {
        session
            .jeton
            .get_or_try_init(|| async {
                let nom = session.nom.clone();
                match self.au_trousseau(move |t| t.lire(&nom)).await {
                    Ok(Some(jeton)) => Ok(Secret(jeton)),
                    Ok(None) => Err(non_connecte()),
                    Err(e) => {
                        tracing::warn!("trousseau illisible : {e}");
                        Err(hors_ligne("Le trousseau du système ne répond pas. Reconnecte-toi."))
                    }
                }
            })
            .await
    }

    fn session(&self) -> Result<Arc<Session>, Echec> {
        self.courante().clone().ok_or_else(non_connecte)
    }

    /// Une requête avec le jeton. Un jeton refusé finit la session.
    async fn avec_jeton<T>(
        self: &Arc<Self>,
        session: &Arc<Session>,
        requete: impl AsyncFnOnce(&Secret) -> Result<T, Echec>,
    ) -> Result<T, Echec> {
        let resultat = match self.jeton(session).await {
            Ok(jeton) => requete(jeton).await,
            Err(e) => Err(e),
        };
        if matches!(&resultat, Err(e) if e.code == Some(CodeErreur::NonConnecte)) {
            self.perdre(session);
        }
        resultat
    }

    async fn demander<T: DeserializeOwned>(
        self: &Arc<Self>,
        session: &Arc<Session>,
        appel: Appel,
    ) -> Result<T, Echec> {
        self.avec_jeton(session, async |jeton| {
            self.http.appeler(&session.base, Some(jeton), appel).await
        })
        .await
    }

    pub async fn appeler<T: DeserializeOwned>(self: Arc<Self>, appel: Appel) -> Result<T, Echec> {
        self.demander(&self.session()?, appel).await
    }

    pub async fn appeler_public<T: DeserializeOwned>(
        self: Arc<Self>,
        lieu: String,
        appel: Appel,
    ) -> Result<T, Echec> {
        self.http.appeler(&adresse(&lieu)?, None, appel).await
    }

    pub async fn messages(
        self: Arc<Self>,
        salon: IdSalon,
        avant: Option<IdMessage>,
        limite: u32,
    ) -> Result<PageMessages, Echec> {
        let session = self.session()?;
        let appel = Appel::new(Method::GET, &[&"salons", &salon.0, &"messages"])
            .parametre("avant", avant.map(|m| m.0))
            .parametre("limite", Some(limite));
        let echec = loop {
            let etats = session.etats.load(Ordering::Relaxed);
            match self.demander(&session, appel.clone()).await {
                // Une page plus vieille que le dernier état peut manquer de messages que personne
                // ne renverra : à redemander.
                Ok(_) if etats != session.etats.load(Ordering::Relaxed) => {}
                Ok(page) => {
                    if avant.is_none() {
                        noter(session.cache.page_recente(salon, &page).await);
                    }
                    return Ok(page);
                }
                Err(echec) if echec.code.is_none() => break echec,
                Err(echec) => return Err(echec),
            }
        };
        match session.cache.page(salon, avant, limite).await {
            Ok(page) if !page.messages.is_empty() => Ok(page),
            _ => Err(echec),
        }
    }

    pub async fn envoyer_message(
        self: Arc<Self>,
        salon: IdSalon,
        envoi: EnvoiMessage,
    ) -> Result<Message, Echec> {
        let session = self.session()?;
        let appel = Appel::new(Method::POST, &[&"salons", &salon.0, &"messages"]).json(&envoi);
        let mut essai = 0;
        loop {
            let resultat = self.demander(&session, appel.clone()).await;
            essai += 1;
            // Sans réponse, le message est peut-être arrivé : la clé évite le doublon.
            if essai == ESSAIS_ENVOI || !matches!(&resultat, Err(e) if e.code.is_none()) {
                return resultat;
            }
            sleep(self.delais.reprise_min * essai).await;
        }
    }

    pub async fn gifs(self: Arc<Self>, texte: String, page: u32) -> Result<PageGifs, Echec> {
        let session = self.session()?;
        let recherche = (gifs::normaliser(&texte, page)?, page);
        let connues = || session.gifs.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(connue) = connues().get(&recherche) {
            return Ok(connue.clone());
        }
        let cle = session
            .cle_gifs
            .get_or_try_init(async || {
                let appel = Appel::new(Method::GET, &[&"gifs", &"cle"]);
                self.demander(&session, appel).await.map(|CleGifs { cle }| cle)
            })
            .await?;
        let trouvee = self.klipy.chercher(cle, &recherche.0, page).await?;
        let mut connues = connues();
        // Quelques mégaoctets au plus.
        if connues.len() >= PAGES_GIFS_MAX {
            connues.clear();
        }
        connues.insert(recherche, trouvee.clone());
        Ok(trouvee)
    }

    pub async fn image_gif(self: Arc<Self>, adresse: String) -> Result<Arc<[u8]>, Echec> {
        self.klipy.image(&adresse).await
    }

    pub async fn fichier(self: Arc<Self>, id: IdFichier) -> Result<Arc<[u8]>, Echec> {
        // Devient un nom de fichier local.
        if id.0.len() != 64 || !id.0.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(refus(CodeErreur::Invalide, "Ce fichier n'existe pas."));
        }
        let session = self.session()?;
        let chemin = session.fichier(&id);
        let lu = spawn_blocking({
            let chemin = chemin.clone();
            let id = id.clone();
            move || lire_copie(&chemin, &id)
        });
        if let Ok(Some(octets)) = lu.await {
            return Ok(octets.into());
        }
        let appel = Appel::new(Method::GET, &[&"fichiers", &id.0]).telecharge();
        let octets = self
            .avec_jeton(&session, async |jeton| {
                self.http.envoyer(&session.base, Some(jeton), appel).await
            })
            .await?;
        let verifie = spawn_blocking(move || {
            if !conforme(&octets, &id) {
                return None;
            }
            if let Err(e) = session.garder_copie(&chemin, &octets) {
                tracing::warn!("fichier non gardé : {e}");
            }
            Some(octets.into())
        });
        verifie
            .await
            .ok()
            .flatten()
            .ok_or_else(|| hors_ligne("Ce fichier est arrivé abîmé. Réessaie."))
    }

    pub fn signaler(&self, message: MessageClient) {
        if let Some(session) = &*self.courante() {
            let _ = session.signaux.unbounded_send(message);
        }
    }

    pub fn relier(&self) {
        // Sans attente en cours, il n'y a rien à raccourcir.
        self.relier.notify_waiters();
    }

    async fn suivre(
        self: Arc<Self>,
        session: Arc<Session>,
        signaux: UnboundedReceiver<MessageClient>,
    ) {
        match session.cache.etat().await {
            Ok(Some(etat)) => self.annoncer(Nouvelle::Etat(Box::new(etat))),
            Ok(None) => {}
            Err(e) => noter(Err(e)),
        }
        if let Err(echec) = self.jeton(&session).await
            && echec.code.is_none()
        {
            // Trousseau fermé pour l'instant : la session gardée resservira à la prochaine ouverture.
            self.courante().take_if(|s| Arc::ptr_eq(s, &session));
            self.annoncer(Nouvelle::SessionPerdue);
            return;
        }
        let mut suivi =
            Suivi { etat: None, signaux, vocal: None, activite: None, liaison: None, essais: 0 };
        loop {
            let Err(fin) = self.lier(&session, &mut suivi).await;
            let attente = match fin {
                Fin::Perdue => return self.perdre(&session),
                Fin::Version(message) => {
                    self.changer_liaison(&mut suivi, Liaison::VersionIncompatible);
                    self.annoncer(Nouvelle::VersionRefusee(message));
                    self.delais.version
                }
                Fin::Coupure => {
                    self.changer_liaison(&mut suivi, Liaison::Reconnexion);
                    let double = self.delais.reprise_min * 2u32.pow(suivi.essais.min(10));
                    double.min(self.delais.reprise_max)
                }
            };
            suivi.essais += 1;
            let attente = attente.mul_f64(0.5 + (hasard() % 1000) as f64 / 2000.0);
            if suivi.liaison == Some(Liaison::Reconnexion) {
                self.annoncer(Nouvelle::ProchainEssai { essai: suivi.essais, delai: attente });
            }
            let _ = timeout(attente, self.relier.notified()).await;
        }
    }

    fn changer_liaison(&self, suivi: &mut Suivi, liaison: Liaison) {
        if suivi.liaison.replace(liaison) != Some(liaison) {
            self.annoncer(Nouvelle::Liaison(liaison));
        }
    }

    /// Une liaison, de la demande d'état à la coupure.
    async fn lier(
        self: &Arc<Self>,
        session: &Arc<Session>,
        suivi: &mut Suivi,
    ) -> Result<Infallible, Fin> {
        let jeton = self.jeton(session).await?;
        let etat = match &mut suivi.etat {
            Some(etat) => etat,
            vide => {
                let appel = Appel::new(Method::GET, &[&"etat"]);
                let etat: EtatComplet =
                    self.http.appeler(&session.base, Some(jeton), appel).await?;
                session.etats.fetch_add(1, Ordering::Relaxed);
                noter(session.cache.nouvel_etat(&etat).await);
                self.annoncer(Nouvelle::Etat(Box::new(etat.clone())));
                vide.insert(etat)
            }
        };

        let mut ws = self.http.websocket(&session.base, jeton).await?;
        let silence = self.delais.reponse_ping;
        let bonjour = MessageClient::Bonjour {
            version: VERSION,
            jeton: jeton.clone(),
            dernier_evenement: Some(etat.dernier_evenement),
        };
        envoyer(&mut ws, trame(&bonjour), silence).await?;

        let mut accueilli = false;
        let mut ping_envoye = false;
        let mut echeance = Instant::now() + self.delais.ping;
        loop {
            let recu = tokio::select! {
                recu = ws.next() => recu,
                Some(signal) = suivi.signaux.next(), if accueilli => {
                    if let Some(trame) = retenir(signal, &mut suivi.vocal, &mut suivi.activite) {
                        envoyer(&mut ws, trame, silence).await?;
                    }
                    continue;
                }
                () = sleep_until(echeance) => {
                    if ping_envoye {
                        return Err(Fin::Coupure);
                    }
                    envoyer(&mut ws, Trame::Ping(Default::default()), silence).await?;
                    ping_envoye = true;
                    echeance = Instant::now() + silence;
                    continue;
                }
            };
            ping_envoye = false;
            echeance = Instant::now() + self.delais.ping;
            let texte = match recu {
                Some(Ok(Trame::Text(texte))) => texte,
                Some(Ok(Trame::Ping(_) | Trame::Pong(_))) => continue,
                _ => return Err(Fin::Coupure),
            };
            let Ok(message) = serde_json::from_str(&texte) else {
                // Un événement illisible serait perdu : l'état complet le remplace.
                tracing::warn!("message du serveur illisible, resynchronisation");
                suivi.etat = None;
                return Err(Fin::Coupure);
            };
            match message {
                MessageServeur::Bienvenue => {
                    accueilli = true;
                    suivi.essais = 0;
                    // Le reste, écrit pendant la coupure, est périmé. À vider avant l'annonce : un signal
                    // qui répond à « en ligne » doit partir.
                    while let Ok(signal) = suivi.signaux.try_recv() {
                        retenir(signal, &mut suivi.vocal, &mut suivi.activite);
                    }
                    if suivi.liaison.replace(Liaison::EnLigne) != Some(Liaison::EnLigne) {
                        self.annoncer(Nouvelle::Liaison(Liaison::EnLigne));
                    }
                    for signal in [&suivi.vocal, &suivi.activite].into_iter().flatten() {
                        envoyer(&mut ws, trame(signal), silence).await?;
                    }
                }
                MessageServeur::Resynchroniser => {
                    suivi.etat = None;
                    return Err(Fin::Coupure);
                }
                MessageServeur::Evenement(Evenement { numero, contenu }) => {
                    if numero <= etat.dernier_evenement {
                        continue;
                    }
                    etat.dernier_evenement = numero;
                    let change = appliquer(etat, &contenu);
                    self.annoncer(Nouvelle::Evenement(contenu.clone()));
                    noter(match &contenu {
                        ContenuEvenement::MessageCree { message } => {
                            session.cache.message_cree(message).await
                        }
                        ContenuEvenement::MessageModifie { message } => {
                            session.cache.message_modifie(message).await
                        }
                        ContenuEvenement::MessageSupprime { message, .. } => {
                            session.cache.message_supprime(*message).await
                        }
                        _ if change => session.cache.garder_etat(etat).await,
                        _ => Ok(()),
                    });
                }
                MessageServeur::Ephemere { contenu } => self.annoncer(Nouvelle::Ephemere(contenu)),
                MessageServeur::Erreur { erreur } => {
                    let fin = Fin::from(Echec { code: Some(erreur.code), message: String::new() });
                    if !matches!(fin, Fin::Coupure) {
                        return Err(fin);
                    }
                    // Un signal refusé ne coupe pas la liaison.
                    tracing::debug!("refus du serveur : {:?}", erreur.code);
                }
            }
        }
    }
}

fn non_connecte() -> Echec {
    refus(CodeErreur::NonConnecte, "Tu n'es plus connecté. Reconnecte-toi.")
}

fn noter(resultat: Result<(), sqlx::Error>) {
    if let Err(e) = resultat {
        tracing::warn!("cache local : {e}");
    }
}

async fn envoyer(
    ws: &mut WebSocketStream<Upgraded>,
    trame: Trame,
    delai: Duration,
) -> Result<(), Fin> {
    match timeout(delai, ws.send(trame)).await {
        Ok(Ok(())) => Ok(()),
        _ => Err(Fin::Coupure),
    }
}

fn trame(message: &MessageClient) -> Trame {
    Trame::text(serde_json::to_string(message).unwrap_or_default())
}

/// Garde le dernier état vocal et la dernière activité, à redire après une coupure.
fn retenir(
    signal: MessageClient,
    vocal: &mut Option<MessageClient>,
    activite: &mut Option<MessageClient>,
) -> Option<Trame> {
    let envoi = trame(&signal);
    match signal {
        // Le client dit bonjour lui-même.
        MessageClient::Bonjour { .. } => return None,
        MessageClient::EtatVocal { .. } => *vocal = Some(signal),
        MessageClient::Activite { .. } => *activite = Some(signal),
        MessageClient::EntrainDEcrire { .. }
        | MessageClient::JouerSon { .. }
        | MessageClient::Geste { .. }
        | MessageClient::RefuserAppel { .. } => {}
    }
    Some(envoi)
}

/// Tient à jour l'état gardé pour l'ouverture hors ligne. Rend vrai s'il a changé.
fn appliquer(etat: &mut EtatComplet, contenu: &ContenuEvenement) -> bool {
    fn mettre<T: Clone, C: PartialEq>(liste: &mut Vec<T>, element: &T, cle: impl Fn(&T) -> C) {
        match liste.iter_mut().find(|e| cle(e) == cle(element)) {
            Some(place) => *place = element.clone(),
            None => liste.push(element.clone()),
        }
    }
    use ContenuEvenement::*;
    match contenu {
        // Les messages ont leur table ; la présence vocale n'a pas de sens hors ligne.
        MessageCree { .. }
        | MessageModifie { .. }
        | MessageSupprime { .. }
        | VocalRejoint { .. }
        | VocalChange { .. }
        | VocalQuitte { .. } => return false,
        LectureChangee { lecture } => mettre(&mut etat.lectures, lecture, |l| l.salon),
        ConversationOuverte { conversation } => {
            mettre(&mut etat.conversations, conversation, |c| c.salon);
        }
        UtilisateurChange { utilisateur } => {
            mettre(&mut etat.utilisateurs, utilisateur, |u| u.id);
        }
        RelationChangee { relation } => mettre(&mut etat.relations, relation, |r| r.avec),
        RelationSupprimee { avec } => etat.relations.retain(|r| r.avec != *avec),
        ServeurChange { serveur } => mettre(&mut etat.serveurs, serveur, |s| s.id),
        ServeurRetire { serveur } => {
            etat.serveurs.retain(|s| s.id != *serveur);
            etat.membres.retain(|m| m.serveur != *serveur);
            etat.salons.retain(|s| s.serveur != *serveur);
            etat.sons.retain(|s| s.serveur != *serveur);
            etat.autocollants.retain(|a| a.serveur != *serveur);
        }
        MembreChange { membre } => {
            mettre(&mut etat.membres, membre, |m| (m.serveur, m.utilisateur));
        }
        MembreRetire { serveur, utilisateur } => {
            etat.membres.retain(|m| (m.serveur, m.utilisateur) != (*serveur, *utilisateur));
        }
        SalonChange { salon } => mettre(&mut etat.salons, salon, |s| s.id),
        SalonSupprime { salon, .. } => etat.salons.retain(|s| s.id != *salon),
        CategorieChange { categorie } => mettre(&mut etat.categories, categorie, |c| c.id),
        CategorieSupprimee { categorie, .. } => {
            etat.categories.retain(|c| c.id != *categorie);
            for salon in etat.salons.iter_mut().filter(|s| s.categorie == Some(*categorie)) {
                salon.categorie = None;
            }
        }
        ReglageChange { reglage } => mettre(&mut etat.reglages, reglage, |r| r.cible),
        SonChange { son } => mettre(&mut etat.sons, son, |s| s.id),
        SonSupprime { son, .. } => etat.sons.retain(|s| s.id != *son),
        AutocollantChange { autocollant } => mettre(&mut etat.autocollants, autocollant, |a| a.id),
        AutocollantSupprime { autocollant, .. } => {
            etat.autocollants.retain(|a| a.id != *autocollant);
        }
    }
    true
}

fn comptes(racine: &Path) -> Vec<String> {
    let Ok(entrees) = fs::read_dir(racine) else { return Vec::new() };
    entrees
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|nom| nom.starts_with(PREFIXE_COMPTE))
        .collect()
}

/// Lisible par la personne seule. Sous Windows, son dossier de profil l'est déjà.
pub fn creer_dossier(chemin: &Path) -> std::io::Result<()> {
    let mut dossier = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut dossier, 0o700);
    dossier.recursive(true).create(chemin)
}

/// Pour des noms et des attentes, pas pour des secrets.
fn hasard() -> u64 {
    RandomState::new().build_hasher().finish()
}
