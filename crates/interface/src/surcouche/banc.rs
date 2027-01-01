//! La surcouche sur un vrai bureau : vraies fenêtres, vraie pose, voix fabriquées. Aucun compte, aucun
//! micro, aucun son. `outils/surcouche.ps1` le lance avec un faux jeu et prend les mesures.
//!
//! - `BANC_DUREE` : secondes avant de quitter ;
//! - `BANC_COUPEE` : le réglage coupé, pour comparer ;
//! - `BANC_PRESENTS`, `BANC_PARLENT` : combien de personnes, et combien parlent ;
//! - `BANC_PLACE`, `BANC_TAILLE` : comme dans les réglages ;
//! - `BANC_SALON` : secondes où le salon s'affiche avant d'être réduit, comme avant une partie ;
//! - `BANC_ALLEES` : une arrivée ou un départ toutes les tant de secondes ;
//! - `BANC_RACCROCHE` : secondes avant la fin de l'appel ;
//! - `BANC_ECRAN` : `x,y,l,h` d'un jeu imaginaire toujours devant, quand aucune fenêtre ne doit prendre
//!   la place de celle en cours.

use std::{
    env,
    str::FromStr,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui_kit::{AppContext as _, WindowBounds, WindowOptions, px, size};
use media_api::{
    Canal, Devant, Fenetre, MoteurAudio, NiveauxMicro, Peripheriques, RecepteurDevant,
    ReglagesAudio, Resultat, Surcouche, Zone,
};
use protocole::IdUtilisateur;

use super::brancher;
#[cfg(target_os = "linux")]
use capture_linux::surcouche as bureau;
#[cfg(target_os = "macos")]
use capture_macos::surcouche as bureau;
#[cfg(windows)]
use capture_windows::surcouche as bureau;

use crate::{
    application::Application,
    etat::{Ecran, Present},
    exemple::{ALEXIS, LE_CANAPE},
    images::Moteur,
    preferences::modifier,
};

const IMAGINAIRE: u32 = u32::MAX;

fn lu<T: FromStr>(nom: &str) -> Option<T> {
    env::var(nom).ok()?.parse().ok()
}

fn ecran() -> Option<Zone> {
    let texte = env::var("BANC_ECRAN").ok()?;
    let v: Vec<i32> = texte.split(',').filter_map(|v| v.parse().ok()).collect();
    let [x, y, largeur, hauteur] = v[..] else { return None };
    Some(Zone { x, y, largeur, hauteur })
}

/// Un jeu imaginaire devant, mais la vraie pose du système.
struct Imaginaire(Box<dyn Surcouche>, Zone);

impl Surcouche for Imaginaire {
    fn suivre(&mut self, mut recepteur: RecepteurDevant) -> Resultat<()> {
        self.0.suivre(Box::new(|_| {}))?;
        recepteur(Some(Devant { pid: IMAGINAIRE, zone: self.1, echelle: 1. }));
        Ok(())
    }
    fn surveiller(&mut self, _: Option<u32>) {}
    fn poser(&self, fenetre: &dyn Fenetre, zone: Zone) -> Resultat<()> {
        self.0.poser(fenetre, zone)
    }
    fn placer(&self, fenetre: &dyn Fenetre, zone: Zone) -> Resultat<()> {
        self.0.placer(fenetre, zone)
    }
    fn cacher(&self, fenetre: &dyn Fenetre) -> Resultat<bool> {
        self.0.cacher(fenetre)
    }
}

fn fabrique() -> Box<dyn Surcouche> {
    match ecran() {
        Some(zone) => Box::new(Imaginaire(bureau(), zone)),
        None => bureau(),
    }
}

/// Les premiers présents parlent sans arrêt, en syllabes décalées.
struct Voix(Instant, Vec<i64>);

impl MoteurAudio for Voix {
    fn peripheriques(&self) -> Resultat<Peripheriques> {
        Ok(Peripheriques::default())
    }
    fn regler(&mut self, _: ReglagesAudio) -> Resultat<()> {
        Ok(())
    }
    fn couper_micro(&mut self, _: bool) {}
    fn sourdine(&mut self, _: bool) {}
    fn touche_parler(&mut self, _: bool) {}
    fn volume(&mut self, _: Canal, _: f32) {}
    fn niveaux_micro(&self) -> NiveauxMicro {
        NiveauxMicro::default()
    }
    fn niveau_personne(&self, qui: i64) -> f32 {
        let Some(rang) = self.1.iter().position(|id| *id == qui) else { return 0. };
        let t = self.0.elapsed().as_secs_f32() * 11. + rang as f32;
        0.3 + 0.7 * t.sin().abs()
    }
    fn jouer_son(&mut self, _: Arc<[f32]>) {}
    fn jouer_son_stereo(&mut self, _: Arc<[f32]>) {}
}

impl Moteur for Voix {}

/// L'heure commune avec le faux jeu, en millisecondes.
fn heure() -> i64 {
    crate::dates::maintenant()
}

#[test]
#[ignore = "ouvre de vraies fenêtres : outils/surcouche.ps1"]
fn banc() {
    let duree = Duration::from_secs(lu("BANC_DUREE").unwrap_or(20));
    let nombre = lu::<usize>("BANC_PRESENTS").unwrap_or(6).max(1);
    gpui_kit::application().with_assets(crate::Ressources).run(move |cx| {
        crate::initialiser(cx).unwrap();
        modifier(cx, |p| {
            p.sons = false;
            p.surcouche.active = env::var_os("BANC_COUPEE").is_none();
            p.surcouche.place = lu("BANC_PLACE").unwrap_or(p.surcouche.place);
            p.surcouche.taille = lu("BANC_TAILLE").unwrap_or(p.surcouche.taille);
        });
        let salon = lu("BANC_SALON").unwrap_or(0);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1440.), px(900.)), cx)),
            focus: false,
            show: salon > 0,
            inactive_frame_interval: None,
            ..Default::default()
        };
        // La fenêtre principale existe, réduite : comme pendant une partie.
        let fenetre = gpui_kit::open_window(options, cx, move |window, cx| {
            let vue = cx.new(Application::exemple);
            let etat = vue.read(cx).etat.clone();
            etat.update(cx, |etat, cx| {
                (etat.fenetre_visible, etat.fenetre_active) = (salon > 0, false);
                let modele = etat.presents[0];
                while etat.utilisateurs.len() < nombre {
                    let mut ami = etat.utilisateurs[etat.utilisateurs.len() % 5].clone();
                    ami.id = IdUtilisateur(1_000 + etat.utilisateurs.len() as i64);
                    etat.utilisateurs.push(ami);
                }
                let mut connus: Vec<IdUtilisateur> =
                    etat.utilisateurs.iter().map(|u| u.id).collect();
                connus.sort_by_key(|id| *id == ALEXIS);
                connus.truncate(nombre);
                let parlent = connus.iter().take(lu("BANC_PARLENT").unwrap_or(2)).map(|id| id.0);
                let voix = Voix(Instant::now(), parlent.collect());
                let presents = connus.iter().map(|id| Present {
                    id: *id,
                    salon: LE_CANAPE,
                    niveau: 0.,
                    micro_coupe: false,
                    sourdine: false,
                    partage: false,
                    ..modele
                });
                etat.presents = presents.collect();
                println!("présents : {}", etat.presents.len());
                etat.vocal = Some(LE_CANAPE);
                etat.aller(Ecran::Vocal(LE_CANAPE), cx);
                etat.ligne_d_essai(voix, cx);
                match ecran() {
                    Some(_) => etat.programmes_des_jeux([IMAGINAIRE].into(), cx),
                    None => etat.suivre_les_jeux(::jeux::Sources::default(), cx),
                }
            });
            let suivi = etat.clone();
            let bureau = window.to_async(cx);
            cx.spawn(async move |cx| {
                if salon > 0 {
                    cx.background_executor().timer(Duration::from_secs(salon)).await;
                    let mut bureau = bureau;
                    let _ = bureau.update(|window, cx| {
                        window.minimize_window();
                        suivi.update(cx, |e, cx| {
                            e.fenetre_visible = false;
                            cx.notify();
                        });
                    });
                }
                let gardien = cx.update(|cx| brancher(&suivi, fabrique, cx));
                gardien.update(cx, |g, cx| g.accorder(cx));
                let mut avant = false;
                // Lire deux booléens ne se voit pas dans les mesures.
                loop {
                    cx.background_executor().timer(Duration::from_millis(50)).await;
                    let posee = gardien.read_with(cx, |g, _| g.zone.is_some());
                    if posee != avant {
                        let suivie = suivi.read_with(cx, |e, _| e.surcouche.suivie);
                        println!("{} posée : {posee}, suivie : {suivie}", heure());
                    }
                    avant = posee;
                }
            })
            .detach();
            if let Some(toutes) = lu("BANC_ALLEES") {
                let etat = etat.clone();
                cx.spawn(async move |cx| {
                    loop {
                        cx.background_executor().timer(Duration::from_secs(toutes)).await;
                        etat.update(cx, |etat, cx| {
                            // Une personne part, et revient au tour suivant.
                            if etat.presents.len() == nombre {
                                etat.presents.pop();
                            } else {
                                let mut connus = etat.utilisateurs.iter().map(|u| u.id);
                                let absent =
                                    connus.find(|id| etat.presents.iter().all(|p| p.id != *id));
                                let modele = etat.presents[0];
                                etat.presents.extend(absent.map(|id| Present { id, ..modele }));
                            }
                            cx.notify();
                        });
                    }
                })
                .detach();
            }
            if let Some(apres) = lu("BANC_RACCROCHE") {
                cx.spawn(async move |cx| {
                    cx.background_executor().timer(Duration::from_secs(apres)).await;
                    println!("{} raccroché", heure());
                    etat.update(cx, |etat, cx| {
                        etat.ligne = None;
                        cx.notify();
                    });
                })
                .detach();
            }
            vue
        });
        cx.spawn(async move |cx| {
            let _fenetre = fenetre.await.unwrap();
            cx.background_executor().timer(duree).await;
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}
