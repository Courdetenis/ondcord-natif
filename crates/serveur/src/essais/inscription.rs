//! Inscription avec confirmation par courriel, devant un faux serveur SMTP.

use super::*;
use crate::reglages::Smtp;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
    sync::mpsc,
};

const MDP: &str = "phrase-de-test-assez-longue";

/// Un courriel reçu : à qui, et tout son contenu.
struct Recu {
    a: String,
    contenu: String,
}

impl Recu {
    fn code(&self) -> String {
        let ligne = self.contenu.lines().find(|l| l.len() == 6 && l.parse::<u32>().is_ok());
        ligne.unwrap_or_else(|| panic!("aucun code : {}", self.contenu)).into()
    }
}

/// Accepte tout, sauf les adresses qui commencent par « refus ».
async fn faux_smtp() -> (u16, mpsc::UnboundedReceiver<Recu>) {
    let ecoute = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = ecoute.local_addr().unwrap().port();
    let (envoie, recoit) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((prise, _)) = ecoute.accept().await {
            let envoie = envoie.clone();
            tokio::spawn(async move {
                let (lit, mut ecrit) = prise.into_split();
                let mut lignes = BufReader::new(lit).lines();
                ecrit.write_all(b"220 faux\r\n").await.unwrap();
                let mut a = String::new();
                while let Ok(Some(ligne)) = lignes.next_line().await {
                    let reponse = if ligne.starts_with("EHLO") {
                        "250-faux\r\n250 AUTH PLAIN\r\n"
                    } else if ligne.starts_with("AUTH") {
                        "235 bon\r\n"
                    } else if let Some(adresse) = ligne.strip_prefix("RCPT TO:<") {
                        a = adresse.split('>').next().unwrap().into();
                        if a.starts_with("refus") {
                            "550 inconnu : refus@exemple.fr\r\n"
                        } else {
                            "250 bon\r\n"
                        }
                    } else if ligne == "DATA" {
                        ecrit.write_all(b"354 vas-y\r\n").await.unwrap();
                        let mut contenu = String::new();
                        while let Ok(Some(ligne)) = lignes.next_line().await {
                            if ligne == "." {
                                break;
                            }
                            contenu += &ligne;
                            contenu.push('\n');
                        }
                        envoie.send(Recu { a: a.clone(), contenu }).unwrap();
                        "250 bon\r\n"
                    } else {
                        "250 bon\r\n"
                    };
                    ecrit.write_all(reponse.as_bytes()).await.unwrap();
                }
            });
        }
    });
    (port, recoit)
}

async fn essai() -> (Essai, mpsc::UnboundedReceiver<Recu>) {
    let (port, recus) = faux_smtp().await;
    let e = Essai::avec(|nom| match nom {
        "SMTP_HOTE" => Some("127.0.0.1".into()),
        "SMTP_PORT" => Some(port.to_string()),
        "SMTP_UTILISATEUR" => Some("ondcord@exemple.fr".into()),
        "SMTP_MOT_DE_PASSE" => Some("faux-mot-de-passe".into()),
        _ => variable(nom),
    })
    .await;
    (e, recus)
}

fn demande(pseudo: &str, email: Value, invitation: Value) -> Value {
    json!({"pseudo": pseudo, "mot_de_passe": MDP, "email": email, "invitation": invitation})
}

impl Essai {
    async fn public(&self, chemin: &str, corps: Value) -> Reponse {
        self.jeton("POST", chemin, "", corps).await
    }

    async fn demander(&self, pseudo: &str, email: &str) -> ConfirmationAttendue {
        let reponse = self.public("/inscription", demande(pseudo, email.into(), Value::Null)).await;
        match lu(reponse) {
            ReponseInscription::Confirmation(attendue) => attendue,
            autre => panic!("{autre:?}"),
        }
    }

    async fn confirmer(&self, attendue: &ConfirmationAttendue, code: &str) -> Reponse {
        let corps = json!({"jeton": attendue.jeton, "code": code});
        self.public("/inscription/confirmation", corps).await
    }

    async fn compter(&self, table: &'static str) -> i64 {
        let sql = match table {
            "utilisateurs" => "SELECT count(*) FROM utilisateurs",
            _ => "SELECT count(*) FROM inscriptions",
        };
        sqlx::query_scalar(sql).fetch_one(&mut *self.etat.base.lire().await.unwrap()).await.unwrap()
    }
}

#[tokio::test]
async fn inscription_ouverte() {
    let (e, mut recus) = essai().await;
    let options: OptionsInscription =
        lu(e.jeton("GET", "/inscription/options", "", Value::Null).await);
    assert!(options.courriel);
    // Le code d'invitation n'est plus exigé pour savoir si un pseudo est libre.
    let libre: DisponibilitePseudo = lu(e.jeton("GET", "/pseudos/nono", "", Value::Null).await);
    assert!(libre.libre);
    for (corps, code) in [
        (demande("nono", Value::Null, Value::Null), CodeErreur::Invalide),
        (demande("nono", "pas une adresse".into(), Value::Null), CodeErreur::Invalide),
        (demande("nono", "a@b.fr\r\nBcc: c@d.fr".into(), Value::Null), CodeErreur::Invalide),
        (demande("no no", "nono@exemple.fr".into(), Value::Null), CodeErreur::Invalide),
        (
            demande("nono", "nono@exemple.fr".into(), "ABCD-EFGH-JKLM".into()),
            CodeErreur::InvitationInvalide,
        ),
    ] {
        refuse(e.public("/inscription", corps).await, code);
    }
    assert!(recus.try_recv().is_err());

    let attendue = e.demander("Nono", "Nono@Exemple.fr").await;
    let recu = recus.recv().await.unwrap();
    assert_eq!(recu.a, "Nono@Exemple.fr");
    // Rien n'existe encore, et rien n'est rangé en clair.
    assert_eq!(e.compter("utilisateurs").await, 0);
    let (hache, clairs): (String, i64) = sqlx::query_as(
        "SELECT mot_de_passe, instr(hex(jeton) || hex(code), upper(?1)) + (code = ?2)
         FROM inscriptions",
    )
    .bind(&attendue.jeton.0)
    .bind(Sha256::digest(recu.code()).to_vec())
    .fetch_one(&mut *e.etat.base.lire().await.unwrap())
    .await
    .unwrap();
    assert!(hache.starts_with("$argon2id$") && clairs == 0);

    let faux = if recu.code() == "000000" { "000001" } else { "000000" };
    refuse(e.confirmer(&attendue, faux).await, CodeErreur::ConfirmationRefusee);
    let espace = format!(" {} {}", &recu.code()[..3], &recu.code()[3..]);
    let session: Session = lu(e.confirmer(&attendue, &espace).await);
    assert_eq!(session.utilisateur.pseudo, "Nono");
    refuse(e.confirmer(&attendue, &recu.code()).await, CodeErreur::ConfirmationRefusee);
    let connexion = json!({"pseudo": "nono", "mot_de_passe": MDP});
    reussi(e.public("/connexion", connexion).await);
}

#[tokio::test]
async fn adresse_deja_prise_sans_le_reveler() {
    let (e, mut recus) = essai().await;
    let attendue = e.demander("nono", "nono@exemple.fr").await;
    // Deux demandes en même temps pour la même adresse : la première confirmée gagne.
    let autre = e.demander("kiwi", "NONO@exemple.fr").await;
    let (premier, second) = (recus.recv().await.unwrap(), recus.recv().await.unwrap());
    reussi(e.confirmer(&attendue, &premier.code()).await);
    refuse(e.confirmer(&autre, &second.code()).await, CodeErreur::EmailPris);

    let prise = demande("zoe", "Nono@exemple.FR".into(), Value::Null);
    let libre = demande("zoe", "zoe@exemple.fr".into(), Value::Null);
    let forme = |reponse: Reponse| {
        let cles = reponse.1["confirmation"].as_object().unwrap().keys().cloned();
        (reponse.0, cles.collect::<Vec<_>>())
    };
    let (prise, libre) =
        (e.public("/inscription", prise).await, e.public("/inscription", libre).await);
    let jeton = json!({"jeton": prise.1["confirmation"]["jeton"]});
    assert_eq!(forme(prise.clone()), forme(libre));
    let recu = recus.recv().await.unwrap();
    assert!(recu.contenu.contains("connecte-toi avec ton pseudo"), "{}", recu.contenu);
    assert!(!recu.contenu.contains("ton code"));
    recus.recv().await.unwrap();
    // Le renvoi et la confirmation ne disent rien non plus.
    assert_eq!(e.public("/inscription/renvoi", jeton.clone()).await.0, StatusCode::NO_CONTENT);
    assert!(recus.recv().await.unwrap().contenu.contains("connecte-toi avec ton pseudo"));
    let corps = json!({"jeton": jeton["jeton"], "code": "123456"});
    refuse(e.public("/inscription/confirmation", corps).await, CodeErreur::ConfirmationRefusee);
    assert_eq!(e.compter("utilisateurs").await, 1);
}

#[tokio::test]
async fn essais_renvois_et_expiration_bornes() {
    let (e, mut recus) = essai().await;
    let attendue = e.demander("nono", "nono@exemple.fr").await;
    let premier = recus.recv().await.unwrap().code();
    let faux = if premier == "000000" { "000001" } else { "000000" };
    for _ in 0..5 {
        refuse(e.confirmer(&attendue, faux).await, CodeErreur::ConfirmationRefusee);
    }
    // Au-delà, même le bon code ne passe plus. Un autre remet les compteurs à zéro.
    refuse(e.confirmer(&attendue, &premier).await, CodeErreur::ConfirmationRefusee);
    let renvoi = json!({"jeton": attendue.jeton});
    reussi(e.public("/inscription/renvoi", renvoi.clone()).await);
    let second = recus.recv().await.unwrap().code();
    if premier != second {
        refuse(e.confirmer(&attendue, &premier).await, CodeErreur::ConfirmationRefusee);
    }
    // Cinq courriels par heure pour une adresse, quel que soit le pseudo.
    for _ in 0..3 {
        reussi(e.public("/inscription/renvoi", renvoi.clone()).await);
    }
    refuse(e.public("/inscription/renvoi", renvoi.clone()).await, CodeErreur::TropRapide);
    let encore = demande("kiwi", "NONO@exemple.fr".into(), Value::Null);
    refuse(e.public("/inscription", encore).await, CodeErreur::TropRapide);

    let mut a = e.etat.base.ecrire().await.unwrap();
    sqlx::query("UPDATE inscriptions SET expire_le = 1").execute(&mut *a).await.unwrap();
    a.valider().await.unwrap();
    let mut dernier = second;
    while let Ok(recu) = recus.try_recv() {
        dernier = recu.code();
    }
    refuse(e.confirmer(&attendue, &dernier).await, CodeErreur::ConfirmationRefusee);
    refuse(e.public("/inscription/renvoi", renvoi).await, CodeErreur::ConfirmationRefusee);
    crate::nettoyer(&e.etat).await.unwrap();
    assert_eq!(e.compter("inscriptions").await, 0);
}

#[tokio::test]
async fn invitation_facultative_et_courriel_refuse() {
    let (e, mut recus) = essai().await;
    let alice = e.personne("alice").await;
    let (serveur, _, _) = e.serveur(&alice).await;
    let chemin = format!("/serveurs/{serveur}/invitations");
    let une_fois = json!({"utilisations": 1, "duree_s": null});
    let invitation: Invitation = lu(e.faire(&alice, "POST", &chemin, une_fois).await);
    let mut sessions = Vec::new();
    let mut attentes = Vec::new();
    for pseudo in ["nono", "kiwi"] {
        let corps =
            demande(pseudo, format!("{pseudo}@exemple.fr").into(), invitation.code.clone().into());
        let ReponseInscription::Confirmation(attendue) = lu(e.public("/inscription", corps).await)
        else {
            panic!()
        };
        attentes.push((attendue, recus.recv().await.unwrap().code()));
    }
    for (attendue, code) in &attentes {
        let session: Session = lu(e.confirmer(attendue, code).await);
        sessions.push(Personne { id: session.utilisateur.id.0, jeton: session.jeton.0 });
    }
    // Le premier a pris la place ; le second a son compte, sans le serveur.
    assert_eq!(e.etat_de(&sessions[0]).await.serveurs.len(), 1);
    assert_eq!(e.etat_de(&sessions[1]).await.serveurs.len(), 0);

    let refusee = demande("zoe", "refus@exemple.fr".into(), Value::Null);
    let (statut, corps) = e.public("/inscription", refusee).await;
    assert_eq!(statut, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(corps["message"].as_str().unwrap().contains("Vérifie ton adresse"));
    // Ce que dit le journal ne cite pas l'adresse, même si le serveur de courriel la répète.
    let courriel = e.etat.courriel.as_ref().unwrap();
    let erreur = courriel.envoyer("refus@exemple.fr".parse().unwrap(), "x", "x").await;
    assert_eq!(
        erreur.unwrap_err().to_string(),
        "courriel non envoyé : refus du serveur de courriel (550)"
    );
}

#[tokio::test]
async fn sans_courriel_l_invitation_reste_obligatoire() {
    let e = Essai::nouveau().await;
    let options: OptionsInscription =
        lu(e.jeton("GET", "/inscription/options", "", Value::Null).await);
    assert!(!options.courriel);
    let corps = demande("nono", "nono@exemple.fr".into(), Value::Null);
    refuse(e.public("/inscription", corps).await, CodeErreur::InvitationInvalide);
    refuse(e.jeton("GET", "/pseudos/nono", "", Value::Null).await, CodeErreur::InvitationInvalide);
    let jeton = json!({"jeton": "x", "code": "123456"});
    for chemin in ["/inscription/confirmation", "/inscription/renvoi"] {
        refuse(e.public(chemin, jeton.clone()).await, CodeErreur::PasDisponible);
    }
    // Avec une invitation, l'adresse reste unique sans majuscule.
    let alice = e.personne("alice").await;
    let (serveur, _, _) = e.serveur(&alice).await;
    let chemin = format!("/serveurs/{serveur}/invitations");
    let sans_fin = json!({"utilisations": null, "duree_s": null});
    let invitation: Invitation = lu(e.faire(&alice, "POST", &chemin, sans_fin).await);
    let corps = |pseudo, email: &str| demande(pseudo, email.into(), invitation.code.clone().into());
    reussi(e.public("/inscription", corps("nono", "nono@exemple.fr")).await);
    refuse(e.public("/inscription", corps("kiwi", "Nono@Exemple.fr")).await, CodeErreur::EmailPris);
}

/// Un compte Gmail se règle avec son adresse et son mot de passe d'application, rien d'autre.
#[test]
fn reglages_du_courriel() {
    let lire = |valeurs: &'static [(&str, &str)]| {
        Reglages::lire(move |nom| {
            let trouve = valeurs.iter().find(|v| v.0 == nom).map(|v| v.1.to_owned());
            trouve.or_else(|| variable(nom))
        })
        .map(|r| r.smtp)
    };
    let gmail: Smtp = lire(&[
        ("SMTP_HOTE", "smtp.gmail.com"),
        ("SMTP_UTILISATEUR", "ondcord@gmail.com"),
        ("SMTP_MOT_DE_PASSE", "abcdefghijklmnop"),
    ])
    .unwrap()
    .unwrap();
    assert_eq!((gmail.port, gmail.locale()), (465, false));
    assert_eq!(gmail.expediteur.to_string(), "OndCord <ondcord@gmail.com>");
    assert!(crate::courriel::Courriel::new(&gmail).is_ok());
    assert!(lire(&[]).unwrap().is_none());
    // Rien à la main hors de la machine sans mot de passe, donc sans chiffrement.
    assert!(lire(&[("SMTP_HOTE", "x.fr"), ("SMTP_EXPEDITEUR", "a@x.fr")]).is_err());
    assert!(lire(&[("SMTP_HOTE", "127.0.0.1"), ("SMTP_EXPEDITEUR", "a@x.fr")]).is_ok());
    let erreur = lire(&[("SMTP_HOTE", "localhost"), ("SMTP_EXPEDITEUR", "secret arobase x")]);
    assert!(!format!("{:#}", erreur.err().unwrap()).contains("secret"));
}
