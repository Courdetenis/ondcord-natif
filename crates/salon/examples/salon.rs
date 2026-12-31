//! La vue Salon toute seule.
//!
//! ```text
//! salon [--decor salon|campement|toit|station|lagon] [--nuit] [--reduites] [--personnes 0..10] [--parle 0,2]
//!       [--anime] [--capture dossier] [--mesure secondes] [--taille LxH] [--direct]
//! ```
//!
//! `--direct` joue une étape toutes les trois secondes : autre pièce, arrivée, départ, danse,
//! salut, animations réduites.
//!
//! Dans la fenêtre : D change de décor, N jour ou nuit, + et - le nombre de
//! personnes, 1 à 9 et 0 font parler quelqu'un, Q ferme.

use std::{borrow::Cow, collections::BTreeSet, error::Error, sync::Arc, time::Duration};

use gpui_kit::{platform::current_platform, *};
use protocole::{Decor, Famille, IdUtilisateur, Recette};
use salon::{GesteAnime, Personne, Reglages, VueSalon};

/// Les six de la maquette, puis quatre autres.
fn personnes(n: usize) -> Vec<Personne> {
    ["Alexis", "Zélie", "Nono", "Baptou", "Kiwi", "Marlo", "Inès", "Tim", "Sacha", "Lou"]
        .into_iter()
        .take(n)
        .zip(Famille::TOUS)
        .zip(1..)
        .map(|((nom, famille), id)| Personne {
            id: IdUtilisateur(id),
            nom: nom.into(),
            // Une famille chacun : le pire cas pour la carte graphique.
            recette: Recette::de(*famille),
            micro_coupe: nom == "Kiwi",
            sourdine: false,
            enceinte: nom == "Baptou",
            absent: false,
            ecrit: false,
            partage: false,
        })
        .collect()
}

#[derive(Clone)]
struct Options {
    decor: Decor,
    nuit: bool,
    anime: bool,
    reduites: bool,
    direct: bool,
    n: usize,
    parle: BTreeSet<usize>,
    capture: Option<String>,
    mesure: Option<u64>,
    taille: (f32, f32),
}

fn options() -> Result<Options, Box<dyn Error>> {
    let mut o = Options {
        decor: Decor::Salon,
        nuit: false,
        anime: false,
        reduites: false,
        direct: false,
        n: 5,
        parle: BTreeSet::new(),
        capture: None,
        mesure: None,
        taille: (1120., 516.),
    };
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut valeur = || args.next().ok_or(format!("{a} attend une valeur"));
        match a.as_str() {
            "--nuit" => o.nuit = true,
            "--anime" => o.anime = true,
            "--reduites" => o.reduites = true,
            "--direct" => o.direct = true,
            "--decor" => {
                o.decor = match valeur()?.as_str() {
                    "campement" => Decor::Campement,
                    "toit" => Decor::Toit,
                    "station" => Decor::Station,
                    "lagon" => Decor::Lagon,
                    _ => Decor::Salon,
                }
            }
            "--personnes" => o.n = valeur()?.parse()?,
            "--parle" => {
                for i in valeur()?.split(',') {
                    o.parle.insert(i.parse()?);
                }
            }
            "--capture" => o.capture = Some(valeur()?),
            "--mesure" => o.mesure = Some(valeur()?.parse()?),
            "--taille" => {
                let v = valeur()?;
                let (l, h) = v.split_once('x').ok_or("--taille LxH")?;
                o.taille = (l.parse()?, h.parse()?);
            }
            _ => return Err(format!("option inconnue : {a}").into()),
        }
    }
    Ok(o)
}

fn polices() -> Vec<Cow<'static, [u8]>> {
    vec![Cow::Borrowed(include_bytes!("../../interface/polices/figtree-600.ttf"))]
}

fn faire_parler(vue: &mut VueSalon, parle: &BTreeSet<usize>, cx: &mut Context<VueSalon>) {
    for i in parle {
        vue.niveau(IdUtilisateur(*i as i64 + 1), 0.5, cx);
    }
}

/// Rend hors écran, sans ouvrir de fenêtre.
fn capturer(o: &Options, dossier: &str) -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all(dossier)?;
    let mut cx = HeadlessAppContext::with_platform(
        current_platform(true).text_system(),
        Arc::new(()),
        gpui_kit::platform::current_headless_renderer,
    );
    cx.update(|cx| cx.text_system().add_fonts(polices()))?;
    let taille = size(px(o.taille.0), px(o.taille.1));
    let fenetre =
        cx.open_window(taille, |_, cx| cx.new(|cx| VueSalon::new(Decor::Salon, false, cx)))?;
    // La maquette : Zélie et Nono parlent au salon, Zélie et Alexis ailleurs.
    for decor in Decor::TOUS.iter().copied() {
        let nom = format!("{decor:?}").to_lowercase();
        let parle = if decor == Decor::Salon { [1, 2] } else { [0, 1] };
        for (nuit, moment) in [(false, "jour"), (true, "nuit")] {
            for n in [5, 10] {
                fenetre.update(&mut cx, |vue, _, cx| {
                    vue.set_decor(decor, nuit, cx);
                    vue.set_personnes(Vec::new(), cx);
                    vue.set_personnes(personnes(n), cx);
                    faire_parler(vue, &parle.into(), cx);
                    vue.animer(o.anime, cx);
                })?;
                // Tout le monde finit de s'asseoir.
                let avancer = |cx: &mut HeadlessAppContext| {
                    cx.run_until_parked();
                    cx.advance_clock(Duration::from_millis(100));
                    cx.update_window(fenetre.into(), |_, window, cx| {
                        window.refresh();
                        window.draw(cx).clear(cx);
                    })
                };
                for _ in 0..12 {
                    avancer(&mut cx)?;
                }
                let image = cx.capture_screenshot(fenetre.into())?;
                image.save(format!("{dossier}/{nom}-{moment}-{n}.png"))?;
                if o.anime && n == 5 {
                    for i in 0..4 {
                        avancer(&mut cx)?;
                        let image = cx.capture_screenshot(fenetre.into())?;
                        image.save(format!("{dossier}/{nom}-{moment}-anime-{i}.png"))?;
                    }
                }
            }
        }
    }

    Ok(())
}

/// Mémoire résidente du processus et sa part anonyme, en Mio (Linux seulement).
fn ram(champ: &str) -> Option<f32> {
    let statut = std::fs::read_to_string("/proc/self/status").ok()?;
    let ligne = statut.lines().find_map(|l| l.strip_prefix(champ))?;
    let kio: f32 = ligne.split_whitespace().next()?.parse().ok()?;
    Some(kio / 1024.)
}

struct Exemple {
    vue: Entity<VueSalon>,
    o: Options,
    focus: FocusHandle,
}

impl Exemple {
    fn appliquer(&mut self, cx: &mut Context<Self>) {
        let o = self.o.clone();
        self.vue.update(cx, |vue, cx| {
            vue.set_decor(o.decor, o.nuit, cx);
            vue.animer(o.anime, cx);
            vue.regler(Reglages { reduites: o.reduites, ..Reglages::default() }, cx);
            vue.set_personnes(personnes(o.n), cx);
            for i in 0..o.n {
                let niveau = if o.parle.contains(&i) { 0.5 } else { 0. };
                vue.niveau(IdUtilisateur(i as i64 + 1), niveau, cx);
            }
        });
    }

    fn touche(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let o = &mut self.o;
        match e.keystroke.key.as_str() {
            "d" => {
                let i = Decor::TOUS.iter().position(|d| *d == o.decor).unwrap_or(0);
                o.decor = Decor::TOUS[(i + 1) % Decor::TOUS.len()];
            }
            "n" => o.nuit = !o.nuit,
            "+" | "=" => o.n = (o.n + 1).min(10),
            "-" => o.n = o.n.saturating_sub(1),
            "q" | "escape" => cx.quit(),
            touche => {
                if let Ok(chiffre) = touche.parse::<usize>() {
                    let i = (chiffre + 9) % 10;
                    if !o.parle.remove(&i) {
                        o.parle.insert(i);
                    }
                }
            }
        }
        self.appliquer(cx);
    }
}

impl Render for Exemple {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::touche))
            .child(self.vue.clone())
    }
}

/// Ouvre la fenêtre. Avec `--mesure`, relève la mémoire et les rendus au repos puis quitte.
fn ouvrir(o: Options) {
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        if cx.text_system().add_fonts(polices()).is_err() {
            eprintln!("police Figtree refusée");
        }
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let taille = size(px(o.taille.0), px(o.taille.1));
        let interactif = !o.direct && (o.mesure.is_none() || o.anime);
        let reglages = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, taille, cx))),
            // Une mesure ne prend pas le clavier à qui travaille, sauf pour la scène à 60 images.
            focus: interactif,
            ..Default::default()
        };
        let ouverture = cx.open_window(reglages, move |fenetre, cx| {
            let vue = cx.new(|cx| VueSalon::new(o.decor, o.nuit, cx));
            let exemple = cx.new(|cx| {
                let focus = cx.focus_handle();
                focus.focus(fenetre, cx);
                let mut e = Exemple { vue: vue.clone(), o: o.clone(), focus };
                e.appliquer(cx);
                e
            });
            if o.direct {
                en_direct(vue.clone(), cx);
            }
            if let Some(secondes) = o.mesure {
                mesurer(vue, o.n, secondes, cx);
            }
            exemple
        });
        ouverture.detach_and_log_err(cx);
        if interactif {
            cx.activate(true);
        }
    });
}

fn en_direct(vue: Entity<VueSalon>, cx: &mut App) {
    type Action = fn(&mut VueSalon, &mut Context<VueSalon>);
    const ETAPES: [Action; 6] = [
        |v, cx| v.set_decor(Decor::Toit, true, cx),
        |v, cx| v.set_personnes(personnes(6), cx),
        |v, cx| v.set_personnes(personnes(6).split_off(1), cx),
        |v, cx| v.geste(None, GesteAnime::Danse, cx),
        |v, cx| v.geste(Some(IdUtilisateur(3)), GesteAnime::Salut, cx),
        |v, cx| v.regler(Reglages { reduites: true, ..v.reglages() }, cx),
    ];
    cx.spawn(async move |cx| {
        for action in ETAPES {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            println!("{:?}", std::time::SystemTime::now());
            vue.update(cx, action);
        }
    })
    .detach();
}

fn mesurer(vue: Entity<VueSalon>, n: usize, secondes: u64, cx: &mut App) {
    let depart = std::time::Instant::now();
    cx.spawn(async move |cx| {
        let attendre = |ms| cx.background_executor().timer(Duration::from_millis(ms));
        while !cx.update(|cx| vue.read(cx).pret()) {
            attendre(5).await;
        }
        println!("prêt en {} ms", depart.elapsed().as_millis());
        // La fenêtre finit de s'installer (premiers redimensionnements).
        attendre(2000).await;
        let images = cx.update(|cx| vue.read(cx).images());
        let avant = cx.update(|cx| vue.read(cx).rendus());
        // Une ligne par seconde : la cadence se vérifie en changeant l'état de la fenêtre.
        let mut faites = images;
        for _ in 0..secondes {
            attendre(1000).await;
            let total = cx.update(|cx| vue.read(cx).images());
            println!("  {} images", total - std::mem::replace(&mut faites, total));
        }
        let apres = cx.update(|cx| vue.read(cx).rendus());
        let images = cx.update(|cx| vue.read(cx).images()) - images;
        println!("{:.1} images par seconde", images as f64 / secondes as f64);
        println!(
            "{n} bonshommes : {avant} rendus à l'installation puis {} en {secondes} s au repos, \
             {:.0} Mio résidents dont {:.0} anonymes",
            apres - avant,
            ram("VmRSS:").unwrap_or(f32::NAN),
            ram("RssAnon:").unwrap_or(f32::NAN)
        );
        cx.update(|cx| cx.quit());
    })
    .detach();
}

fn main() -> Result<(), Box<dyn Error>> {
    let o = options()?;
    match o.capture.clone() {
        Some(dossier) => capturer(&o, &dossier)?,
        None => ouvrir(o),
    }
    Ok(())
}
