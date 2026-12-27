//! Un serveur minuscule pour les essais sans fenêtre : il connecte tout le monde, puis répond ce
//! que l'essai a prévu. Pas de WebSocket : les événements passent par `branchement`.

use std::{
    collections::HashMap,
    env, fs,
    io::{BufRead as _, BufReader, Read as _, Write as _},
    net::TcpListener,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use client_reseau::{Client, Trousseau};
use gpui_kit::{
    AppContext as _, Context, HeadlessAppContext, Modifiers, MouseButton, MouseDownEvent,
    MouseUpEvent, PlatformInput, VisualTestContext, base::Root, point, px, size,
};
use protocole::{
    Ambiance, CodeErreur, Connexion, Erreur, IdUtilisateur, Secret, Session, Utilisateur,
};

use crate::{application::Application, etat::Etat, theme};

#[derive(Default)]
pub(crate) struct EnMemoire(pub Mutex<HashMap<String, String>>);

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

/// Méthode et chemin avec ses paramètres, corps ; statut et corps de la réponse.
type Reponses = dyn Fn(&str, &[u8]) -> (u16, Vec<u8>) + Send + Sync;

pub(crate) struct FauxServeur {
    pub client: Client,
    /// « GET /gifs?page=1 », dans l'ordre d'arrivée.
    pub demandes: Arc<Mutex<Vec<String>>>,
    dossier: PathBuf,
}

impl FauxServeur {
    /// Rend un client déjà connecté comme `moi`.
    pub fn connecte(
        moi: Utilisateur,
        reponses: impl Fn(&str, &[u8]) -> (u16, Vec<u8>) + Send + Sync + 'static,
    ) -> Self {
        static NUMERO: AtomicUsize = AtomicUsize::new(0);
        let ecoute = TcpListener::bind("127.0.0.1:0").unwrap();
        let adresse = ecoute.local_addr().unwrap().to_string();
        let demandes = Arc::<Mutex<Vec<String>>>::default();
        let session = Session { jeton: Secret("essai".into()), utilisateur: moi };
        let session = serde_json::to_vec(&session).unwrap();
        let (notees, reponses): (_, Arc<Reponses>) = (demandes.clone(), Arc::new(reponses));
        std::thread::spawn(move || {
            for flux in ecoute.incoming().map_while(Result::ok) {
                let (session, notees, reponses) =
                    (session.clone(), notees.clone(), reponses.clone());
                std::thread::spawn(move || {
                    let mut lecteur = BufReader::new(flux);
                    let mut ligne = String::new();
                    if lecteur.read_line(&mut ligne).is_err() {
                        return;
                    }
                    let mut taille = 0;
                    loop {
                        let mut entete = String::new();
                        if lecteur.read_line(&mut entete).is_err() || entete.trim().is_empty() {
                            break;
                        }
                        if let Some(n) = entete.to_lowercase().strip_prefix("content-length:") {
                            taille = n.trim().parse().unwrap();
                        }
                    }
                    let mut corps = vec![0; taille];
                    if lecteur.read_exact(&mut corps).is_err() {
                        return;
                    }
                    let demande = ligne
                        .trim_end()
                        .trim_end_matches(" HTTP/1.1")
                        .replace(protocole::routes::PREFIXE, "");
                    let (statut, corps) = match demande.as_str() {
                        "POST /connexion" => (200, session),
                        // Sans état ni liaison, le client réessaie en silence.
                        "GET /etat" | "GET /ws" => (503, Vec::new()),
                        _ => {
                            notees.lock().unwrap().push(demande.clone());
                            reponses(&demande, &corps)
                        }
                    };
                    let mut flux = lecteur.into_inner();
                    let entete = format!(
                        "HTTP/1.1 {statut} -\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                        corps.len()
                    );
                    let _ = flux.write_all(entete.as_bytes()).and_then(|()| flux.write_all(&corps));
                });
            }
        });
        let numero = NUMERO.fetch_add(1, Ordering::Relaxed);
        let dossier = env::temp_dir().join(format!("ondcord-faux-{}-{numero}", std::process::id()));
        let trousseau = Arc::new(EnMemoire::default());
        // Rien n'écoute les nouvelles : l'état d'exemple reste en place.
        let (client, _) = Client::demarrer_avec(dossier.clone(), trousseau).unwrap();
        let demande = Connexion { pseudo: "essai".into(), mot_de_passe: Secret("essai".into()) };
        futures::executor::block_on(client.connexion(&adresse, demande)).unwrap();
        Self { client, demandes, dossier }
    }

    pub fn recues(&self) -> Vec<String> {
        self.demandes.lock().unwrap().clone()
    }
}

impl Drop for FauxServeur {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dossier);
    }
}

/// Photographie l'application branchée sur ce serveur, avec les personnes d'exemple, dans
/// `target/photos-reelles`. Pour les essais ignorés : `test -p interface photo_ -- --ignored`.
pub(crate) fn photographier(
    faux: &FauxServeur,
    nom: &str,
    clair: bool,
    preparer: impl FnOnce(&mut Etat, &mut Context<Etat>),
    clics: &[(f32, f32)],
) {
    let texte = gpui_kit::platform::current_platform(true).text_system();
    let rendu = gpui_kit::platform::current_headless_renderer;
    let mut cx = HeadlessAppContext::with_platform(texte, Arc::new(crate::Ressources), rendu);
    cx.allow_parking();
    let mode = if clair { theme::Mode::Clair } else { theme::Mode::Sombre };
    cx.update(|cx| {
        crate::initialiser(cx).unwrap();
        theme::choisir(Ambiance::Cassis, mode, cx);
    });
    let fenetre = cx.open_window(size(px(1440.), px(900.)), |window, cx| {
        let vue = cx.new(Application::exemple);
        vue.read(cx).etat.clone().update(cx, |etat, cx| {
            etat.client = Some(faux.client.clone());
            preparer(etat, cx);
        });
        cx.new(|cx| Root::new(vue, window, cx))
    });
    let fenetre = fenetre.unwrap().into();
    let dessiner = |cx: &mut HeadlessAppContext| {
        for _ in 0..15 {
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(20));
            cx.advance_clock(Duration::from_millis(100));
            cx.update_window(fenetre, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
        }
    };
    dessiner(&mut cx);
    for (x, y) in clics {
        let position = point(px(*x), px(*y));
        let (button, modifiers, click_count) = (MouseButton::Left, Modifiers::default(), 1);
        cx.update_window(fenetre, |_, window, cx| {
            let appui =
                MouseDownEvent { position, button, modifiers, click_count, first_mouse: false };
            window.dispatch_event(PlatformInput::MouseDown(appui), cx);
            let relache = MouseUpEvent { position, button, modifiers, click_count };
            window.dispatch_event(PlatformInput::MouseUp(relache), cx);
        })
        .unwrap();
        dessiner(&mut cx);
    }
    let dossier = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/photos-reelles");
    fs::create_dir_all(&dossier).unwrap();
    cx.capture_screenshot(fenetre).unwrap().save(dossier.join(format!("{nom}.png"))).unwrap();
}

/// Fait tourner l'application jusqu'à ce que `vrai` le soit, dix secondes au plus.
#[track_caller]
pub(crate) fn attendre(
    quoi: &str,
    cx: &mut VisualTestContext,
    mut vrai: impl FnMut(&mut VisualTestContext) -> bool,
) {
    for _ in 0..500 {
        cx.run_until_parked();
        if vrai(cx) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
        cx.executor().advance_clock(Duration::from_millis(20));
    }
    panic!("{quoi} : rien au bout de dix secondes");
}

pub(crate) fn refuser(code: CodeErreur, message: &str) -> (u16, Vec<u8>) {
    let erreur = Erreur { code, message: message.into() };
    (code.statut_http(), serde_json::to_vec(&erreur).unwrap())
}

pub(crate) fn repondre(corps: &impl serde::Serialize) -> (u16, Vec<u8>) {
    (200, serde_json::to_vec(corps).unwrap())
}

pub(crate) fn personne(id: i64) -> Utilisateur {
    crate::exemple::etat()
        .utilisateurs
        .into_iter()
        .find(|u| u.id == IdUtilisateur(id))
        .expect("personne d'exemple")
}
