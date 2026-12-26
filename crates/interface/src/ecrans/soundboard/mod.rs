//! Soundboard du salon vocal et ajout de son (maquettes 02 et 03).

use gpui_kit::{App, AppContext as _, Entity, Global};

use crate::{
    ecrans::Scene,
    etat::{Ecran, Etat, Superposition},
    exemple::LE_CANAPE,
    theme::CouleurPad,
};

mod ajout;
mod exemple;
mod panneau;

pub use ajout::AjoutSon;
pub use panneau::Soundboard;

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

#[derive(Debug, Clone)]
struct Son {
    id: u32,
    nom: String,
    icone: &'static str,
    couleur: CouleurPad,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chargement {
    Pret,
    EnCours,
    Echec,
}

/// Les sons du serveur, partagés entre le panneau et la fenêtre d'ajout.
/// shortcut: une seule soundboard d'exemple ; une par serveur quand `client-reseau` la remplira.
struct Banque {
    sons: Vec<Son>,
    chargement: Chargement,
    /// De 0 à 100, pour soi.
    volume: f32,
    /// Fichier à montrer à l'ouverture de la fenêtre d'ajout.
    depot: Option<String>,
    /// Menu ouvert sur ce son, à cette position de la fenêtre.
    menu: Option<(u32, f32, f32)>,
}

impl Banque {
    fn pleine(&self) -> bool {
        self.sons.len() >= protocole::limites::SONS_PAR_SERVEUR
    }

    fn son(&self, id: u32) -> Option<&Son> {
        self.sons.iter().find(|s| s.id == id)
    }

    fn ajouter(&mut self, nom: String, icone: &'static str, couleur: CouleurPad) {
        if !self.pleine() {
            let id = self.sons.iter().map(|s| s.id + 1).max().unwrap_or(0);
            self.sons.push(Son { id, nom, icone, couleur });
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
        b.ajouter(format!("Son {}", b.sons.len() + 1), "music-note", CouleurPad::Ciel);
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
    use gpui_kit::{TestAppContext, base::Root, test::TestWindowExt as _};

    use super::*;
    use crate::application::Application;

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
}
