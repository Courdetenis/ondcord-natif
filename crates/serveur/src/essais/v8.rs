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
        let gens =
            [e.personne("alice").await, e.personne("bob").await, e.personne("chloe").await];
        let (serveur, _, vocal) = e.serveur(&gens[0]).await;
        for qui in &gens[1..] {
            e.inviter(&gens[0], serveur, qui).await;
        }
        for (qui, sid) in [(&gens[0], "PA_A"), (&gens[1], "PA_B")] {
            entrer(&e, qui, vocal, sid).await;
        }
        let adresse = e.adresse().await;
        let ouvrir = async |i: usize| {
            let mut direct = Direct::ouvrir(&adresse, &gens[i].jeton, None).await;
            suite(&mut direct).await;
            direct
        };
        let chez = [ouvrir(0).await, ouvrir(1).await, ouvrir(2).await];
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
