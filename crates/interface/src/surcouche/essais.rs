//! La surcouche sans vrai bureau : ce qu'elle demande au système, et quand.

use std::{
    cell::RefCell,
    collections::HashSet,
    sync::{Arc, Mutex},
    time::Duration,
};

use gpui_kit::TestAppContext;
use media_api::{
    Canal, Fenetre, MoteurAudio, NiveauxMicro, Peripheriques, RecepteurDevant, ReglagesAudio,
    Resultat,
};

use protocole::IdUtilisateur;

use super::*;
use crate::{
    exemple::{self, ALEXIS, BAPTOU, LE_CANAPE, NONO, ZELIE},
    images::Moteur,
    preferences::modifier,
};

const JEU: u32 = 42;

thread_local! {
    static RECEPTEUR: RefCell<Option<RecepteurDevant>> = const { RefCell::new(None) };
    static DEMANDES: RefCell<Vec<Demande>> = const { RefCell::new(Vec::new()) };
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Demande {
    Surveiller(Option<u32>),
    Poser(Zone),
    Placer(Zone),
    Cacher,
    Lacher,
}

struct Faux;

fn note(demande: Demande) {
    DEMANDES.with_borrow_mut(|d| d.push(demande));
}

fn demandes() -> Vec<Demande> {
    DEMANDES.take()
}

impl Drop for Faux {
    fn drop(&mut self) {
        note(Demande::Lacher);
    }
}

impl Surcouche for Faux {
    fn suivre(&mut self, recepteur: RecepteurDevant) -> Resultat<()> {
        RECEPTEUR.set(Some(recepteur));
        Ok(())
    }
    fn surveiller(&mut self, pid: Option<u32>) {
        note(Demande::Surveiller(pid));
    }
    fn poser(&self, _: &dyn Fenetre, zone: Zone) -> Resultat<()> {
        note(Demande::Poser(zone));
        Ok(())
    }
    fn placer(&self, _: &dyn Fenetre, zone: Zone) -> Resultat<()> {
        note(Demande::Placer(zone));
        Ok(())
    }
    fn cacher(&self, _: &dyn Fenetre) -> Resultat<bool> {
        note(Demande::Cacher);
        Ok(true)
    }
}

/// Ce que chacun dit, par identifiant.
#[derive(Clone, Default)]
struct Voix(Arc<Mutex<Vec<(i64, f32)>>>);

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
        self.0.lock().unwrap().iter().find(|(id, _)| *id == qui).map_or(0., |(_, n)| *n)
    }
    fn jouer_son(&mut self, _: Arc<[f32]>) {}
    fn jouer_son_stereo(&mut self, _: Arc<[f32]>) {}
}

impl Moteur for Voix {}

const PLEIN: Devant =
    Devant { pid: JEU, zone: Zone { x: 2560, y: 174, largeur: 1920, hauteur: 1080 }, echelle: 1. };

fn devant(quoi: Option<Devant>, cx: &mut TestAppContext) {
    RECEPTEUR.with_borrow_mut(|r| r.as_mut().unwrap()(quoi));
    cx.run_until_parked();
}

fn passer(ms: u64, cx: &mut TestAppContext) {
    for _ in 0..ms.div_ceil(34) {
        cx.executor().advance_clock(Duration::from_millis(34));
        cx.run_until_parked();
    }
}

fn banc(cx: &mut TestAppContext) -> (Entity<Etat>, Entity<Gardien>, Voix) {
    cx.update(|cx| crate::initialiser(cx).unwrap());
    demandes();
    let voix = Voix::default();
    let etat = cx.new(|cx| {
        let mut etat = exemple::etat();
        for p in &mut etat.presents {
            p.niveau = 0.;
        }
        etat.ligne_d_essai(voix.clone(), cx);
        etat.programmes_des_jeux(HashSet::from([JEU]), cx);
        etat
    });
    let gardien = cx.update(|cx| brancher(&etat, || Box::new(Faux), cx));
    gardien.update(cx, |g, cx| g.accorder(cx));
    cx.run_until_parked();
    (etat, gardien, voix)
}

#[gpui_kit::test]
fn elle_suit_l_appel_et_le_jeu_de_devant(cx: &mut TestAppContext) {
    let (etat, _gardien, _) = banc(cx);
    // Rien à montrer à personne : la surcouche n'en dépend pas.
    etat.update(cx, |e, cx| e.regler_jeux(|p| p.montrer_jeux = false, cx));
    cx.run_until_parked();
    assert!(etat.read_with(cx, |e, _| e.surcouche.suivie && !e.surcouche.affichee));
    devant(Some(Devant { pid: 7, ..PLEIN }), cx);
    assert!(cx.windows().is_empty() && demandes().is_empty(), "le navigateur n'est pas un jeu");

    devant(Some(PLEIN), cx);
    let posees = demandes();
    let [Demande::Surveiller(Some(JEU)), Demande::Poser(zone)] = posees[..] else {
        panic!("{posees:?}")
    };
    // À 20 px du bord, marge de l'onde comprise, et pas plus grande que la liste.
    assert_eq!((zone.x, zone.y), (2570, 184));
    let nombre = etat.read_with(cx, |e, _| e.presents_dans(LE_CANAPE).count());
    assert_eq!(zone.hauteur, 44 * nombre as i32 + 20);
    assert!((100..400).contains(&zone.largeur), "{zone:?}");
    assert!(etat.read_with(cx, |e, _| e.surcouche.affichee && e.surcouche.fenetre.is_some()));

    // Le jeu se déplace, puis je reviens au bureau.
    let bouge = Devant { zone: Zone { x: 0, ..PLEIN.zone }, ..PLEIN };
    devant(Some(bouge), cx);
    devant(None, cx);
    devant(Some(bouge), cx);
    let la = Zone { x: 10, ..zone };
    assert_eq!(
        demandes(),
        [
            Demande::Placer(la),
            Demande::Surveiller(None),
            Demande::Cacher,
            Demande::Surveiller(Some(JEU)),
            Demande::Placer(la)
        ]
    );
    // Coupée, puis rallumée pendant le jeu.
    let activer = |oui, cx: &mut TestAppContext| {
        cx.update(|cx| modifier(cx, |p| p.surcouche.active = oui));
        etat.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    };
    activer(false, cx);
    assert!(cx.windows().is_empty() && demandes() == [Demande::Lacher]);
    activer(true, cx);
    devant(Some(PLEIN), cx);
    assert_eq!(cx.windows().len(), 1);
    // Cachée avec la touche ; elle revient à l'appel suivant.
    etat.update(cx, |e, cx| {
        e.surcouche.cachee = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(demandes().last(), Some(&Demande::Cacher));
    etat.update(cx, |e, cx| {
        e.ligne = None;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
    assert!(etat.read_with(cx, |e, _| {
        let s = &e.surcouche;
        !s.suivie && !s.affichee && !s.cachee && s.fenetre.is_none()
    }));
}

#[gpui_kit::test]
fn rien_ne_se_dessine_sans_voix_et_rien_d_autre_ne_se_reveille(cx: &mut TestAppContext) {
    let (etat, gardien, voix) = banc(cx);
    devant(Some(PLEIN), cx);
    passer(1000, cx);
    let liste = gardien.read_with(cx, |g, _| g.liste.clone());
    let dessins = |cx: &mut TestAppContext| liste.read_with(cx, |l, _| l.dessins);
    let reveils = Arc::new(Mutex::new(0));
    let compte = reveils.clone();
    let _suivi = cx.update(|cx| cx.observe(&etat, move |_, _| *compte.lock().unwrap() += 1));
    let avant = dessins(cx);
    passer(2000, cx);
    assert_eq!(dessins(cx), avant, "tout le monde se tait");

    *voix.0.lock().unwrap() = vec![(ZELIE.0, 0.8)];
    passer(1000, cx);
    let parle = dessins(cx) - avant;
    assert!((20..=31).contains(&parle), "{parle} images en une seconde");
    let niveau = |qui, cx: &mut TestAppContext| {
        liste.read_with(cx, |l, _| l.lignes().iter().find(|l| l.id == qui).unwrap().niveau)
    };
    assert_eq!((niveau(ZELIE, cx), niveau(NONO, cx)), (0.8125, 0.));
    voix.0.lock().unwrap().clear();
    passer(700, cx);
    let avant = dessins(cx);
    passer(2000, cx);
    assert_eq!(dessins(cx), avant, "revenue au repos");
    assert_eq!(*reveils.lock().unwrap(), 0, "fenêtre réduite : l'application dort");
}

#[gpui_kit::test]
fn arrivees_departs_et_ceux_qui_parlent(cx: &mut TestAppContext) {
    let (etat, gardien, voix) = banc(cx);
    devant(Some(PLEIN), cx);
    passer(300, cx);
    let liste = gardien.read_with(cx, |g, _| g.liste.clone());
    let noms = |cx: &mut TestAppContext| -> Vec<IdUtilisateur> {
        liste.read_with(cx, |l, _| l.lignes().iter().map(|l| l.id).collect())
    };
    let tous = noms(cx);
    let mut parti = None;
    etat.update(cx, |e, cx| {
        let rang = e.presents.iter().position(|p| p.id == NONO).unwrap();
        parti = Some(e.presents.remove(rang));
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(noms(cx), tous, "il s'efface à sa place");
    demandes();
    passer(150, cx);
    assert!(!noms(cx).contains(&NONO));
    assert_eq!(demandes().len(), 1, "la fenêtre rétrécit une fois");
    etat.update(cx, |e, cx| {
        e.presents.extend(parti);
        cx.notify();
    });
    passer(300, cx);
    assert!(noms(cx).contains(&NONO));

    // Seulement ceux qui parlent : personne, puis Baptou, puis personne.
    cx.update(|cx| modifier(cx, |p| p.surcouche.parlants = true));
    passer(400, cx);
    assert_eq!(noms(cx), []);
    assert_eq!(demandes().last(), Some(&Demande::Cacher));
    *voix.0.lock().unwrap() = vec![(BAPTOU.0, 0.5)];
    passer(100, cx);
    assert_eq!(noms(cx), [BAPTOU]);
    voix.0.lock().unwrap().clear();
    passer(300, cx);
    assert_eq!(noms(cx), [BAPTOU], "un blanc entre deux mots ne l'efface pas");
    passer(500, cx);
    assert_eq!(noms(cx), []);
}

#[test]
fn six_places_a_toutes_les_echelles() {
    let liste = (160., 460.);
    for echelle in [1., 1.5, 2.] {
        let jeu = Devant { echelle, ..PLEIN };
        let z = jeu.zone;
        for place in 0..6 {
            let r = Reglages { place, ..Reglages::default() };
            let p = placer(&jeu, &r, liste, MARGE);
            let (gauche, droite) = (p.x - z.x, z.x + z.largeur - p.x - p.largeur);
            let (haut, bas) = (p.y - z.y, z.y + z.hauteur - p.y - p.hauteur);
            let bord = (10. * echelle) as i32;
            assert_eq!(if r.a_droite() { droite } else { gauche }, bord);
            match r.rangee() {
                0 => assert_eq!(haut, bord),
                1 => assert!((haut - bas).abs() <= 1),
                _ => assert_eq!(bas, bord),
            }
            assert_eq!(p.largeur, (160. * echelle) as i32);
        }
    }
    // Dix personnes en grand tiennent en 1080p.
    assert!((10. * 44. + 20.) * 1.25 + 20. < 1080.);
    // Une fenêtre plus petite que la liste ne déborde pas.
    let petite = Devant { zone: Zone { x: 5, y: 5, largeur: 100, hauteur: 90 }, ..PLEIN };
    let r = Reglages { place: 5, ..Reglages::default() };
    assert_eq!(placer(&petite, &r, liste, MARGE), petite.zone);
}

#[test]
fn le_silence_attend_puis_s_efface() {
    use super::liste::Ligne;
    let etat = exemple::etat();
    let p = etat.presents.iter().find(|p| p.id == ALEXIS).unwrap();
    let mut l = Ligne::de(&etat, p).unwrap();
    (l.niveau, l.entendue) = (0.4, 10.);
    assert_eq!(l.repos(10.), 0.);
    l.niveau = 0.;
    assert_eq!((l.repos(10.29), l.repos(10.51)), (0., 1.));
    assert!(l.repos(10.35) > 0.5 && l.bouge(10.45) && !l.bouge(10.51));
    l.arrivee = 20.;
    assert_eq!((l.presence(20.), l.presence(20.19)), (0., 1.));
    l.depart = Some(30.);
    assert_eq!((l.presence(30.), l.presence(30.13), l.partie(30.13)), (1., 0., true));
}

#[test]
fn les_reglages_manquants_gardent_leur_valeur() {
    let lus: Reglages = serde_json::from_str(r#"{"place":5}"#).unwrap();
    assert_eq!(lus, Reglages { place: 5, ..Reglages::default() });
    assert!(lus.active && lus.a_droite() && lus.rangee() == 2);
    let fous = Reglages { taille: 9, place: 99, ..lus };
    assert_eq!((liste::unite(&fous), fous.rangee()), (1., 2));
}
