//! Création d'un compte. Avec un courriel réglé, le compte n'existe qu'une fois le code reçu
//! recopié ; sans, un code d'invitation reste obligatoire.

use crate::{
    App, Etat,
    base::maintenant,
    comptes::{creer, empreinte, exiger_identifiants, exiger_place, exiger_pseudo, ouvrir_session},
    courriel::Courriel,
    echec::{Echec, Resultat, echec, refus},
    limites::{Ip, alea, hexa},
    serveurs,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use lettre::Address;
use protocole::{
    CodeErreur, ConfirmationAttendue, ConfirmationCourriel, DisponibilitePseudo, Inscription,
    OptionsInscription, RenvoiCourriel, ReponseInscription, Secret, Session, limites::cle_pseudo,
};
use sqlx::SqliteConnection;
use std::{collections::HashMap, time::Duration};
use subtle::ConstantTimeEq;

const HEURE: Duration = Duration::from_secs(3600);
const CINQ_MINUTES: Duration = Duration::from_secs(300);
const VALIDITE_MS: i64 = 3600 * 1000;
/// Avant de devoir demander un autre code.
const ESSAIS_MAX: i64 = 5;
const COURRIELS_PAR_ADRESSE: u32 = 5;
/// Pour tout le serveur : Gmail ferme un compte au-delà de 500.
const COURRIELS_PAR_JOUR: u32 = 100;

pub async fn options(State(etat): App) -> Json<OptionsInscription> {
    Json(OptionsInscription { courriel: etat.courriel.is_some() })
}

/// Une personne, une adresse : sans majuscule.
pub fn cle_email(email: &str) -> String {
    email.to_ascii_lowercase()
}

fn lire_adresse(email: Option<&str>) -> Resultat<Option<Address>> {
    let Some(email) = email.map(str::trim).filter(|e| !e.is_empty()) else { return Ok(None) };
    match email.parse::<Address>() {
        Ok(adresse) if email.len() <= 254 && email.is_ascii() => Ok(Some(adresse)),
        _ => refus(CodeErreur::Invalide, "Cette adresse e-mail n'est pas valable."),
    }
}

pub async fn inscrire(
    State(etat): App,
    Ip(ip): Ip,
    Json(demande): Json<Inscription>,
) -> Resultat<Json<ReponseInscription>> {
    etat.limites.compter(format!("inscription {ip}"), 20, CINQ_MINUTES)?;
    let invitation = demande.invitation.filter(|code| !code.trim().is_empty());
    let invitation = match (&etat.courriel, invitation) {
        (Some(_), None) => None,
        (_, code) => {
            let code = code.unwrap_or_default();
            Some(serveurs::code_valide(&etat, &etat.limites, &ip, &code).await?)
        }
    };
    exiger_identifiants(&demande.pseudo, &demande.mot_de_passe)?;
    let adresse = lire_adresse(demande.email.as_deref())?;
    let (Some(courriel), adresse) = (&etat.courriel, adresse.clone()) else {
        let hache = etat.hacheur.hacher(demande.mot_de_passe).await?;
        let mut a = etat.base.ecrire().await?;
        let email = adresse.as_ref().map(AsRef::as_ref);
        let id = creer(&mut a, &demande.pseudo, &hache, email).await?;
        serveurs::utiliser_code(&mut a, &invitation.unwrap_or_default(), id).await?;
        let session = ouvrir_session(&mut a, id).await?;
        a.valider().await?;
        return Ok(Json(ReponseInscription::Session(session)));
    };
    let Some(adresse) = adresse else {
        return refus(CodeErreur::Invalide, "Écris ton adresse e-mail pour recevoir ton code.");
    };
    {
        let mut cx = etat.base.lire().await?;
        exiger_place(&mut cx).await?;
        if !pseudo_libre(&mut cx, &demande.pseudo).await? {
            return refus(CodeErreur::PseudoPris, "Ce pseudo est déjà pris. Choisis-en un autre.");
        }
    }
    compter_courriel(&etat, &adresse)?;
    let hache = etat.hacheur.hacher(demande.mot_de_passe).await?;
    let (jeton, code) = (hexa(&alea::<32>()?), nouveau_code()?);
    let expire_le = maintenant() + VALIDITE_MS;
    let mut a = etat.base.ecrire().await?;
    sqlx::query(
        "INSERT INTO inscriptions (jeton, code, pseudo, mot_de_passe, email, invitation, expire_le)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(empreinte(&jeton))
    .bind(melanger(&jeton, &code))
    .bind(&demande.pseudo)
    .bind(hache)
    .bind(adresse.to_string())
    .bind(invitation)
    .bind(expire_le)
    .execute(&mut *a)
    .await?;
    a.valider().await?;
    envoyer_code(&etat, courriel, adresse, &code).await?;
    let attendue = ConfirmationAttendue { jeton: Secret(jeton), expire_le };
    Ok(Json(ReponseInscription::Confirmation(attendue)))
}

fn nouveau_code() -> anyhow::Result<String> {
    Ok(format!("{:06}", u32::from_le_bytes(alea()?) % 1_000_000))
}

fn melanger(jeton: &str, code: &str) -> Vec<u8> {
    empreinte(&format!("{jeton} {code}"))
}

fn compter_courriel(etat: &Etat, adresse: &Address) -> Resultat<()> {
    let cle = hexa(&empreinte(&cle_email(adresse.as_ref())));
    etat.limites.compter(format!("courriel {cle}"), COURRIELS_PAR_ADRESSE, HEURE)?;
    etat.limites.compter("courriels".into(), COURRIELS_PAR_JOUR, 24 * HEURE)
}

/// Une adresse déjà prise reçoit un autre courriel : la réponse, elle, ne révèle rien.
async fn envoyer_code(
    etat: &Etat,
    courriel: &Courriel,
    adresse: Address,
    code: &str,
) -> Resultat<()> {
    let pris: Option<i64> = sqlx::query_scalar("SELECT id FROM utilisateurs WHERE email_cle = ?")
        .bind(cle_email(adresse.as_ref()))
        .fetch_optional(&mut *etat.base.lire().await?)
        .await?;
    let envoi = if pris.is_some() {
        courriel.envoyer(
            adresse,
            "OndCord : tu as déjà un compte",
            "Quelqu'un a voulu créer un compte OndCord avec cette adresse, mais elle en a déjà un.\n\n\
             Si c'était toi, connecte-toi avec ton pseudo et ton mot de passe. Mot de passe perdu : \
             demande un nouveau à la personne qui gère le serveur.\n\n\
             Sinon, ignore ce message : rien n'a changé.\n",
        )
        .await
    } else {
        let texte = format!(
            "Voici ton code pour finir ton inscription à OndCord :\n\n{code}\n\n\
             Il sert une seule fois, pendant une heure.\n\n\
             Si tu n'as rien demandé, ignore ce message : aucun compte ne sera créé.\n"
        );
        courriel.envoyer(adresse, &format!("OndCord : ton code est {code}"), &texte).await
    };
    envoi.map_err(|erreur| {
        tracing::error!("{erreur:#}");
        echec(
            CodeErreur::Interne,
            "Le courriel n'est pas parti. Vérifie ton adresse, puis réessaie.",
        )
    })
}

fn courriel(etat: &Etat) -> Resultat<&Courriel> {
    etat.courriel.as_ref().ok_or_else(|| {
        echec(
            CodeErreur::PasDisponible,
            "Ce serveur n'envoie pas de courriel. Utilise une invitation.",
        )
    })
}

fn refuse() -> Echec {
    echec(
        CodeErreur::ConfirmationRefusee,
        "Ce code est faux ou périmé. Vérifie-le, ou demande un autre code.",
    )
}

pub async fn confirmer(
    State(etat): App,
    Ip(ip): Ip,
    Json(demande): Json<ConfirmationCourriel>,
) -> Resultat<Json<Session>> {
    courriel(&etat)?;
    etat.limites.compter(format!("confirmation {ip}"), 30, CINQ_MINUTES)?;
    let jeton = empreinte(&demande.jeton.0);
    let code: String = demande.code.chars().filter(|c| !c.is_whitespace()).take(7).collect();
    let mut a = etat.base.ecrire().await?;
    type Attente = (Vec<u8>, String, String, String, Option<String>);
    let attente: Option<Attente> = sqlx::query_as(
        "UPDATE inscriptions SET essais = essais + 1
         WHERE jeton = ? AND expire_le > ? AND essais < ?
         RETURNING code, pseudo, mot_de_passe, email, invitation",
    )
    .bind(&jeton)
    .bind(maintenant())
    .bind(ESSAIS_MAX)
    .fetch_optional(&mut *a)
    .await?;
    let Some((attendu, pseudo, hache, email, invitation)) = attente else { return Err(refuse()) };
    if !bool::from(melanger(&demande.jeton.0, &code).ct_eq(&attendu)) {
        a.valider().await?;
        return Err(refuse());
    }
    let id = creer(&mut a, &pseudo, &hache, Some(&email)).await?;
    if let Some(invitation) = invitation {
        match serveurs::utiliser_code(&mut a, &invitation, id).await {
            // Périmée entre-temps : le compte existe quand même, un autre code suffira.
            Err(e) if e.0.code != CodeErreur::InvitationInvalide => return Err(e),
            _ => {}
        }
    }
    sqlx::query("DELETE FROM inscriptions WHERE jeton = ?").bind(&jeton).execute(&mut *a).await?;
    let session = ouvrir_session(&mut a, id).await?;
    a.valider().await?;
    Ok(Json(session))
}

/// Un autre code, puisque le premier n'est gardé que sous forme d'empreinte.
pub async fn renvoyer(
    State(etat): App,
    Ip(ip): Ip,
    Json(demande): Json<RenvoiCourriel>,
) -> Resultat<StatusCode> {
    let courriel = courriel(&etat)?;
    etat.limites.compter(format!("renvoi {ip}"), 20, CINQ_MINUTES)?;
    let jeton = empreinte(&demande.jeton.0);
    let email: Option<String> =
        sqlx::query_scalar("SELECT email FROM inscriptions WHERE jeton = ? AND expire_le > ?")
            .bind(&jeton)
            .bind(maintenant())
            .fetch_optional(&mut *etat.base.lire().await?)
            .await?;
    let Some(adresse) = lire_adresse(email.as_deref())? else {
        return refus(
            CodeErreur::ConfirmationRefusee,
            "Cette inscription a expiré. Recommence avec ton pseudo et ton adresse.",
        );
    };
    compter_courriel(&etat, &adresse)?;
    let code = nouveau_code()?;
    let mut a = etat.base.ecrire().await?;
    sqlx::query("UPDATE inscriptions SET code = ?, essais = 0 WHERE jeton = ?")
        .bind(melanger(&demande.jeton.0, &code))
        .bind(&jeton)
        .execute(&mut *a)
        .await?;
    a.valider().await?;
    envoyer_code(&etat, courriel, adresse, &code).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn pseudo_libre(cx: &mut SqliteConnection, pseudo: &str) -> Resultat<bool> {
    let pris: Option<i64> = sqlx::query_scalar("SELECT id FROM utilisateurs WHERE cle = ?")
        .bind(cle_pseudo(pseudo))
        .fetch_optional(cx)
        .await?;
    Ok(pris.is_none())
}

/// Sans courriel, le code d'invitation est exigé : il garde fermée la liste des comptes. Avec, tout
/// le monde peut s'inscrire et donc apprendre qu'un pseudo est pris.
pub async fn disponibilite(
    State(etat): App,
    Ip(ip): Ip,
    Path(pseudo): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Resultat<Json<DisponibilitePseudo>> {
    if etat.courriel.is_some() {
        // Vérifié pendant la frappe.
        etat.limites.compter(format!("pseudo {ip}"), 200, CINQ_MINUTES)?;
    } else {
        let code = q.get("invitation").map_or("", String::as_str);
        serveurs::code_valide(&etat, &etat.limites, &ip, code).await?;
    }
    exiger_pseudo(&pseudo)?;
    let libre = pseudo_libre(&mut *etat.base.lire().await?, &pseudo).await?;
    Ok(Json(DisponibilitePseudo { libre }))
}
