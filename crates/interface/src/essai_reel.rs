//! Parcours complet contre un vrai serveur : l'application est pilotée au clavier, sans fenêtre.
//!
//! Se lance par `crates/interface/essai-reel.sh`, qui prépare le serveur, LiveKit et un PipeWire
//! sans matériel : aucun micro n'est ouvert et rien ne s'entend.

use std::{
    collections::HashMap,
    env,
    path::Path,
    process::{Child, Command},
    sync::{Arc, Mutex},
    time::Duration,
};

use client_reseau::{Client, Liaison, Trousseau};
use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext, base::Root};
use protocole::{EtatRelation, GenreSalon, Role};

use crate::{
    appel::{Phase, raccrocher_et_attendre},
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

/// Le binaire du serveur, réglé par le script. S'arrête avec l'essai, réussi ou non.
struct Serveur(Child);

impl Serveur {
    fn lancer() -> Self {
        let binaire = env::var("ONDCORD_SERVEUR").expect("ONDCORD_SERVEUR");
        let serveur = Self(Command::new(binaire).spawn().unwrap());
        std::thread::sleep(Duration::from_secs(1));
        serveur
    }
}

impl Drop for Serveur {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Écrit dans le champ du salon ouvert, puis Entrée.
fn ecrire(cx: &mut VisualTestContext, texte: &str) {
    cx.run_until_parked();
    let taille = cx.update(|window, _| window.viewport_size());
    let champ = gpui_kit::point(taille.width / 2., taille.height - gpui_kit::px(48.));
    cx.simulate_click(champ, Default::default());
    cx.simulate_input(texte);
    cx.simulate_keystrokes("enter");
}

#[track_caller]
fn attendre_message(
    etat: &Entity<Etat>,
    cx: &mut VisualTestContext,
    salon: protocole::IdSalon,
    voulus: &[&str],
) {
    for _ in 0..500 {
        cx.run_until_parked();
        if textes(etat, cx, salon) == voulus {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
        cx.executor().advance_clock(Duration::from_millis(20));
    }
    panic!("messages : {:?} au lieu de {voulus:?}", textes(etat, cx, salon));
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
    let mut serveur = Serveur::lancer();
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
    let (id, general) = a.read_with(cx, |e, _| {
        assert_eq!(e.salons_de(e.serveur, true).count(), 1);
        assert_eq!(e.role(e.serveur, e.moi), Some(Role::Proprietaire));
        let Ecran::Texte(salon) = e.ecran else { unreachable!() };
        (e.serveur, salon)
    });
    let demande = protocole::CreationSalon { nom: "clips".into(), genre: GenreSalon::Texte };
    drop(client.creer_salon(id, demande));
    attendre("salon", &a, cx, |e| e.salons_de(id, false).count() == 2);
    // Un ami arrive avec un code.
    let demande = protocole::CreationInvitation { utilisations: Some(1), duree_s: None };
    let invitation = cx.foreground_executor().block_test(client.creer_invitation(id, demande));
    let code = invitation.expect("invitation").code;
    let (b, cx_b) = ouvrir(&dossier.join("b"), &trousseau_b, cx_b);
    b.update(cx_b, |e, cx| e.aller(Ecran::Bienvenue(Etape::Compte), cx));
    taper(cx_b, &[&adresse, &code, "Second", "", "un mot de passe bien long"]);
    attendre("inscription", &b, cx_b, |e| e.ecran == Ecran::Bienvenue(Etape::Couleur));
    b.update(cx_b, |e, cx| e.aller(Ecran::Texte(general), cx));
    attendre("arrivée", &a, cx, |e| e.membres.len() == 2);
    let (moi_a, moi_b) = (a.read_with(cx, |e, _| e.moi), b.read_with(cx_b, |e, _| e.moi));

    // Chacun écrit dans le champ, l'autre reçoit.
    let client_b = b.read_with(cx_b, |e, _| e.client.clone().unwrap());
    ecrire(cx, "bonjour");
    attendre_message(&b, cx_b, general, &["bonjour"]);
    ecrire(cx_b, "salut");
    attendre_message(&a, cx, general, &["bonjour", "salut"]);

    // Les deux en vocal : chacun voit l'autre, puis son micro coupé.
    let vocal = a.read_with(cx, |e, _| e.salons_de(id, true).next().unwrap().id);
    a.update(cx, |e, cx| e.rejoindre(vocal, cx));
    attendre("entrée en vocal", &a, cx, |e| e.phase() == Some(Phase::Dedans));
    b.update(cx_b, |e, cx| e.rejoindre(vocal, cx));
    attendre("second en vocal", &b, cx_b, |e| e.phase() == Some(Phase::Dedans));
    attendre("présences", &a, cx, |e| e.presents_dans(vocal).count() == 2);
    b.update(cx_b, |e, cx| e.couper_casque(cx));
    attendre("micro coupé", &a, cx, |e| {
        e.presents_dans(vocal).any(|p| p.id == moi_b && p.micro_coupe)
    });

    // Le serveur s'arrête puis revient : l'appel tient, et ce qui a été écrit entre-temps arrive.
    drop(serveur);
    attendre("coupure", &a, cx, |e| e.liaison == Some(Liaison::Reconnexion));
    assert_eq!(a.read_with(cx, |e, _| e.phase()), Some(Phase::Dedans));
    serveur = Serveur::lancer();
    attendre("reprise", &a, cx, |e| e.liaison == Some(Liaison::EnLigne));
    attendre("reprise du second", &b, cx_b, |e| e.liaison == Some(Liaison::EnLigne));
    b.update(cx_b, |e, cx| e.aller(Ecran::Texte(general), cx));
    ecrire(cx_b, "me revoilà");
    attendre_message(&a, cx, general, &["bonjour", "salut", "me revoilà"]);
    assert_eq!(a.read_with(cx, |e, _| e.presents_dans(vocal).count()), 2);
    // Quitter l'application raccroche pour de bon : l'horloge d'essai n'avance pas, donc la fin
    // vient bien du salon et pas du délai.
    let debut = std::time::Instant::now();
    let fin = cx_b.update(|_, cx| raccrocher_et_attendre(&b, cx));
    while !fin.is_ready() {
        assert!(debut.elapsed() < Duration::from_secs(5), "le salon ne se quitte pas");
        std::thread::sleep(Duration::from_millis(5));
        cx_b.run_until_parked();
    }
    println!("salon quitté en {:?}", debut.elapsed());
    b.update(cx_b, |e, cx| e.raccrocher(cx));
    attendre("départ du second", &a, cx, |e| e.presents_dans(vocal).count() == 1);
    a.update(cx, |e, cx| e.raccrocher(cx));
    attendre("départ", &b, cx_b, |e| e.presents_dans(vocal).count() == 0);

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
    b.update(cx_b, |e, cx| e.aller(Ecran::Prive(moi_a), cx));
    ecrire(cx_b, "en privé");
    attendre("message privé non lu", &a, cx, |e| e.non_lus(prive) == 1);
    a.update(cx, |e, cx| e.aller(Ecran::Prive(moi_b), cx));
    attendre_message(&a, cx, prive, &["en privé"]);

    // Le nouveau pseudo arrive partout.
    let demande =
        protocole::ModificationProfil { pseudo: Some("Deuxieme".into()), ..Default::default() };
    drop(client_b.modifier_profil(demande));
    attendre("pseudo", &a, cx, |e| e.nom(moi_b) == "Deuxieme");

    // Exclu : le serveur disparaît chez lui.
    b.update(cx_b, |e, cx| e.aller(Ecran::Texte(general), cx));
    drop(client.retirer_membre(id, moi_b));
    attendre("exclusion", &b, cx_b, |e| e.serveurs.is_empty() && e.ecran == Ecran::Accueil);

    // La session gardée rouvre directement à l'intérieur ; une déconnexion l'efface.
    let (rouverte, cx_b) = ouvrir(&dossier.join("b"), &trousseau_b, cx_b);
    attendre("réouverture", &rouverte, cx_b, |e| e.moi == moi_b && e.ecran == Ecran::Accueil);

    a.update(cx, |e, cx| e.deconnecter(cx));
    attendre("déconnexion", &a, cx, |e| e.ecran == Ecran::Connexion && e.serveurs.is_empty());
    attendre("session effacée", &a, cx, |_| trousseau_a.0.lock().unwrap().is_empty());
    drop(serveur);
    let _ = std::fs::remove_dir_all(dossier);
}
