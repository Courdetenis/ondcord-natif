//! Connexion, inscription, sessions, profil et état complet.

use crate::{
    App, Etat,
    base::{self, Action, Vues, dernier_numero, existe, liste, maintenant, texte, un},
    echec::{Echec, Resultat, introuvable, refus},
    fichiers,
    inscription::cle_email,
    limites::{Ip, alea, hexa},
    vocal,
};
use axum::{
    Json,
    body::Body,
    extract::{FromRequestParts, State},
    http::{HeaderMap, StatusCode, header, request::Parts},
};
use protocole::{
    ChangementMotDePasse, CodeErreur, Connexion, EtatComplet, IdUtilisateur, ModificationProfil,
    Presence, Secret, Session, Utilisateur,
    limites::{
        DESCRIPTION_MAX, MOT_DE_PASSE_MAX, MOT_DE_PASSE_MIN, PSEUDO_MAX, PSEUDO_MIN, STATUT_MAX,
        cle_pseudo, mot_de_passe_valide, pseudo_valide,
    },
};
use sha2::{Digest, Sha256};
use sqlx::SqliteConnection;
use std::{sync::Arc, time::Duration};

const JOUR_MS: i64 = 24 * 3600 * 1000;
/// Repoussée à chaque ouverture de l'application.
const SESSION_MS: i64 = 90 * JOUR_MS;
const COMPTES_MAX: i64 = 50;
const SESSIONS_PAR_PERSONNE: i64 = 20;
const CINQ_MINUTES: Duration = Duration::from_secs(300);
const QUART_D_HEURE: Duration = Duration::from_secs(900);

/// La personne connectée. Une route qui la demande refuse les autres.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Moi {
    pub id: i64,
    pub session: i64,
}

pub fn empreinte(jeton: &str) -> Vec<u8> {
    Sha256::digest(jeton).to_vec()
}

impl Moi {
    pub async fn trouver(cx: &mut SqliteConnection, jeton: &str) -> sqlx::Result<Option<Self>> {
        let ligne: Option<(i64, i64)> = sqlx::query_as(
            "SELECT utilisateur, id FROM sessions WHERE empreinte = ? AND expire_le > ?",
        )
        .bind(empreinte(jeton))
        .bind(maintenant())
        .fetch_optional(cx)
        .await?;
        Ok(ligne.map(|(id, session)| Self { id, session }))
    }

    pub async fn encore_valide(self, cx: &mut SqliteConnection) -> sqlx::Result<bool> {
        existe(
            cx,
            "SELECT 1 FROM sessions WHERE id = ? AND expire_le > ?",
            &[self.session, maintenant()],
        )
        .await
    }
}

/// Jeton de l'en-tête `Authorization`, vide s'il manque.
pub fn porteur(entetes: &HeaderMap) -> &str {
    let valeur = entetes.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok());
    valeur.and_then(|v| v.strip_prefix("Bearer ")).unwrap_or_default()
}

impl FromRequestParts<Arc<Etat>> for Moi {
    type Rejection = Echec;
    async fn from_request_parts(parties: &mut Parts, etat: &Arc<Etat>) -> Resultat<Self> {
        match Self::trouver(&mut *etat.base.lire().await?, porteur(&parties.headers)).await? {
            Some(moi) => Ok(moi),
            None => refus(CodeErreur::NonConnecte, "Ta session a expiré. Reconnecte-toi."),
        }
    }
}

pub async fn vu_par(cx: &mut SqliteConnection, moi: i64, id: i64) -> Resultat<Option<Utilisateur>> {
    Ok(un(cx, "SELECT json FROM vus WHERE moi = ? AND id = ?", &[moi, id]).await?)
}

pub async fn ouvrir_session(a: &mut Action, id: i64) -> Resultat<Session> {
    let jeton = hexa(&alea::<32>()?);
    sqlx::query("INSERT INTO sessions (utilisateur, empreinte, expire_le) VALUES (?, ?, ?)")
        .bind(id)
        .bind(empreinte(&jeton))
        .bind(maintenant() + SESSION_MS)
        .execute(&mut **a)
        .await?;
    sqlx::query(
        "DELETE FROM sessions WHERE utilisateur = ?1 AND id NOT IN
         (SELECT id FROM sessions WHERE utilisateur = ?1 ORDER BY expire_le DESC, id DESC LIMIT ?2)",
    )
    .bind(id)
    .bind(SESSIONS_PAR_PERSONNE)
    .execute(&mut **a)
    .await?;
    match vu_par(a, id, id).await? {
        Some(utilisateur) => Ok(Session { jeton: Secret(jeton), utilisateur }),
        None => introuvable(),
    }
}

pub async fn prolonger_session(etat: &Etat, moi: Moi) -> Resultat<()> {
    let mut a = etat.base.ecrire().await?;
    sqlx::query("UPDATE sessions SET expire_le = ? WHERE id = ?")
        .bind(maintenant() + SESSION_MS)
        .bind(moi.session)
        .execute(&mut *a)
        .await?;
    Ok(a.valider().await?)
}

pub async fn connexion(
    State(etat): App,
    Ip(ip): Ip,
    Json(demande): Json<Connexion>,
) -> Resultat<Json<Session>> {
    let cle = cle_pseudo(&demande.pseudo);
    let mut cles = vec![format!("connexion {ip}")];
    etat.limites.compter(cles[0].clone(), 10, CINQ_MINUTES)?;
    let compte: Option<(i64, String)> =
        sqlx::query_as("SELECT id, mot_de_passe FROM utilisateurs WHERE cle = ?")
            .bind(&cle)
            .fetch_optional(&mut *etat.base.lire().await?)
            .await?;
    let (id, attendu) = compte.unzip();
    // shortcut: qui attaque depuis une dizaine d'adresses bloque les connexions au compte depuis une
    // adresse nouvelle, à revoir si cela arrive. Celles où la personne est déjà venue passent.
    if !id.is_some_and(|id| etat.adresse_connue(id, &ip)) {
        let par_compte = format!("compte {}", hexa(&empreinte(&cle)));
        etat.limites.compter(par_compte.clone(), 100, QUART_D_HEURE)?;
        cles.push(par_compte);
    }
    let taille_bonne = demande.mot_de_passe.0.len() <= 4 * MOT_DE_PASSE_MAX;
    let bon = taille_bonne && etat.hacheur.verifier(demande.mot_de_passe, attendu.clone()).await?;
    let (Some(id), Some(attendu), true) = (id, attendu, bon) else {
        return refus(CodeErreur::IdentifiantsRefuses, "Pseudo ou mot de passe incorrect.");
    };
    let mut a = etat.base.ecrire().await?;
    // Le mot de passe a pu changer pendant le calcul.
    let actuel: String = sqlx::query_scalar("SELECT mot_de_passe FROM utilisateurs WHERE id = ?")
        .bind(id)
        .fetch_one(&mut *a)
        .await?;
    if actuel != attendu {
        return refus(CodeErreur::IdentifiantsRefuses, "Pseudo ou mot de passe incorrect.");
    }
    let session = ouvrir_session(&mut a, id).await?;
    a.valider().await?;
    etat.retenir_adresse(id, &ip);
    for cle in &cles {
        etat.limites.rendre(cle);
    }
    Ok(Json(session))
}

pub fn exiger_pseudo(pseudo: &str) -> Resultat<()> {
    if pseudo_valide(pseudo) {
        return Ok(());
    }
    refus(
        CodeErreur::Invalide,
        format!(
            "Un pseudo a de {PSEUDO_MIN} à {PSEUDO_MAX} caractères : lettres, chiffres, « . », « - » et « _ »."
        ),
    )
}

fn exiger_mot_de_passe(mot_de_passe: &Secret) -> Resultat<()> {
    if mot_de_passe_valide(&mot_de_passe.0) {
        return Ok(());
    }
    refus(
        CodeErreur::Invalide,
        format!(
            "Le mot de passe doit avoir de {MOT_DE_PASSE_MIN} à {MOT_DE_PASSE_MAX} caractères."
        ),
    )
}

pub async fn exiger_place(cx: &mut SqliteConnection) -> Resultat<()> {
    let comptes: i64 =
        sqlx::query_scalar("SELECT count(*) FROM utilisateurs").fetch_one(cx).await?;
    if comptes >= COMPTES_MAX {
        return refus(CodeErreur::Interdit, "Ce serveur a déjà ses 50 comptes, le maximum.");
    }
    Ok(())
}

/// Crée le compte. Sert aussi à `admin creer`.
pub async fn creer(
    a: &mut Action,
    pseudo: &str,
    mot_de_passe_hache: &str,
    email: Option<&str>,
) -> Resultat<i64> {
    exiger_place(a).await?;
    let email_cle = email.map(cle_email);
    let deja: Option<i64> = sqlx::query_scalar("SELECT id FROM utilisateurs WHERE email_cle = ?")
        .bind(&email_cle)
        .fetch_optional(&mut **a)
        .await?;
    if deja.is_some() {
        return refus(
            CodeErreur::EmailPris,
            "Cette adresse e-mail a déjà un compte. Connecte-toi.",
        );
    }
    let creation = sqlx::query_scalar(
        "INSERT INTO utilisateurs (pseudo, cle, mot_de_passe, email, email_cle, bonhomme, etat_vocal, cree_le)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT (cle) DO NOTHING RETURNING id",
    )
    .bind(pseudo)
    .bind(cle_pseudo(pseudo))
    .bind(mot_de_passe_hache)
    .bind(email)
    .bind(email_cle)
    .bind(texte(&protocole::Recette::default())?)
    .bind(texte(&protocole::EtatVocal::default())?)
    .bind(maintenant())
    .fetch_optional(&mut **a)
    .await?;
    match creation {
        Some(id) => Ok(id),
        None => refus(CodeErreur::PseudoPris, "Ce pseudo est déjà pris. Choisis-en un autre."),
    }
}

/// Contrôles communs à l'application et à `admin creer`.
pub fn exiger_identifiants(pseudo: &str, mot_de_passe: &Secret) -> Resultat<()> {
    exiger_pseudo(pseudo)?;
    exiger_mot_de_passe(mot_de_passe)
}

pub async fn deconnexion(State(etat): App, moi: Moi) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    sqlx::query("DELETE FROM sessions WHERE id = ?").bind(moi.session).execute(&mut *a).await?;
    a.valider().await?;
    vocal::reconcilier(&etat).await;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn changer_mot_de_passe(
    State(etat): App,
    moi: Moi,
    Json(demande): Json<ChangementMotDePasse>,
) -> Resultat<StatusCode> {
    let cle = format!("mot de passe {}", moi.id);
    etat.limites_membres.compter(cle.clone(), 10, QUART_D_HEURE)?;
    let actuel: String = sqlx::query_scalar("SELECT mot_de_passe FROM utilisateurs WHERE id = ?")
        .bind(moi.id)
        .fetch_one(&mut *etat.base.lire().await?)
        .await?;
    let taille_bonne = demande.ancien.0.len() <= 4 * MOT_DE_PASSE_MAX;
    if !taille_bonne || !etat.hacheur.verifier(demande.ancien, Some(actuel)).await? {
        return refus(CodeErreur::IdentifiantsRefuses, "L'ancien mot de passe est incorrect.");
    }
    exiger_mot_de_passe(&demande.nouveau)?;
    let nouveau = etat.hacheur.hacher(demande.nouveau).await?;
    let mut a = etat.base.ecrire().await?;
    remplacer_mot_de_passe(&mut a, moi.id, &nouveau, Some(moi.session)).await?;
    a.valider().await?;
    etat.limites_membres.rendre(&cle);
    vocal::reconcilier(&etat).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Ferme toutes les autres sessions : c'est le geste de quelqu'un qui craint un vol.
pub async fn remplacer_mot_de_passe(
    a: &mut Action,
    id: i64,
    hache: &str,
    sauf: Option<i64>,
) -> Resultat<()> {
    sqlx::query("UPDATE utilisateurs SET mot_de_passe = ? WHERE id = ?")
        .bind(hache)
        .bind(id)
        .execute(&mut **a)
        .await?;
    sqlx::query("DELETE FROM sessions WHERE utilisateur = ? AND id IS NOT ?")
        .bind(id)
        .bind(sauf)
        .execute(&mut **a)
        .await?;
    Ok(())
}

pub async fn modifier_profil(
    State(etat): App,
    moi: Moi,
    Json(demande): Json<ModificationProfil>,
) -> Resultat<Json<Utilisateur>> {
    if let Some(pseudo) = &demande.pseudo {
        exiger_pseudo(pseudo)?;
    }
    if demande.description.as_ref().is_some_and(|d| d.chars().count() > DESCRIPTION_MAX) {
        return refus(
            CodeErreur::Invalide,
            format!("La description a {DESCRIPTION_MAX} caractères au plus."),
        );
    }
    if demande
        .statut
        .as_ref()
        .is_some_and(|s| s.trim().chars().count() > STATUT_MAX || s.contains(char::is_control))
    {
        return refus(
            CodeErreur::Invalide,
            format!("Un statut a {STATUT_MAX} caractères au plus."),
        );
    }
    if demande.presence == Some(Presence::HorsLigne) {
        return refus(CodeErreur::Invalide, "Choisis « Invisible » pour paraître hors ligne.");
    }
    if demande.bonhomme.is_some_and(|b| !b.est_valide()) {
        return refus(
            CodeErreur::Invalide,
            "Ce bonhomme a un réglage impossible. Refais-le, puis enregistre.",
        );
    }
    let bonhomme = demande.bonhomme.as_ref().map(texte).transpose()?;
    let presence = demande.presence.as_ref().map(texte).transpose()?;
    let mut a = etat.base.ecrire().await?;
    let avant = a.vues().await?;
    let resultat = sqlx::query(
        "UPDATE utilisateurs SET pseudo = coalesce(?1, pseudo), cle = coalesce(?2, cle),
         description = coalesce(?3, description), bonhomme = coalesce(?4, bonhomme),
         bonhomme_converti = iif(?4 IS NULL, bonhomme_converti, 0),
         vu_le = CASE WHEN ?5 = 'invisible' AND presence <> ?5 THEN ?6 ELSE vu_le END,
         presence = coalesce(?5, presence),
         presence_jusqu_a = iif(?5 IS NULL, presence_jusqu_a, ?8),
         statut = iif(?9 IS NULL, statut, nullif(?9, '')) WHERE id = ?7",
    )
    .bind(&demande.pseudo)
    .bind(demande.pseudo.as_deref().map(cle_pseudo))
    .bind(demande.description.as_deref().map(str::trim))
    .bind(bonhomme)
    .bind(presence)
    .bind(maintenant())
    .bind(moi.id)
    .bind(demande.presence_jusqu_a)
    .bind(demande.statut.as_deref().map(str::trim))
    .execute(&mut *a)
    .await;
    if let Err(sqlx::Error::Database(e)) = &resultat
        && e.is_unique_violation()
    {
        return refus(CodeErreur::PseudoPris, "Ce pseudo est déjà pris. Choisis-en un autre.");
    }
    resultat?;
    a.publier_vues(&avant).await?;
    let Some(utilisateur) = vu_par(&mut a, moi.id, moi.id).await? else { return introuvable() };
    a.valider().await?;
    Ok(Json(utilisateur))
}

pub async fn changer_photo(State(etat): App, moi: Moi, corps: Body) -> Resultat<Json<Utilisateur>> {
    let (recu, controle) =
        fichiers::recevoir(&etat, moi, corps.into_data_stream(), fichiers::Usage::Photo).await?;
    let mut a = etat.base.ecrire().await?;
    let avant = a.vues().await?;
    let photo = fichiers::ranger(&etat, &mut a, moi, recu, controle, "photo".into()).await?;
    poser_photo(a, &avant, moi, Some(photo.fichier.0)).await
}

pub async fn retirer_photo(State(etat): App, moi: Moi) -> Resultat<Json<Utilisateur>> {
    let mut a = etat.base.ecrire().await?;
    let avant = a.vues().await?;
    poser_photo(a, &avant, moi, None).await
}

/// L'ancienne photo part au ménage suivant, si plus rien ne la cite.
async fn poser_photo(
    mut a: Action,
    avant: &Vues,
    moi: Moi,
    photo: Option<String>,
) -> Resultat<Json<Utilisateur>> {
    sqlx::query("UPDATE utilisateurs SET photo = ? WHERE id = ?")
        .bind(photo)
        .bind(moi.id)
        .execute(&mut *a)
        .await?;
    a.publier_vues(avant).await?;
    let Some(utilisateur) = vu_par(&mut a, moi.id, moi.id).await? else { return introuvable() };
    a.valider().await?;
    Ok(Json(utilisateur))
}

pub async fn etat_complet(State(etat): App, moi: Moi) -> Resultat<Json<EtatComplet>> {
    let mut cx = etat.base.lire().await?;
    let moi = moi.id;
    macro_rules! lire {
        ($sql:literal) => {
            liste(&mut cx, $sql, &[moi]).await?
        };
    }
    Ok(Json(EtatComplet {
        moi: IdUtilisateur(moi),
        categories: lire!(
            "SELECT json FROM categories_json
             WHERE serveur IN (SELECT serveur FROM membres WHERE utilisateur = ?)
             ORDER BY serveur, position, id"
        ),
        reglages: lire!(
            "SELECT json FROM reglages_json WHERE utilisateur = ? ORDER BY serveur, salon"
        ),
        utilisateurs: lire!("SELECT json FROM vus WHERE moi = ?"),
        relations: lire!("SELECT json FROM relations_json WHERE utilisateur = ?"),
        serveurs: lire!(
            "SELECT json FROM serveurs_json JOIN membres ON serveur = id
             WHERE utilisateur = ? ORDER BY depuis, id"
        ),
        membres: lire!(
            "SELECT json FROM membres_json
             WHERE serveur IN (SELECT serveur FROM membres WHERE utilisateur = ?)"
        ),
        salons: lire!(
            "SELECT json FROM salons_json
             WHERE id IN (SELECT salon FROM acces WHERE utilisateur = ?)
             ORDER BY serveur, position, id"
        ),
        conversations: lire!("SELECT json FROM conversations_json WHERE moi = ?"),
        lectures: lire!("SELECT json FROM lectures_json WHERE utilisateur = ?"),
        sons: lire!(
            "SELECT json FROM sons_json
             WHERE serveur IN (SELECT serveur FROM membres WHERE utilisateur = ?)
             ORDER BY serveur, position, id"
        ),
        autocollants: lire!(
            "SELECT json FROM autocollants_json
             WHERE serveur IN (SELECT serveur FROM membres WHERE utilisateur = ?)
             ORDER BY serveur, id"
        ),
        vocaux: lire!(
            "SELECT json FROM vocaux_json
             WHERE salon IN (SELECT salon FROM acces WHERE utilisateur = ?)"
        ),
        bonhomme_converti: existe(
            &mut cx,
            "SELECT 1 FROM utilisateurs WHERE id = ? AND bonhomme_converti",
            &[moi],
        )
        .await?,
        dernier_evenement: base::dernier_numero(&mut cx).await?.try_into()?,
    }))
}

/// Présence annoncée aux autres. Sans effet si elle est déjà connue.
pub async fn annoncer_connexion(etat: &Etat, id: i64, connecte: bool) -> Resultat<()> {
    let mut a = etat.base.ecrire().await?;
    let avant = a.vues().await?;
    // La dernière visite d'une personne invisible la trahirait.
    sqlx::query(
        "UPDATE utilisateurs SET connecte = ?1, activite = CASE WHEN ?1 THEN activite END,
         activite_depuis = CASE WHEN ?1 THEN activite_depuis END,
         vu_le = CASE WHEN NOT ?1 AND presence <> 'invisible' THEN ?2 ELSE vu_le END
         WHERE id = ?3 AND connecte <> ?1",
    )
    .bind(connecte)
    .bind(maintenant())
    .bind(id)
    .execute(&mut *a)
    .await?;
    a.publier_vues(&avant).await?;
    Ok(a.valider().await?)
}

/// Rend « en ligne » ceux dont la présence choisie est arrivée à son heure.
pub async fn terminer_presences(etat: &Etat) -> Resultat<()> {
    let echues = "SELECT 1 FROM utilisateurs WHERE presence_jusqu_a <= ?";
    if !existe(&mut *etat.base.lire().await?, echues, &[maintenant()]).await? {
        return Ok(());
    }
    let mut a = etat.base.ecrire().await?;
    let avant = a.vues().await?;
    sqlx::query(
        "UPDATE utilisateurs SET presence = 'en_ligne', presence_jusqu_a = NULL
         WHERE presence_jusqu_a <= ?",
    )
    .bind(maintenant())
    .execute(&mut *a)
    .await?;
    a.publier_vues(&avant).await?;
    Ok(a.valider().await?)
}

/// Numéro à partir duquel une reprise est possible. Prudent : au pire, le client redemande l'état.
pub async fn premier_numero(cx: &mut SqliteConnection) -> sqlx::Result<i64> {
    let premier: Option<i64> =
        sqlx::query_scalar("SELECT min(numero) FROM evenements").fetch_one(&mut *cx).await?;
    match premier {
        Some(numero) => Ok(numero - 1),
        None => dernier_numero(cx).await,
    }
}
