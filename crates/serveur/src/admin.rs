//! Commandes d'administration, lancées dans le conteneur. La sauvegarde et la restauration sont ici.

use crate::{
    base::{Base, NOM_BASE, maintenant},
    comptes, fichiers,
    limites::hacher_maintenant,
    serveurs,
};
use anyhow::{Context, bail, ensure};
use protocole::{CreationInvitation, Secret, limites::cle_pseudo};
use sqlx::{ConnectOptions, Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use std::{
    fs::{self, File},
    path::Path,
};

const AIDE: &str = "\
Commandes :
  admin creer <pseudo>                      mot de passe lu sur l'entrée standard
  admin nombre                              nombre de comptes
  motdepasse reinitialiser <pseudo>         mot de passe lu sur l'entrée standard
  invitation creer [--utilisations N] [--jours N] [--serveur ID]
  sauvegarder
  restaurer <sauvegarde>                    serveur arrêté
  sante";
const SAUVEGARDES: &str = "sauvegardes";
const JOURS_GARDES: &str = "-14 days";

/// Un refus destiné à l'application se lit aussi en ligne de commande.
fn lisible(echec: crate::echec::Echec) -> anyhow::Error {
    anyhow::anyhow!(echec.0.message)
}

pub async fn lancer(commande: &[&str], donnees: &Path) -> anyhow::Result<()> {
    match commande {
        ["admin", "creer", pseudo] => {
            let hache = lire_mot_de_passe(pseudo)?;
            let mut a = Base::ouvrir(donnees).await?.ecrire().await?;
            comptes::creer(&mut a, pseudo, &hache, None).await.map_err(lisible)?;
            a.valider().await?;
            println!("Compte {pseudo} créé.");
        }
        ["admin", "nombre"] => {
            let mut cx = Base::ouvrir(donnees).await?.lire().await?;
            let nombre: i64 =
                sqlx::query_scalar("SELECT count(*) FROM utilisateurs").fetch_one(&mut *cx).await?;
            println!("{nombre}");
        }
        ["motdepasse", "reinitialiser", pseudo] => {
            let mut a = Base::ouvrir(donnees).await?.ecrire().await?;
            let id: Option<i64> = sqlx::query_scalar("SELECT id FROM utilisateurs WHERE cle = ?")
                .bind(cle_pseudo(pseudo))
                .fetch_optional(&mut *a)
                .await?;
            let id = id.with_context(|| format!("aucun compte {pseudo}"))?;
            drop(a);
            let hache = lire_mot_de_passe(pseudo)?;
            let mut a = Base::ouvrir(donnees).await?.ecrire().await?;
            comptes::remplacer_mot_de_passe(&mut a, id, &hache, None).await.map_err(lisible)?;
            a.valider().await?;
            println!("Mot de passe changé. {pseudo} est déconnecté partout sous 30 secondes.");
        }
        ["invitation", "creer", options @ ..] => creer_invitation(donnees, options).await?,
        ["sauvegarder"] => println!("Sauvegarde {} prête.", sauvegarder(donnees).await?),
        ["restaurer", nom] => restaurer(donnees, nom).await?,
        ["aide" | "--help" | "-h"] => println!("{AIDE}"),
        _ => bail!("commande inconnue\n{AIDE}"),
    }
    Ok(())
}

/// Jamais en argument : la commande se lit dans la liste des processus et l'historique du shell.
fn lire_mot_de_passe(pseudo: &str) -> anyhow::Result<String> {
    eprintln!("Mot de passe pour {pseudo}, puis Entrée :");
    let mut ligne = String::new();
    std::io::stdin().read_line(&mut ligne)?;
    let mot_de_passe = Secret(ligne.trim_end_matches(['\r', '\n']).into());
    comptes::exiger_identifiants(pseudo, &mot_de_passe).map_err(lisible)?;
    hacher_maintenant(mot_de_passe.0.as_bytes())
}

async fn creer_invitation(donnees: &Path, options: &[&str]) -> anyhow::Result<()> {
    let (mut demande, mut choisi) =
        (CreationInvitation { utilisations: None, duree_s: None }, None);
    for paire in options.chunks(2) {
        match paire {
            ["--utilisations", n] => demande.utilisations = Some(n.parse()?),
            ["--jours", n] => {
                demande.duree_s =
                    Some(n.parse::<u64>()?.checked_mul(86_400).context("durée trop longue")?);
            }
            ["--serveur", id] => choisi = Some(id.parse::<i64>()?),
            _ => bail!("option inconnue\n{AIDE}"),
        }
    }
    let mut a = Base::ouvrir(donnees).await?.ecrire().await?;
    let serveurs: Vec<(i64, String, i64)> = sqlx::query_as(
        "SELECT id, nom, utilisateur FROM serveurs JOIN membres ON serveur = id
         WHERE role = 'proprietaire' AND (?1 IS NULL OR id = ?1) ORDER BY id",
    )
    .bind(choisi)
    .fetch_all(&mut *a)
    .await?;
    let [(id, nom, proprietaire)] = &serveurs[..] else {
        for (id, nom, _) in &serveurs {
            eprintln!("  --serveur {id} : {nom}");
        }
        bail!(if serveurs.is_empty() {
            "aucun serveur : crée-le d'abord dans l'application"
        } else {
            "plusieurs serveurs : choisis-en un dans la liste ci-dessus"
        });
    };
    let invitation = serveurs::inserer_invitation(&mut a, *id, *proprietaire, &demande)
        .await
        .map_err(lisible)?;
    a.valider().await?;
    println!("Invitation dans {nom} : {}", invitation.code);
    Ok(())
}

/// Gardé par le serveur tant qu'il tourne : la restauration remplace la base sous ses pieds.
pub fn verrouiller(donnees: &Path) -> anyhow::Result<File> {
    let verrou = File::create(donnees.join("verrou"))?;
    ensure!(verrou.try_lock().is_ok(), "le serveur tourne déjà sur ces données");
    Ok(verrou)
}

async fn ouvrir_seule(chemin: &Path) -> anyhow::Result<SqliteConnection> {
    Ok(SqliteConnectOptions::new()
        .filename(chemin)
        .pragma("temp_store", "memory")
        .disable_statement_logging()
        .connect()
        .await?)
}

/// Contrôle une base et rend les fichiers dont elle a besoin, avec leur taille.
async fn controler(chemin: &Path) -> anyhow::Result<Vec<(String, i64)>> {
    let mut cx = ouvrir_seule(chemin).await?;
    let etat: String = sqlx::query_scalar("PRAGMA integrity_check").fetch_one(&mut cx).await?;
    ensure!(etat == "ok", "base abîmée : {etat}");
    let fichiers =
        sqlx::query_as("SELECT empreinte, octets FROM fichiers").fetch_all(&mut cx).await?;
    cx.close().await?;
    Ok(fichiers)
}

/// Lien sur le même disque, copie sinon. Un fichier rangé sous son empreinte ne change jamais.
fn relier(de: &Path, vers: &Path) -> std::io::Result<()> {
    if vers.exists() || fs::hard_link(de, vers).is_ok() {
        return Ok(());
    }
    fs::copy(de, vers).map(|_| ())
}

fn relier_tous(fichiers_: &[(String, i64)], de: &Path, vers: &Path) -> anyhow::Result<()> {
    let (de, vers) = (de.join(fichiers::DOSSIER), vers.join(fichiers::DOSSIER));
    fs::create_dir_all(&vers)?;
    for (empreinte, octets) in fichiers_ {
        let but = vers.join(empreinte);
        relier(&de.join(empreinte), &but).with_context(|| format!("fichier {empreinte}"))?;
        let taille = i64::try_from(fs::metadata(&but)?.len())?;
        ensure!(taille == *octets, "fichier {empreinte} incomplet");
    }
    Ok(())
}

async fn date(cx: &mut SqliteConnection, decalage: &str) -> sqlx::Result<String> {
    sqlx::query_scalar("SELECT strftime('%Y-%m-%d-%H%M%S', 'now', ?)")
        .bind(decalage)
        .fetch_one(cx)
        .await
}

/// Rend le nom de la sauvegarde. Le serveur peut tourner pendant ce temps.
pub async fn sauvegarder(donnees: &Path) -> anyhow::Result<String> {
    let base = donnees.join(NOM_BASE);
    ensure!(base.exists(), "aucune base à sauvegarder");
    let dossier = donnees.join(SAUVEGARDES);
    fs::create_dir_all(&dossier)?;
    let verrou = File::create(dossier.join("verrou"))?;
    ensure!(verrou.try_lock().is_ok(), "une autre sauvegarde est en cours");
    let travail = dossier.join("en-cours");
    if travail.exists() {
        fs::remove_dir_all(&travail)?;
    }
    fs::create_dir(&travail)?;

    let mut cx = ouvrir_seule(&base).await?;
    let nom = date(&mut cx, "+0 days").await?;
    let limite = date(&mut cx, JOURS_GARDES).await?;
    let copie = travail.join(NOM_BASE);
    sqlx::query("VACUUM INTO ?")
        .bind(copie.to_str().context("chemin illisible")?)
        .execute(&mut cx)
        .await?;
    cx.close().await?;
    relier_tous(&controler(&copie).await?, donnees, &travail)?;
    File::open(&copie)?.sync_all()?;
    let finale = dossier.join(&nom);
    fs::rename(&travail, &finale)?;
    File::open(&dossier)?.sync_all()?;

    // Les anciennes ne partent qu'une fois la nouvelle en place.
    for entree in fs::read_dir(&dossier)? {
        let entree = entree?;
        let ancienne = entree
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()) && n < limite.as_str());
        if ancienne && entree.file_type()?.is_dir() {
            fs::remove_dir_all(entree.path())?;
        }
    }
    Ok(nom)
}

pub async fn restaurer(donnees: &Path, nom: &str) -> anyhow::Result<()> {
    let _verrou = verrouiller(donnees).context("arrête d'abord le serveur")?;
    let source = donnees.join(SAUVEGARDES).join(nom);
    ensure!(
        !nom.is_empty()
            && nom.chars().all(|c| c.is_ascii_digit() || c == '-')
            && source.join(NOM_BASE).exists(),
        "sauvegarde introuvable : regarde dans le dossier {SAUVEGARDES}"
    );
    let base = donnees.join(NOM_BASE);
    let nouvelle = donnees.join("restauration.db");
    fs::copy(source.join(NOM_BASE), &nouvelle)?;
    relier_tous(&controler(&nouvelle).await?, &source, donnees)?;

    let mut cx = ouvrir_seule(&nouvelle).await?;
    // Les clients ont vu plus loin que la sauvegarde. Sauter des numéros évite qu'un même numéro
    // désigne deux choses, et les oblige à redemander l'état. Une session fermée depuis la
    // sauvegarde ne doit pas renaître : chacun se reconnecte.
    let mut transaction = cx.begin().await?;
    for sql in [
        "DELETE FROM evenements",
        "DELETE FROM vocaux",
        "DELETE FROM sessions",
        // Sans `activite_depuis` : une sauvegarde d'avant l'Alpha 0.6.1 n'a pas cette colonne.
        "UPDATE utilisateurs SET connecte = 0, activite = NULL",
        "UPDATE sqlite_sequence SET seq = seq + 1000000",
    ] {
        sqlx::query(sql).execute(&mut *transaction).await?;
    }
    transaction.commit().await?;
    cx.close().await?;
    File::open(&nouvelle)?.sync_all()?;

    // Le journal WAL appartient à l'ancienne base : laissé là, il abîmerait la nouvelle.
    let ecartee = donnees.join(format!("avant-restauration-{}", maintenant()));
    fs::create_dir(&ecartee)?;
    for suffixe in ["", "-wal", "-shm"] {
        let ancien = format!("{NOM_BASE}{suffixe}");
        if donnees.join(&ancien).exists() {
            fs::rename(donnees.join(&ancien), ecartee.join(&ancien))?;
        }
    }
    fs::rename(&nouvelle, &base)?;
    File::open(donnees)?.sync_all()?;
    println!("Sauvegarde {nom} restaurée. L'ancienne base est dans {}.", ecartee.display());
    println!("Relance le serveur. Chacun devra se reconnecter.");
    Ok(())
}
