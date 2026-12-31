//! Données d'exemple du salon vocal et préparation des photos.

use std::sync::{Arc, LazyLock};

use gpui_kit::{Context, Image, ImageFormat, ImageSource};
use protocole::{Decor, GenreSalon, IdSalon, IdUtilisateur};

use crate::{
    etat::{Ecran, Etat, Present, Superposition},
    exemple::{
        ALEXIS, BAPTOU, CANAPES, FEU, GENERAL, INES, KIWI, LA_STATION, LE_CANAPE, LE_LAGON,
        LE_TOIT, MARLO, NONO, TIM, ZELIE,
    },
};

/// Sans serveur, les partages montrent le jeu de la maquette 31.
pub(super) fn image_du_jeu() -> ImageSource {
    static IMAGE: LazyLock<Arc<Image>> = LazyLock::new(|| {
        let octets = include_bytes!("../../../../../assets/exemples/course.png");
        Arc::new(Image::from_bytes(ImageFormat::Png, octets.to_vec()))
    });
    ImageSource::Image(IMAGE.clone())
}

/// La courbe et les chiffres de la maquette 32.
pub(super) fn latences() -> Vec<f32> {
    (0..60).map(|i| 16. + 5. * ((i as f32) * 0.9).sin() + if i == 38 { 22. } else { 0. }).collect()
}

pub(super) fn releve() -> super::connexion::Releve {
    let lignes = [
        ("Paquets perdus", "0,0 %"),
        ("Voix", "Opus, 96 kb/s"),
        ("Partage de Nono", "1080p à 60, 8 Mb/s"),
        ("Trajet", "Direct vers le NAS"),
    ];
    super::connexion::Releve {
        latence: Some(18.),
        pertes: Some(0.),
        lignes: lignes.map(|(a, b)| (a.into(), b.into())).into(),
    }
}

/// La maquette 32 : dans « général », en appel, le panneau ouvert.
pub(super) fn connexion(etat: &mut Etat, cx: &mut Context<Etat>) {
    canape(etat, cx);
    etat.appel.soundboard = false;
    etat.aller(Ecran::Texte(GENERAL), cx);
    etat.ouvrir(Superposition::Connexion, cx);
}

/// Depuis quand l'appel dure. Viendra du serveur.
pub(super) const DUREE: &str = "depuis 1 h 12";

pub(super) fn canape(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.appel.soundboard = true;
    etat.rejoindre(LE_CANAPE, cx);
}

/// Le campement des maquettes 09 et 18 : « Autour du feu », avec Marlo.
pub(super) fn campement(etat: &mut Etat, cx: &mut Context<Etat>) {
    for serveur in &mut etat.serveurs {
        if serveur.id == FEU {
            serveur.nom = "Le Campement".into();
        }
    }
    etat.salons.retain(|s| s.serveur != FEU);
    etat.non_lus.retain(|(salon, _)| etat.salons.iter().any(|s| s.id == *salon));
    for salon in &mut etat.salons {
        if salon.serveur == CANAPES {
            salon.serveur = FEU;
        }
        if salon.id == LE_CANAPE {
            salon.nom = "Autour du feu".into();
            salon.genre = GenreSalon::Vocal { decor: Decor::Campement };
        }
    }
    etat.presents.retain(|p| p.id != KIWI);
    for p in &mut etat.presents {
        p.partage = false;
        p.niveau = if p.id == ZELIE || p.id == ALEXIS { 0.45 } else { 0. };
    }
    etat.presents.push(present(MARLO));
    canape(etat, cx);
}

fn present(id: IdUtilisateur) -> Present {
    Present {
        id,
        salon: LE_CANAPE,
        niveau: 0.,
        micro_coupe: false,
        sourdine: false,
        enceintes: false,
        partage: false,
        camera: false,
        depuis: 0,
    }
}

/// Le choix de la pièce du Canapé (maquette 53).
pub(super) fn choix(etat: &mut Etat, cx: &mut Context<Etat>) {
    canape(etat, cx);
    etat.ouvrir(Superposition::ChoisirPiece(LE_CANAPE), cx);
}

pub(super) fn toit(etat: &mut Etat, cx: &mut Context<Etat>) {
    a_sept(etat, cx, LE_TOIT);
}

pub(super) fn station(etat: &mut Etat, cx: &mut Context<Etat>) {
    // Inès est de la partie sur la maquette 51.
    etat.presents.push(present(INES));
    a_sept(etat, cx, LA_STATION);
}

pub(super) fn lagon(etat: &mut Etat, cx: &mut Context<Etat>) {
    a_sept(etat, cx, LE_LAGON);
}

/// Les maquettes 50 à 52 : la bande au complet, avec Marlo et Tim, dans une autre pièce.
fn a_sept(etat: &mut Etat, cx: &mut Context<Etat>, salon: IdSalon) {
    etat.presents.extend([present(MARLO), present(TIM)]);
    for p in &mut etat.presents {
        (p.salon, p.partage, p.enceintes) = (salon, false, false);
        p.niveau = if p.id == BAPTOU { 0.45 } else { 0. };
    }
    etat.appel.soundboard = true;
    etat.vocal = Some(salon);
    etat.aller(Ecran::Vocal(salon), cx);
}

pub(super) fn dix(etat: &mut Etat, cx: &mut Context<Etat>) {
    // Sept comptes d'exemple seulement hors de l'appel : on en double trois.
    for (rang, modele) in [MARLO, TIM, ZELIE, NONO, BAPTOU].into_iter().enumerate() {
        let id = IdUtilisateur(100 + rang as i64);
        if let Some(mut u) = etat.utilisateur(modele).cloned() {
            u.id = id;
            etat.utilisateurs.push(u);
            etat.presents.push(present(id));
        }
    }
    canape(etat, cx);
    etat.appel.soundboard = false;
}

pub(super) fn webcam(etat: &mut Etat, cx: &mut Context<Etat>) {
    canape(etat, cx);
    for p in &mut etat.presents {
        p.camera = p.id == ZELIE || p.id == BAPTOU;
    }
}

pub(super) fn seul(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.presents.retain(|p| p.id == ALEXIS);
    etat.rejoindre(LE_CANAPE, cx);
}

pub(super) fn vide(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.presents.clear();
    etat.vocal = None;
    etat.aller(crate::etat::Ecran::Vocal(LE_CANAPE), cx);
}

/// Je suis dans le salon, mais le serveur ne me compte plus : la liaison est tombée.
pub(super) fn perdue(etat: &mut Etat, cx: &mut Context<Etat>) {
    canape(etat, cx);
    etat.appel.soundboard = false;
    etat.presents.clear();
}

pub(super) fn sourd(etat: &mut Etat, cx: &mut Context<Etat>) {
    canape(etat, cx);
    etat.couper_casque(cx);
}

pub(super) fn partages(etat: &mut Etat, cx: &mut Context<Etat>) {
    canape(etat, cx);
    etat.appel.soundboard = false;
    for p in &mut etat.presents {
        p.partage |= p.id == ZELIE;
    }
}

/// La maquette 31 : la grille sans la soundboard, avec le seul partage de Nono.
pub(super) fn un_partage(etat: &mut Etat, cx: &mut Context<Etat>) {
    canape(etat, cx);
    etat.appel.soundboard = false;
}

pub(super) fn appel_entrant(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.aller(crate::etat::Ecran::Prive(NONO), cx);
    etat.appel_entrant(protocole::IdSalon(-9), ZELIE, cx);
}

pub(super) fn appel_sonne(etat: &mut Etat, cx: &mut Context<Etat>) {
    etat.aller(crate::etat::Ecran::Prive(ZELIE), cx);
    etat.appeler_ami(ZELIE, cx);
}

pub(super) fn appel_refuse(etat: &mut Etat, cx: &mut Context<Etat>) {
    appel_sonne(etat, cx);
    etat.appel_refuse(protocole::IdSalon(-ZELIE.0), cx);
}

/// Les appareils des menus du micro et du casque, sans toucher à ceux de la machine.
pub(super) fn appareils(sortie: bool) -> Vec<media_api::Peripherique> {
    let noms = match sortie {
        true => ["Casque USB", "Enceintes du bureau"],
        false => ["Interface USB, entrée 1", "Micro du casque"],
    };
    noms.map(|n| media_api::Peripherique { id: n.into(), nom: n.into(), par_defaut: false }).into()
}
