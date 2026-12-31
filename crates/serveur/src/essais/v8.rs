//! Ce que la V8 ajoute : recettes, gestes, réactions des sons, pièces et refus des anciennes versions.

use super::*;

/// Alice et Bob dans le même salon vocal, Chloé dans le serveur mais dehors. Chacun écoute en direct.
struct Salon8 {
    e: Essai,
    gens: [Personne; 3],
    serveur: i64,
    vocal: i64,
    chez: [Direct; 3],
}

impl Salon8 {
    async fn nouveau() -> Self {
        let e = Essai::nouveau().await;
        let gens = [e.personne("alice").await, e.personne("bob").await, e.personne("chloe").await];
        let (serveur, _, vocal) = e.serveur(&gens[0]).await;
        for qui in &gens[1..] {
            e.inviter(&gens[0], serveur, qui).await;
        }
        for (qui, sid) in [(&gens[0], "PA_A"), (&gens[1], "PA_B")] {
            entrer(&e, qui, vocal, sid).await;
        }
        let adresse = e.adresse().await;
        let ouvrir = async |i: usize| Direct::ouvrir(&adresse, &gens[i].jeton, None).await;
        let mut chez = [ouvrir(0).await, ouvrir(1).await, ouvrir(2).await];
        // Chacun a vu arriver les autres.
        for direct in &mut chez {
            suite(direct).await;
        }
        Self { e, gens, serveur, vocal, chez }
    }
}

async fn entrer(e: &Essai, qui: &Personne, salon: i64, sid: &str) {
    reussi(e.faire(qui, "POST", &format!("/salons/{salon}/vocal"), Value::Null).await);
    e.webhook("participant_joined", &format!("salon-{salon}"), qui.id, sid, maintenant()).await;
}

/// Tout ce qui arrive avant une seconde de silence, sauf les événements gardés.
async fn suite(direct: &mut Direct) -> Vec<MessageServeur> {
    let mut recus = Vec::new();
    while let Some(message) = direct.recevoir().await {
        if !matches!(message, MessageServeur::Evenement(_) | MessageServeur::Bienvenue) {
            recus.push(message);
        }
    }
    recus
}

#[tokio::test]
async fn recettes_controlees() {
    let e = Essai::nouveau().await;
    let alice = e.personne("alice").await;
    let etat = e.etat_de(&alice).await;
    // Un compte neuf a déjà une recette, et personne ne lui propose de la refaire.
    assert_eq!(etat.utilisateurs[0].bonhomme, Recette::default());
    assert!(!etat.bonhomme_converti);

    let changer = async |bonhomme: Value| {
        e.faire(&alice, "PATCH", "/moi", json!({ "bonhomme": bonhomme })).await
    };
    for famille in Famille::TOUS {
        let recette = Recette { yt: 3, nh: -3, ..Recette::de(*famille) };
        let moi: Utilisateur = lu(changer(json!(recette)).await);
        assert_eq!(moi.bonhomme, recette);
    }
    let bon = json!(Recette::default());
    for (champ, valeur) in [
        ("version", json!(2)),
        ("style", json!("dragon")),
        ("c1", json!("#000000")),
        ("yt", json!(4)),
        ("nh", json!(-4)),
        ("ye", json!(1000)),
        // La signature d'une autre famille.
        ("sig", json!("kart")),
        ("chapeau", Value::Null),
    ] {
        let mut faux = bon.clone();
        faux[champ] = valeur;
        refuse(changer(faux).await, CodeErreur::Invalide);
    }
    // L'ancien bonhomme ne passe plus.
    refuse(changer(json!({"corps": "corail"})).await, CodeErreur::Invalide);
    let garde = e.etat_de(&alice).await.utilisateurs[0].bonhomme;
    assert_eq!(garde.style, Famille::Esprit);
}

#[tokio::test]
async fn gestes_du_salon_vocal() {
    let Salon8 { e, gens: [alice, bob, chloe], vocal, serveur, mut chez } = Salon8::nouveau().await;
    let [chez_alice, chez_bob, chez_chloe] = &mut chez;
    let faire = |geste: &str| json!({"type": "geste", "geste": geste});
    let vu = |par: &Personne, geste| MessageServeur::Ephemere {
        contenu: Ephemere::Geste { salon: IdSalon(vocal), par: IdUtilisateur(par.id), geste },
    };
    let interdit = |recus: Vec<MessageServeur>| {
        assert!(
            matches!(&recus[..], [MessageServeur::Erreur { erreur }] if erreur.code == CodeErreur::Interdit),
            "{recus:?}"
        );
    };

    // Trois d'un coup : un seul part, les autres se perdent sans erreur. Chloé, dehors, ne voit rien.
    let debut = std::time::Instant::now();
    for geste in ["danse", "gg", "rire"] {
        chez_bob.envoyer(faire(geste)).await;
    }
    assert_eq!(chez_alice.recevoir().await, Some(vu(&bob, Geste::Danse)));
    println!("geste vu {:?} après l'envoi", debut.elapsed());
    assert_eq!(suite(chez_bob).await, [vu(&bob, Geste::Danse)]);
    assert!(suite(chez_alice).await.is_empty());
    assert!(suite(chez_chloe).await.is_empty());

    // La limite est par personne, et par seconde.
    chez_alice.envoyer(faire("coeur")).await;
    chez_bob.envoyer(faire("facepalm")).await;
    let mut recus = suite(chez_alice).await;
    recus.sort_by_key(|m| *m != vu(&alice, Geste::Coeur));
    assert_eq!(recus, [vu(&alice, Geste::Coeur), vu(&bob, Geste::Facepalm)]);
    suite(chez_bob).await;

    // Hors de tout salon vocal : refusé, et personne ne reçoit rien.
    chez_chloe.envoyer(faire("salut")).await;
    interdit(suite(chez_chloe).await);
    assert!(suite(chez_alice).await.is_empty());

    // Dans un autre salon vocal, il reste là-bas.
    let demande = json!({"nom": "Toit", "genre": {"type": "vocal", "decor": "toit"}});
    let autre: Salon =
        lu(e.faire(&alice, "POST", &format!("/serveurs/{serveur}/salons"), demande).await);
    entrer(&e, &chloe, autre.id.0, "PA_C").await;
    suite(chez_chloe).await;
    chez_chloe.envoyer(faire("salut")).await;
    assert_eq!(suite(chez_chloe).await.len(), 1);
    assert!(suite(chez_alice).await.is_empty());

    // Exclu mais encore dans LiveKit, Bob ne fait plus rien et ne voit plus rien.
    let mut a = e.etat.base.ecrire().await.unwrap();
    sqlx::query("DELETE FROM membres WHERE utilisateur = ?")
        .bind(bob.id)
        .execute(&mut *a)
        .await
        .unwrap();
    a.valider().await.unwrap();
    chez_bob.envoyer(faire("salut")).await;
    interdit(suite(chez_bob).await);
    chez_alice.envoyer(faire("saut")).await;
    assert!(suite(chez_bob).await.is_empty());
    assert_eq!(suite(chez_alice).await, [vu(&alice, Geste::Saut)]);
}

#[tokio::test]
async fn reaction_des_sons() {
    let Salon8 { e, gens: [alice, bob, _], serveur, mut chez, .. } = Salon8::nouveau().await;
    let ajouter = async |reaction: Option<Value>| {
        let mut infos = infos_son();
        if let Some(reaction) = reaction {
            infos["reaction"] = reaction;
        }
        e.ajouter_son(&bob, serveur, infos, SON.into()).await
    };
    let mut attendus = Vec::new();
    for geste in Geste::TOUS {
        let son: Son = lu(ajouter(Some(json!(geste))).await);
        assert_eq!(son.reaction, *geste);
        attendus.push(son);
    }
    // Sans choix, selon la durée.
    for reaction in [None, Some(Value::Null)] {
        let son: Son = lu(ajouter(reaction).await);
        assert_eq!(son.reaction, Geste::Sursaut);
        attendus.push(son);
    }
    refuse(ajouter(Some(json!("arrive"))).await, CodeErreur::Invalide);
    assert_eq!(e.etat_de(&alice).await.sons, attendus);
    let annonces: Vec<_> = chez[0]
        .evenements()
        .await
        .into_iter()
        .filter_map(|e| match e.contenu {
            ContenuEvenement::SonChange { son } => Some(son),
            _ => None,
        })
        .collect();
    assert_eq!(annonces, attendus);
}

#[tokio::test]
async fn les_cinq_pieces_changent_en_appel() {
    let Salon8 { e, gens: [alice, bob, _], vocal, mut chez, .. } = Salon8::nouveau().await;
    let chemin = format!("/salons/{vocal}");
    for decor in Decor::TOUS {
        reussi(e.faire(&alice, "PATCH", &chemin, json!({ "decor": decor })).await);
    }
    // Un simple membre ne change pas la pièce, et une pièce inconnue est refusée.
    refuse(e.faire(&bob, "PATCH", &chemin, json!({"decor": "lagon"})).await, CodeErreur::Interdit);
    refuse(
        e.faire(&alice, "PATCH", &chemin, json!({"decor": "grotte"})).await,
        CodeErreur::Invalide,
    );
    for direct in &mut chez {
        let vus: Vec<_> = direct
            .evenements()
            .await
            .into_iter()
            .filter_map(|e| match e.contenu {
                ContenuEvenement::SalonChange { salon } => Some(salon.genre),
                _ => None,
            })
            .collect();
        let attendus: Vec<_> =
            Decor::TOUS.iter().map(|decor| GenreSalon::Vocal { decor: *decor }).collect();
        assert_eq!(vus, attendus);
    }
    // Personne n'est sorti de l'appel.
    assert_eq!(e.etat_de(&alice).await.vocaux.len(), 2);
}

/// Ce que l'Alpha 0.5 envoie vraiment : aucune version par HTTP, 2 dans son Bonjour.
#[tokio::test]
async fn ancienne_application_refusee() {
    let Salon8 { e, gens: [alice, ..], vocal, .. } = Salon8::nouveau().await;
    let demander = async |methode: &str, chemin: &str, version: Option<&str>| -> Reponse {
        let mut requete = Request::builder()
            .method(methode)
            .uri(format!("/api/v1{chemin}"))
            .header(header::AUTHORIZATION, format!("Bearer {}", alice.jeton))
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(version) = version {
            requete = requete.header("ondcord-protocole", version);
        }
        let reponse =
            e.routes.clone().oneshot(requete.body(Body::from("{}")).unwrap()).await.unwrap();
        let statut = reponse.status();
        let octets = axum::body::to_bytes(reponse.into_body(), usize::MAX).await.unwrap();
        (statut, serde_json::from_slice(&octets).unwrap_or(Value::Null))
    };
    let page = client_reseau::PAGE_TELECHARGEMENT;
    let vocal = format!("/salons/{vocal}/vocal");
    for (methode, chemin) in [
        ("GET", "/etat"),
        ("PATCH", "/moi"),
        ("POST", "/connexion"),
        ("POST", "/inscription"),
        ("GET", "/inscription/options"),
        ("GET", "/invitations/ABCD-EFGH-JKLM"),
        ("GET", "/pseudos/bob"),
        ("POST", &vocal),
    ] {
        for version in [None, Some("2"), Some("x")] {
            let reponse = demander(methode, chemin, version).await;
            assert_eq!(reponse.0, StatusCode::UPGRADE_REQUIRED, "{methode} {chemin}");
            assert!(reponse.1["message"].as_str().unwrap().contains(page), "{reponse:?}");
            refuse(reponse, CodeErreur::VersionIncompatible);
        }
        // Une application plus récente n'a rien à télécharger.
        let reponse = demander(methode, chemin, Some("4")).await;
        assert!(!reponse.1["message"].as_str().unwrap().contains(page), "{reponse:?}");
        refuse(reponse, CodeErreur::VersionIncompatible);
    }
    reussi(demander("GET", "/etat", Some("3")).await);

    let (prise, _) = tokio_tungstenite::connect_async(&e.adresse().await).await.unwrap();
    let mut ancien = Direct(prise);
    let bonjour =
        json!({"type": "bonjour", "version": 2, "jeton": alice.jeton, "dernier_evenement": 1});
    ancien.envoyer(bonjour).await;
    let Some(MessageServeur::Erreur { erreur }) = ancien.recevoir().await else { panic!() };
    assert_eq!(erreur.code, CodeErreur::VersionIncompatible);
    assert!(erreur.message.contains(page));
    assert_eq!(ancien.recevoir().await, None);
}
