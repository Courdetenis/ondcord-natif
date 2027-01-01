//! Une base en production, faite par les migrations d'un ancien serveur, puis ouverte par celui-ci.

use super::*;
use sqlx::{ConnectOptions, Connection, SqliteConnection, sqlite::SqliteConnectOptions};
use std::borrow::Cow;

const TABLES: [&str; 17] = [
    "utilisateurs",
    "sessions",
    "fichiers",
    "envois",
    "serveurs",
    "membres",
    "invitations",
    "salons",
    "conversations",
    "messages",
    "mentions",
    "pieces_jointes",
    "reactions",
    "lectures",
    "relations",
    "sons",
    "evenements",
];

async fn compter(cx: &mut SqliteConnection) -> Vec<i64> {
    let mut nombres = Vec::new();
    for table in TABLES {
        let sql = sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}"));
        nombres.push(sqlx::query_scalar(sql).fetch_one(&mut *cx).await.unwrap());
    }
    nombres
}

/// Une base vide, telle que la faisait le serveur qui s'arrêtait à cette migration.
async fn ancienne(version: i64) -> (PathBuf, SqliteConnection) {
    let alea = crate::limites::hexa(&crate::limites::alea::<8>().unwrap());
    let donnees = std::env::temp_dir().join(format!("ondcord-essai-{alea}"));
    fs::create_dir_all(donnees.join("fichiers")).unwrap();
    let chemin = donnees.join(crate::base::NOM_BASE);
    let ouvrir = SqliteConnectOptions::new().filename(&chemin).create_if_missing(true);
    let mut cx = ouvrir.connect().await.unwrap();
    let mut anciennes = sqlx::migrate!();
    anciennes.migrations =
        Cow::Owned(anciennes.iter().filter(|m| m.version <= version).cloned().collect());
    assert_eq!(anciennes.iter().count(), usize::try_from(version).unwrap());
    anciennes.run(&mut cx).await.unwrap();
    (donnees, cx)
}

async fn rouvrir(donnees: PathBuf) -> Essai {
    let mut reglages = Reglages::lire(variable).unwrap();
    reglages.donnees = donnees.clone();
    let etat = Etat::ouvrir(reglages).await.unwrap();
    Essai { routes: application(etat.clone()).unwrap(), etat, donnees }
}

const BONHOMME: &str = r#"{"corps":"corail","joues":"peche","regard":"grands","accessoire":null,"couleur_accessoire":null,"bouche_animee":true}"#;

#[tokio::test]
async fn base_en_production_sans_perte() {
    let (donnees, mut cx) = ancienne(6).await;

    let mdp = "phrase-de-test-assez-longue";
    let hache = hacher_maintenant(mdp.as_bytes()).unwrap();
    let jeton = "a".repeat(64);
    let etat_vocal = texte(&EtatVocal::default()).unwrap();
    // Bob n'a pas d'adresse ; Zoé et Kiwi ont la même, ce que rien n'empêchait.
    for (id, pseudo, email) in [
        (1, "alice", Some("Alice@Exemple.fr")),
        (2, "bob", None),
        (3, "zoé", Some("deux@exemple.fr")),
        (4, "kiwi", Some("DEUX@exemple.fr ")),
    ] {
        sqlx::query(
            "INSERT INTO utilisateurs (id, pseudo, cle, mot_de_passe, email, bonhomme, etat_vocal,
                cree_le) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(pseudo)
        .bind(limites::cle_pseudo(pseudo))
        .bind(&hache)
        .bind(email)
        .bind(BONHOMME)
        .bind(&etat_vocal)
        .bind(id * 1000)
        .execute(&mut cx)
        .await
        .unwrap();
    }
    sqlx::query("INSERT INTO sessions (utilisateur, empreinte, expire_le) VALUES (1, ?, ?)")
        .bind(comptes::empreinte(&jeton))
        .bind(maintenant() + 1_000_000)
        .execute(&mut cx)
        .await
        .unwrap();
    sqlx::raw_sql(
        r#"INSERT INTO serveurs (id, nom, image, ambiance) VALUES (1, 'Raclette', '"fromage"', 'cassis');
        INSERT INTO membres VALUES (1, 1, 'proprietaire', 0), (1, 2, 'membre', 3), (1, 3, 'membre', 9);
        INSERT INTO salons (id, serveur, nom, genre, position) VALUES
            (1, 1, 'général', '{"type":"texte"}', 0),
            (2, 1, 'Le salon', '{"type":"vocal","decor":"salon"}', 1),
            (3, NULL, '', '{"type":"texte"}', 0);
        INSERT INTO conversations VALUES (3, 1, 2);
        INSERT INTO invitations VALUES ('ABCD-EFGH-JKLM', 1, 1, NULL, NULL);
        INSERT INTO messages (id, salon, auteur, texte, cherchable, envoye_le, cle, epingle) VALUES
            (1, 1, 1, 'Bonjour <@2>', 'bonjour <@2>', 5000, 'a', 1), (2, 3, 2, 'privé', 'prive', 6000, 'b', 0);
        INSERT INTO mentions VALUES (1, 2);
        INSERT INTO fichiers VALUES ('f1', 'text/plain', 3, NULL, NULL), ('f2', 'audio/ogg', 3, NULL, NULL);
        INSERT INTO envois VALUES ('f1', 1, 'a.txt', 1);
        INSERT INTO pieces_jointes VALUES (1, 0, 'f1', 'a.txt');
        INSERT INTO sons (serveur, nom, icone, couleur, position, duree_ms, fichier, ajoute_par)
            VALUES (1, 'Fanfare', 'music-note', 'ciel', 0, 500, 'f2', 1);
        INSERT INTO reactions VALUES (1, '🧀', 2);
        INSERT INTO lectures VALUES (1, 1, 1), (2, 1, 0);
        INSERT INTO relations VALUES (1, 2, 'ami', 1), (2, 1, 'ami', 1);
        INSERT INTO evenements (numero, contenu, utilisateur, serveur, cree_le) VALUES
            (4, '{"genre":"serveur_change","serveur":{"id":1,"nom":"Raclette","image":"fromage","ambiance":"cassis"}}', 2, 1, 7777);"#,
    )
    .execute(&mut cx)
    .await
    .unwrap();
    let mut avant = compter(&mut cx).await;
    assert!(avant.iter().all(|n| *n > 0), "{avant:?}");
    cx.close().await.unwrap();

    // Les événements d'avant la V8 ne se relisent plus : chacun redemande l'état complet.
    *avant.last_mut().unwrap() = 0;
    let e = rouvrir(donnees).await;
    {
        let mut cx = e.etat.base.lire().await.unwrap();
        assert_eq!(compter(&mut cx).await, avant);
        let pannes = sqlx::query("PRAGMA foreign_key_check").fetch_all(&mut *cx).await.unwrap();
        assert!(pannes.is_empty());
    }
    let alice = Personne { id: 1, jeton };
    let etat = e.etat_de(&alice).await;
    assert_eq!((etat.salons.len(), etat.conversations.len(), etat.sons.len()), (2, 1, 1));
    // Datée par l'événement s'il reste, sinon par la création du compte.
    let arrivees: Vec<_> = etat.membres.iter().map(|m| (m.utilisateur.0, m.arrive_le)).collect();
    assert_eq!(arrivees, [(1, 1000), (2, 7777), (3, 3000)]);
    assert!(
        etat.salons.iter().all(|s| (&s.categorie, &s.reserve_a, s.places) == (&None, &None, None))
    );
    let page: PageMessages = e.lire(&alice, "/salons/1/messages").await;
    assert_eq!((page.messages[0].mentions[0].0, page.messages[0].epingle), (2, true));
    // Les comptes sans adresse, ou avec une adresse en double, entrent comme avant.
    for pseudo in ["alice", "bob", "zoé", "kiwi"] {
        let connexion = json!({"pseudo": pseudo, "mot_de_passe": mdp});
        reussi(e.jeton("POST", "/connexion", "", connexion).await);
    }
    let mut a = e.etat.base.ecrire().await.unwrap();
    for email in ["ALICE@exemple.fr", "deux@exemple.fr"] {
        let refus = comptes::creer(&mut a, "nouveau", "x", Some(email)).await.unwrap_err();
        assert_eq!(refus.0.code, CodeErreur::EmailPris);
    }
}

/// Une base de l'Alpha 0.5 : bonshommes, sons et événements d'avant la V8.
#[tokio::test]
async fn base_de_l_alpha_0_5() {
    let (donnees, mut cx) = ancienne(7).await;
    let bonhommes = [
        ("alice", BONHOMME),
        (
            "bob",
            r#"{"corps":"lavande","joues":"miel","regard":"malin","accessoire":"casque","couleur_accessoire":"soleil","bouche_animee":false}"#,
        ),
        // Une couleur que personne n'a jamais proposée : le compte reste.
        ("carl", r#"{"corps":"dore"}"#),
    ];
    let jeton = |id: usize| id.to_string().repeat(64);
    for (rang, (pseudo, bonhomme)) in bonhommes.iter().enumerate() {
        sqlx::query(
            "INSERT INTO utilisateurs (id, pseudo, cle, mot_de_passe, description, bonhomme,
                etat_vocal, cree_le, statut) VALUES (?1, ?2, ?2, 'x', 'Bio', ?3, ?4, 1000, '🧀')",
        )
        .bind(rang as i64 + 1)
        .bind(pseudo)
        .bind(bonhomme)
        .bind(texte(&EtatVocal::default()).unwrap())
        .execute(&mut cx)
        .await
        .unwrap();
        sqlx::query("INSERT INTO sessions (utilisateur, empreinte, expire_le) VALUES (?, ?, ?)")
            .bind(rang as i64 + 1)
            .bind(comptes::empreinte(&jeton(rang + 1)))
            .bind(maintenant() + 1_000_000)
            .execute(&mut cx)
            .await
            .unwrap();
    }
    sqlx::raw_sql(
        r#"INSERT INTO serveurs (id, nom, image, ambiance) VALUES (1, 'Raclette', '"fromage"', 'cassis');
        INSERT INTO membres VALUES (1, 1, 'proprietaire', 0, 1), (1, 2, 'membre', 0, 1), (1, 3, 'membre', 0, 1);
        INSERT INTO salons (id, serveur, nom, genre, position, places) VALUES
            (1, 1, 'général', '{"type":"texte"}', 0, NULL),
            (2, 1, 'Le feu', '{"type":"vocal","decor":"campement"}', 1, 4);
        INSERT INTO invitations VALUES ('ABCD-EFGH-JKLM', 1, 2, NULL, NULL);
        INSERT INTO fichiers VALUES ('f1', 'audio/ogg', 3, NULL, NULL);
        INSERT INTO sons (serveur, nom, icone, couleur, position, duree_ms, fichier, ajoute_par) VALUES
            (1, 'Clap', 'music-note', 'ciel', 0, 500, 'f1', 1),
            (1, 'Pile', 'music-note', 'ciel', 1, 3000, 'f1', 1),
            (1, 'Refrain', 'music-note', 'ciel', 2, 3001, 'f1', 2);"#,
    )
    .execute(&mut cx)
    .await
    .unwrap();
    for i in 1..=300 {
        sqlx::query(
            "INSERT INTO messages (salon, auteur, texte, cherchable, envoye_le, cle)
             VALUES (1, ?1 % 3 + 1, 'message ' || ?1, 'message ' || ?1, ?1, ?1)",
        )
        .bind(i)
        .execute(&mut cx)
        .await
        .unwrap();
        sqlx::query("INSERT INTO evenements (contenu, utilisateur, cree_le) VALUES (?, 1, ?)")
            .bind(format!(
                r#"{{"genre":"utilisateur_change","utilisateur":{{"id":2,"pseudo":"bob","description":"","bonhomme":{BONHOMME},"photo":null,"presence":"en_ligne","activite":null,"statut":null,"vu_le":null}}}}"#
            ))
            .bind(maintenant())
            .execute(&mut cx)
            .await
            .unwrap();
    }
    cx.close().await.unwrap();

    let e = rouvrir(donnees).await;
    let alice = Personne { id: 1, jeton: jeton(1) };
    let bob = Personne { id: 2, jeton: jeton(2) };
    let etat = e.etat_de(&alice).await;
    assert!(etat.bonhomme_converti);
    assert_eq!((etat.serveurs.len(), etat.membres.len(), etat.salons.len()), (1, 3, 2));
    assert_eq!(etat.utilisateurs.len(), 3);
    assert!(etat.utilisateurs.iter().all(|u| u.bonhomme.est_valide() && u.description == "Bio"));
    let chez_bob = etat.utilisateurs.iter().find(|u| u.pseudo == "bob").unwrap().bonhomme;
    assert_eq!(
        (chez_bob.c1, chez_bob.c3, chez_bob.chapeau),
        (Couleur::Violet, Couleur::Jaune, Chapeau::Audio)
    );
    let reactions: Vec<_> = etat.sons.iter().map(|s| s.reaction).collect();
    assert_eq!(reactions, [Geste::Sursaut, Geste::Sursaut, Geste::Danse].map(Some));
    assert!(etat.sons.iter().all(|s| s.reaction == Some(Geste::d_un_son(s.duree_ms))));
    assert_eq!(etat.lectures[0].non_lus, 200);
    let page: PageMessages = e.lire(&alice, "/salons/1/messages?limite=100").await;
    assert_eq!((page.messages.len(), page.messages[99].texte.as_str()), (100, "message 300"));
    let apercu: ApercuInvitation =
        lu(e.jeton("GET", "/invitations/ABCD-EFGH-JKLM", "", Value::Null).await);
    assert_eq!((apercu.par.as_str(), apercu.bonhomme.chapeau), ("bob", Chapeau::Audio));

    // En retard ou à jour, une application redemande l'état au lieu de lire un ancien bonhomme.
    let adresse = e.adresse().await;
    for dernier in [0, 150, 299, 300] {
        let mut direct = Direct::ouvrir(&adresse, &alice.jeton, Some(dernier)).await;
        assert_eq!(direct.recevoir().await, Some(MessageServeur::Resynchroniser), "{dernier}");
    }
    let actuel = e.etat_de(&alice).await.dernier_evenement;
    let mut direct = Direct::ouvrir(&adresse, &alice.jeton, Some(actuel)).await;
    assert_eq!(direct.recevoir().await, Some(MessageServeur::Bienvenue));

    // Refaire son bonhomme efface la marque, pour soi seulement. Changer autre chose, non.
    reussi(e.faire(&bob, "PATCH", "/moi", json!({"description": "x"})).await);
    assert!(e.etat_de(&bob).await.bonhomme_converti);
    let recette = Recette::de(Famille::Mouton);
    let moi: Utilisateur = lu(e.faire(&bob, "PATCH", "/moi", json!({"bonhomme": recette})).await);
    assert_eq!(moi.bonhomme, recette);
    assert!(!e.etat_de(&bob).await.bonhomme_converti);
    assert!(e.etat_de(&alice).await.bonhomme_converti);

    // Au démarrage suivant, plus rien ne change.
    let avant = e.etat_de(&alice).await;
    crate::base::Base::ouvrir(&e.donnees).await.unwrap();
    let apres = e.etat_de(&alice).await;
    assert_eq!(apres.utilisateurs, avant.utilisateurs);
    assert_eq!(apres.dernier_evenement, avant.dernier_evenement);
    assert!(!e.etat_de(&bob).await.bonhomme_converti);
}

/// Une sauvegarde faite par l'Alpha 0.6 se restaure avec le serveur d'aujourd'hui.
#[tokio::test]
async fn sauvegarde_de_l_alpha_0_6() {
    let (donnees, mut cx) = ancienne(8).await;
    sqlx::query(
        "INSERT INTO utilisateurs (id, pseudo, cle, mot_de_passe, bonhomme, etat_vocal, cree_le,
            activite) VALUES (1, 'a', 'a', 'x', ?, ?, 1000, 'Un jeu')",
    )
    .bind(texte(&Recette::default()).unwrap())
    .bind(texte(&EtatVocal::default()).unwrap())
    .execute(&mut cx)
    .await
    .unwrap();
    cx.close().await.unwrap();
    let nom = admin::sauvegarder(&donnees).await.unwrap();
    admin::restaurer(&donnees, &nom).await.unwrap();
    let e = rouvrir(donnees).await;
    let activites: Vec<Option<String>> = sqlx::query_scalar("SELECT activite FROM utilisateurs")
        .fetch_all(&mut *e.etat.base.lire().await.unwrap())
        .await
        .unwrap();
    assert_eq!(activites, [None]);
}
