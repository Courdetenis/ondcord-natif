//! Soundboard du salon vocal et ajout de son (maquettes 02 et 03).

use gpui_kit::{App, AppContext as _, Entity, Global};
use protocole::Geste;

use crate::{
    ecrans::Scene,
    etat::{Ecran, Etat, Superposition},
    exemple::LE_CANAPE,
    theme::CouleurPad,
};

mod ajout;
mod exemple;
mod mesure;
mod panneau;

pub use ajout::AjoutSon;
pub use panneau::{Lance, Soundboard};

/// Nombre de caractères d'un nom de son.
const NOM_MAX: usize = 20;

/// Icônes proposées, avec leur nom lu.
const ICONES: [(&str, &str); 16] = [
    ("music-note", "Note"),
    ("airplane", "Avion"),
    ("bell", "Cloche"),
    ("cow", "Vache"),
    ("confetti", "Confettis"),
    ("skull", "Crâne"),
    ("siren", "Sirène"),
    ("drop", "Goutte"),
    ("bird", "Oiseau"),
    ("car-profile", "Voiture"),
    ("ghost", "Fantôme"),
    ("rocket", "Fusée"),
    ("baby", "Bébé"),
    ("guitar", "Guitare"),
    ("lightning", "Éclair"),
    ("trophy", "Coupe"),
];

const COULEURS: [(CouleurPad, &str); 6] = [
    (CouleurPad::Ciel, "Ciel"),
    (CouleurPad::Soleil, "Soleil"),
    (CouleurPad::Rose, "Rose"),
    (CouleurPad::Menthe, "Menthe"),
    (CouleurPad::Saumon, "Saumon"),
    (CouleurPad::Lavande, "Lavande"),
];

#[derive(Debug, Clone, PartialEq)]
struct Son {
    id: i64,
    nom: String,
    icone: &'static str,
    couleur: CouleurPad,
    /// Ce que font tous les bonshommes quand il part.
    reaction: Option<Geste>,
    duree_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chargement {
    Pret,
    EnCours,
    Echec,
}

/// Le réseau et l'affichage ne donnent pas le même nom à deux des six couleurs.
fn couleur_recue(couleur: protocole::CouleurPad) -> CouleurPad {
    use protocole::CouleurPad as P;
    match couleur {
        P::Ciel => CouleurPad::Ciel,
        P::Soleil => CouleurPad::Soleil,
        P::Bonbon => CouleurPad::Rose,
        P::Menthe => CouleurPad::Menthe,
        P::Corail => CouleurPad::Saumon,
        P::Lavande => CouleurPad::Lavande,
    }
}

fn couleur_envoyee(couleur: CouleurPad) -> protocole::CouleurPad {
    use protocole::CouleurPad as P;
    match couleur {
        CouleurPad::Ciel => P::Ciel,
        CouleurPad::Soleil => P::Soleil,
        CouleurPad::Rose => P::Bonbon,
        CouleurPad::Menthe => P::Menthe,
        CouleurPad::Saumon => P::Corail,
        CouleurPad::Lavande => P::Lavande,
    }
}

/// L'icône d'un son du serveur. Une icône d'une version plus récente devient une note.
fn icone_recue(nom: &str) -> &'static str {
    ICONES.iter().find(|(connue, _)| *connue == nom).map_or(ICONES[0].0, |(connue, _)| connue)
}

/// Les sons montrés, partagés entre le panneau et la fenêtre d'ajout. Avec un serveur, une copie de
/// [`Etat::sons`] tenue par [`accorder`].
struct Banque {
    sons: Vec<Son>,
    chargement: Chargement,
    /// De 0 à 100, pour soi.
    volume: f32,
    /// Fichier à montrer à l'ouverture de la fenêtre d'ajout.
    depot: Option<String>,
    /// Menu ouvert sur ce son, à cette position de la fenêtre.
    menu: Option<(i64, f32, f32)>,
}

impl Banque {
    fn pleine(&self) -> bool {
        self.sons.len() >= protocole::limites::SONS_PAR_SERVEUR
    }

    fn son(&self, id: i64) -> Option<&Son> {
        self.sons.iter().find(|s| s.id == id)
    }

    /// L'ajout sans serveur : le son reçoit son identifiant ici.
    fn ajouter(&mut self, son: Son) {
        if !self.pleine() {
            let id = self.sons.iter().map(|s| s.id + 1).max().unwrap_or(0);
            self.sons.push(Son { id, ..son });
        }
    }
}

struct Partagee(gpui_kit::EntityId, Entity<Banque>);

impl Global for Partagee {}

/// La banque liée à cet état : un nouvel état repart des données d'exemple.
fn banque(etat: gpui_kit::EntityId, cx: &mut App) -> Entity<Banque> {
    if let Some(p) = cx.try_global::<Partagee>()
        && p.0 == etat
    {
        return p.1.clone();
    }
    let banque = cx.new(|_| Banque {
        sons: exemple::sons(),
        chargement: Chargement::Pret,
        volume: 55.,
        depot: None,
        menu: None,
    });
    cx.set_global(Partagee(etat, banque.clone()));
    banque
}

/// Reprend les sons du serveur, s'ils ont changé.
fn accorder(etat: &Entity<Etat>, banque: &Entity<Banque>, cx: &mut App) {
    let lu = etat.read(cx);
    if lu.client.is_none() {
        return;
    }
    let sons: Vec<_> = lu
        .sons_de(lu.serveur_des_sons())
        .map(|s| Son {
            id: s.id.0,
            nom: s.nom.clone(),
            icone: icone_recue(&s.icone),
            couleur: couleur_recue(s.couleur),
            reaction: s.reaction,
            duree_ms: s.duree_ms,
        })
        .collect();
    if banque.read(cx).sons != sons {
        banque.update(cx, |b, cx| {
            b.sons = sons;
            cx.notify();
        });
    }
}

fn salon(etat: &mut Etat, cx: &mut gpui_kit::Context<Etat>) {
    etat.appel.soundboard = true;
    etat.aller(Ecran::Vocal(LE_CANAPE), cx);
}

fn regler(cx: &mut gpui_kit::Context<Etat>, f: impl FnOnce(&mut Banque)) {
    let banque = banque(cx.entity_id(), cx);
    banque.update(cx, |b, _| f(b));
}

fn fenetre(etat: &mut Etat, cx: &mut gpui_kit::Context<Etat>, fichier: Option<&str>) {
    salon(etat, cx);
    regler(cx, |b| b.depot = fichier.map(Into::into));
    etat.ouvrir(Superposition::AjoutSon, cx);
}

fn pleine(b: &mut Banque) {
    while !b.pleine() {
        let nom = format!("Son {}", b.sons.len() + 1);
        let (icone, couleur) = ("music-note", CouleurPad::Ciel);
        b.ajouter(Son { id: 0, nom, icone, couleur, reaction: None, duree_ms: 900 });
    }
}

pub fn scenes() -> Vec<Scene> {
    let scene = |nom, clair, preparer| Scene { nom, clair, preparer, clics: &[] };
    vec![
        scene("02-soundboard", false, salon),
        scene("02-soundboard-clair", true, salon),
        scene("02-soundboard-vide", false, |e, cx| {
            salon(e, cx);
            regler(cx, |b| b.sons.clear());
        }),
        scene("02-soundboard-pleine", false, |e, cx| {
            salon(e, cx);
            regler(cx, pleine);
        }),
        scene("02-soundboard-chargement", false, |e, cx| {
            salon(e, cx);
            regler(cx, |b| b.chargement = Chargement::EnCours);
        }),
        scene("02-soundboard-erreur", false, |e, cx| {
            salon(e, cx);
            regler(cx, |b| b.chargement = Chargement::Echec);
        }),
        scene("02-soundboard-menu", false, |e, cx| {
            salon(e, cx);
            regler(cx, |b| b.menu = Some((9, 540., 750.)));
        }),
        Scene {
            nom: "02-soundboard-trop-de-clics",
            clair: false,
            preparer: salon,
            clics: &[(407., 685.), (542., 685.)],
        },
        Scene {
            nom: "02-soundboard-renommer",
            clair: false,
            preparer: |e, cx| {
                salon(e, cx);
                regler(cx, |b| b.menu = Some((9, 540., 600.)));
            },
            clics: &[(600., 618.)],
        },
        scene("03-ajout-son", false, |e, cx| fenetre(e, cx, Some(exemple::FICHIER))),
        scene("03-ajout-son-clair", true, |e, cx| fenetre(e, cx, Some(exemple::FICHIER))),
        scene("03-ajout-son-vide", false, |e, cx| fenetre(e, cx, None)),
        scene("03-ajout-son-format", false, |e, cx| fenetre(e, cx, Some("discours.pdf"))),
        scene("03-ajout-son-pleine", false, |e, cx| {
            fenetre(e, cx, Some(exemple::FICHIER));
            regler(cx, pleine);
        }),
        Scene {
            nom: "03-ajout-son-icone",
            clair: false,
            preparer: |e, cx| fenetre(e, cx, Some(exemple::FICHIER)),
            clics: &[(448., 587.)],
        },
    ]
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use client_reseau::Liaison;
    use gpui_kit::{TestAppContext, VisualTestContext, base::Root, test::TestWindowExt as _};
    use media_api::{Canal, MoteurAudio, NiveauxMicro, Peripheriques, ReglagesAudio, Resultat};
    use protocole::{CodeErreur, Ephemere, IdFichier, IdSalon, IdSon, IdUtilisateur};

    use super::*;
    use crate::{
        application::Application,
        branchement::recevoir,
        faux_serveur::{FauxServeur, attendre, personne, photographier, refuser, repondre},
    };

    #[gpui_kit::test]
    fn ajout_au_clavier(cx: &mut TestAppContext) {
        cx.update(|cx| assert!(crate::initialiser(cx).is_ok()));
        let mut etat = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let vue = cx.new(Application::exemple);
            etat = Some(vue.read(cx).etat.clone());
            Root::new(vue, window, cx)
        });
        let Some(etat) = etat else { return };
        let ouvrir = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|_, cx| etat.update(cx, |e, cx| fenetre(e, cx, Some(exemple::FICHIER))));
            cx.run_until_parked();
        };
        let presser = |cx: &mut gpui_kit::VisualTestContext, touche: &str| {
            cx.update(|window, cx| window.press(touche, cx));
            cx.run_until_parked();
            cx.executor().advance_clock(crate::composants::mouvement::FERMETURE);
            cx.run_until_parked();
        };
        let etat_actuel = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|_, cx| {
                let sons = banque(etat.entity_id(), cx).read(cx).sons.len();
                (sons, etat.read(cx).superposition)
            })
        };

        // Le nom a le focus : Entrée ajoute le son et ferme.
        ouvrir(cx);
        presser(cx, "enter");
        assert_eq!(etat_actuel(cx), (22, None));

        ouvrir(cx);
        presser(cx, "escape");
        assert_eq!(etat_actuel(cx), (22, None));
    }

    /// Ne garde que ce qu'on lui fait jouer et le volume de la soundboard.
    #[derive(Clone, Default)]
    struct Moteur(Arc<Mutex<(Vec<usize>, f32)>>);

    impl MoteurAudio for Moteur {
        fn peripheriques(&self) -> Resultat<Peripheriques> {
            Ok(Peripheriques::default())
        }
        fn regler(&mut self, _: ReglagesAudio) -> Resultat<()> {
            Ok(())
        }
        fn couper_micro(&mut self, _: bool) {}
        fn sourdine(&mut self, _: bool) {}
        fn touche_parler(&mut self, _: bool) {}
        fn volume(&mut self, canal: Canal, volume: f32) {
            if canal == Canal::Soundboard {
                self.0.lock().unwrap().1 = volume;
            }
        }
        fn niveaux_micro(&self) -> NiveauxMicro {
            NiveauxMicro::default()
        }
        fn niveau_personne(&self, _: i64) -> f32 {
            0.
        }
        fn jouer_son(&mut self, echantillons: Arc<[f32]>) {
            self.0.lock().unwrap().0.push(echantillons.len());
        }
        fn jouer_son_stereo(&mut self, echantillons: Arc<[f32]>) {
            self.0.lock().unwrap().0.push(echantillons.len());
        }
    }

    impl crate::images::Moteur for Moteur {}

    fn recu(id: i64, nom: &str, icone: &str) -> protocole::Son {
        protocole::Son {
            reaction: Some(protocole::Geste::Sursaut),
            id: IdSon(id),
            serveur: protocole::IdServeur(1),
            nom: nom.into(),
            icone: icone.into(),
            couleur: protocole::CouleurPad::Corail,
            position: id as u32,
            duree_ms: 900,
            fichier: IdFichier(format!("{id:064}")),
            ajoute_par: IdUtilisateur(id),
        }
    }

    fn sons_du_serveur() -> Vec<protocole::Son> {
        vec![recu(1, "Ding", "bell"), recu(2, "Un son au nom bien long", "inconnue")]
    }

    #[gpui_kit::test]
    fn recu_joue_et_supprime(cx: &mut TestAppContext) {
        let reponses = |demande: &str, _: &[u8]| match demande {
            "DELETE /sons/1" => refuser(CodeErreur::Interdit, "Pas le droit."),
            _ => refuser(CodeErreur::Introuvable, "Rien ici."),
        };
        let faux = FauxServeur::connecte(personne(1), reponses);
        cx.executor().allow_parking();
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let etat = cx.new(|cx| {
            let mut etat = Etat { client: Some(faux.client.clone()), ..crate::exemple::etat() };
            etat.sons = sons_du_serveur();
            etat.ecran = Ecran::Vocal(LE_CANAPE);
            etat.vocal = Some(LE_CANAPE);
            etat.liaison = Some(Liaison::EnLigne);
            etat.ligne_d_essai(Moteur::default(), cx);
            etat
        });
        let mut vue = None;
        let suivi = etat.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let soundboard = cx.new(|cx| Soundboard::new(suivi, window, cx));
            vue = Some(soundboard.clone());
            Root::new(soundboard, window, cx)
        });
        let vue = vue.unwrap();
        let lances = Arc::new(Mutex::new(Vec::new()));
        let suivi = lances.clone();
        cx.update(|_, cx| {
            cx.subscribe(&vue, move |_, ev: &Lance, _| suivi.lock().unwrap().push(ev.reaction))
                .detach();
        });
        cx.run_until_parked();
        let noms = |cx: &mut VisualTestContext| -> Vec<String> {
            let banque = cx.update(|_, cx| banque(etat.entity_id(), cx));
            banque.read_with(cx, |b, _| b.sons.iter().map(|s| s.nom.clone()).collect())
        };
        assert_eq!(noms(cx), ["Ding", "Un son au nom bien long"]);

        // Un son ajouté par quelqu'un arrive, puis s'en va.
        let evenement = |contenu| client_reseau::Nouvelle::Evenement(contenu);
        let son = recu(3, "Meuh", "cow");
        let ajoute = evenement(protocole::ContenuEvenement::SonChange { son });
        cx.update(|_, cx| recevoir(&etat, ajoute, cx));
        assert_eq!(noms(cx).len(), 3);

        // « Untel joue » suit l'annonce du serveur, et seulement dans mon salon.
        let joue = |salon| {
            let (son, par) = (IdSon(3), IdUtilisateur(2));
            client_reseau::Nouvelle::Ephemere(Ephemere::SonJoue { salon, son, par })
        };
        cx.update(|_, cx| recevoir(&etat, joue(IdSalon(999)), cx));
        cx.run_until_parked();
        assert_eq!(vue.read_with(cx, |v, _| v.en_train()), None);
        cx.update(|_, cx| recevoir(&etat, joue(LE_CANAPE), cx));
        cx.run_until_parked();
        assert_eq!(vue.read_with(cx, |v, _| v.en_train()), Some((IdUtilisateur(2), 3)));
        // La vue Salon apprend quelle réaction jouer.
        assert_eq!(*lances.lock().unwrap(), [Some(Geste::Sursaut)]);
        // Fichier absent du serveur : on le dit.
        attendre("échec dit", cx, |cx| {
            etat.read_with(cx, |e, _| e.avis.as_ref().is_some_and(|a| a.ends_with("Rien ici.")))
        });

        let son = IdSon(3);
        let serveur = protocole::IdServeur(1);
        let retire = evenement(protocole::ContenuEvenement::SonSupprime { serveur, son });
        cx.update(|_, cx| recevoir(&etat, retire, cx));
        assert_eq!(noms(cx).len(), 2);

        // Une suppression refusée garde la fenêtre et donne la raison.
        vue.update_in(cx, |v, window, cx| v.supprimer(1, window, cx));
        attendre("refus", cx, |cx| {
            vue.read_with(cx, |v, _| v.refus_de_retrait().as_deref() == Some("Pas le droit."))
        });
        assert_eq!(noms(cx).len(), 2);
    }

    #[test]
    #[ignore = "photographie la soundboard et l'ajout, à regarder"]
    fn photo_soundboard() {
        let faux = FauxServeur::connecte(personne(1), |_, _| repondre(&()));
        let preparer = |sons: Vec<protocole::Son>| {
            move |etat: &mut Etat, cx: &mut gpui_kit::Context<Etat>| {
                etat.sons = sons;
                etat.ligne_d_essai(Moteur::default(), cx);
                salon(etat, cx);
            }
        };
        photographier(&faux, "soundboard", false, preparer(sons_du_serveur()), &[]);
        photographier(&faux, "soundboard-vide", true, preparer(Vec::new()), &[]);
        let page = |etat: &mut Etat, cx: &mut gpui_kit::Context<Etat>| {
            etat.sons = sons_du_serveur();
            etat.aller(Ecran::ReglagesServeur(protocole::IdServeur(1)), cx);
        };
        photographier(&faux, "soundboard-reglages", false, page, &[(130., 268.)]);
    }
}
