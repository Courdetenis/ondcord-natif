use super::*;
use std::{fs, path::PathBuf, time::Duration};

struct Dossier(PathBuf);

impl Drop for Dossier {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn dossier(nom: &str) -> Dossier {
    let d = std::env::temp_dir().join(format!("ondcord-jeux-{}-{nom}", std::process::id()));
    fs::create_dir_all(&d).unwrap();
    Dossier(fs::canonicalize(d).unwrap())
}

fn ecrire(chemin: PathBuf, texte: &str) {
    fs::create_dir_all(chemin.parent().unwrap()).unwrap();
    fs::write(chemin, texte).unwrap();
}

fn vdf_chemin(chemin: &Path) -> String {
    chemin.to_string_lossy().trim_start_matches(r"\\?\").replace('\\', "\\\\")
}

fn manifeste(numero: u32, nom: &str, dossier: &str) -> String {
    format!(
        "\"AppState\"\n{{\n\t\"appid\"\t\t\"{numero}\"\n\t\"name\"\t\t\"{nom}\"\n\t\"installdir\"\t\t\"{dossier}\"\n\t\"UserConfig\" {{ \"language\" \"french\" }}\n}}\n"
    )
}

/// Deux disques, un jeu sur chacun, un outil, et des fichiers abîmés.
fn steam(d: &Dossier) -> Sources {
    let (un, deux) = (d.0.join("un"), d.0.join("deux"));
    let liste = format!(
        "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} \"1\" {{ \"path\" \"{}\" \"apps\" {{ \"20\" \"1\" }} }} \"2\" {{ \"path\" \"{}\" }} }}",
        vdf_chemin(&un),
        vdf_chemin(&deux),
        vdf_chemin(&d.0.join("disque-debranche")),
    );
    ecrire(un.join("steamapps/libraryfolders.vdf"), &liste);
    ecrire(un.join("steamapps/appmanifest_10.acf"), &manifeste(10, "Turbo Colline™", "Turbo"));
    ecrire(un.join("steamapps/appmanifest_11.acf"), &manifeste(11, "Proton 9.0", "Proton 9.0"));
    ecrire(un.join("steamapps/appmanifest_12.acf"), "\"AppState\" { \"appid\" \"12\" \"na");
    ecrire(un.join("steamapps/appmanifest_13.acf"), &manifeste(13, "Évasion", "../../ailleurs"));
    ecrire(un.join("steamapps/appmanifest_14.acf"), "");
    ecrire(deux.join("steamapps/appmanifest_20.acf"), &manifeste(20, "Petite Ferme", "Ferme"));
    Sources { steam: vec![un, d.0.join("absent")], ..Sources::default() }
}

fn programme(pid: u32, chemin: PathBuf, lance_le: i64) -> Programme {
    Programme {
        pid,
        nom: chemin.file_name().unwrap().to_string_lossy().into_owned(),
        chemin: Some(chemin),
        lance_le: Some(lance_le),
        steam: None,
    }
}

fn releve(d: &mut Detecteur, programmes: &[Programme]) -> Vec<(String, i64)> {
    let jeux = d.relever(programmes, &[], &|_| None, 9000);
    jeux.into_iter().map(|j| (j.nom, j.lance_le)).collect()
}

fn nommes(liste: &[(&str, i64)]) -> Vec<(String, i64)> {
    liste.iter().map(|(n, l)| ((*n).to_owned(), *l)).collect()
}

#[test]
fn steam_sur_deux_disques() {
    let d = dossier("steam");
    let mut detecteur = Detecteur::new(steam(&d));
    let commun = |disque: &str, suite: &str| d.0.join(disque).join("steamapps/common").join(suite);
    let turbo = programme(1, commun("un", "Turbo/bin/turbo.exe"), 100);
    let ferme = programme(2, commun("deux", "Ferme/ferme.exe"), 200);
    let autres = [
        programme(3, commun("un", "Turbo/UnityCrashHandler64.exe"), 50),
        programme(4, commun("un", "Proton 9.0/files/bin/wineserver"), 60),
        programme(5, commun("un", "Turbo 2/autre.exe"), 70),
        programme(6, d.0.join("ailleurs/jeu.exe"), 300),
        programme(7, d.0.join("un/steam.exe"), 300),
    ];
    assert_eq!(releve(&mut detecteur, &autres), []);
    let mut tout = autres.to_vec();
    tout.extend([turbo.clone(), ferme.clone()]);
    // Le dernier lancé d'abord.
    let attendu = nommes(&[("Petite Ferme", 200), ("Turbo Colline", 100)]);
    assert_eq!(releve(&mut detecteur, &tout), attendu);

    // Un jeu installé pendant que l'application tourne.
    let neuf = programme(8, commun("un", "Neuf/neuf.exe"), 400);
    assert_eq!(releve(&mut detecteur, &[turbo.clone(), ferme, neuf.clone()]), attendu);
    std::thread::sleep(Duration::from_millis(20));
    ecrire(d.0.join("un/steamapps/appmanifest_15.acf"), &manifeste(15, "Neuf", "Neuf"));
    assert_eq!(releve(&mut detecteur, &[turbo, neuf])[0], ("Neuf".into(), 400));
}

#[test]
fn se_termine_apres_deux_releves() {
    let d = dossier("fin");
    let mut detecteur = Detecteur::new(steam(&d));
    let turbo =
        |pid, heure| [programme(pid, d.0.join("un/steamapps/common/Turbo/turbo.exe"), heure)];
    assert_eq!(releve(&mut detecteur, &turbo(1, 100)), nommes(&[("Turbo Colline", 100)]));
    // Un redémarrage ne le fait pas disparaître, et sa durée repart.
    assert_eq!(releve(&mut detecteur, &[]), nommes(&[("Turbo Colline", 100)]));
    assert_eq!(releve(&mut detecteur, &turbo(2, 500)), nommes(&[("Turbo Colline", 500)]));
    assert_eq!(releve(&mut detecteur, &[]).len(), 1);
    assert_eq!(releve(&mut detecteur, &[]), []);
    // Le même numéro, repris par un autre programme.
    let autre = programme(2, d.0.join("ailleurs/turbo.exe"), 900);
    assert_eq!(releve(&mut detecteur, &[autre]), []);
}

#[test]
fn proton_par_l_environnement() {
    let d = dossier("proton");
    let mut detecteur = Detecteur::new(steam(&d));
    let wine = |pid, nom: &str, fichier: &str, steam| Programme {
        nom: nom.into(),
        steam,
        ..programme(pid, d.0.join("compatibilitytools.d/GE/files/bin").join(fichier), 100)
    };
    let autour = [
        wine(1, "services.exe", "wine64-preloader", Some(10)),
        wine(2, "wineserver", "wineserver", Some(10)),
        // Ouvert depuis le jeu, il lui survit.
        programme(3, "/usr/lib/firefox/firefox".into(), 100),
        wine(4, "turbo.exe", "wine64-preloader", Some(999)),
        wine(5, "turbo.exe", "wine64-preloader", Some(11)),
        wine(6, "turbo.exe", "wine64-preloader", None),
    ];
    assert_eq!(releve(&mut detecteur, &autour), []);
    let jeu = [wine(7, "turbo.exe", "wine64-preloader", Some(10))];
    assert_eq!(releve(&mut detecteur, &jeu), nommes(&[("Turbo Colline", 100)]));
    // Le Proton de Valve est installé comme un jeu, et Steam le connaît comme un outil.
    let mut detecteur = Detecteur::new(steam(&d));
    let valve = d.0.join("un/steamapps/common/Proton 9.0/files/bin/wine64-preloader");
    let jeu = [Programme { nom: "turbo.exe".into(), steam: Some(10), ..programme(8, valve, 100) }];
    assert_eq!(releve(&mut detecteur, &jeu), nommes(&[("Turbo Colline", 100)]));
    detecteur.oublier();
    assert_eq!(releve(&mut detecteur, &[]), []);
}

#[test]
fn manifestes_epic() {
    let d = dossier("epic");
    let lieu = |nom: &str| serde_json::to_string(&d.0.join(nom)).unwrap();
    let item = |fichier: &str, suite: String| {
        ecrire(d.0.join("Manifests").join(fichier), &format!("{{\"FormatVersion\":0,{suite}}}"));
    };
    let jeu = lieu("Mots");
    item(
        "a.item",
        format!(
            "\"AppName\":\"mots\",\"DisplayName\":\"Mots fléchés\",\"InstallLocation\":{jeu},\"AppCategories\":[\"public\",\"games\"],\"MainGameAppName\":\"mots\""
        ),
    );
    item(
        "b.item",
        format!(
            "\"AppName\":\"dlc\",\"DisplayName\":\"Extension\",\"InstallLocation\":{jeu},\"MainGameAppName\":\"mots\""
        ),
    );
    item(
        "c.item",
        format!(
            "\"AppName\":\"UE\",\"DisplayName\":\"Unreal Engine\",\"InstallLocation\":{},\"AppCategories\":[\"engines\"]",
            lieu("UE")
        ),
    );
    item("d.item", "\"AppName\":\"x\"".into());
    ecrire(d.0.join("Manifests/e.item"), "{\"AppName\":");
    ecrire(d.0.join("Manifests/f.txt"), "rien");
    let epic = vec![d.0.join("Manifests"), d.0.join("absent")];
    let mut detecteur = Detecteur::new(Sources { epic, ..Sources::default() });
    let ouverts =
        [programme(1, d.0.join("Mots/mots.exe"), 1), programme(2, d.0.join("UE/UE.exe"), 2)];
    assert_eq!(releve(&mut detecteur, &ouverts), nommes(&[("Mots fléchés", 1)]));
}

#[test]
fn notre_liste() {
    let mut detecteur = Detecteur::new(Sources::default());
    let seul = |nom: &str, chemin: Option<&str>| Programme {
        pid: 1,
        nom: nom.into(),
        chemin: chemin.map(Into::into),
        ..Programme::default()
    };
    let mut voir = |p: Programme| {
        detecteur.ouverts.clear();
        detecteur.examines.clear();
        releve(&mut detecteur, &[p]).pop().map(|(nom, _)| nom)
    };
    // Chemin refusé par l'anti-triche : le nom suffit.
    let valorant = voir(seul("VALORANT-Win64-Shipping.exe", None));
    assert_eq!(valorant.as_deref(), Some("VALORANT"));
    // Nom coupé par Linux.
    assert_eq!(voir(seul("League of Legen", None)).as_deref(), Some("League of Legends"));
    let java = "/home/a/.minecraft/runtime/java-runtime-delta/linux/java/bin/java";
    assert_eq!(voir(seul("java", Some(java))).as_deref(), Some("Minecraft"));
    assert_eq!(voir(seul("java", Some("/usr/lib/jvm/bin/java"))), None);
    assert_eq!(voir(seul("javaw.exe", None)), None);
    assert_eq!(voir(seul("RiotClientServices.exe", None)), None);
}

#[test]
fn heure_refusee() {
    let mut detecteur = Detecteur::new(Sources::default());
    let p = [Programme { pid: 1, nom: "Overwatch.exe".into(), ..Programme::default() }];
    let mut heure = |t| detecteur.relever(&p, &[], &|_| None, t)[0].lance_le;
    assert_eq!((heure(1000), heure(2000)), (1000, 1000));
}

#[test]
fn ajoute_a_la_main() {
    let d = dossier("ajout");
    let mut detecteur = Detecteur::new(steam(&d));
    let chemin = d.0.join("Vieux/VieuxChateau.exe");
    let p = [programme(1, chemin.clone(), 5)];
    assert_eq!(releve(&mut detecteur, &p), []);
    let ajoutes = [vdf_chemin(&chemin).replace("\\\\", "\\")];
    let jeu = detecteur.relever(&p, &ajoutes, &|_| Some("Vieux Château".into()), 9000);
    assert_eq!((jeu[0].nom.as_str(), jeu[0].origine), ("Vieux Château", Origine::Ajoute));
    assert_eq!(jeu[0].id, id_ajoute(&ajoutes[0]));
    // Retiré de la liste : il n'est plus reconnu, et finit comme les autres.
    releve(&mut detecteur, &p);
    assert_eq!(releve(&mut detecteur, &p), []);
}

#[test]
fn liste_de_windows() {
    let mut detecteur = Detecteur::new(Sources::default());
    let racine = if cfg!(windows) { "C:/" } else { "/c:/" };
    let jeux = ["Jeux/Grand Huit/Binaries/Win64/GH-Win64-Shipping.exe", "Apps/chrome.exe"];
    let chemins = jeux.map(|j| PathBuf::from(format!("{racine}{j}")));
    detecteur.bibliotheque.windows = chemins.iter().map(|c| normal(c)).collect();
    let p = [programme(1, chemins[0].clone(), 1), programme(2, chemins[1].clone(), 2)];
    assert_eq!(releve(&mut detecteur, &p), nommes(&[("Grand Huit", 1)]));
    detecteur.examines.clear();
    let inscrit = detecteur.relever(&p, &[], &|_| Some("Grand Huit® II".into()), 9);
    assert_eq!(inscrit[0].nom, "Grand Huit II");
    detecteur.examines.clear();
    let vague = detecteur.relever(&p, &[], &|_| Some("BootstrapPackagedGame".into()), 9);
    assert_eq!(vague[0].nom, "Grand Huit");
}

#[test]
fn noms() {
    assert_eq!(nom_propre("  Tom’s\u{0}  Jeu® \n"), "Tom’s Jeu");
    assert_eq!(nom_propre(&"é".repeat(300)).chars().count(), NOM_MAX);
    assert_eq!(nom_du_programme(Path::new("/x/grue64"), &|_| None), "grue64");
    for personnel in [
        "/Program Files/Binaries/x.exe",
        "/Users/Prénom Nom/Games/x.exe",
        "/Users/Prénom Nom/x.exe",
        "/home/prenom/projet/target/release/x",
    ] {
        assert_eq!(nom_du_dossier(Path::new(personnel)), None, "{personnel}");
    }
    let range = Path::new("/Users/Prénom Nom/Games/Grand Huit/bin/x.exe");
    assert_eq!(nom_du_dossier(range).as_deref(), Some("Grand Huit"));
    let store = |v| sans_version(&format!("c:/windowsapps/editeur.jeu_{v}_x64__8wek/jeu_2.exe"));
    assert_eq!(store("1.2.3.0"), store("1.3.0.0"));
    assert!(store("1.2.3.0").ends_with("editeur.jeu_x64__8wek/jeu_2.exe"));
}

/// Ce que ce PC a d'installé, sans rien lancer. Les noms restent sur l'écran de la personne.
#[test]
#[ignore = "lit les vrais lanceurs de ce PC"]
fn sur_ce_pc() {
    let mut b = Bibliotheque::new(Sources::du_systeme());
    let debut = std::time::Instant::now();
    b.relire();
    let premiere = debut.elapsed();
    let debut = std::time::Instant::now();
    b.relire();
    eprintln!("{b:#?}\npremière lecture {premiere:?}, suivante {:?}", debut.elapsed());
}
