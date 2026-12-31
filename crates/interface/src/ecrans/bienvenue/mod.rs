//! Connexion, création du compte, micro, webcam et fin du parcours (maquettes 11, 15, 16, 17).

/// PNG, ou JPEG avec `Jpeg`, intégré au binaire, chemin depuis `assets/`. `etat::png!` compte
/// depuis le fichier qui l'appelle et ne marche donc pas à cette profondeur.
macro_rules! image {
    ($chemin:literal) => {
        image!($chemin, Png)
    };
    ($chemin:literal, $format:ident) => {{
        static IMAGE: std::sync::LazyLock<std::sync::Arc<gpui_kit::Image>> =
            std::sync::LazyLock::new(|| {
                std::sync::Arc::new(gpui_kit::Image::from_bytes(
                    gpui_kit::ImageFormat::$format,
                    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/", $chemin))
                        .to_vec(),
                ))
            });
        gpui_kit::ImageSource::Image(IMAGE.clone())
    }};
}

mod appareils;
mod commun;
mod compte;
mod connexion;
mod courriel;
mod exemple;
mod pret;
mod refaire;
mod reprise;
mod version;

use client_reseau::Liaison;
use gpui_kit::{
    App, Context, Entity, FocusHandle, Global, KeyDownEvent, Window, div, prelude::*, px,
};

pub use connexion::Connexion;
use exemple::Situation;
pub use refaire::Refaire;
pub(crate) use reprise::{
    InscriptionEnCours, brancher as brancher_inscription, ranger_dans as ranger_inscription,
    suite as suite_inscription,
};
pub(crate) use version::ecran_version;

use crate::{
    composants::Etapes,
    ecrans::Scene,
    etat::{Ecran, Etape, Etat, Superposition},
    jetons::{self, e},
    theme::couleurs,
};

/// Ce que la personne a choisi pendant le parcours. La vue est recréée quand on passe par le
/// créateur de bonhomme : les choix vivent donc à côté d'elle.
#[derive(Clone, Copy, Default)]
struct Choix {
    situation: Situation,
    micro: usize,
    sortie: usize,
    enceintes: bool,
    webcam: bool,
    camera: usize,
    /// « Caméra coupée en arrivant » décoché.
    camera_allumee: bool,
    flou: bool,
    touche: bool,
}

impl Global for Choix {}

fn choix(cx: &App) -> Choix {
    cx.try_global::<Choix>().copied().unwrap_or_default()
}

fn choisir(cx: &mut App, changer: impl FnOnce(&mut Choix)) {
    changer(cx.default_global::<Choix>());
    cx.refresh_windows();
}

/// L'avancement du parcours.
pub(super) fn etapes(courante: usize) -> Etapes {
    Etapes::new(["Bonhomme", "Micro", "Webcam", "Prêt"], courante)
}

/// L'étape d'avant, ou rien à la création du compte.
fn precedente(etape: Etape) -> Option<Etape> {
    match etape {
        Etape::Compte => None,
        Etape::Courriel | Etape::Couleur => Some(Etape::Compte),
        Etape::Visage => Some(Etape::Couleur),
        Etape::Accessoires => Some(Etape::Visage),
        Etape::Micro => Some(Etape::Accessoires),
        Etape::Webcam => Some(Etape::Micro),
        Etape::Pret => Some(Etape::Webcam),
    }
}

pub struct Bienvenue {
    etat: Entity<Etat>,
    /// Faux : données d'exemple.
    reel: bool,
    focus: FocusHandle,
    compte: compte::Compte,
    courriel: courriel::Courriel,
    appareils: appareils::Appareils,
}

impl Bienvenue {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let compte = compte::Compte::new(&etat, window, cx);
        let courriel = courriel::Courriel::new(&etat, window, cx);
        let appareils = appareils::Appareils::new(&etat, window, cx);
        // Rien n'est sélectionné après un changement d'étape : reprendre le clavier.
        cx.observe_in(&etat, window, |vue, _, window, cx| {
            if window.focused(cx).is_none() {
                vue.prendre_focus(window, cx);
            }
        })
        .detach();
        let reel = etat.read(cx).client.is_some();
        let mut vue = Self { reel, etat, focus, compte, courriel, appareils };
        if reel {
            match vue.etat.read(cx).ecran {
                Ecran::Bienvenue(Etape::Compte) => vue.chercher_serveur(cx),
                Ecran::Bienvenue(Etape::Courriel) => vue.reprendre_courriel(window, cx),
                _ => {}
            }
        }
        // L'écran précédent tient peut-être encore le clavier : le prendre dans tous les cas.
        vue.prendre_focus(window, cx);
        vue
    }

    fn prendre_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.etat.read(cx).ecran {
            Ecran::Bienvenue(Etape::Compte) => self.compte.prendre_focus(window, cx),
            Ecran::Bienvenue(Etape::Courriel) => self.courriel.prendre_focus(window, cx),
            _ => window.focus(&self.focus, cx),
        }
    }

    fn aller(&mut self, etape: Etape, window: &mut Window, cx: &mut Context<Self>) {
        self.appareils.arreter(cx);
        if self.reel && etape == Etape::Webcam {
            self.chercher_cameras(cx);
        }
        window.blur(cx);
        self.etat.update(cx, |etat, cx| etat.aller(Ecran::Bienvenue(etape), cx));
    }

    fn avancement(&self, courante: usize) -> impl IntoElement {
        div().flex_none().mb(e(10.)).child(etapes(courante))
    }
}

impl Render for Bienvenue {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Ecran::Bienvenue(etape) = self.etat.read(cx).ecran else {
            return div().into_any_element();
        };
        let contenu = match etape {
            Etape::Courriel => self.courriel(window, cx).into_any_element(),
            Etape::Micro => self.micro(window, cx).into_any_element(),
            Etape::Webcam => self.webcam(window, cx).into_any_element(),
            Etape::Pret => self.pret(window, cx).into_any_element(),
            _ => self.compte(window, cx).into_any_element(),
        };
        div()
            .id("bienvenue")
            .track_focus(&self.focus)
            .size_full()
            .rounded_tl(jetons::RAYON_LIGNE)
            .bg(couleurs(cx).b0)
            .on_key_down(cx.listener(move |vue, ev: &KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape"
                    && let Some(avant) = precedente(etape)
                {
                    vue.aller(avant, window, cx);
                }
            }))
            .child(contenu)
            .min_h(px(0.))
            .into_any_element()
    }
}

macro_rules! scene {
    ($nom:literal, $clair:literal, $ecran:expr, $situation:ident, $clics:expr) => {
        Scene {
            nom: $nom,
            clair: $clair,
            preparer: |etat, cx| exemple::preparer(etat, $ecran, Situation::$situation, cx),
            clics: $clics,
        }
    };
}

/// Les deux écrans qui n'ont pas de maquette : après la mise à jour, et version refusée.
fn scenes_mise_a_jour() -> [Scene; 4] {
    let converti: fn(&mut Etat, &mut Context<Etat>) = |etat, cx| {
        etat.aller(Ecran::Amis, cx);
        etat.ouvrir(Superposition::RefaireBonhomme, cx);
    };
    let refuse: fn(&mut Etat, &mut Context<Etat>) = |etat, cx| {
        etat.liaison = Some(Liaison::VersionIncompatible);
        cx.notify();
    };
    [
        ("bonhomme-converti", false, converti),
        ("bonhomme-converti-clair", true, converti),
        ("nouvelle-version", false, refuse),
        ("nouvelle-version-clair", true, refuse),
    ]
    .map(|(nom, clair, preparer)| Scene { nom, clair, preparer, clics: &[] })
}

pub fn scenes() -> Vec<Scene> {
    const COMPTE: Ecran = Ecran::Bienvenue(Etape::Compte);
    const COURRIEL: Ecran = Ecran::Bienvenue(Etape::Courriel);
    const MICRO: Ecran = Ecran::Bienvenue(Etape::Micro);
    const WEBCAM: Ecran = Ecran::Bienvenue(Etape::Webcam);
    const PRET: Ecran = Ecran::Bienvenue(Etape::Pret);
    const CONNEXION: Ecran = Ecran::Connexion;
    let mut scenes = vec![
        scene!("11-bienvenue", false, COMPTE, Normale, &[]),
        scene!("11-bienvenue-clair", true, COMPTE, Normale, &[]),
        scene!("11-bienvenue-vide", false, COMPTE, Vide, &[]),
        scene!("11-bienvenue-pris", false, COMPTE, PseudoPris, &[]),
        scene!("11-bienvenue-expiree", false, COMPTE, InvitationExpiree, &[]),
        scene!("11-bienvenue-envoi", false, COMPTE, Envoi, &[]),
        scene!("inscription-sans-code", false, COMPTE, SansInvitation, &[]),
        scene!("inscription-courriel", false, COURRIEL, Normale, &[]),
        scene!("inscription-courriel-clair", true, COURRIEL, Refuse, &[]),
        scene!("15-micro", false, MICRO, Normale, &[]),
        scene!("15-micro-clair", true, MICRO, Normale, &[]),
        scene!("15-micro-liste", false, MICRO, Normale, &[(1345., 473.)]),
        scene!("15-micro-enceintes", false, MICRO, Normale, &[(1212., 669.)]),
        scene!("15-micro-aucun", false, MICRO, Aucun, &[]),
        scene!("15-micro-refuse", false, MICRO, Refuse, &[]),
        scene!("15-micro-recherche", false, MICRO, Recherche, &[]),
        scene!("16-webcam", false, WEBCAM, Normale, &[]),
        scene!("16-webcam-clair", true, WEBCAM, Normale, &[]),
        scene!("16-webcam-apercu", false, WEBCAM, Normale, &[(1266., 456.)]),
        scene!("16-webcam-aucune", false, WEBCAM, Aucun, &[]),
        scene!("16-webcam-refuse", false, WEBCAM, Refuse, &[]),
        scene!("16-webcam-recherche", false, WEBCAM, Recherche, &[]),
        scene!("17-pret", false, PRET, Normale, &[]),
        scene!("17-pret-clair", true, PRET, Normale, &[]),
        scene!("17-pret-seul", false, PRET, Vide, &[]),
        scene!("connexion", false, CONNEXION, Normale, &[]),
        scene!("connexion-clair", true, CONNEXION, Normale, &[]),
        scene!("connexion-vide", false, CONNEXION, Vide, &[]),
        scene!("connexion-injoignable", false, CONNEXION, Injoignable, &[]),
        scene!("connexion-refusee", false, CONNEXION, Refuse, &[]),
        scene!("connexion-expiree", false, CONNEXION, InvitationExpiree, &[]),
        scene!("connexion-envoi", false, CONNEXION, Envoi, &[]),
    ];
    scenes.extend(scenes_mise_a_jour());
    scenes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui_kit::test]
    fn au_clavier_entree_cree_le_compte_et_echap_revient(cx: &mut gpui_kit::TestAppContext) {
        use gpui_kit::{AppContext as _, base::Root};

        cx.update(|cx| crate::initialiser(cx).unwrap());
        let mut application = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let vue = cx.new(crate::application::Application::exemple);
            application = Some(vue.clone());
            Root::new(vue, window, cx)
        });
        let etat = application.unwrap().read_with(cx, |a, _| a.etat.clone());
        let ecran = |cx: &mut gpui_kit::VisualTestContext| etat.read_with(cx, |e, _| e.ecran);

        etat.update(cx, |e, cx| e.aller(Ecran::Bienvenue(Etape::Compte), cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.executor().advance_clock(std::time::Duration::from_secs(1));
        cx.run_until_parked();
        assert_eq!(ecran(cx), Ecran::Bienvenue(Etape::Couleur));

        etat.update(cx, |e, cx| e.aller(Ecran::Bienvenue(Etape::Pret), cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        assert_eq!(ecran(cx), Ecran::Bienvenue(Etape::Webcam));
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        assert_eq!(ecran(cx), Ecran::Bienvenue(Etape::Micro));
    }

    #[gpui_kit::test]
    fn l_inscription_reprend_apres_une_fermeture(cx: &mut gpui_kit::TestAppContext) {
        use std::sync::Arc;

        use gpui_kit::{AppContext as _, base::Root};
        use protocole::{
            CodeErreur, ConfirmationAttendue, DisponibilitePseudo, IdUtilisateur,
            OptionsInscription, ReponseInscription, Secret, Session,
        };

        use crate::{
            faux_serveur::{EnMemoire, FauxServeur, attendre, personne, refuser, repondre},
            preferences::{modifier, preferences},
        };

        const JETON: &str = "jeton-d-attente";
        let moi = personne(1);
        let session = Session { jeton: Secret("session".into()), utilisateur: moi.clone() };
        let faux = FauxServeur::connecte(moi, move |demande, corps| {
            let corps = String::from_utf8_lossy(corps);
            match demande {
                "GET /inscription/options" => repondre(&OptionsInscription { courriel: true }),
                d if d.starts_with("GET /pseudos/") => {
                    repondre(&DisponibilitePseudo { libre: true })
                }
                "POST /inscription" if corps.contains("a@b.fr") => {
                    let jeton = Secret(JETON.into());
                    let expire_le = crate::dates::maintenant() + 3_600_000;
                    let attendue = ConfirmationAttendue { jeton, expire_le };
                    repondre(&ReponseInscription::Confirmation(attendue))
                }
                "POST /inscription/confirmation"
                    if corps.contains(JETON) && corps.contains("123456") =>
                {
                    repondre(&session)
                }
                "POST /inscription/confirmation" => {
                    refuser(CodeErreur::ConfirmationRefusee, "Code faux.")
                }
                _ => refuser(CodeErreur::Introuvable, "Rien ici."),
            }
        });
        let adresse = faux.adresse.clone();
        let coffre = Arc::new(EnMemoire::default());
        cx.executor().allow_parking();
        cx.update(|cx| {
            crate::initialiser(cx).unwrap();
            reprise::ranger_dans(coffre.clone(), cx);
            modifier(cx, |p| {
                p.adresse = adresse;
                p.inscription = Some(InscriptionEnCours::default());
            });
        });
        // Une ouverture de l'application, sans session.
        let ouvrir = |cx: &mut gpui_kit::TestAppContext| {
            let client = faux.client.clone();
            let (etat, vue) = cx.update(|cx| {
                let etat = cx.new(|_| Etat {
                    client: Some(client),
                    ecran: Ecran::Connexion,
                    ..Etat::new(IdUtilisateur(0), protocole::IdServeur(0))
                });
                brancher_inscription(&etat, cx);
                (etat.clone(), etat)
            });
            let mut bienvenue = None;
            let (_, cx) = cx.add_window_view(|window, cx| {
                let vue = cx.new(|cx| Bienvenue::new(vue, window, cx));
                bienvenue = Some(vue.clone());
                Root::new(vue, window, cx)
            });
            (etat, bienvenue.unwrap(), cx.clone())
        };
        let ecran = |etat: &Entity<Etat>, cx: &mut gpui_kit::VisualTestContext| {
            etat.read_with(cx, |e, _| e.ecran)
        };

        // Les champs sont gardés pendant la frappe, sauf le mot de passe.
        let (etat, vue, mut fenetre) = ouvrir(cx);
        assert_eq!(ecran(&etat, &mut fenetre), Ecran::Bienvenue(Etape::Compte));
        vue.update_in(&mut fenetre, |v, window, cx| {
            v.compte.remplir("Alexis", "a@b.fr", "mot-de-passe-long", window, cx);
        });
        fenetre.run_until_parked();
        let garde = fenetre.update(|_, cx| serde_json::to_string(&preferences(cx)).unwrap());
        assert!(garde.contains("a@b.fr") && !garde.contains("mot-de-passe-long"));

        vue.update_in(&mut fenetre, |v, window, cx| v.creer(window, cx));
        attendre("le code demandé", &mut fenetre, |cx| {
            ecran(&etat, cx) == Ecran::Bienvenue(Etape::Courriel)
        });
        attendre("le jeton rangé", &mut fenetre, |_| {
            coffre.0.lock().unwrap().get("inscription").is_some_and(|j| j == JETON)
        });
        let garde = fenetre.update(|_, cx| serde_json::to_string(&preferences(cx)).unwrap());
        assert!(!garde.contains(JETON), "le jeton ne va pas dans les préférences");

        // Rouverte, elle attend toujours le code. Un faux code se dit, le bon ouvre la session.
        let (etat, vue, mut fenetre) = ouvrir(cx);
        assert_eq!(ecran(&etat, &mut fenetre), Ecran::Bienvenue(Etape::Courriel));
        attendre("le jeton relu", &mut fenetre, |cx| vue.read_with(cx, |v, _| v.courriel.prete()));
        vue.update_in(&mut fenetre, |v, window, cx| v.courriel.taper("111 111", window, cx));
        attendre("le refus", &mut fenetre, |cx| {
            vue.read_with(cx, |v, _| v.courriel.refus() == Some("Code faux.".into()))
        });
        vue.update_in(&mut fenetre, |v, window, cx| v.courriel.taper("123 456", window, cx));
        attendre("la session", &mut fenetre, |_| faux.jeton_garde("session"));
        assert_eq!(
            fenetre.update(|_, cx| suite_inscription(cx)),
            Some(Ecran::Bienvenue(Etape::Couleur)),
            "fermée à cet instant, elle rouvrirait sur le bonhomme"
        );
        etat.update(&mut fenetre, |e, cx| e.aller(Ecran::Bienvenue(Etape::Visage), cx));
        fenetre.run_until_parked();
        attendre("le jeton effacé", &mut fenetre, |_| coffre.0.lock().unwrap().is_empty());
        assert_eq!(
            fenetre.update(|_, cx| suite_inscription(cx)),
            Some(Ecran::Bienvenue(Etape::Visage))
        );
        etat.update(&mut fenetre, |e, cx| e.aller(Ecran::Accueil, cx));
        fenetre.run_until_parked();
        assert!(fenetre.update(|_, cx| preferences(cx).inscription.is_none()));

        // Sans jeton dans le trousseau, elle revient au compte et garde les champs.
        fenetre.update(|_, cx| {
            modifier(cx, |p| {
                p.inscription = Some(InscriptionEnCours {
                    etape: Etape::Courriel,
                    pseudo: "Alexis".into(),
                    ..Default::default()
                });
            });
        });
        let (etat, _, mut fenetre) = ouvrir(cx);
        attendre("le retour au compte", &mut fenetre, |cx| {
            ecran(&etat, cx) == Ecran::Bienvenue(Etape::Compte)
        });
        let gardee = fenetre.update(|_, cx| preferences(cx).inscription);
        assert_eq!(gardee.unwrap().pseudo, "Alexis");
    }

    #[test]
    fn retour_remonte_jusqu_au_compte() {
        let mut etape = Etape::Pret;
        for _ in 0..6 {
            etape = precedente(etape).unwrap();
        }
        assert_eq!(etape, Etape::Compte);
        assert_eq!(precedente(etape), None);
    }
}
