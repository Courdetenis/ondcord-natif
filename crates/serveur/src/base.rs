//! Base SQLite : ouverture, lectures en JSON, et écritures qui publient leurs événements.

use crate::echec::Resultat;
use protocole::{ContenuEvenement, Recette, Utilisateur, ancien::AncienBonhomme};
use serde::de::DeserializeOwned;
use sqlx::{
    ConnectOptions, Connection, Executor, Sqlite, SqliteConnection, SqlitePool, Transaction,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
    types::Json,
};
use std::{
    collections::BTreeMap,
    ops::{Deref, DerefMut},
    path::Path,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::watch;

pub const NOM_BASE: &str = "ondcord.db";

pub fn maintenant() -> i64 {
    let ecoule = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    i64::try_from(ecoule.as_millis()).unwrap_or(i64::MAX)
}

fn options(chemin: &Path) -> SqliteConnectOptions {
    SqliteConnectOptions::new()
        .filename(chemin)
        .busy_timeout(Duration::from_secs(10))
        .pragma("temp_store", "memory")
        .disable_statement_logging()
}

/// Un bonhomme d'avant la V8 n'a pas de `version`. Déjà convertis, tous sont laissés tels quels.
async fn convertir_bonshommes(cx: &mut SqliteConnection) -> anyhow::Result<()> {
    // IMMEDIATE : une commande d'administration peut ouvrir la base au même moment.
    let mut lot = cx.begin_with("BEGIN IMMEDIATE").await?;
    let comptes: Vec<(i64, String)> =
        sqlx::query_as("SELECT id, bonhomme FROM utilisateurs").fetch_all(&mut *lot).await?;
    for (id, json) in comptes {
        let lu: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
        if !lu["version"].is_null() {
            continue;
        }
        let ancien = serde_json::from_value::<AncienBonhomme>(lu).unwrap_or_else(|_| {
            // Mieux vaut un bonhomme de départ qu'un compte perdu.
            tracing::warn!(id, "ancien bonhomme illisible, remplacé");
            AncienBonhomme::default()
        });
        sqlx::query("UPDATE utilisateurs SET bonhomme = ?, bonhomme_converti = 1 WHERE id = ?")
            .bind(serde_json::to_string(&Recette::from(ancien))?)
            .bind(id)
            .execute(&mut *lot)
            .await?;
    }
    Ok(lot.commit().await?)
}

#[derive(Clone)]
pub struct Base {
    /// Une seule connexion : elle sert aussi de file d'attente aux écritures.
    ecrits: SqlitePool,
    lectures: SqlitePool,
    reveil: watch::Sender<()>,
}

impl Base {
    pub async fn ouvrir(dossier: &Path) -> anyhow::Result<Self> {
        let options = options(&dossier.join(NOM_BASE));
        let avec_vues = || {
            SqlitePoolOptions::new().after_connect(|cx, _| {
                Box::pin(async move { cx.execute(include_str!("vues.sql")).await.map(|_| ()) })
            })
        };
        let ecriture = options
            .clone()
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            // Une coupure de courant ne perd aucun message déjà confirmé.
            .synchronous(SqliteSynchronous::Full);
        // Avant les vues, qui ont besoin des tables.
        let mut cx = ecriture.connect().await?;
        sqlx::migrate!().run(&mut cx).await?;
        convertir_bonshommes(&mut cx).await?;
        cx.close().await?;
        Ok(Self {
            ecrits: avec_vues().max_connections(1).connect_with(ecriture).await?,
            lectures: avec_vues().max_connections(4).connect_with(options.read_only(true)).await?,
            reveil: watch::Sender::new(()),
        })
    }

    /// Une image fixe de la base, le temps de plusieurs lectures.
    pub async fn lire(&self) -> sqlx::Result<Transaction<'static, Sqlite>> {
        self.lectures.begin().await
    }

    pub async fn ecrire(&self) -> sqlx::Result<Action> {
        // IMMEDIATE : les commandes d'administration écrivent depuis un autre processus.
        let transaction = self.ecrits.begin_with("BEGIN IMMEDIATE").await?;
        Ok(Action { transaction, reveil: self.reveil.clone() })
    }

    /// Prévient à chaque écriture validée.
    pub fn suivre(&self) -> watch::Receiver<()> {
        self.reveil.subscribe()
    }
}

/// Lit la colonne `json` d'une vue. Les paramètres sont tous des identifiants.
pub async fn liste<T: DeserializeOwned + Send + Unpin + 'static>(
    cx: &mut SqliteConnection,
    sql: &'static str,
    parametres: &[i64],
) -> sqlx::Result<Vec<T>> {
    let mut requete = sqlx::query_scalar::<_, Json<T>>(sql);
    for p in parametres {
        requete = requete.bind(*p);
    }
    Ok(requete.fetch_all(cx).await?.into_iter().map(|j| j.0).collect())
}

pub async fn un<T: DeserializeOwned + Send + Unpin + 'static>(
    cx: &mut SqliteConnection,
    sql: &'static str,
    parametres: &[i64],
) -> sqlx::Result<Option<T>> {
    Ok(liste(cx, sql, parametres).await?.pop())
}

pub async fn existe(
    cx: &mut SqliteConnection,
    sql: &'static str,
    parametres: &[i64],
) -> sqlx::Result<bool> {
    let mut requete = sqlx::query(sql);
    for p in parametres {
        requete = requete.bind(*p);
    }
    Ok(requete.fetch_optional(cx).await?.is_some())
}

/// Texte d'une énumération de `protocole`, tel qu'il est rangé dans la base.
pub fn texte(valeur: &impl serde::Serialize) -> serde_json::Result<String> {
    Ok(match serde_json::to_value(valeur)? {
        serde_json::Value::String(texte) => texte,
        autre => autre.to_string(),
    })
}

/// Dernier numéro d'événement attribué.
pub async fn dernier_numero(cx: &mut SqliteConnection) -> sqlx::Result<i64> {
    Ok(sqlx::query_scalar("SELECT seq FROM sqlite_sequence WHERE name = 'evenements'")
        .fetch_optional(cx)
        .await?
        .unwrap_or(0))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cible {
    /// Les membres du serveur au moment de la livraison.
    Serveur(i64),
    Personne(i64),
    /// Cette personne, tant qu'elle est membre du serveur.
    Membre(i64, i64),
}

/// Ce que chacun voit de chacun, par (qui regarde, qui est vu).
pub type Vues = BTreeMap<(i64, i64), Utilisateur>;

/// Une écriture. Lâchée sans [`Action::valider`], elle n'a jamais eu lieu.
pub struct Action {
    transaction: Transaction<'static, Sqlite>,
    reveil: watch::Sender<()>,
}

impl Deref for Action {
    type Target = SqliteConnection;
    fn deref(&self) -> &SqliteConnection {
        &self.transaction
    }
}

impl DerefMut for Action {
    fn deref_mut(&mut self) -> &mut SqliteConnection {
        &mut self.transaction
    }
}

impl Action {
    pub async fn valider(self) -> sqlx::Result<()> {
        self.transaction.commit().await?;
        self.reveil.send_replace(());
        Ok(())
    }

    /// Un événement qui porte un salon n'est livré qu'à ceux qui voient ce salon à ce moment-là.
    pub async fn publier(&mut self, cible: Cible, contenu: &ContenuEvenement) -> Resultat<()> {
        use ContenuEvenement as C;
        let (salon, message) = match contenu {
            C::MessageCree { message } | C::MessageModifie { message } => {
                (Some(message.salon), Some(message.id.0))
            }
            C::MessageSupprime { salon, .. } => (Some(*salon), None),
            C::LectureChangee { lecture } => (Some(lecture.salon), None),
            C::SalonChange { salon } => (Some(salon.id), None),
            C::VocalRejoint { presence } | C::VocalChange { presence } => {
                (Some(presence.salon), None)
            }
            C::ReglageChange { reglage } => match reglage.cible {
                protocole::Cible::Salon(salon) => (Some(salon), None),
                protocole::Cible::Serveur(_) => (None, None),
            },
            C::VocalQuitte { salon, .. } => (Some(*salon), None),
            // `SalonSupprime` n'en a pas : il s'adresse à qui ne voit plus le salon.
            _ => (None, None),
        };
        let (utilisateur, serveur) = match cible {
            Cible::Serveur(serveur) => (None, Some(serveur)),
            Cible::Personne(personne) => (Some(personne), None),
            Cible::Membre(serveur, personne) => (Some(personne), Some(serveur)),
        };
        sqlx::query(
            "INSERT INTO evenements (contenu, utilisateur, serveur, salon, message, cree_le)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(serde_json::to_string(contenu)?)
        .bind(utilisateur)
        .bind(serveur)
        .bind(salon.map(|s| s.0))
        .bind(message)
        .bind(maintenant())
        .execute(&mut **self)
        .await?;
        Ok(())
    }

    // shortcut: toutes les paires sont recalculées, à restreindre au-delà d'une centaine de comptes.
    pub async fn vues(&mut self) -> Resultat<Vues> {
        let lignes: Vec<(i64, i64, Json<Utilisateur>)> =
            sqlx::query_as("SELECT moi, id, json FROM vus").fetch_all(&mut **self).await?;
        Ok(lignes.into_iter().map(|(moi, id, vu)| ((moi, id), vu.0)).collect())
    }

    /// Annonce à chacun ce qui a changé pour lui depuis `avant`, et rien d'autre : une personne
    /// invisible ne se trahit pas par un événement vide.
    pub async fn publier_vues(&mut self, avant: &Vues) -> Resultat<()> {
        for ((moi, id), utilisateur) in self.vues().await? {
            if avant.get(&(moi, id)) != Some(&utilisateur) {
                self.publier(
                    Cible::Personne(moi),
                    &ContenuEvenement::UtilisateurChange { utilisateur },
                )
                .await?;
            }
        }
        Ok(())
    }
}
