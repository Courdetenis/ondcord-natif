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
    etat::Present,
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
/// Un bureau qui refuse de poser la fenêtre.
struct Refus;

impl Surcouche for Refus {
    fn suivre(&mut self, recepteur: RecepteurDevant) -> Resultat<()> {
        RECEPTEUR.set(Some(recepteur));
        Ok(())
    }
    fn surveiller(&mut self, _: Option<u32>) {}
    fn poser(&self, _: &dyn Fenetre, zone: Zone) -> Resultat<()> {
        note(Demande::Poser(zone));
        Err(media_api::ErreurMedia::Introuvable)
    }
    fn placer(&self, _: &dyn Fenetre, _: Zone) -> Resultat<()> {
        Ok(())
    }
    fn cacher(&self, _: &dyn Fenetre) -> Resultat<bool> {
        Ok(true)
    }
}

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

/// Pour `essai-a-deux.sh` : un jeu imaginaire passe devant la fenêtre réduite de cette application.
pub(crate) fn jouer(etat: &Entity<Etat>, cx: &mut App) -> Entity<Gardien> {
    etat.update(cx, |etat, cx| {
        etat.fenetre_visible = false;
        etat.programmes_des_jeux(HashSet::from([JEU]), cx);
    });
    let gardien = brancher(etat, || Box::new(Faux), cx);
    gardien.update(cx, |g, cx| g.accorder(cx));
    RECEPTEUR.with_borrow_mut(|r| r.as_mut().unwrap()(Some(PLEIN)));
    gardien
}

/// Le niveau que la surcouche montre pour cette personne.
pub(crate) fn niveau_montre(gardien: &Gardien, qui: IdUtilisateur, cx: &App) -> Option<f32> {
    gardien.fenetre?;
    gardien.liste.read(cx).lignes().iter().find(|l| l.id == qui).map(|l| l.niveau)
}

#[gpui_kit::test]
fn un_refus_ne_recommence_qu_a_l_appel_suivant(cx: &mut TestAppContext) {
    let (etat, gardien, voix) = banc_avec(|| Box::new(Refus), cx);
    devant(Some(PLEIN), cx);
    passer(500, cx);
    assert!(matches!(demandes()[..], [Demande::Poser(_)]), "un seul essai");
    assert!(cx.windows().is_empty());
    assert!(etat.read_with(cx, |e, _| !e.surcouche.suivie && !e.surcouche.affichee));
    // Il raccroche, puis rappelle.
    for dedans in [false, true] {
        etat.update(cx, |e, cx| {
            e.ligne = None;
            if dedans {
                e.ligne_d_essai(voix.clone(), cx);
            }
        });
        gardien.update(cx, |g, cx| g.accorder(cx));
    }
    devant(Some(PLEIN), cx);
    assert!(matches!(demandes()[..], [Demande::Poser(_)]), "un nouvel essai");
}

#[test]
fn elle_grandit_depuis_son_coin() {
    let z = |x, y, largeur, hauteur| Zone { x, y, largeur, hauteur };
    for place in 0..6 {
        let r = Reglages { place, ..Reglages::default() };
        let [a, b] = [(150., 284.), (180., 240.)].map(|t| placer(&PLEIN, &r, t, MARGE));
        assert!(meme_coin(&a, &b, &r), "{place} : {a:?} {b:?}");
        assert!(!meme_coin(&a, &z(a.x + 30, a.y + 30, a.largeur, a.hauteur), &r));
    }
}

fn banc(cx: &mut TestAppContext) -> (Entity<Etat>, Entity<Gardien>, Voix) {
    banc_avec(|| Box::new(Faux), cx)
}

fn banc_avec(
    fabrique: fn() -> Box<dyn Surcouche>,
    cx: &mut TestAppContext,
) -> (Entity<Etat>, Entity<Gardien>, Voix) {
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
    let gardien = cx.update(|cx| brancher(&etat, fabrique, cx));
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
    let dix = (400., (10. * 44. + 2. * MARGE) * 1.25);
    let p = placer(&PLEIN, &Reglages::default(), dix, MARGE * 1.25);
    assert_eq!((p.largeur, p.hauteur), (400, 575));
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

/// Les voix de la maquette 65 : début, fin et graine de chaque prise de parole, sur huit secondes.
type Parole = (f64, f64, f64);
const PAROLES: [(IdUtilisateur, &[Parole]); 6] = [
    (ZELIE, &[(0.5, 2.5, 0.), (6.3, 7.5, 2.)]),
    (ALEXIS, &[(3.1, 4.4, 4.)]),
    (NONO, &[(2.1, 3.5, 1.), (7., 7.7, 3.)]),
    (BAPTOU, &[(4.7, 6.1, 5.)]),
    (exemple::KIWI, &[]),
    (exemple::MARLO, &[(5.9, 6.9, 6.)]),
];

fn voix_de_la_maquette(paroles: &[Parole], t: f64) -> f32 {
    let une = |&(a, b, g): &Parole| {
        if t < a || t > b {
            return 0.;
        }
        let bords = ((t - a) / 0.08).min((b - t) / 0.16).min(1.);
        bords * (0.28 + 0.72 * ((t * 9.1 + g).sin() * (t * 3.7 + g * 2.).cos()).abs())
    };
    paroles.iter().map(une).fold(0., f64::max) as f32
}

/// La liste de la maquette 65 à cet instant.
fn lignes_de_la_maquette(t: f64) -> Vec<liste::Ligne> {
    let etat = exemple::etat();
    let modele = etat.presents[0];
    let lignes = PAROLES.iter().map(|(id, paroles)| {
        let (nono, kiwi) = (*id == NONO, *id == exemple::KIWI);
        let p = Present { id: *id, partage: nono, micro_coupe: kiwi, ..modele };
        let mut l = liste::Ligne::de(&etat, &p).unwrap();
        l.niveau = Some(voix_de_la_maquette(paroles, t)).filter(|v| *v > 0.05).unwrap_or(0.);
        let entendue = paroles.iter().filter(|(a, ..)| *a < t).map(|(_, b, _)| b.min(t));
        l.entendue = entendue.fold(f64::NEG_INFINITY, f64::max);
        if *id == exemple::MARLO {
            (l.arrivee, l.depart) = (5.2, (t >= 7.8).then_some(7.8));
        }
        l
    });
    lignes.filter(|l| l.arrivee <= t && !l.partie(t)).collect()
}

type Dessin = Box<dyn Fn(&mut gpui_kit::Window, &mut Context<Planche>) -> gpui_kit::Div>;
struct Planche(Dessin);
impl gpui_kit::Render for Planche {
    fn render(
        &mut self,
        window: &mut gpui_kit::Window,
        cx: &mut Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        (self.0)(window, cx)
    }
}

#[cfg(windows)]
fn banc_de_photo() -> gpui_kit::HeadlessAppContext {
    use gpui_renderer_wgpu::{CosmicTextSystem, WgpuHeadlessRenderer};
    gpui_kit::HeadlessAppContext::with_platform(
        Arc::new(CosmicTextSystem::new("Figtree")),
        Arc::new(crate::Ressources),
        || Ok(Some(Box::new(WgpuHeadlessRenderer::new()?))),
    )
}
#[cfg(not(windows))]
fn banc_de_photo() -> gpui_kit::HeadlessAppContext {
    gpui_kit::HeadlessAppContext::with_platform(
        gpui_kit::platform::current_platform(true).text_system(),
        Arc::new(crate::Ressources),
        gpui_kit::platform::current_headless_renderer,
    )
}

/// À comparer avec `65-surcouche-en-jeu.html?t=…` et la planche 67 :
/// `test -p interface photo_surcouche -- --ignored`.
#[test]
#[ignore = "photographie la surcouche, à regarder"]
fn photo_surcouche() {
    use gpui_kit::{ParentElement as _, Styled as _, div, img, rgb};
    let racine = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dossier = racine.join("target/photos-reelles");
    std::fs::create_dir_all(&dossier).unwrap();
    let mut cx = banc_de_photo();
    cx.allow_parking();
    cx.update(|cx| crate::initialiser(cx).unwrap());
    let mut photographier = |nom: String, dessin: Dessin| {
        let fenetre =
            cx.open_window(size(px(1440.), px(900.)), |_, cx| cx.new(|_| Planche(dessin)));
        let fenetre = fenetre.unwrap().into();
        for _ in 0..8 {
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(30));
            cx.update_window(fenetre, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
        }
        let photo = cx.capture_screenshot(fenetre).unwrap();
        photo.save(dossier.join(format!("{nom}.png"))).unwrap();
        cx.update_window(fenetre, |_, window, _| window.remove_window()).unwrap();
    };
    let jeu = racine.join("maquettes/html/r/rally.jpg");
    for t in [1.2, 2.4, 3.3, 5.25, 7.3] {
        let jeu = jeu.clone();
        photographier(
            format!("65-surcouche-{t}"),
            Box::new(move |window, cx| {
                let fond = img(jeu.clone()).absolute().left(px(-80.)).w(px(1600.)).h(px(900.));
                let lignes = lignes_de_la_maquette(t);
                let vue = cx.entity_id();
                let liste = liste::dessiner(&lignes, t, &Reglages::default(), 1., vue, window, cx);
                let liste = div().absolute().left(px(20.)).top(px(20.)).child(liste);
                div().size_full().relative().child(fond).child(liste)
            }),
        );
    }
    // La planche 67 : les six états, à droite, sans les noms, et les trois tailles.
    photographier(
        "67-surcouche".into(),
        Box::new(|window, cx| {
            let etat = exemple::etat();
            let modele = etat.presents[0];
            let une = |id, niveau: f32, [partage, sourdine, micro_coupe]: [bool; 3]| {
                let p = Present { id, niveau, partage, sourdine, micro_coupe, ..modele };
                liste::Ligne::de(&etat, &p).unwrap()
            };
            let rien = [false; 3];
            let etats = vec![
                une(ALEXIS, 0., rien),
                une(ZELIE, 0.3, rien),
                une(ZELIE, 1., rien),
                une(exemple::KIWI, 0., [false, false, true]),
                une(BAPTOU, 0., [false, true, false]),
                une(NONO, 0.5, [true, false, false]),
            ];
            let vue = cx.entity_id();
            let noms = Reglages::default();
            let ou = |r: &Reglages, u: f32, x: f32, y: f32, cx: &mut Context<Planche>| {
                let l = liste::dessiner(&etats, 1., r, u, vue, window, cx);
                div().absolute().left(px(x)).top(px(y)).child(l)
            };
            let droite = Reglages { place: 1, ..noms };
            let sans = Reglages { noms: false, ..noms };
            let pale = Reglages { discretion: 30., ..noms };
            let listes = vec![
                ou(&noms, 1., 40., 40., cx),
                ou(&droite, 1., 260., 40., cx),
                ou(&noms, 0.8, 480., 40., cx),
                ou(&noms, 1.25, 660., 40., cx),
                ou(&pale, 1., 900., 40., cx),
                ou(&sans, 1., 40., 420., cx),
            ];
            div().size_full().relative().bg(rgb(0x1b0d17)).children(listes)
        }),
    );
}
