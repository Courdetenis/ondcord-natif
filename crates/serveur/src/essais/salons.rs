//! Catégories, salons privés, places, discussion d'un salon vocal et appels privés.

use super::*;
use ContenuEvenement as C;

impl Essai {
    async fn creer_salon(&self, qui: &Personne, serveur: i64, corps: Value) -> Salon {
        lu(self.faire(qui, "POST", &format!("/serveurs/{serveur}/salons"), corps).await)
    }

    async fn role(&self, chef: &Personne, serveur: i64, qui: &Personne, role: &str) {
        let chemin = format!("/serveurs/{serveur}/membres/{}", qui.id);
        reussi(self.faire(chef, "PATCH", &chemin, json!({"role": role})).await);
    }

    /// Demande l'accès, puis arrive vraiment.
    async fn entrer(&self, qui: &Personne, salon: i64, sid: &str, depuis: i64) {
        let chemin = format!("/salons/{salon}/vocal");
        reussi(self.faire(qui, "POST", &chemin, Value::Null).await);
        self.webhook("participant_joined", &format!("salon-{salon}"), qui.id, sid, depuis).await;
    }

    async fn suivre(&self, adresse: &str, qui: &Personne) -> Direct {
        let dernier = self.etat_de(qui).await.dernier_evenement;
        let mut direct = Direct::ouvrir(adresse, &qui.jeton, Some(dernier)).await;
        assert_eq!(direct.recevoir().await, Some(MessageServeur::Bienvenue));
        direct
    }
}

impl Direct {
    /// Tout ce qui est arrivé, événements et éphémères.
    async fn tout(&mut self) -> Vec<MessageServeur> {
        let mut recus = Vec::new();
        while let Some(message) = self.recevoir().await {
            recus.push(message);
        }
        recus
    }

    async fn contenus(&mut self) -> Vec<C> {
        let recus = self.tout().await.into_iter();
        recus
            .filter_map(|m| match m {
                MessageServeur::Evenement(e) => Some(e.contenu),
                _ => None,
            })
            .collect()
    }

    async fn ephemeres(&mut self) -> Vec<Ephemere> {
        let recus = self.tout().await.into_iter();
        recus
            .filter_map(|m| match m {
                MessageServeur::Ephemere { contenu } => Some(contenu),
                _ => None,
            })
            .collect()
    }
}

/// Bob est invité, Eve est membre sans l'être, Zoé administre, Mallory est dehors.
#[tokio::test]
async fn un_salon_prive_ne_fuit_nulle_part() {
    let e = Essai::nouveau().await;
    let ws = e.adresse().await;
    let (alice, bob) = (e.personne("alice").await, e.personne("bob").await);
    let (eve, zoe, mallory) =
        (e.personne("eve").await, e.personne("zoe").await, e.personne("mallory").await);
    let (serveur, texte, _) = e.serveur(&alice).await;
    for qui in [&bob, &eve, &zoe] {
        e.inviter(&alice, serveur, qui).await;
    }
    e.role(&alice, serveur, &zoe, "administrateur").await;
    let son: Son = lu(e.ajouter_son(&alice, serveur, infos_son(), SON.into()).await);
    let (mut chez_bob, mut chez_eve) = (e.suivre(&ws, &bob).await, e.suivre(&ws, &eve).await);

    let reserve = json!([bob.id]);
    let corps = json!({"nom": "secret", "genre": {"type": "texte"}, "reserve_a": reserve});
    let prive = e.creer_salon(&alice, serveur, corps).await;
    assert_eq!(prive.reserve_a, Some(vec![IdUtilisateur(bob.id)]));
    let genre = json!({"type": "vocal", "decor": "salon"});
    let corps = json!({"nom": "secret vocal", "genre": genre, "reserve_a": reserve});
    let vocal = e.creer_salon(&alice, serveur, corps).await;
    let (p, v) = (prive.id.0, vocal.id.0);

    // Tout ce qui peut s'y passer.
    let (_, piece) =
        e.brut(Method::POST, "/fichiers?nom=a.txt", &bob.jeton, b"secret".to_vec()).await;
    let piece: PieceJointe = serde_json::from_slice(&piece).unwrap();
    let demande = json!({"cle": "1", "texte": format!("mot secret <@{}> <@tous>", eve.id),
        "reponse_a": null, "pieces_jointes": [piece.fichier]});
    let message: Message =
        lu(e.faire(&bob, "POST", &format!("/salons/{p}/messages"), demande).await);
    let m = message.id.0;
    assert!(!message.mentions.contains(&IdUtilisateur(eve.id)));
    let vocal_ecrit: Message = lu(e.ecrire(&zoe, v, "2", "secret aussi").await);
    reussi(e.faire(&zoe, "PUT", &format!("/messages/{m}/reactions/x"), Value::Null).await);
    reussi(e.faire(&zoe, "PUT", &format!("/messages/{m}/epingle"), Value::Null).await);
    reussi(e.faire(&zoe, "PUT", &format!("/salons/{p}/lecture/{m}"), Value::Null).await);
    reussi(e.faire(&zoe, "PATCH", &format!("/salons/{p}"), json!({"nom": "secret 2"})).await);
    chez_bob.envoyer(json!({"type": "entrain_d_ecrire", "salon": p})).await;
    e.entrer(&bob, v, "PA_1", 1000).await;
    chez_bob
        .envoyer(json!({"type": "etat_vocal", "etat": {"micro_coupe": true, "sourdine": false,
            "sur_enceintes": false, "partage": false, "camera": false}}))
        .await;
    chez_bob.envoyer(json!({"type": "jouer_son", "son": son.id})).await;
    // Eve n'a pas le droit d'y être : LiveKit l'annonce, le serveur ne la montre pas.
    e.webhook("participant_joined", &format!("salon-{v}"), eve.id, "PA_E", 1000).await;

    let vus = chez_bob.tout().await;
    let dit = |recus: &[MessageServeur], quoi: &str| format!("{recus:?}").contains(quoi);
    for quoi in ["mot secret", "secret aussi", "VocalChange", "SonJoue", "secret 2"] {
        assert!(dit(&vus, quoi), "{quoi} : {vus:?}");
    }
    let (salon_p, salon_v) = (format!("IdSalon({p})"), format!("IdSalon({v})"));
    let vus = chez_eve.tout().await;
    for quoi in ["secret", &salon_p, &salon_v, "PA_", "SonJoue", "Ecrit"] {
        assert!(!dit(&vus, quoi), "{quoi} : {vus:?}");
    }
    for qui in [&eve, &mallory] {
        let etat = format!("{:?}", e.etat_de(qui).await);
        for quoi in ["secret", &salon_p, &salon_v] {
            assert!(!etat.contains(quoi), "{quoi} : {etat}");
        }
        let page: PageMessages = e.lire(qui, "/recherche?texte=secret").await;
        assert!(page.messages.is_empty());
        let page: PageMessages = e.lire(qui, &format!("/recherche?salon={p}")).await;
        assert!(page.messages.is_empty());
        let vm = vocal_ecrit.id.0;
        let envoi = json!({"cle": "x", "texte": "x", "reponse_a": null, "pieces_jointes": []});
        let silence = json!({"cible": {"type": "salon", "id": p}, "niveau": "rien", "silence_jusqu_a": null, "ignorer_tous": false});
        for (methode, chemin, corps) in [
            ("GET", format!("/salons/{p}/messages"), Value::Null),
            ("GET", format!("/salons/{v}/messages"), Value::Null),
            ("GET", format!("/salons/{p}/epingles"), Value::Null),
            ("POST", format!("/salons/{p}/messages"), envoi),
            ("PUT", format!("/salons/{p}/lecture/{m}"), Value::Null),
            ("PATCH", format!("/salons/{p}"), json!({"nom": "x"})),
            ("DELETE", format!("/salons/{p}"), Value::Null),
            ("POST", format!("/salons/{v}/vocal"), Value::Null),
            ("PATCH", format!("/messages/{m}"), json!({"texte": "x"})),
            ("DELETE", format!("/messages/{m}"), Value::Null),
            ("DELETE", format!("/messages/{vm}"), Value::Null),
            ("PUT", format!("/messages/{m}/reactions/x"), Value::Null),
            ("PUT", format!("/messages/{m}/epingle"), Value::Null),
            ("GET", format!("/fichiers/{}", piece.fichier.0), Value::Null),
            ("PUT", "/reglages".into(), silence),
        ] {
            let reponse = e.faire(qui, methode, &chemin, corps).await;
            assert_eq!(reponse.0, StatusCode::NOT_FOUND, "{methode} {chemin} {reponse:?}");
        }
    }
    // Une invitation montre combien de personnes parlent, pas dans un salon privé.
    let chemin = format!("/serveurs/{serveur}/invitations");
    let invitation: Invitation =
        lu(e.faire(&alice, "POST", &chemin, json!({"utilisations": null, "duree_s": null})).await);
    let apercu: ApercuInvitation =
        lu(e.jeton("GET", &format!("/invitations/{}", invitation.code), "", Value::Null).await);
    assert_eq!(apercu.en_vocal, 0);

    // Qui arrive ensuite n'en entend pas parler non plus.
    e.inviter(&alice, serveur, &mallory).await;
    assert!(!format!("{:?}", e.etat_de(&mallory).await).contains("secret"));

    // Eve remplace Bob : elle reçoit les salons, il les perd et quitte le vocal.
    let _ = chez_eve.tout().await;
    let _ = chez_bob.tout().await;
    let hors_ligne = e.etat_de(&bob).await.dernier_evenement;
    for salon in [p, v] {
        let corps = json!({"reserve_a": [eve.id]});
        reussi(e.faire(&zoe, "PATCH", &format!("/salons/{salon}"), corps).await);
    }
    let perdus = |recus: &[C]| {
        let salons = recus.iter().filter_map(|c| match c {
            C::SalonSupprime { salon, .. } => Some(salon.0),
            _ => None,
        });
        salons.collect::<Vec<_>>()
    };
    let recus = chez_bob.contenus().await;
    assert_eq!(perdus(&recus), [p, v]);
    assert!(!recus.iter().any(|c| matches!(c, C::SalonChange { .. })), "{recus:?}");
    assert!(e.etat_de(&alice).await.vocaux.is_empty());
    refuse(
        e.faire(&bob, "GET", &format!("/salons/{p}/messages"), Value::Null).await,
        CodeErreur::Introuvable,
    );
    // Un appareil de Bob éteint à ce moment-là l'apprend à son retour.
    let mut direct = Direct::ouvrir(&ws, &bob.jeton, Some(hors_ligne)).await;
    assert_eq!(perdus(&direct.contenus().await), [p, v]);
    let recus = chez_eve.contenus().await;
    assert!(recus.iter().any(|c| matches!(c, C::SalonChange { salon } if salon.id.0 == p)));
    // Ce qui a été dit avant n'est pas « non lu ».
    let lecture = e.etat_de(&eve).await.lectures.into_iter().find(|l| l.salon.0 == p).unwrap();
    assert_eq!((lecture.non_lus, lecture.dernier_lu), (0, Some(message.id)));

    // Zoé n'est plus administratrice : elle perd les deux. Ouvert à tous, elle en retrouve un.
    e.role(&alice, serveur, &zoe, "membre").await;
    let voit = |etat: EtatComplet| etat.salons.iter().any(|s| s.id.0 == p);
    assert!(!voit(e.etat_de(&zoe).await));
    let ouvrir = json!({"reserve_a": null});
    reussi(e.faire(&alice, "PATCH", &format!("/salons/{p}"), ouvrir).await);
    assert!(voit(e.etat_de(&zoe).await) && voit(e.etat_de(&bob).await));

    // Supprimer un salon privé ne se dit qu'à ceux qui le voyaient. Partir fait oublier l'accès.
    let _ = (chez_bob.tout().await, chez_eve.tout().await);
    reussi(
        e.faire(&eve, "DELETE", &format!("/serveurs/{serveur}/membres/{}", eve.id), Value::Null)
            .await,
    );
    e.inviter(&alice, serveur, &eve).await;
    assert!(!e.etat_de(&eve).await.salons.iter().any(|s| s.id.0 == v));
    let _ = (chez_bob.tout().await, chez_eve.tout().await);
    reussi(e.faire(&alice, "DELETE", &format!("/salons/{v}"), Value::Null).await);
    assert!(perdus(&chez_bob.contenus().await).is_empty());

    // Chacun garde un salon de discussion ouvert à tous.
    let fermer = json!({"reserve_a": []});
    reussi(e.faire(&alice, "PATCH", &format!("/salons/{p}"), fermer.clone()).await);
    refuse(
        e.faire(&alice, "PATCH", &format!("/salons/{texte}"), fermer).await,
        CodeErreur::Interdit,
    );
    refuse(
        e.faire(&alice, "DELETE", &format!("/salons/{texte}"), Value::Null).await,
        CodeErreur::Interdit,
    );
    let dehors = json!({"reserve_a": [999]});
    refuse(e.faire(&alice, "PATCH", &format!("/salons/{p}"), dehors).await, CodeErreur::Invalide);
}

#[tokio::test]
async fn categories_et_ordre() {
    let e = Essai::nouveau().await;
    let (alice, bob, mallory) =
        (e.personne("alice").await, e.personne("bob").await, e.personne("mallory").await);
    let (serveur, texte, vocal) = e.serveur(&alice).await;
    let (ailleurs, autre_texte, _) = e.serveur(&mallory).await;
    e.inviter(&alice, serveur, &bob).await;
    let categories = format!("/serveurs/{serveur}/categories");
    let creer = async |nom: &str| -> i64 {
        let c: Categorie = lu(e.faire(&alice, "POST", &categories, json!({"nom": nom})).await);
        c.id.0
    };
    let (jeux, films) = (creer("Jeux").await, creer("Films").await);
    let ordre = format!("/serveurs/{serveur}/salons/ordre");
    let groupe =
        |categorie: Option<i64>, salons: &[i64]| json!({"categorie": categorie, "salons": salons});
    for (qui, code) in [(&bob, CodeErreur::Interdit), (&mallory, CodeErreur::Introuvable)] {
        for (methode, chemin, corps) in [
            ("POST", categories.clone(), json!({"nom": "x"})),
            ("PATCH", format!("/categories/{jeux}"), json!({"nom": "x"})),
            ("DELETE", format!("/categories/{jeux}"), Value::Null),
            ("PUT", ordre.clone(), json!({"groupes": []})),
        ] {
            refuse(e.faire(qui, methode, &chemin, corps).await, code);
        }
    }
    let corps =
        |categorie| json!({"nom": "manette", "genre": {"type": "texte"}, "categorie": categorie});
    let manette = e.creer_salon(&alice, serveur, corps(jeux)).await;
    assert_eq!(manette.categorie, Some(IdCategorie(jeux)));
    let manette = manette.id.0;
    // La catégorie d'un autre serveur.
    let ici: Categorie = lu(e
        .faire(&mallory, "POST", &format!("/serveurs/{ailleurs}/categories"), json!({"nom": "x"}))
        .await);
    let chemin = format!("/serveurs/{serveur}/salons");
    refuse(e.faire(&alice, "POST", &chemin, corps(ici.id.0)).await, CodeErreur::Invalide);

    for mauvais in [
        json!([groupe(None, &[texte, vocal, manette])]),
        json!([groupe(Some(jeux), &[texte, vocal, manette])]),
        json!([groupe(Some(jeux), &[texte]), groupe(Some(jeux), &[vocal, manette])]),
        json!([groupe(Some(jeux), &[texte, vocal]), groupe(Some(films), &[])]),
        json!([groupe(Some(jeux), &[texte, vocal, vocal]), groupe(Some(films), &[])]),
        json!([groupe(Some(jeux), &[texte, vocal, autre_texte]), groupe(Some(films), &[])]),
        json!([groupe(Some(jeux), &[texte, vocal, manette]), groupe(Some(ici.id.0), &[])]),
        json!([
            groupe(Some(jeux), &[]),
            groupe(Some(films), &[]),
            groupe(None, &[texte, vocal, manette])
        ]),
    ] {
        let reponse = e.faire(&alice, "PUT", &ordre, json!({"groupes": mauvais})).await;
        refuse(reponse, CodeErreur::Invalide);
    }
    let bon = json!([
        groupe(None, &[manette]),
        groupe(Some(films), &[vocal]),
        groupe(Some(jeux), &[texte])
    ]);
    reussi(e.faire(&alice, "PUT", &ordre, json!({"groupes": bon})).await);
    let etat = e.etat_de(&bob).await;
    let noms: Vec<_> = etat.categories.iter().map(|c| (c.id.0, c.position)).collect();
    assert_eq!(noms, [(films, 0), (jeux, 1)]);
    let salons: Vec<_> =
        etat.salons.iter().map(|s| (s.id.0, s.categorie.map(|c| c.0), s.position)).collect();
    assert_eq!(salons, [(manette, None, 0), (vocal, Some(films), 1), (texte, Some(jeux), 2)]);

    reussi(e.faire(&alice, "PATCH", &format!("/categories/{jeux}"), json!({"nom": "Ciné"})).await);
    reussi(e.faire(&alice, "DELETE", &format!("/categories/{films}"), Value::Null).await);
    let etat = e.etat_de(&bob).await;
    assert_eq!(etat.categories.iter().map(|c| c.nom.as_str()).collect::<Vec<_>>(), ["Ciné"]);
    assert_eq!(etat.salons.iter().find(|s| s.id.0 == vocal).unwrap().categorie, None);
    for i in 0..19 {
        creer(&format!("n° {i}")).await;
    }
    let trop = e.faire(&alice, "POST", &categories, json!({"nom": "x"})).await;
    refuse(trop, CodeErreur::Invalide);
    // Une arrivée reçoit aussi les catégories.
    let ws = e.adresse().await;
    let mut direct = e.suivre(&ws, &mallory).await;
    e.inviter(&alice, serveur, &mallory).await;
    let recus = direct.contenus().await;
    let combien = recus.iter().filter(|c| matches!(c, C::CategorieChange { .. })).count();
    assert_eq!(combien, 20);
}

#[tokio::test]
async fn places_et_discussion_d_un_salon_vocal() {
    let e = Essai::nouveau().await;
    let (alice, bob, zoe) =
        (e.personne("alice").await, e.personne("bob").await, e.personne("zoe").await);
    let mallory = e.personne("mallory").await;
    let (serveur, texte, vocal) = e.serveur(&alice).await;
    e.inviter(&alice, serveur, &bob).await;
    e.inviter(&alice, serveur, &zoe).await;
    for (salon, places) in [(texte, 2), (vocal, 0), (vocal, 11)] {
        let demande = json!({"places": places});
        let reponse = e.faire(&alice, "PATCH", &format!("/salons/{salon}"), demande).await;
        refuse(reponse, CodeErreur::Invalide);
    }
    reussi(e.faire(&alice, "PATCH", &format!("/salons/{vocal}"), json!({"places": 1})).await);
    let acces = format!("/salons/{vocal}/vocal");
    // Deux accès donnés pour une place : le premier arrivé la garde.
    reussi(e.faire(&zoe, "POST", &acces, Value::Null).await);
    e.entrer(&alice, vocal, "PA_1", 1000).await;
    e.webhook("participant_joined", &format!("salon-{vocal}"), zoe.id, "PA_2", 1001).await;
    let presents =
        |etat: EtatComplet| etat.vocaux.iter().map(|v| v.utilisateur.0).collect::<Vec<_>>();
    assert_eq!(presents(e.etat_de(&bob).await), [alice.id]);
    refuse(e.faire(&bob, "POST", &acces, Value::Null).await, CodeErreur::SalonPlein);
    // Une reconnexion garde sa place.
    e.entrer(&alice, vocal, "PA_3", 2000).await;
    assert_eq!(presents(e.etat_de(&bob).await), [alice.id]);

    // On s'y écrit comme ailleurs, non-lus et mentions compris.
    let message: Message = lu(e.ecrire(&alice, vocal, "1", &format!("coucou <@{}>", bob.id)).await);
    let lecture = |etat: EtatComplet| {
        let l = etat.lectures.into_iter().find(|l| l.salon.0 == vocal).unwrap();
        (l.non_lus, l.mentions)
    };
    assert_eq!(lecture(e.etat_de(&bob).await), (1, 1));
    let lire = format!("/salons/{vocal}/lecture/{}", message.id.0);
    reussi(e.faire(&bob, "PUT", &lire, Value::Null).await);
    assert_eq!(lecture(e.etat_de(&bob).await), (0, 0));
    let page: PageMessages = e.lire(&bob, "/recherche?texte=coucou").await;
    assert_eq!(page.messages.len(), 1);
    refuse(e.ecrire(&mallory, vocal, "1", "x").await, CodeErreur::Introuvable);
}

#[tokio::test]
async fn appels_prives() {
    let e = Essai::nouveau().await;
    let ws = e.adresse().await;
    let (alice, bob, eve) =
        (e.personne("alice").await, e.personne("bob").await, e.personne("eve").await);
    e.amis(&alice, &bob, "bob").await;
    e.amis(&alice, &eve, "eve").await;
    let chemin = format!("/conversations/{}", bob.id);
    let prive: ConversationPrivee = lu(e.faire(&alice, "PUT", &chemin, Value::Null).await);
    let salon = prive.salon;
    let mut chez_alice = e.suivre(&ws, &alice).await;
    let mut chez_bob = e.suivre(&ws, &bob).await;
    let mut chez_eve = e.suivre(&ws, &eve).await;
    let acces = format!("/salons/{}/vocal", salon.0);
    refuse(e.faire(&eve, "POST", &acces, Value::Null).await, CodeErreur::Introuvable);

    e.entrer(&alice, salon.0, "PA_1", 1000).await;
    // Une reconnexion de l'appelante ne refait pas sonner.
    e.webhook("participant_joined", &format!("salon-{}", salon.0), alice.id, "PA_2", 2000).await;
    let appel = Ephemere::AppelEntrant { salon, par: IdUtilisateur(alice.id) };
    assert_eq!(chez_bob.ephemeres().await, [appel]);
    assert_eq!(e.etat_de(&bob).await.vocaux.len(), 1);
    assert!(e.etat_de(&eve).await.vocaux.is_empty());

    let refuser = json!({"type": "refuser_appel", "salon": salon});
    chez_eve.envoyer(refuser.clone()).await;
    let recus = chez_eve.tout().await;
    assert!(
        matches!(&recus[..], [MessageServeur::Erreur { erreur }] if erreur.code == CodeErreur::Introuvable),
        "{recus:?}"
    );
    chez_bob.envoyer(refuser).await;
    let refus = Ephemere::AppelRefuse { salon, par: IdUtilisateur(bob.id) };
    assert_eq!(chez_alice.ephemeres().await, std::slice::from_ref(&refus));
    assert_eq!(chez_bob.ephemeres().await, [refus]);

    // Décrocher ne fait sonner personne.
    e.entrer(&bob, salon.0, "PA_3", 3000).await;
    assert!(chez_alice.ephemeres().await.is_empty());
    assert_eq!(e.etat_de(&alice).await.vocaux.len(), 2);
    // Bloquer coupe l'appel et empêche le suivant, dans les deux sens.
    reussi(e.faire(&bob, "PUT", &format!("/blocages/{}", alice.id), Value::Null).await);
    assert!(e.etat_de(&alice).await.vocaux.is_empty());
    for qui in [&alice, &bob] {
        refuse(e.faire(qui, "POST", &acces, Value::Null).await, CodeErreur::Interdit);
    }
    // Ni amis ni serveur en commun : la conversation reste, sans appel.
    reussi(e.faire(&bob, "DELETE", &format!("/blocages/{}", alice.id), Value::Null).await);
    refuse(e.faire(&alice, "POST", &acces, Value::Null).await, CodeErreur::Interdit);
    let (serveur, _, _) = e.serveur(&alice).await;
    e.inviter(&alice, serveur, &bob).await;
    reussi(e.faire(&alice, "POST", &acces, Value::Null).await);
    let vus = format!("{:?}", chez_eve.tout().await);
    assert!(!vus.contains("Vocal"), "{vus}");
}
