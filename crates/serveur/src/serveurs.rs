//! Serveurs, membres, rôles et invitations.

use crate::{
    App, Etat,
    base::{Action, Cible, dernier_numero, existe, liste, maintenant, texte, un},
    comptes::{Moi, vu_par},
    echec::{Resultat, introuvable, refus},
    limites::{Ip, Limites, alea},
    salons::{inserer_salon, lire_salon, publier_salon},
    vocal,
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use protocole::*;
use sqlx::SqliteConnection;
use std::{collections::BTreeSet, time::Duration};

/// Aussi la limite des champs de l'application.
const NOM_MAX: usize = 40;
const SERVEURS_MAX: i64 = 50;
const INVITATIONS_MAX: i64 = 50;
const VIDE: StatusCode = StatusCode::NO_CONTENT;

pub async fn role(cx: &mut SqliteConnection, serveur: i64, id: i64) -> Resultat<Option<Role>> {
    let role: Option<String> =
        sqlx::query_scalar("SELECT role FROM membres WHERE serveur = ? AND utilisateur = ?")
            .bind(serveur)
            .bind(id)
            .fetch_optional(cx)
            .await?;
    Ok(role.map(|r| serde_json::from_value(r.into())).transpose()?)
}

/// Un non-membre apprend seulement que le serveur est « introuvable ».
pub async fn exiger(
    cx: &mut SqliteConnection,
    serveur: i64,
    moi: Moi,
    minimum: Role,
) -> Resultat<Role> {
    match role(cx, serveur, moi.id).await? {
        None => introuvable(),
        Some(role) if role >= minimum => Ok(role),
        Some(_) if minimum == Role::Proprietaire => {
            refus(CodeErreur::Interdit, "Seul le propriétaire du serveur peut faire cela.")
        }
        Some(_) => refus(CodeErreur::Interdit, "Seuls les administrateurs peuvent faire cela."),
    }
}

pub fn nom_valide(nom: &str) -> Resultat<String> {
    let nom = nom.trim();
    if nom.is_empty() || nom.chars().count() > NOM_MAX || nom.contains(char::is_control) {
        return refus(CodeErreur::Invalide, format!("Un nom a de 1 à {NOM_MAX} caractères."));
    }
    Ok(nom.into())
}

async fn verifier_image(cx: &mut SqliteConnection, image: &ImageServeur, moi: Moi) -> Resultat<()> {
    let ImageServeur::Envoyee(fichier) = image else { return Ok(()) };
    let est_image: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM envois JOIN fichiers ON empreinte = fichier
         WHERE fichier = ? AND utilisateur = ? AND largeur IS NOT NULL",
    )
    .bind(&fichier.0)
    .bind(moi.id)
    .fetch_optional(cx)
    .await?;
    if est_image.is_none() {
        return refus(CodeErreur::Invalide, "Envoie d'abord l'image du serveur.");
    }
    Ok(())
}

async fn lire_serveur(cx: &mut SqliteConnection, id: i64) -> Resultat<Serveur> {
    match un(cx, "SELECT json FROM serveurs_json WHERE id = ?", &[id]).await? {
        Some(serveur) => Ok(serveur),
        None => introuvable(),
    }
}

/// Qui voit quel salon de ce serveur : (personne, salon).
type Acces = BTreeSet<(i64, i64)>;

pub async fn acces(cx: &mut SqliteConnection, serveur: i64) -> sqlx::Result<Acces> {
    let paires: Vec<(i64, i64)> =
        sqlx::query_as("SELECT utilisateur, salon FROM acces WHERE serveur = ?")
            .bind(serveur)
            .fetch_all(cx)
            .await?;
    Ok(paires.into_iter().collect())
}

/// Après un changement de rôle ou d'invités : chacun reçoit les salons qu'il gagne et perd ceux
/// qu'il ne voit plus.
pub async fn publier_acces(a: &mut Action, serveur: i64, avant: &Acces) -> Resultat<()> {
    let apres = acces(a, serveur).await?;
    for (id, salon) in avant.difference(&apres) {
        sqlx::query("DELETE FROM reglages WHERE utilisateur = ? AND salon = ?")
            .bind(id)
            .bind(salon)
            .execute(&mut **a)
            .await?;
        let contenu =
            ContenuEvenement::SalonSupprime { serveur: IdServeur(serveur), salon: IdSalon(*salon) };
        a.publier(Cible::Membre(serveur, *id), &contenu).await?;
    }
    for (id, salon) in apres.difference(avant) {
        tout_lire(a, *id, &[*salon]).await?;
        montrer_salons(a, serveur, *id, &[*salon]).await?;
    }
    Ok(())
}

/// Ce qui a été dit avant son arrivée n'est pas « non lu ».
async fn tout_lire(a: &mut Action, id: i64, salons: &[i64]) -> Resultat<()> {
    for salon in salons {
        sqlx::query(
            "INSERT OR REPLACE INTO lectures (utilisateur, salon, dernier_lu)
             VALUES (?1, ?2, coalesce((SELECT max(id) FROM messages WHERE salon = ?2), 0))",
        )
        .bind(id)
        .bind(salon)
        .execute(&mut **a)
        .await?;
    }
    Ok(())
}

/// Envoie à cette personne ces salons, leur lecture et qui y parle.
async fn montrer_salons(a: &mut Action, serveur: i64, id: i64, salons: &[i64]) -> Resultat<()> {
    use ContenuEvenement as C;
    let mut contenus = Vec::new();
    for salon in salons {
        contenus.push(C::SalonChange { salon: lire_salon(a, *salon).await? });
        let lecture = "SELECT json FROM lectures_json WHERE utilisateur = ? AND salon = ?";
        let lecture = un(a, lecture, &[id, *salon]).await?;
        contenus.extend(lecture.map(|lecture| C::LectureChangee { lecture }));
        let vocaux = liste(a, "SELECT json FROM vocaux_json WHERE salon = ?", &[*salon]).await?;
        contenus.extend(vocaux.into_iter().map(|presence| C::VocalRejoint { presence }));
    }
    for contenu in &contenus {
        a.publier(Cible::Membre(serveur, id), contenu).await?;
    }
    Ok(())
}

/// Ajoute la personne et lui envoie tout ce qu'il faut pour afficher le serveur.
async fn ajouter_membre(a: &mut Action, serveur: i64, id: i64, role: Role) -> Resultat<()> {
    use ContenuEvenement as C;
    let avant = a.vues().await?;
    let depuis = dernier_numero(a).await?;
    sqlx::query(
        "INSERT INTO membres (serveur, utilisateur, role, depuis, arrive_le) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(serveur)
    .bind(id)
    .bind(texte(&role)?)
    .bind(depuis)
    .bind(maintenant())
    .execute(&mut **a)
    .await?;
    let salons: Vec<i64> = sqlx::query_scalar(
        "SELECT salon FROM acces JOIN salons ON id = salon
         WHERE utilisateur = ? AND acces.serveur = ? ORDER BY position, id",
    )
    .bind(id)
    .bind(serveur)
    .fetch_all(&mut **a)
    .await?;
    tout_lire(a, id, &salons).await?;
    a.publier_vues(&avant).await?;

    let mut contenus = vec![C::ServeurChange { serveur: lire_serveur(a, serveur).await? }];
    let membres = "SELECT json FROM membres_json WHERE serveur = ?";
    contenus.extend(
        liste(a, membres, &[serveur]).await?.into_iter().map(|membre| C::MembreChange { membre }),
    );
    let categories = "SELECT json FROM categories_json WHERE serveur = ? ORDER BY position, id";
    contenus.extend(
        liste(a, categories, &[serveur])
            .await?
            .into_iter()
            .map(|categorie| C::CategorieChange { categorie }),
    );
    let sons = "SELECT json FROM sons_json WHERE serveur = ? ORDER BY position, id";
    contenus.extend(liste(a, sons, &[serveur]).await?.into_iter().map(|son| C::SonChange { son }));
    let autocollants = "SELECT json FROM autocollants_json WHERE serveur = ? ORDER BY id";
    contenus.extend(
        liste(a, autocollants, &[serveur])
            .await?
            .into_iter()
            .map(|autocollant| C::AutocollantChange { autocollant }),
    );
    for contenu in &contenus {
        a.publier(Cible::Membre(serveur, id), contenu).await?;
    }
    montrer_salons(a, serveur, id, &salons).await?;
    publier_membre(a, serveur, id).await
}

async fn publier_membre(a: &mut Action, serveur: i64, id: i64) -> Resultat<()> {
    let sql = "SELECT json FROM membres_json WHERE serveur = ? AND utilisateur = ?";
    let Some(membre) = un(a, sql, &[serveur, id]).await? else { return introuvable() };
    a.publier(Cible::Serveur(serveur), &ContenuEvenement::MembreChange { membre }).await
}

pub async fn creer_serveur(
    State(etat): App,
    moi: Moi,
    Json(demande): Json<CreationServeur>,
) -> Resultat<Json<Serveur>> {
    let nom = nom_valide(&demande.nom)?;
    let mut a = etat.base.ecrire().await?;
    verifier_image(&mut a, &demande.image, moi).await?;
    let combien: i64 = sqlx::query_scalar("SELECT count(*) FROM membres WHERE utilisateur = ?")
        .bind(moi.id)
        .fetch_one(&mut *a)
        .await?;
    if combien >= SERVEURS_MAX {
        return refus(
            CodeErreur::Invalide,
            format!("{SERVEURS_MAX} serveurs au plus par personne."),
        );
    }
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO serveurs (nom, image, ambiance) VALUES (?, ?, ?) RETURNING id",
    )
    .bind(nom)
    .bind(serde_json::to_string(&demande.image)?)
    .bind(texte(&demande.ambiance)?)
    .fetch_one(&mut *a)
    .await?;
    for (nom, genre) in
        [("général", GenreSalon::Texte), ("Le salon", GenreSalon::Vocal { decor: Decor::Salon })]
    {
        let demande = CreationSalon {
            nom: nom.into(),
            genre,
            categorie: None,
            reserve_a: None,
            places: None,
        };
        inserer_salon(&mut a, id, &demande).await?;
    }
    ajouter_membre(&mut a, id, moi.id, Role::Proprietaire).await?;
    let invites: BTreeSet<i64> = demande.inviter.iter().map(|i| i.0).collect();
    for ami in invites {
        let amis = "SELECT 1 FROM relations WHERE utilisateur = ? AND autre = ? AND etat = 'ami'";
        if !existe(&mut a, amis, &[moi.id, ami]).await? {
            return refus(CodeErreur::Interdit, "Tu ne peux ajouter que tes amis.");
        }
        ajouter_membre(&mut a, id, ami, Role::Membre).await?;
    }
    let serveur = lire_serveur(&mut a, id).await?;
    a.valider().await?;
    Ok(Json(serveur))
}

pub async fn modifier_serveur(
    State(etat): App,
    moi: Moi,
    Path(id): Path<i64>,
    Json(demande): Json<ModificationServeur>,
) -> Resultat<StatusCode> {
    let nom = demande.nom.as_deref().map(nom_valide).transpose()?;
    let mut a = etat.base.ecrire().await?;
    exiger(&mut a, id, moi, Role::Administrateur).await?;
    if let Some(image) = &demande.image {
        verifier_image(&mut a, image, moi).await?;
    }
    sqlx::query(
        "UPDATE serveurs SET nom = coalesce(?, nom), image = coalesce(?, image),
         ambiance = coalesce(?, ambiance) WHERE id = ?",
    )
    .bind(nom)
    .bind(demande.image.as_ref().map(serde_json::to_string).transpose()?)
    .bind(demande.ambiance.as_ref().map(texte).transpose()?)
    .bind(id)
    .execute(&mut *a)
    .await?;
    let serveur = lire_serveur(&mut a, id).await?;
    a.publier(Cible::Serveur(id), &ContenuEvenement::ServeurChange { serveur }).await?;
    a.valider().await?;
    Ok(VIDE)
}

pub async fn supprimer_serveur(
    State(etat): App,
    moi: Moi,
    Path(id): Path<i64>,
) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    exiger(&mut a, id, moi, Role::Proprietaire).await?;
    let avant = a.vues().await?;
    let membres: Vec<i64> =
        sqlx::query_scalar("DELETE FROM membres WHERE serveur = ? RETURNING utilisateur")
            .bind(id)
            .fetch_all(&mut *a)
            .await?;
    sqlx::query("DELETE FROM serveurs WHERE id = ?").bind(id).execute(&mut *a).await?;
    for membre in membres {
        let retire = ContenuEvenement::ServeurRetire { serveur: IdServeur(id) };
        a.publier(Cible::Personne(membre), &retire).await?;
    }
    a.publier_vues(&avant).await?;
    a.valider().await?;
    vocal::reconcilier(&etat).await;
    Ok(VIDE)
}

pub async fn changer_role(
    State(etat): App,
    moi: Moi,
    Path((serveur, id)): Path<(i64, i64)>,
    Json(demande): Json<ChangementRole>,
) -> Resultat<StatusCode> {
    nommer(&etat, moi, serveur, id, demande.role).await
}

pub async fn donner_propriete(
    State(etat): App,
    moi: Moi,
    Path(serveur): Path<i64>,
    Json(demande): Json<NouveauProprietaire>,
) -> Resultat<StatusCode> {
    nommer(&etat, moi, serveur, demande.utilisateur.0, Role::Proprietaire).await
}

async fn nommer(
    etat: &Etat,
    moi: Moi,
    serveur: i64,
    id: i64,
    nouveau: Role,
) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    exiger(&mut a, serveur, moi, Role::Proprietaire).await?;
    if id == moi.id {
        return refus(CodeErreur::Interdit, "Nomme d'abord un autre propriétaire à ta place.");
    }
    if role(&mut a, serveur, id).await?.is_none() {
        return introuvable();
    }
    let (vues, avant) = (a.vues().await?, acces(&mut a, serveur).await?);
    let mut changements = vec![(id, nouveau)];
    // Un seul propriétaire à la fois : le nommer, c'est lui laisser la place.
    if nouveau == Role::Proprietaire {
        changements.insert(0, (moi.id, Role::Administrateur));
    }
    for (utilisateur, role) in changements {
        sqlx::query("UPDATE membres SET role = ? WHERE serveur = ? AND utilisateur = ?")
            .bind(texte(&role)?)
            .bind(serveur)
            .bind(utilisateur)
            .execute(&mut *a)
            .await?;
        publier_membre(&mut a, serveur, utilisateur).await?;
    }
    a.publier_vues(&vues).await?;
    publier_acces(&mut a, serveur, &avant).await?;
    a.valider().await?;
    // Un administrateur redevenu membre peut être en vocal dans un salon privé.
    vocal::reconcilier(etat).await;
    Ok(VIDE)
}

/// Exclure quelqu'un, ou partir soi-même.
pub async fn retirer_membre(
    State(etat): App,
    moi: Moi,
    Path((serveur, id)): Path<(i64, i64)>,
) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    let mon_role = exiger(&mut a, serveur, moi, Role::Membre).await?;
    if id == moi.id {
        if mon_role == Role::Proprietaire {
            return refus(
                CodeErreur::Interdit,
                "Nomme un autre propriétaire avant de partir, ou supprime le serveur.",
            );
        }
    } else {
        exiger(&mut a, serveur, moi, Role::Administrateur).await?;
        match role(&mut a, serveur, id).await? {
            None => return introuvable(),
            Some(son_role) if son_role >= mon_role => {
                return refus(CodeErreur::Interdit, "Son rôle est égal ou supérieur au tien.");
            }
            Some(_) => {}
        }
        fermer_invitations(&mut a, serveur).await?;
    }
    let avant = a.vues().await?;
    oter_membre(&mut a, serveur, id).await?;
    a.publier_vues(&avant).await?;
    a.valider().await?;
    vocal::reconcilier(&etat).await;
    Ok(VIDE)
}

/// N'importe quel code que l'exclu connaît le ferait revenir aussitôt, au besoin avec un compte neuf.
async fn fermer_invitations(a: &mut Action, serveur: i64) -> Resultat<()> {
    sqlx::query("DELETE FROM invitations WHERE serveur = ?")
        .bind(serveur)
        .execute(&mut **a)
        .await?;
    Ok(())
}

/// Exclut aussi, si la personne est encore là.
pub async fn bannir(
    State(etat): App,
    moi: Moi,
    Path((serveur, id)): Path<(i64, i64)>,
) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    let mon_role = exiger(&mut a, serveur, moi, Role::Administrateur).await?;
    let son_role = role(&mut a, serveur, id).await?;
    if son_role.is_some_and(|r| r >= mon_role) {
        return refus(CodeErreur::Interdit, "Son rôle est égal ou supérieur au tien.");
    }
    if vu_par(&mut a, moi.id, id).await?.is_none() {
        return introuvable();
    }
    let avant = a.vues().await?;
    sqlx::query("INSERT OR IGNORE INTO bannis (serveur, utilisateur) VALUES (?, ?)")
        .bind(serveur)
        .bind(id)
        .execute(&mut *a)
        .await?;
    fermer_invitations(&mut a, serveur).await?;
    if son_role.is_some() {
        oter_membre(&mut a, serveur, id).await?;
    }
    a.publier_vues(&avant).await?;
    a.valider().await?;
    vocal::reconcilier(&etat).await;
    Ok(VIDE)
}

/// Ne la fait pas revenir : il lui faudra une invitation.
pub async fn debannir(
    State(etat): App,
    moi: Moi,
    Path((serveur, id)): Path<(i64, i64)>,
) -> Resultat<StatusCode> {
    let mut a = etat.base.ecrire().await?;
    exiger(&mut a, serveur, moi, Role::Administrateur).await?;
    let avant = a.vues().await?;
    sqlx::query("DELETE FROM bannis WHERE serveur = ? AND utilisateur = ?")
        .bind(serveur)
        .bind(id)
        .execute(&mut *a)
        .await?;
    a.publier_vues(&avant).await?;
    a.valider().await?;
    Ok(VIDE)
}

pub async fn bannis(
    State(etat): App,
    moi: Moi,
    Path(serveur): Path<i64>,
) -> Resultat<Json<Vec<Utilisateur>>> {
    let mut cx = etat.base.lire().await?;
    exiger(&mut cx, serveur, moi, Role::Administrateur).await?;
    let sql = "SELECT json FROM vus JOIN bannis b ON b.utilisateur = vus.id
         WHERE b.serveur = ? AND vus.moi = ? ORDER BY vus.id";
    Ok(Json(liste(&mut cx, sql, &[serveur, moi.id]).await?))
}

/// Rien ne reste de son passage : un retour ne lui rend ni ses salons privés, ni ses réglages.
async fn oter_membre(a: &mut Action, serveur: i64, id: i64) -> Resultat<()> {
    let reserves: Vec<i64> = sqlx::query_scalar(
        "DELETE FROM salons_reserves WHERE utilisateur = ?
         AND salon IN (SELECT id FROM salons WHERE serveur = ?) RETURNING salon",
    )
    .bind(id)
    .bind(serveur)
    .fetch_all(&mut **a)
    .await?;
    sqlx::query(
        "DELETE FROM reglages WHERE utilisateur = ?1
         AND (serveur = ?2 OR salon IN (SELECT id FROM salons WHERE serveur = ?2))",
    )
    .bind(id)
    .bind(serveur)
    .execute(&mut **a)
    .await?;
    sqlx::query("DELETE FROM membres WHERE serveur = ? AND utilisateur = ?")
        .bind(serveur)
        .bind(id)
        .execute(&mut **a)
        .await?;
    let (serveur_, utilisateur) = (IdServeur(serveur), IdUtilisateur(id));
    a.publier(Cible::Personne(id), &ContenuEvenement::ServeurRetire { serveur: serveur_ }).await?;
    a.publier(
        Cible::Serveur(serveur),
        &ContenuEvenement::MembreRetire { serveur: serveur_, utilisateur },
    )
    .await?;
    for salon in reserves {
        publier_salon(a, salon).await?;
    }
    Ok(())
}

// Invitations

/// Douze caractères parmi 32 : 60 bits, avec les essais ratés limités.
pub async fn inserer_invitation(
    cx: &mut SqliteConnection,
    serveur: i64,
    par: i64,
    demande: &CreationInvitation,
) -> Resultat<Invitation> {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let mut code = String::new();
    for (i, octet) in alea::<12>()?.into_iter().enumerate() {
        if i > 0 && i % 4 == 0 {
            code.push('-');
        }
        code.push(char::from(ALPHABET[usize::from(octet % 32)]));
    }
    if demande.utilisations == Some(0) || demande.duree_s == Some(0) {
        return refus(CodeErreur::Invalide, "Une invitation doit servir au moins une fois.");
    }
    let duree = demande.duree_s.map(|s| i64::try_from(s).unwrap_or(i64::MAX).saturating_mul(1000));
    let invitation = Invitation {
        code,
        serveur: IdServeur(serveur),
        par: IdUtilisateur(par),
        utilisations_restantes: demande.utilisations,
        expire_le: duree.map(|d| maintenant().saturating_add(d)),
    };
    sqlx::query(
        "INSERT INTO invitations (code, serveur, par, restantes, expire_le) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(&invitation.code)
    .bind(serveur)
    .bind(par)
    .bind(invitation.utilisations_restantes)
    .bind(invitation.expire_le)
    .execute(cx)
    .await?;
    Ok(invitation)
}

pub async fn creer_invitation(
    State(etat): App,
    moi: Moi,
    Path(serveur): Path<i64>,
    Json(demande): Json<CreationInvitation>,
) -> Resultat<Json<Invitation>> {
    let mut a = etat.base.ecrire().await?;
    exiger(&mut a, serveur, moi, Role::Membre).await?;
    let combien: i64 =
        sqlx::query_scalar("SELECT count(*) FROM invitations_json WHERE serveur = ?")
            .bind(serveur)
            .fetch_one(&mut *a)
            .await?;
    if combien >= INVITATIONS_MAX {
        return refus(CodeErreur::Invalide, "Trop d'invitations actives. Révoques-en une.");
    }
    let invitation = inserer_invitation(&mut a, serveur, moi.id, &demande).await?;
    a.valider().await?;
    Ok(Json(invitation))
}

pub async fn invitations(
    State(etat): App,
    moi: Moi,
    Path(serveur): Path<i64>,
) -> Resultat<Json<Vec<Invitation>>> {
    let mut cx = etat.base.lire().await?;
    let mon_role = exiger(&mut cx, serveur, moi, Role::Membre).await?;
    let mut codes: Vec<Invitation> =
        liste(&mut cx, "SELECT json FROM invitations_json WHERE serveur = ?", &[serveur]).await?;
    codes.retain(|i| mon_role >= Role::Administrateur || i.par.0 == moi.id);
    Ok(Json(codes))
}

/// Le code tel qu'il est rangé, même tapé en minuscules ou sans tiret.
fn normaliser(code: &str) -> String {
    let lettres: Vec<char> = code.chars().filter(char::is_ascii_alphanumeric).take(13).collect();
    let groupes: Vec<String> = lettres.chunks(4).map(|g| g.iter().collect()).collect();
    groupes.join("-").to_ascii_uppercase()
}

async fn lire_invitation(cx: &mut SqliteConnection, code: &str) -> Resultat<Option<Invitation>> {
    let json: Option<sqlx::types::Json<Invitation>> =
        sqlx::query_scalar("SELECT json FROM invitations_json WHERE code = ?")
            .bind(code)
            .fetch_optional(cx)
            .await?;
    Ok(json.map(|j| j.0))
}

fn invitation_refusee<T>() -> Resultat<T> {
    refus(CodeErreur::InvitationInvalide, "Ce code n'existe pas, ou il a expiré.")
}

/// Rend le code normalisé. Seuls les codes faux comptent dans la limite.
pub async fn code_valide(
    etat: &Etat,
    limites: &Limites,
    qui: &str,
    code: &str,
) -> Resultat<String> {
    let cle = format!("invitation {qui}");
    limites.compter(cle.clone(), 30, Duration::from_secs(300))?;
    let code = normaliser(code);
    if lire_invitation(&mut *etat.base.lire().await?, &code).await?.is_none() {
        return invitation_refusee();
    }
    limites.rendre(&cle);
    Ok(code)
}

/// Rend le serveur rejoint.
pub async fn utiliser_code(a: &mut Action, code: &str, id: i64) -> Resultat<Serveur> {
    let Some(invitation) = lire_invitation(a, code).await? else { return invitation_refusee() };
    let serveur = invitation.serveur.0;
    if existe(a, "SELECT 1 FROM bannis WHERE serveur = ? AND utilisateur = ?", &[serveur, id])
        .await?
    {
        return refus(CodeErreur::Interdit, "Tu as été banni de ce serveur.");
    }
    if role(a, serveur, id).await?.is_none() {
        sqlx::query("UPDATE invitations SET restantes = restantes - 1 WHERE code = ?")
            .bind(code)
            .execute(&mut **a)
            .await?;
        ajouter_membre(a, serveur, id, Role::Membre).await?;
    }
    lire_serveur(a, serveur).await
}

pub async fn rejoindre(
    State(etat): App,
    moi: Moi,
    Path(code): Path<String>,
) -> Resultat<Json<Serveur>> {
    let code = code_valide(&etat, &etat.limites_membres, &moi.id.to_string(), &code).await?;
    let mut a = etat.base.ecrire().await?;
    let serveur = utiliser_code(&mut a, &code, moi.id).await?;
    a.valider().await?;
    Ok(Json(serveur))
}

pub async fn apercu(
    State(etat): App,
    Ip(ip): Ip,
    Path(code): Path<String>,
) -> Resultat<Json<ApercuInvitation>> {
    let code = code_valide(&etat, &etat.limites, &ip, &code).await?;
    let apercu: Option<sqlx::types::Json<ApercuInvitation>> = sqlx::query_scalar(
        "SELECT json_object('par', u.pseudo, 'bonhomme', json(u.bonhomme), 'serveur', s.nom,
            'image', json(s.image),
            'membres', (SELECT count(*) FROM membres WHERE serveur = s.id),
            'en_vocal', (SELECT count(*) FROM vocaux v JOIN salons x ON x.id = v.salon
                WHERE x.serveur = s.id AND NOT x.prive))
         FROM invitations i JOIN serveurs s ON s.id = i.serveur JOIN utilisateurs u ON u.id = i.par
         WHERE i.code = ?",
    )
    .bind(code)
    .fetch_optional(&mut *etat.base.lire().await?)
    .await?;
    match apercu {
        Some(apercu) => Ok(Json(apercu.0)),
        None => invitation_refusee(),
    }
}

pub async fn supprimer_invitation(
    State(etat): App,
    moi: Moi,
    Path(code): Path<String>,
) -> Resultat<StatusCode> {
    let code = normaliser(&code);
    let mut a = etat.base.ecrire().await?;
    let Some(invitation) = lire_invitation(&mut a, &code).await? else { return introuvable() };
    let minimum = if invitation.par.0 == moi.id { Role::Membre } else { Role::Administrateur };
    exiger(&mut a, invitation.serveur.0, moi, minimum).await?;
    sqlx::query("DELETE FROM invitations WHERE code = ?").bind(code).execute(&mut *a).await?;
    a.valider().await?;
    Ok(VIDE)
}
