//! Le logiciel des essais de la porte 1 : une fenêtre qui lance les prototypes à la place des
//! commandes. Les programmes sont cherchés à côté de celui-ci.

use std::{
    collections::HashMap,
    fs::File,
    io::{BufRead as _, BufReader, Read, Write as _},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context as _, Result, bail};
use gpui_kit::{base::input::InputState, prelude::*, *};
use interface::{
    Ressources,
    composants::{BarreTitre, Bouton, Champ, Typo as _, racine},
    jetons::{RAYON_CONTROLE, TEXTE_SECONDAIRE, TITRE_18, TITRE_20, e},
    theme::{self, couleurs},
};

const LIGNES: usize = 200;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Genre {
    Voix,
    Partage,
    Vue,
    Sources,
}

enum Nouvelle {
    Ligne(Genre, String),
    Fini(Genre, u32),
}

/// Jamais affiché ni écrit : d'où l'absence de `Debug`.
#[derive(serde::Deserialize)]
struct Acces {
    url: String,
    jeton: String,
}

struct Lance {
    enfant: Child,
    numero: u32,
}

impl Drop for Lance {
    fn drop(&mut self) {
        let _ = self.enfant.kill();
        let _ = self.enfant.wait();
    }
}

struct Essais {
    adresse: Entity<InputState>,
    code: Entity<InputState>,
    etat: SharedString,
    erreur: bool,
    occupe: bool,
    connecte: bool,
    facon_b: bool,
    lances: HashMap<Genre, Lance>,
    numero: u32,
    sources: Vec<(String, SharedString)>,
    lignes: Vec<SharedString>,
    dossier: PathBuf,
    journal: Arc<Mutex<File>>,
    nouvelles: async_channel::Sender<Nouvelle>,
}

pub fn lancer() -> Result<()> {
    let ici = std::env::current_exe()?;
    let ici = ici.parent().context("dossier du programme introuvable")?;
    let date = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let dossier = ici.join("journaux").join(date.to_string());
    std::fs::create_dir_all(&dossier)
        .with_context(|| format!("création de {}", dossier.display()))?;
    let journal = Arc::new(Mutex::new(File::create(dossier.join("journal.txt"))?));
    let secours = journal.clone();
    let ancienne = std::fs::read_to_string(ici.join("adresse.txt")).unwrap_or_default();

    gpui_kit::application().with_assets(Ressources).run(move |cx| {
        if let Err(erreur) = interface::initialiser(cx) {
            eprintln!("démarrage impossible : {erreur}");
            return cx.quit();
        }
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(760.), px(820.)), cx)),
            app_id: Some("ondcord-essais".into()),
            ..Default::default()
        };
        let fenetre = gpui_kit::open_window(options, cx, move |window, cx| {
            window.set_window_title("OndCord, essais");
            theme::suivre_systeme(window, cx);
            let essais = cx.new(|cx| Essais::new(ancienne.trim(), dossier, journal, window, cx));
            let fermes = essais.clone();
            window.on_window_should_close(cx, move |_, cx| {
                fermes.update(cx, |essais, _| essais.fermer());
                true
            });
            essais
        });
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.spawn(async move |cx| {
            if let Err(erreur) = fenetre.await {
                eprintln!("fenêtre impossible : {erreur:#}");
                // Sous Windows, personne ne voit la sortie d'erreur.
                let mut secours = secours.lock().unwrap_or_else(PoisonError::into_inner);
                let _ = writeln!(secours, "fenêtre impossible : {erreur:#}");
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    Ok(())
}

impl Essais {
    fn new(
        adresse: &str,
        dossier: PathBuf,
        journal: Arc<Mutex<File>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (nouvelles, recues) = async_channel::unbounded();
        cx.spawn(async move |essais, cx| {
            while let Ok(nouvelle) = recues.recv().await {
                if essais.update(cx, |essais, cx| essais.apprendre(nouvelle, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let adresse = adresse.to_owned();
        Self {
            adresse: cx.new(|cx| {
                InputState::new(window, cx).placeholder("nom.duckdns.org").default_value(adresse)
            }),
            code: cx.new(|cx| InputState::new(window, cx).placeholder("Code d'accès").masked(true)),
            etat: "Entre l'adresse du serveur et le code d'accès.".into(),
            erreur: false,
            occupe: false,
            connecte: false,
            facon_b: true,
            lances: HashMap::new(),
            numero: 0,
            sources: Vec::new(),
            lignes: Vec::new(),
            dossier,
            journal,
            nouvelles,
        }
    }

    /// Aucun programme ne survit à la fenêtre. Le vocal a deux secondes pour finir ses fichiers.
    fn fermer(&mut self) {
        self.ecrire_voix("q");
        if let Some(voix) = self.lances.get_mut(&Genre::Voix) {
            for _ in 0..40 {
                if !matches!(voix.enfant.try_wait(), Ok(None)) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        self.lances.clear();
    }

    fn dire(&mut self, texte: impl Into<SharedString>, erreur: bool, cx: &mut Context<Self>) {
        self.etat = texte.into();
        self.erreur = erreur;
        cx.notify();
    }

    /// Le message simple en haut, la cause technique dans le journal.
    fn echouer(&mut self, erreur: &anyhow::Error, cx: &mut Context<Self>) {
        let detail = format!("Erreur : {erreur:#}");
        let mut journal = self.journal.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = writeln!(journal, "{detail}");
        drop(journal);
        self.lignes.push(detail.into());
        self.dire(erreur.to_string(), true, cx);
    }

    fn apprendre(&mut self, nouvelle: Nouvelle, cx: &mut Context<Self>) {
        match nouvelle {
            Nouvelle::Ligne(Genre::Sources, ligne) => self.sources.extend(source(&ligne)),
            Nouvelle::Ligne(genre, ligne) => {
                if self.lignes.len() == LIGNES {
                    self.lignes.remove(0);
                }
                self.lignes.push(format!("{genre:?} : {ligne}").into());
            }
            Nouvelle::Fini(genre, numero) => {
                // Un ancien programme peut finir après le lancement du suivant.
                if self.lances.get(&genre).is_none_or(|l| l.numero != numero) {
                    return;
                }
                let Some(mut lance) = self.lances.remove(&genre) else { return };
                let reussi = lance.enfant.wait().is_ok_and(|statut| statut.success());
                match genre {
                    Genre::Vue => self.entendre_partage(),
                    Genre::Sources if self.sources.is_empty() => {
                        self.dire("Aucun écran ni aucune fenêtre trouvés.", true, cx);
                    }
                    Genre::Sources => self.dire("Choisis ce que tu partages.", false, cx),
                    _ => {}
                }
                if !reussi {
                    self.dire(
                        format!("{genre:?} s'est arrêté sur une erreur, voir le journal en bas."),
                        true,
                        cx,
                    );
                }
            }
        }
        cx.notify();
    }

    /// Demande un accès neuf au serveur, puis fait la suite sur le fil de l'interface.
    fn avec_acces(
        &mut self,
        cx: &mut Context<Self>,
        suite: impl FnOnce(&mut Self, Acces, &mut Context<Self>) -> Result<()> + 'static,
    ) {
        if self.occupe {
            return;
        }
        let code = self.code.read(cx).value().trim().to_owned();
        let adresse = match adresse(&self.adresse.read(cx).value()) {
            Ok(adresse) if !code.is_empty() => adresse,
            Ok(_) => return self.dire("Entre le code d'accès.", true, cx),
            Err(erreur) => return self.dire(erreur.to_string(), true, cx),
        };
        self.occupe = true;
        self.dire("Connexion au serveur…", false, cx);
        let demande = cx.background_executor().spawn({
            let adresse = adresse.clone();
            async move { demander(&adresse, &code) }
        });
        cx.spawn(async move |essais, cx| {
            let reponse = demande.await;
            let _ = essais.update(cx, |essais, cx| {
                essais.occupe = false;
                match reponse.and_then(|acces| suite(essais, acces, cx)) {
                    Ok(()) => {
                        essais.connecte = true;
                        if let Ok(ici) = std::env::current_exe() {
                            // Confort : sans ce fichier, l'adresse se retape.
                            let _ = std::fs::write(ici.with_file_name("adresse.txt"), &adresse);
                        }
                    }
                    Err(erreur) => essais.echouer(&erreur, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn demarrer(
        &mut self,
        genre: Genre,
        mut commande: Command,
        acces: Option<Acces>,
    ) -> Result<()> {
        commande
            .current_dir(&self.dossier)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(acces) = acces {
            // Chaque prototype a son nom de variable.
            commande.env("LIVEKIT_URL", &acces.url);
            for nom in ["LIVEKIT_JETON", "LIVEKIT_TOKEN", "ONDCORD_JETON"] {
                commande.env(nom, &acces.jeton);
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            commande.creation_flags(CREATE_NO_WINDOW);
        }
        let mut enfant = commande.spawn().with_context(|| {
            format!("lancement de {}", commande.get_program().to_string_lossy())
        })?;
        self.numero += 1;
        let numero = self.numero;
        let sortie = enfant.stdout.take().context("sortie absente")?;
        let erreurs = enfant.stderr.take().context("sortie d'erreur absente")?;
        let second = self.lire(genre, erreurs);
        let premier = self.lire(genre, sortie);
        let nouvelles = self.nouvelles.clone();
        std::thread::spawn(move || {
            let _ = (premier.join(), second.join());
            let _ = nouvelles.send_blocking(Nouvelle::Fini(genre, numero));
        });
        self.lances.insert(genre, Lance { enfant, numero });
        Ok(())
    }

    fn lire(&self, genre: Genre, tuyau: impl Read + Send + 'static) -> std::thread::JoinHandle<()> {
        let (nouvelles, journal) = (self.nouvelles.clone(), self.journal.clone());
        std::thread::spawn(move || {
            for ligne in BufReader::new(tuyau).split(b'\n').map_while(Result::ok) {
                let ligne = String::from_utf8_lossy(&ligne).trim_end().to_owned();
                // Les titres des fenêtres ouvertes ne vont pas dans le journal.
                if genre != Genre::Sources {
                    let mut journal = journal.lock().unwrap_or_else(PoisonError::into_inner);
                    let _ = writeln!(journal, "{genre:?} : {ligne}");
                }
                if nouvelles.send_blocking(Nouvelle::Ligne(genre, ligne)).is_err() {
                    break;
                }
            }
        })
    }

    fn connecter(&mut self, cx: &mut Context<Self>) {
        self.avec_acces(cx, |essais, _, cx| {
            essais.dire("Serveur trouvé, code accepté.", false, cx);
            Ok(())
        });
    }

    fn voix(&mut self, cx: &mut Context<Self>) {
        if self.lances.contains_key(&Genre::Voix) {
            // `q` laisse finir les enregistrements ; la fin arrive par `Nouvelle::Fini`.
            self.ecrire_voix("q");
            return self.dire("Sortie du vocal…", false, cx);
        }
        self.avec_acces(cx, |essais, acces, cx| {
            let facon = if essais.facon_b { "b" } else { "a" };
            let mut commande = programme("proto-audio")?;
            commande
                // L'identité vient du jeton, mais l'option est obligatoire.
                .args([
                    "appel",
                    "--identite",
                    "essai",
                    "--url",
                    &acces.url,
                    "--facon",
                    facon,
                    "--sans-temoin",
                    "--dossier",
                ])
                .arg(format!("voix-{facon}-{}", essais.numero));
            essais.demarrer(Genre::Voix, commande, Some(acces))?;
            essais.entendre_partage();
            essais.dire("Dans le vocal.", false, cx);
            Ok(())
        });
    }

    fn ecrire_voix(&mut self, mot: &str) {
        if let Some(entree) =
            self.lances.get_mut(&Genre::Voix).and_then(|l| l.enfant.stdin.as_mut())
        {
            let _ = writeln!(entree, "{mot}");
        }
    }

    /// Le son du jeu ne s'entend que pendant qu'on regarde : celui qui partage ne se réentend pas.
    fn entendre_partage(&mut self) {
        let mot = if self.lances.contains_key(&Genre::Vue) { "p1" } else { "p0" };
        self.ecrire_voix(mot);
    }

    fn choisir_partage(&mut self, cx: &mut Context<Self>) {
        if self.lances.remove(&Genre::Partage).is_some() {
            return self.dire("Partage arrêté.", false, cx);
        }
        if cfg!(windows) {
            self.sources.clear();
            let resultat = programme("proto-capture-windows").and_then(|mut commande| {
                commande.arg("lister");
                self.demarrer(Genre::Sources, commande, None)
            });
            if let Err(erreur) = resultat {
                self.echouer(&erreur, cx);
            }
        } else {
            self.partager(None, cx);
        }
    }

    fn partager(&mut self, source: Option<String>, cx: &mut Context<Self>) {
        self.sources.clear();
        self.avec_acces(cx, move |essais, acces, cx| {
            let commande = match source {
                // KDE demande lui-même quoi partager.
                None => {
                    let mut commande = programme("proto-capture-linux")?;
                    commande.args(["partager", "--avec-son"]);
                    commande
                }
                Some(source) => {
                    let mut commande = programme("proto-capture-windows")?;
                    let son = if source.starts_with("fenetre:") { "jeu" } else { "tout" };
                    // Trois heures : l'arrêt se fait par le bouton.
                    commande.args(["partager", "--url", &acces.url, "--duree", "10800"]);
                    commande.args(["--source", &source, "--son", son]);
                    if son == "tout" {
                        // Écarte aussi le programme des voix, lancé par cette fenêtre.
                        commande.args(["--sauf", &std::process::id().to_string()]);
                    }
                    commande
                }
            };
            essais.demarrer(Genre::Partage, commande, Some(acces))?;
            essais.dire("Partage lancé.", false, cx);
            Ok(())
        });
    }

    fn regarder(&mut self, cx: &mut Context<Self>) {
        if self.lances.remove(&Genre::Vue).is_some() {
            self.entendre_partage();
            return self.dire("Partage fermé.", false, cx);
        }
        self.avec_acces(cx, |essais, acces, cx| {
            let mut commande = Command::new(std::env::current_exe()?);
            commande.arg("regarder");
            essais.demarrer(Genre::Vue, commande, Some(acces))?;
            essais.entendre_partage();
            let texte = if essais.lances.contains_key(&Genre::Voix) {
                "La vidéo s'ouvre dans une autre fenêtre."
            } else {
                "La vidéo s'ouvre dans une autre fenêtre. Entre dans le vocal pour entendre le jeu."
            };
            essais.dire(texte, false, cx);
            Ok(())
        });
    }
}

fn programme(nom: &str) -> Result<Command> {
    let chemin =
        std::env::current_exe()?.with_file_name(format!("{nom}{}", std::env::consts::EXE_SUFFIX));
    if !chemin.is_file() {
        bail!("{nom} manque : décompresse tout le dossier avant de lancer OndCord");
    }
    Ok(Command::new(chemin))
}

/// Le code ne part jamais en clair, sauf vers ce PC.
fn adresse(texte: &str) -> Result<String> {
    let texte = texte.trim().trim_end_matches('/');
    if texte.is_empty() {
        bail!("Entre l'adresse du serveur.");
    }
    if let Some(hote) = texte.strip_prefix("http://") {
        let hote = hote.split([':', '/']).next().unwrap_or_default();
        if !matches!(hote, "127.0.0.1" | "localhost") {
            bail!("L'adresse doit commencer par https://");
        }
        return Ok(texte.into());
    }
    Ok(format!("https://{}", texte.trim_start_matches("https://")))
}

fn demander(adresse: &str, code: &str) -> Result<Acces> {
    let reponse = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        // Une redirection emporterait le code ailleurs.
        .redirect(reqwest::redirect::Policy::none())
        .build()?
        .post(format!("{adresse}/api/v1/salons/1/vocal"))
        .bearer_auth(code)
        .send()
        .context("Le serveur ne répond pas. Vérifie l'adresse.")?;
    match reponse.status().as_u16() {
        200 => reponse.json().context("Réponse du serveur illisible"),
        401 | 403 => bail!("Code d'accès refusé."),
        429 => bail!("Trop d'essais, attends une minute."),
        autre => bail!("Le serveur répond {autre}. L'adresse est-elle la bonne ?"),
    }
}

/// Une ligne de `proto-capture-windows lister` : ce qu'il faut lui redonner, et le texte à montrer.
fn source(ligne: &str) -> Option<(String, SharedString)> {
    if let Some(reste) = ligne.split_once("Écran ").map(|(_, reste)| reste) {
        let (numero, detail) = reste.split_once(" : ")?;
        let numero: u32 = numero.parse().ok()?;
        return Some((
            format!("ecran:{numero}"),
            format!("Écran {} : {detail}", numero + 1).into(),
        ));
    }
    let mut parties = ligne.splitn(3, " | ");
    let poignee = parties.next().filter(|p| p.starts_with("fenetre:0x"))?;
    let titre = parties.nth(1)?;
    Some((poignee.into(), titre.to_owned().into()))
}

impl Render for Essais {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let actif = |genre| self.lances.contains_key(&genre);
        let (voix, partage, vue) = (actif(Genre::Voix), actif(Genre::Partage), actif(Genre::Vue));
        let attente = self.occupe || !self.connecte;
        let bloc = |titre: &'static str, aide: SharedString| {
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap(e(2.))
                .p(e(4.))
                .rounded(RAYON_CONTROLE)
                .bg(c.b2)
                .child(div().titre(TITRE_18).child(titre))
                .child(div().taille(TEXTE_SECONDAIRE).text_color(c.secondaire).child(aide))
        };
        let rang = || div().flex().flex_wrap().gap(e(2.)).items_center();

        let connexion = bloc(
            "1. Serveur",
            "L'adresse donnée par l'installation du NAS, et le code d'accès. Le code n'est pas gardé."
                .into(),
        )
        .child(Champ::new(&self.adresse))
        .child(Champ::new(&self.code))
        .child(
            rang()
                .child(
                    Bouton::new("connecter", "Se connecter")
                        .principal()
                        .desactive(self.occupe)
                        .on_click(cx.listener(|essais, _, _, cx| essais.connecter(cx))),
                )
                .child(Bouton::new("page", "Tester la connexion dans le navigateur").on_click(
                    cx.listener(|essais, _, _, cx| match adresse(&essais.adresse.read(cx).value()) {
                        Ok(adresse) => cx.open_url(&adresse),
                        Err(erreur) => essais.dire(erreur.to_string(), true, cx),
                    }),
                )),
        );

        let vocal = bloc(
            "2. Vocal",
            "Tes amis t'entendent en direct. Pour comparer les anti-écho, ton micro et le son de ton \
             PC sont aussi enregistrés, sur ce PC seulement."
                .into(),
        )
        .child(
            rang()
                .child(
                    Bouton::new("voix", if voix { "Quitter le vocal" } else { "Entrer en vocal" })
                        .principal()
                        .desactive(!voix && attente)
                        .on_click(cx.listener(|essais, _, _, cx| essais.voix(cx))),
                )
                .child(
                    Bouton::new(
                        "facon",
                        if self.facon_b { "Anti-écho : OndCord" } else { "Anti-écho : LiveKit" },
                    )
                    .desactive(voix)
                    .on_click(cx.listener(|essais, _, _, cx| {
                        essais.facon_b = !essais.facon_b;
                        cx.notify();
                    })),
                ),
        );

        let ecran = bloc(
            "3. Partage d'écran",
            "1080p à 60 images par seconde, avec le son du jeu et sans vos voix.".into(),
        )
        .child(
            rang()
                .child(
                    Bouton::new(
                        "partage",
                        if partage { "Arrêter le partage" } else { "Partager mon écran" },
                    )
                    .desactive(!partage && attente)
                    .on_click(cx.listener(|essais, _, _, cx| essais.choisir_partage(cx))),
                )
                .child(
                    Bouton::new("vue", if vue { "Fermer la vidéo" } else { "Regarder un partage" })
                        .desactive(!vue && attente)
                        .on_click(cx.listener(|essais, _, _, cx| essais.regarder(cx))),
                ),
        )
        .children(self.sources.iter().enumerate().map(|(i, (source, nom))| {
            let source = source.clone();
            Bouton::new(("source", i), nom.clone()).on_click(cx.listener(
                move |essais, _, _, cx| {
                    essais.partager(Some(source.clone()), cx);
                },
            ))
        }));

        let journal =
            bloc("Journal", "Le dossier contient ce texte et les enregistrements.".into())
                .child(rang().child(Bouton::new("dossier", "Ouvrir le dossier").on_click(
                    cx.listener(|essais, _, _, cx| {
                        cx.reveal_path(&essais.dossier.join("journal.txt"))
                    }),
                )))
                .children(self.lignes.iter().rev().take(12).rev().map(|ligne| {
                    div().taille(TEXTE_SECONDAIRE).text_color(c.discret).child(ligne.clone())
                }));

        racine(cx).size_full().flex().flex_col().bg(c.b1).child(BarreTitre).child(
            div()
                .id("essais")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(e(3.))
                .p(e(5.))
                .child(div().titre(TITRE_20).child("Essais d'OndCord"))
                .child(
                    div()
                        // Place pour deux lignes : les boutons ne bougent pas sous la souris.
                        .h(px(44.))
                        .text_color(if self.erreur { c.danger } else { c.secondaire })
                        .child(self.etat.clone()),
                )
                .child(connexion)
                .child(vocal)
                .child(ecran)
                .child(journal),
        )
    }
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn le_code_ne_part_pas_en_clair() {
        assert_eq!(adresse(" nom.duckdns.org/ ").unwrap(), "https://nom.duckdns.org");
        assert_eq!(adresse("https://a.fr").unwrap(), "https://a.fr");
        assert_eq!(adresse("http://127.0.0.1:8080").unwrap(), "http://127.0.0.1:8080");
        for refus in ["", "http://a.fr", "http://127.0.0.1.a.fr", "http://localhost@a.fr"] {
            assert!(adresse(refus).is_err(), "{refus}");
        }
    }

    #[test]
    fn lit_les_ecrans_et_les_fenetres() {
        let lue = source("Écran 0 : 2560 x 1440 à 60 Hz, carte 0, principal").unwrap();
        assert_eq!(lue.0, "ecran:0");
        let lue = source("fenetre:0x1a2b | processus 42 | Un jeu | niveau 2").unwrap();
        assert_eq!((lue.0.as_str(), lue.1.as_ref()), ("fenetre:0x1a2b", "Un jeu | niveau 2"));
        assert!(source("Encodeur : NVIDIA, sur RTX").is_none());
    }
}
