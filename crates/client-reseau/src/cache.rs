use protocole::*;
use sqlx::{
    Connection, SqliteConnection,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqliteSynchronous},
};
use std::{
    collections::{HashMap, hash_map::Entry},
    path::{Path, PathBuf},
};
use tokio::sync::{MappedMutexGuard, Mutex, MutexGuard};

type Resultat<T> = Result<T, sqlx::Error>;

/// Dernier état et messages récents d'un seul compte. Rien d'indispensable : une panne du cache se
/// note dans le journal, sans gêner le reste.
pub struct Cache {
    chemin: PathBuf,
    base: Mutex<Base>,
}

enum Base {
    AOuvrir,
    Ouverte(Box<Ouverte>),
    Fermee,
}

struct Ouverte {
    sql: SqliteConnection,
    /// Le serveur a donné un état depuis l'ouverture.
    etat_recu: bool,
    /// Salons dont les messages gardés se suivent sans trou jusqu'au dernier reçu.
    /// Vrai si la page la plus récente en fait partie.
    a_jour: HashMap<IdSalon, bool>,
}

impl Cache {
    pub fn new(dossier: &Path) -> Self {
        Self { chemin: dossier.join("cache.sqlite"), base: Mutex::new(Base::AOuvrir) }
    }

    async fn ouverte(&self) -> Resultat<MappedMutexGuard<'_, Ouverte>> {
        let mut base = self.base.lock().await;
        if matches!(*base, Base::AOuvrir) {
            let sql = match ouvrir(&self.chemin).await {
                Ok(sql) => sql,
                // Fichier abîmé : tout ce qu'il contient se redemande au serveur.
                Err(e) => {
                    tracing::warn!("cache local refait : {e}");
                    for suffixe in ["", "-wal", "-shm"] {
                        let mut fichier = self.chemin.clone().into_os_string();
                        fichier.push(suffixe);
                        let _ = std::fs::remove_file(fichier);
                    }
                    ouvrir(&self.chemin).await?
                }
            };
            *base =
                Base::Ouverte(Box::new(Ouverte { sql, etat_recu: false, a_jour: HashMap::new() }));
        }
        MutexGuard::try_map(base, |base| match base {
            Base::Ouverte(ouverte) => Some(&mut **ouverte),
            _ => None,
        })
        .map_err(|_| sqlx::Error::PoolClosed)
    }

    /// Définitif : les écritures en retard d'une session finie sont refusées.
    pub async fn fermer(&self) {
        let base = std::mem::replace(&mut *self.base.lock().await, Base::Fermee);
        if let Base::Ouverte(ouverte) = base {
            let _ = ouverte.sql.close().await;
        }
    }

    /// Pour l'ouverture hors ligne : personne n'y est présent ni en vocal. Rien si une version
    /// précédente l'a écrit autrement : le serveur le redonne.
    pub async fn etat(&self) -> Resultat<Option<EtatComplet>> {
        let mut base = self.ouverte().await?;
        let json: Option<String> =
            sqlx::query_scalar("SELECT json FROM etat").fetch_optional(&mut base.sql).await?;
        let etat: Option<EtatComplet> = json.and_then(|json| serde_json::from_str(&json).ok());
        Ok(etat.map(|mut etat| {
            etat.vocaux.clear();
            // Peut-être refait depuis : seul le serveur le sait.
            etat.bonhomme_converti = false;
            for utilisateur in &mut etat.utilisateurs {
                utilisateur.presence = Presence::HorsLigne;
                utilisateur.activite = None;
                utilisateur.activite_depuis = None;
            }
            etat
        }))
    }

    /// Des messages ont pu passer entre l'ancien état et celui-ci.
    pub async fn nouvel_etat(&self, etat: &EtatComplet) -> Resultat<()> {
        let mut base = self.ouverte().await?;
        base.etat_recu = true;
        base.a_jour.clear();
        drop(base);
        self.garder_etat(etat).await
    }

    pub async fn garder_etat(&self, etat: &EtatComplet) -> Resultat<()> {
        let salons: Vec<IdSalon> = etat
            .salons
            .iter()
            .map(|s| s.id)
            .chain(etat.conversations.iter().map(|c| c.salon))
            .collect();
        let mut base = self.ouverte().await?;
        sqlx::query("INSERT OR REPLACE INTO etat (id, json) VALUES (0, ?)")
            .bind(json(etat)?)
            .execute(&mut base.sql)
            .await?;
        sqlx::query("DELETE FROM messages WHERE salon NOT IN (SELECT value FROM json_each(?))")
            .bind(json(&salons)?)
            .execute(&mut base.sql)
            .await?;
        Ok(())
    }

    pub async fn message_cree(&self, message: &Message) -> Resultat<()> {
        let mut base = self.ouverte().await?;
        // Mieux vaut moins d'anciens messages qu'un trou invisible au milieu.
        if let Entry::Vacant(place) = base.a_jour.entry(message.salon) {
            place.insert(false);
            sqlx::query("DELETE FROM messages WHERE salon = ?")
                .bind(message.salon.0)
                .execute(&mut base.sql)
                .await?;
        }
        ajouter(&mut base.sql, message).await
    }

    pub async fn message_modifie(&self, message: &Message) -> Resultat<()> {
        sqlx::query("UPDATE messages SET json = ? WHERE id = ?")
            .bind(json(message)?)
            .bind(message.id.0)
            .execute(&mut self.ouverte().await?.sql)
            .await?;
        Ok(())
    }

    pub async fn message_supprime(&self, id: IdMessage) -> Resultat<()> {
        sqlx::query("DELETE FROM messages WHERE id = ?")
            .bind(id.0)
            .execute(&mut self.ouverte().await?.sql)
            .await?;
        Ok(())
    }

    /// Remplace ce que la page couvre, ou tout le salon s'il a pu manquer des messages. Ceux arrivés
    /// pendant la requête restent.
    pub async fn page_recente(&self, salon: IdSalon, page: &PageMessages) -> Resultat<()> {
        let mut base = self.ouverte().await?;
        let ids = || page.messages.iter().map(|m| m.id.0);
        let (premier, dernier) = if base.a_jour.insert(salon, true).is_none() {
            (i64::MIN, i64::MAX)
        } else {
            (ids().min().unwrap_or(0), ids().max().unwrap_or(0))
        };
        let mut lot = base.sql.begin().await?;
        sqlx::query("DELETE FROM messages WHERE salon = ? AND id BETWEEN ? AND ?")
            .bind(salon.0)
            .bind(premier)
            .bind(dernier)
            .execute(&mut *lot)
            .await?;
        for message in &page.messages {
            ajouter(&mut lot, message).await?;
        }
        lot.commit().await
    }

    /// Vide si le serveur a pu en envoyer d'autres depuis : l'interface ne saurait pas qu'il en manque.
    pub async fn page(
        &self,
        salon: IdSalon,
        avant: Option<IdMessage>,
        limite: u32,
    ) -> Resultat<PageMessages> {
        let mut base = self.ouverte().await?;
        if base.etat_recu && base.a_jour.get(&salon) != Some(&true) {
            return Ok(PageMessages { messages: vec![], reste_avant: true });
        }
        let lignes: Vec<String> = sqlx::query_scalar(
            "SELECT json FROM messages WHERE salon = ? AND id < ? ORDER BY id DESC LIMIT ?",
        )
        .bind(salon.0)
        .bind(avant.map_or(i64::MAX, |m| m.0))
        .bind(limite)
        .fetch_all(&mut base.sql)
        .await?;
        let messages = lignes.iter().rev().filter_map(|l| serde_json::from_str(l).ok()).collect();
        // Le cache ne sait pas où commence le salon : le serveur le dira.
        Ok(PageMessages { messages, reste_avant: true })
    }
}

fn json(valeur: &impl serde::Serialize) -> Resultat<String> {
    serde_json::to_string(valeur).map_err(|e| sqlx::Error::Encode(e.into()))
}

async fn ajouter(sql: &mut SqliteConnection, message: &Message) -> Resultat<()> {
    sqlx::query("INSERT OR REPLACE INTO messages (id, salon, json) VALUES (?, ?, ?)")
        .bind(message.id.0)
        .bind(message.salon.0)
        .bind(json(message)?)
        .execute(sql)
        .await?;
    Ok(())
}

async fn ouvrir(chemin: &Path) -> Resultat<SqliteConnection> {
    let options = SqliteConnectOptions::new()
        .filename(chemin)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal);
    let mut sql = SqliteConnection::connect_with(&options).await?;
    for table in [
        "CREATE TABLE IF NOT EXISTS etat (id INTEGER PRIMARY KEY, json TEXT NOT NULL)",
        "CREATE TABLE IF NOT EXISTS messages (id INTEGER PRIMARY KEY, salon INTEGER NOT NULL, json TEXT NOT NULL)",
        "CREATE INDEX IF NOT EXISTS messages_par_salon ON messages (salon, id)",
    ] {
        sqlx::query(table).execute(&mut sql).await?;
    }
    Ok(sql)
}
