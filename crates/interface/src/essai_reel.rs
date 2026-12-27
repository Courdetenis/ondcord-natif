//! Parcours complet contre un vrai serveur : l'application est pilotée au clavier, sans fenêtre.
//!
//! `ONDCORD_ESSAI=http://127.0.0.1:18080`, et `ONDCORD_ESSAI_SECRET` : le mot de passe du premier
//! compte, « Premier », créé sur une base vide. Puis `test -p interface parcours -- --ignored`.

use std::{
    collections::HashMap,
    env,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use client_reseau::{Client, Trousseau};
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext, base::Root};
use protocole::{EtatRelation, GenreSalon, Role};

use crate::{
    application::Application,
    ecrans::discussion::Depot,
    etat::{Ecran, Etape, Etat, Superposition},
};

#[derive(Default)]
struct EnMemoire(Mutex<HashMap<String, String>>);

impl Trousseau for EnMemoire {
    fn lire(&self, cle: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(cle).cloned())
    }
    fn ecrire(&self, cle: &str, secret: &str) -> Result<(), String> {
        self.0.lock().unwrap().insert(cle.into(), secret.into());
        Ok(())
    }
    fn effacer(&self, cle: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(cle);
        Ok(())
    }
}

fn ouvrir<'a>(
    dossier: &Path,
    trousseau: &Arc<EnMemoire>,
    cx: &'a mut TestAppContext,
) -> (Entity<Etat>, &'a mut VisualTestContext) {
    // Les réponses arrivent d'un autre fil.
    cx.executor().allow_parking();
    cx.update(|cx| crate::initialiser(cx).unwrap());
    let (client, nouvelles) =
        Client::demarrer_avec(dossier.join("cache"), trousseau.clone()).unwrap();
    let mut etat = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let vue = cx.new(|cx| Application::reelle(client, nouvelles, window, cx));
        etat = Some(vue.read(cx).etat.clone());
        Root::new(vue, window, cx)
    });
    (etat.unwrap(), cx)
}

/// Fait tourner l'application jusqu'à ce que `vrai` le soit, dix secondes au plus.
#[track_caller]
fn attendre(
    quoi: &str,
    etat: &Entity<Etat>,
    cx: &mut VisualTestContext,
    vrai: impl Fn(&Etat) -> bool,
) {
    for _ in 0..500 {
        cx.run_until_parked();
        if etat.read_with(cx, |e, _| vrai(e)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
        cx.executor().advance_clock(Duration::from_millis(20));
    }
    let vu = etat.read_with(cx, |e, _| (e.ecran, e.avis.clone()));
    panic!("{quoi} : rien au bout de dix secondes, {vu:?}");
}

fn textes(
    etat: &Entity<Etat>,
    cx: &mut VisualTestContext,
    salon: protocole::IdSalon,
) -> Vec<String> {
    cx.update(|_, cx| {
        let depot = Depot::de(etat, cx);
        depot
            .read(cx)
            .fils
            .get(&salon)
            .map_or(Vec::new(), |f| f.messages.iter().map(|m| m.texte.to_string()).collect())
    })
}

fn taper(cx: &mut VisualTestContext, champs: &[&str]) {
    cx.run_until_parked();
    for (i, champ) in champs.iter().enumerate() {
        if i > 0 {
            cx.simulate_keystrokes("tab");
        }
        cx.simulate_input(champ);
    }
    cx.simulate_keystrokes("enter");
}

#[gpui_kit::test]
#[ignore = "demande un serveur, voir l'en-tête"]
fn parcours(cx_a: &mut TestAppContext, cx_b: &mut TestAppContext) {
    let adresse = env::var("ONDCORD_ESSAI").expect("ONDCORD_ESSAI");
    let secret = env::var("ONDCORD_ESSAI_SECRET").expect("ONDCORD_ESSAI_SECRET");
    let dossier = env::temp_dir().join(format!("ondcord-parcours-{}", std::process::id()));
    let (trousseau_a, trousseau_b) = <(Arc<EnMemoire>, Arc<EnMemoire>)>::default();

    // Un mot de passe faux se dit et garde la saisie, puis la connexion passe.
    let (a, cx) = ouvrir(&dossier.join("a"), &trousseau_a, cx_a);
    taper(cx, &[&adresse, "Premier", "pas le bon mot de passe"]);
    std::thread::sleep(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(a.read_with(cx, |e, _| e.ecran), Ecran::Connexion);
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input(&secret);
    cx.simulate_keystrokes("enter");
    attendre("connexion", &a, cx, |e| e.ecran == Ecran::Accueil);

    // Premier serveur, ses salons, un message.
    let client = a.read_with(cx, |e, _| e.client.clone().unwrap());
    a.update(cx, |e, cx| e.ouvrir(Superposition::CreerServeur, cx));
    taper(cx, &["Les Essais"]);
    attendre("serveur", &a, cx, |e| matches!(e.ecran, Ecran::Texte(_)));
    let (serveur, general) = a.read_with(cx, |e, _| {
        assert_eq!(e.salons_de(e.serveur, true).count(), 1);
        assert_eq!(e.role(e.serveur, e.moi), Some(Role::Proprietaire));
        let Ecran::Texte(salon) = e.ecran else { unreachable!() };
        (e.serveur, salon)
    });
    let demande = protocole::CreationSalon { nom: "clips".into(), genre: GenreSalon::Texte };
    drop(client.creer_salon(serveur, demande));
    attendre("salon", &a, cx, |e| e.salons_de(serveur, false).count() == 2);
    cx.run_until_parked();
    let saisie = cx.update(|window, cx| window.focused(cx).is_some());
    assert!(saisie, "un champ garde le clavier");

    // Un ami arrive avec un code.
    let demande = protocole::CreationInvitation { utilisations: Some(1), duree_s: None };
    let invitation = cx.foreground_executor().block_test(client.creer_invitation(serveur, demande));
    let code = invitation.expect("invitation").code;
    let (b, cx_b) = ouvrir(&dossier.join("b"), &trousseau_b, cx_b);
    b.update(cx_b, |e, cx| e.aller(Ecran::Bienvenue(Etape::Compte), cx));
    taper(cx_b, &[&adresse, &code, "Second", "", "un mot de passe bien long"]);
    attendre("inscription", &b, cx_b, |e| e.ecran == Ecran::Bienvenue(Etape::Couleur));
    b.update(cx_b, |e, cx| e.aller(Ecran::Texte(general), cx));
    attendre("arrivée", &a, cx, |e| e.membres.len() == 2);
    let (moi_a, moi_b) = (a.read_with(cx, |e, _| e.moi), b.read_with(cx_b, |e, _| e.moi));

    // Le message de l'un arrive chez l'autre.
    let client_b = b.read_with(cx_b, |e, _| e.client.clone().unwrap());
    let envoi = |texte: &str| protocole::EnvoiMessage {
        texte: texte.into(),
        reponse_a: None,
        pieces_jointes: Vec::new(),
        cle: format!("essai-{texte}"),
    };
    drop(client_b.envoyer_message(general, envoi("bonjour")));
    attendre("message", &a, cx, |_| true);
    for _ in 0..100 {
        if textes(&a, cx, general) == ["bonjour"] {
            break;
        }
        attendre("message", &a, cx, |_| true);
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(textes(&a, cx, general), ["bonjour"]);

    // Demande d'ami, acceptée, puis conversation privée.
    drop(client_b.demander_ami("premier"));
    attendre("demande d'ami", &a, cx, |e| {
        e.relations.iter().any(|r| r.avec == moi_b && r.etat == EtatRelation::DemandeRecue)
    });
    drop(client.accepter_ami(moi_b));
    attendre("ami", &b, cx_b, |e| e.amis == [moi_a]);
    drop(client_b.conversation(moi_a));
    attendre("conversation", &a, cx, |e| e.conversation(moi_b).is_some());
    let prive = a.read_with(cx, |e, _| e.conversation(moi_b).unwrap());
    drop(client_b.envoyer_message(prive, envoi("en privé")));
    attendre("message privé non lu", &a, cx, |e| e.non_lus(prive) == 1);
    a.update(cx, |e, cx| e.aller(Ecran::Prive(moi_b), cx));
    cx.run_until_parked();

    // La touche du profil : le nouveau pseudo arrive partout.
    let demande =
        protocole::ModificationProfil { pseudo: Some("Deuxieme".into()), ..Default::default() };
    drop(client_b.modifier_profil(demande));
    attendre("pseudo", &a, cx, |e| e.nom(moi_b) == "Deuxieme");

    // Exclu : le serveur disparaît chez lui.
    drop(client.retirer_membre(serveur, moi_b));
    attendre("exclusion", &b, cx_b, |e| e.serveurs.is_empty() && e.ecran == Ecran::Accueil);

    // Sans LiveKit, l'entrée en vocal se termine par une raison, jamais par une attente sans fin.
    let vocal = a.read_with(cx, |e, _| e.salons_de(serveur, true).next().unwrap().id);
    a.update(cx, |e, cx| e.rejoindre(vocal, cx));
    attendre("vocal", &a, cx, |e| e.avis.is_some() && e.phase().is_none());
    a.update(cx, |e, cx| e.raccrocher(cx));

    // Une seconde ouverture reprend la session.
    drop((b, client_b));
    let (client_c, nouvelles) =
        Client::demarrer_avec(dossier.join("a/cache"), trousseau_a.clone()).unwrap();
    assert!(client_c.session_gardee());
    drop((client_c, nouvelles));

    a.update(cx, |e, cx| e.deconnecter(cx));
    attendre("déconnexion", &a, cx, |e| e.ecran == Ecran::Connexion && e.serveurs.is_empty());
    let _ = std::fs::remove_dir_all(dossier);
}
