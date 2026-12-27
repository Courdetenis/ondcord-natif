//! Bannis, propriété, réglages de notification, statut, notes, mentions de groupe et recherche.

use super::*;
use ContenuEvenement as C;

#[tokio::test]
async fn un_banni_ne_revient_par_aucun_code() {
    let e = Essai::nouveau().await;
    let (alice, bob, zoe) =
        (e.personne("alice").await, e.personne("bob").await, e.personne("zoe").await);
    let (kiwi, mallory) = (e.personne("kiwi").await, e.personne("mallory").await);
    let (serveur, texte, _) = e.serveur(&alice).await;
    for qui in [&bob, &zoe, &kiwi] {
        e.inviter(&alice, serveur, qui).await;
    }
    let admin = json!({"role": "administrateur"});
    let chemin = format!("/serveurs/{serveur}/membres/{}", zoe.id);
    reussi(e.faire(&alice, "PATCH", &chemin, admin).await);
    let bannis = format!("/serveurs/{serveur}/bannis");
    let sur = |qui: &Personne| format!("{bannis}/{}", qui.id);
    let invitations = format!("/serveurs/{serveur}/invitations");
    let sans_fin = json!({"utilisations": null, "duree_s": null});
    let ancien: Invitation = lu(e.faire(&bob, "POST", &invitations, sans_fin.clone()).await);

    // Un membre ne bannit personne, un administrateur ni ses égaux ni le propriétaire.
    refuse(e.faire(&kiwi, "PUT", &sur(&bob), Value::Null).await, CodeErreur::Interdit);
    refuse(e.faire(&kiwi, "GET", &bannis, Value::Null).await, CodeErreur::Interdit);
    refuse(e.faire(&kiwi, "DELETE", &sur(&bob), Value::Null).await, CodeErreur::Interdit);
    refuse(e.faire(&zoe, "PUT", &sur(&alice), Value::Null).await, CodeErreur::Interdit);
    refuse(e.faire(&zoe, "PUT", &sur(&zoe), Value::Null).await, CodeErreur::Interdit);
    // Un inconnu reste inconnu.
    refuse(e.faire(&zoe, "PUT", &sur(&mallory), Value::Null).await, CodeErreur::Introuvable);

    reussi(e.faire(&zoe, "PUT", &sur(&bob), Value::Null).await);
    reussi(e.faire(&zoe, "PUT", &sur(&bob), Value::Null).await);
    assert!(e.etat_de(&bob).await.serveurs.is_empty());
    let chemin = format!("/salons/{texte}/messages");
    refuse(e.faire(&bob, "GET", &chemin, Value::Null).await, CodeErreur::Introuvable);
    let liste: Vec<Utilisateur> = e.lire(&zoe, &bannis).await;
    assert_eq!(liste.iter().map(|u| u.pseudo.as_str()).collect::<Vec<_>>(), ["bob"]);
    // Les codes qu'il connaît sont fermés, même pour un compte neuf ; les autres ne l'admettent pas.
    let entrer = |code: &str| format!("/invitations/{code}");
    refuse(
        e.faire(&mallory, "POST", &entrer(&ancien.code), Value::Null).await,
        CodeErreur::InvitationInvalide,
    );
    let neuf: Invitation = lu(e.faire(&alice, "POST", &invitations, sans_fin).await);
    refuse(e.faire(&bob, "POST", &entrer(&neuf.code), Value::Null).await, CodeErreur::Interdit);
    assert!(e.etat_de(&bob).await.serveurs.is_empty());

    reussi(e.faire(&zoe, "DELETE", &sur(&bob), Value::Null).await);
    let liste: Vec<Utilisateur> = e.lire(&zoe, &bannis).await;
    assert!(liste.is_empty() && e.etat_de(&bob).await.serveurs.is_empty());
    reussi(e.faire(&bob, "POST", &entrer(&neuf.code), Value::Null).await);
    assert_eq!(e.etat_de(&bob).await.serveurs.len(), 1);
}

#[tokio::test]
async fn donner_la_propriete() {
    let e = Essai::nouveau().await;
    let (alice, bob) = (e.personne("alice").await, e.personne("bob").await);
    let (serveur, _, _) = e.serveur(&alice).await;
    e.inviter(&alice, serveur, &bob).await;
    let corps = json!({"nom": "secret", "genre": {"type": "texte"}, "reserve_a": []});
    let chemin = format!("/serveurs/{serveur}/salons");
    reussi(e.faire(&alice, "POST", &chemin, corps).await);
    assert_eq!(e.etat_de(&bob).await.salons.len(), 2);
    let chemin = format!("/serveurs/{serveur}/proprietaire");
    let a = |id: i64| json!({"utilisateur": id});
    refuse(e.faire(&bob, "PUT", &chemin, a(bob.id)).await, CodeErreur::Interdit);
    refuse(e.faire(&alice, "PUT", &chemin, a(999)).await, CodeErreur::Introuvable);
    reussi(e.faire(&alice, "PUT", &chemin, a(bob.id)).await);
    let etat = e.etat_de(&bob).await;
    let roles: Vec<_> = etat.membres.iter().map(|m| (m.utilisateur.0, m.role)).collect();
    assert_eq!(roles, [(alice.id, Role::Administrateur), (bob.id, Role::Proprietaire)]);
    assert_eq!(etat.salons.len(), 3);
    assert!(etat.membres.iter().all(|m| maintenant() - m.arrive_le < 60_000));
    refuse(e.faire(&alice, "PUT", &chemin, a(alice.id)).await, CodeErreur::Interdit);
}

#[tokio::test]
async fn reglages_de_notification() {
    let e = Essai::nouveau().await;
    let ws = e.adresse().await;
    let (alice, bob) = (e.personne("alice").await, e.personne("bob").await);
    let (serveur, texte, _) = e.serveur(&alice).await;
    e.inviter(&alice, serveur, &bob).await;
    let dernier = e.etat_de(&alice).await.dernier_evenement;
    let demande = json!({"cible": {"type": "salon", "id": texte}, "niveau": null,
        "silence_jusqu_a": i64::MAX, "ignorer_tous": false});
    reussi(e.faire(&alice, "PUT", "/reglages", demande.clone()).await);
    reussi(e.faire(&alice, "PUT", "/reglages", reglage("serveur", serveur)).await);
    reussi(e.faire(&alice, "PUT", "/reglages", reglage("serveur", serveur)).await);
    let etat = e.etat_de(&alice).await;
    let lu_: Vec<ReglageNotification> =
        [demande, reglage("serveur", serveur)].map(|r| serde_json::from_value(r).unwrap()).into();
    assert_eq!(etat.reglages, lu_);
    // Il ne regarde qu'elle.
    assert!(e.etat_de(&bob).await.reglages.is_empty());
    let recus = async |qui: &Personne| {
        let mut direct = Direct::ouvrir(&ws, &qui.jeton, Some(dernier)).await;
        let recus = direct.evenements().await;
        recus.iter().filter(|e| matches!(e.contenu, C::ReglageChange { .. })).count()
    };
    assert_eq!((recus(&alice).await, recus(&bob).await), (3, 0));
    let vide = json!({"cible": {"type": "salon", "id": texte}, "niveau": null,
        "silence_jusqu_a": null, "ignorer_tous": false});
    reussi(e.faire(&alice, "PUT", "/reglages", vide).await);
    assert_eq!(e.etat_de(&alice).await.reglages.len(), 1);
    // Partir l'efface.
    reussi(e.faire(&bob, "PUT", "/reglages", reglage("salon", texte)).await);
    let chemin = format!("/serveurs/{serveur}/membres/{}", bob.id);
    reussi(e.faire(&bob, "DELETE", &chemin, Value::Null).await);
    assert!(e.etat_de(&bob).await.reglages.is_empty());
}

#[tokio::test]
async fn statut_presence_a_duree_et_note() {
    let e = Essai::nouveau().await;
    let (alice, bob, mallory) =
        (e.personne("alice").await, e.personne("bob").await, e.personne("mallory").await);
    e.amis(&alice, &bob, "bob").await;
    let vu = async |par: &Personne| {
        let etat = e.etat_de(par).await;
        let u = etat.utilisateurs.into_iter().find(|u| u.id.0 == alice.id).unwrap();
        (u.presence, u.statut)
    };
    comptes::annoncer_connexion(&e.etat, alice.id, true).await.unwrap();
    for mauvais in ["x".repeat(61), "a\nb".into()] {
        refuse(
            e.faire(&alice, "PATCH", "/moi", json!({"statut": mauvais})).await,
            CodeErreur::Invalide,
        );
    }
    let fin = maintenant() + 3_600_000;
    let demande =
        json!({"statut": " 🎮 en partie ", "presence": "ne_pas_deranger", "presence_jusqu_a": fin});
    reussi(e.faire(&alice, "PATCH", "/moi", demande).await);
    let statut = Some("🎮 en partie".to_owned());
    assert_eq!(vu(&bob).await, (Presence::NePasDeranger, statut.clone()));
    // Pas encore l'heure ; modifier autre chose ne change pas la durée.
    reussi(e.faire(&alice, "PATCH", "/moi", json!({"description": "x"})).await);
    comptes::terminer_presences(&e.etat).await.unwrap();
    assert_eq!(vu(&bob).await.0, Presence::NePasDeranger);
    let mut a = e.etat.base.ecrire().await.unwrap();
    let recule =
        sqlx::query("UPDATE utilisateurs SET presence_jusqu_a = 1 WHERE presence_jusqu_a = ?");
    assert_eq!(recule.bind(fin).execute(&mut *a).await.unwrap().rows_affected(), 1);
    a.valider().await.unwrap();
    comptes::terminer_presences(&e.etat).await.unwrap();
    assert_eq!(vu(&bob).await, (Presence::EnLigne, statut.clone()));
    // Un choix sans durée efface la précédente.
    let court = json!({"presence": "absent", "presence_jusqu_a": 1});
    reussi(e.faire(&alice, "PATCH", "/moi", court).await);
    reussi(e.faire(&alice, "PATCH", "/moi", json!({"presence": "invisible"})).await);
    comptes::terminer_presences(&e.etat).await.unwrap();
    // Invisible, elle ne se trahit pas par son statut.
    assert_eq!(vu(&bob).await, (Presence::HorsLigne, None));
    assert_eq!(vu(&alice).await, (Presence::Invisible, statut));
    reussi(e.faire(&alice, "PATCH", "/moi", json!({"statut": ""})).await);
    assert_eq!(vu(&alice).await.1, None);

    let note = format!("/utilisateurs/{}/note", bob.id);
    let profil = async |par: &Personne, de: &Personne| -> Profil {
        e.lire(par, &format!("/utilisateurs/{}", de.id)).await
    };
    let ecrire = |texte: &str| json!({"note": texte});
    reussi(e.faire(&alice, "PUT", &note, ecrire(" le fromager ")).await);
    reussi(e.faire(&alice, "PUT", &note, ecrire("le fromager du coin")).await);
    assert_eq!(profil(&alice, &bob).await.note, "le fromager du coin");
    assert!(profil(&bob, &bob).await.note.is_empty());
    assert!(!format!("{:?}", e.etat_de(&bob).await).contains("fromager"));
    refuse(e.faire(&alice, "PUT", &note, ecrire(&"é".repeat(501))).await, CodeErreur::Invalide);
    refuse(e.faire(&mallory, "PUT", &note, ecrire("x")).await, CodeErreur::Introuvable);
    reussi(e.faire(&alice, "PUT", &note, ecrire("")).await);
    assert!(profil(&alice, &bob).await.note.is_empty());
}

#[tokio::test]
async fn tous_et_ici() {
    let e = Essai::nouveau().await;
    let (alice, bob) = (e.personne("alice").await, e.personne("bob").await);
    let (zoe, eve) = (e.personne("zoe").await, e.personne("eve").await);
    let (serveur, texte, _) = e.serveur(&alice).await;
    for qui in [&bob, &zoe, &eve] {
        e.inviter(&alice, serveur, qui).await;
    }
    let corps = json!({"nom": "a", "genre": {"type": "texte"}, "reserve_a": [bob.id]});
    let chemin = format!("/serveurs/{serveur}/salons");
    let prive: Salon = lu(e.faire(&alice, "POST", &chemin, corps).await);
    for qui in [&alice, &bob, &eve] {
        comptes::annoncer_connexion(&e.etat, qui.id, true).await.unwrap();
    }
    reussi(e.faire(&eve, "PATCH", "/moi", json!({"presence": "invisible"})).await);
    let appeles = |m: Message| m.mentions.iter().map(|m| m.0).collect::<Vec<_>>();
    let tous = appeles(lu(e.ecrire(&alice, texte, "1", "<@tous> à table").await));
    assert_eq!(tous, [bob.id, zoe.id, eve.id]);
    // Les invisibles ne se trahissent pas.
    let ici: Message = lu(e.ecrire(&alice, texte, "2", "<@ici> qui jou ?").await);
    let id = ici.id.0;
    assert_eq!(appeles(ici), [bob.id]);
    assert_eq!(appeles(lu(e.ecrire(&alice, prive.id.0, "3", "<@tous>").await)), [bob.id]);
    // Corriger une faute n'appelle pas ceux qui sont arrivés depuis.
    comptes::annoncer_connexion(&e.etat, zoe.id, true).await.unwrap();
    let corps = json!({"texte": "<@ici> qui joue ?"});
    reussi(e.faire(&alice, "PATCH", &format!("/messages/{id}"), corps).await);
    let page: PageMessages = e.lire(&alice, &format!("/salons/{texte}/messages")).await;
    assert_eq!(appeles(page.messages[1].clone()), [bob.id]);
    assert_eq!(e.etat_de(&zoe).await.lectures[0].mentions, 1);
}

#[tokio::test]
async fn filtres_de_recherche() {
    let e = Essai::nouveau().await;
    let (alice, bob) = (e.personne("alice").await, e.personne("bob").await);
    let (serveur, texte, vocal) = e.serveur(&alice).await;
    e.inviter(&alice, serveur, &bob).await;
    let mut ids = Vec::new();
    for (cle, contenu) in [
        ("a.png", image(image::ImageFormat::Png)),
        ("b.mp4", b"\0\0\0\x18ftypisom0000".to_vec()),
        ("c.txt", b"texte".to_vec()),
    ] {
        let chemin = format!("/fichiers?nom={cle}");
        let (_, piece) = e.brut(Method::POST, &chemin, &bob.jeton, contenu).await;
        let piece: PieceJointe = serde_json::from_slice(&piece).unwrap();
        let demande =
            json!({"cle": cle, "texte": "", "reponse_a": null, "pieces_jointes": [piece.fichier]});
        let m: Message =
            lu(e.faire(&bob, "POST", &format!("/salons/{texte}/messages"), demande).await);
        ids.push(m.id.0);
    }
    let textes = [
        (&alice, texte, "voir HTTPS://exemple.fr".to_owned()),
        (&alice, vocal, format!("coucou <@{}>", bob.id)),
    ];
    for (qui, salon, texte) in &textes {
        let m: Message = lu(e.ecrire(qui, *salon, texte, texte).await);
        ids.push(m.id.0);
    }
    reussi(e.faire(&alice, "PUT", &format!("/messages/{}/epingle", ids[2]), Value::Null).await);
    let mut a = e.etat.base.ecrire().await.unwrap();
    for (rang, id) in ids.iter().enumerate() {
        sqlx::query("UPDATE messages SET envoye_le = ? WHERE id = ?")
            .bind(rang as i64 * 100)
            .bind(id)
            .execute(&mut *a)
            .await
            .unwrap();
    }
    a.valider().await.unwrap();
    let (a, b) = (alice.id, bob.id);
    for (filtre, attendus) in [
        ("contient=image".to_owned(), vec![0]),
        ("contient=video".into(), vec![1]),
        ("contient=fichier".into(), vec![2]),
        ("contient=lien".into(), vec![3]),
        (format!("auteur={a}"), vec![3, 4]),
        (format!("auteur={b}&contient=fichier"), vec![2]),
        (format!("mentionne={b}"), vec![4]),
        (format!("salon={vocal}"), vec![4]),
        ("depuis=100&jusqu_a=300".into(), vec![1, 2, 3]),
        ("epingle=true".into(), vec![2]),
        (format!("epingle=false&auteur={b}"), vec![0, 1]),
        (format!("texte=coucou&auteur={b}"), vec![]),
        (format!("depuis=0&avant={}", ids[1]), vec![0]),
    ] {
        let page: PageMessages = e.lire(&bob, &format!("/recherche?{filtre}")).await;
        let trouves: Vec<_> = page.messages.iter().map(|m| m.id.0).collect();
        assert_eq!(trouves, attendus.iter().map(|i| ids[*i]).collect::<Vec<_>>(), "{filtre}");
    }
    let vide = format!("/recherche?serveur={serveur}");
    refuse(e.faire(&bob, "GET", &vide, Value::Null).await, CodeErreur::Invalide);
}
