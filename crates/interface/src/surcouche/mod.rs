//! Qui parle, par-dessus le jeu : une petite fenêtre qui ne prend ni la souris, ni le clavier.
//!
//! Elle vit quand trois choses sont vraies à la fois : je suis en vocal, un jeu reconnu est ouvert et
//! sa fenêtre est devant. Le système signale la fenêtre de devant. Seul macOS, qui ne signale pas les
//! déplacements, se relit deux fois par seconde.

mod liste;

use futures::{StreamExt as _, channel::mpsc::unbounded};
use gpui_kit::{
    App, AppContext as _, Bounds, Context, Entity, Task, TitlebarOptions, WeakEntity,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowId, WindowKind, WindowOptions,
    point, px, size,
};
use media_api::{Devant, Surcouche, Zone};
use serde::{Deserialize, Serialize};

use crate::{appel::MesureEnJeu, etat::Etat, preferences};

use liste::MARGE;
pub(crate) use liste::{Ligne, Liste, dessiner, unite};

#[cfg(all(target_os = "linux", not(test)))]
pub(crate) use capture_linux::surcouche as bureau;
#[cfg(all(target_os = "macos", not(test)))]
pub(crate) use capture_macos::surcouche as bureau;
#[cfg(all(windows, not(test)))]
pub(crate) use capture_windows::surcouche as bureau;

/// Faux si ce bureau ne laisse rien poser par-dessus un jeu : GNOME sous Wayland.
pub(crate) fn possible() -> bool {
    #[cfg(not(test))]
    return bureau().possible();
    #[cfg(test)]
    true
}

/// Du bord de l'écran aux bonshommes, en pixels de maquette.
const BORD: f32 = 20.;

/// Les choix de la page « En jeu ».
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Reglages {
    pub active: bool,
    /// De haut en bas, à gauche puis à droite : 0 en haut à gauche, 5 en bas à droite.
    pub place: usize,
    pub parlants: bool,
    /// Rang dans [`TAILLES`].
    pub taille: usize,
    /// Ce qui reste visible de ceux qui se taisent, en pourcentage.
    pub discretion: f32,
    pub noms: bool,
}

impl Default for Reglages {
    fn default() -> Self {
        Self { active: true, place: 0, parlants: false, taille: 1, discretion: 70., noms: true }
    }
}

impl Reglages {
    pub fn a_droite(&self) -> bool {
        self.place % 2 == 1
    }

    /// 0 en haut, 1 au milieu, 2 en bas.
    pub fn rangee(&self) -> usize {
        (self.place / 2).min(2)
    }
}

/// Ce que le reste de l'application doit en savoir.
#[derive(Default)]
pub(crate) struct Suivi {
    /// En appel, réglage activé : la fenêtre de devant est suivie.
    pub suivie: bool,
    /// Un jeu est devant : les voix se lisent même fenêtre réduite.
    pub affichee: bool,
    /// Cachée avec la touche, jusqu'à la fin de l'appel.
    pub cachee: bool,
    /// Sa fenêtre, que rien ne doit mettre devant.
    pub fenetre: Option<WindowId>,
}

/// Ouvre, place, cache et ferme la fenêtre.
pub(crate) struct Gardien {
    etat: WeakEntity<Etat>,
    fabrique: fn() -> Box<dyn Surcouche>,
    bureau: Option<Box<dyn Surcouche>>,
    /// Le bureau a refusé : pas de nouvel essai avant le prochain appel.
    refuse: bool,
    ecoute: Option<Task<()>>,
    devant: Option<Devant>,
    surveille: Option<u32>,
    liste: Entity<Liste>,
    ouverture: Option<Task<()>>,
    fenetre: Option<WindowHandle<Liste>>,
    posee: bool,
    /// Où elle est ; absente : ouverte, mais cachée.
    zone: Option<Zone>,
    /// La place des réglages à son ouverture : Wayland l'y accroche.
    ancree: usize,
    /// Celle que GPUI donne à ses fenêtres sous X11, parfois différente de celle du bureau.
    echelle: Option<f32>,
}

/// Suit l'appel et la fenêtre de devant tant que l'application vit.
pub(crate) fn brancher(
    etat: &Entity<Etat>,
    fabrique: fn() -> Box<dyn Surcouche>,
    cx: &mut App,
) -> Entity<Gardien> {
    let liste = cx.new(Liste::new);
    cx.new(|cx| {
        cx.observe(etat, |gardien: &mut Gardien, _, cx| gardien.accorder(cx)).detach();
        cx.subscribe(etat, |gardien, _, _: &MesureEnJeu, cx| gardien.accorder(cx)).detach();
        Gardien {
            etat: etat.downgrade(),
            fabrique,
            bureau: None,
            refuse: false,
            ecoute: None,
            devant: None,
            surveille: None,
            liste,
            ouverture: None,
            fenetre: None,
            posee: false,
            zone: None,
            ancree: 0,
            echelle: None,
        }
    })
}

/// La place de la liste sur la fenêtre du jeu. `taille` en pixels de maquette, marge comprise.
fn placer(jeu: &Devant, r: &Reglages, (largeur, hauteur): (f32, f32), marge: f32) -> Zone {
    let reel = |v: f32| (v * jeu.echelle).ceil() as i32;
    let z = jeu.zone;
    let (l, h) = (reel(largeur).min(z.largeur), reel(hauteur).min(z.hauteur));
    let bord = reel(BORD - marge).max(0);
    let x = if r.a_droite() { z.largeur - l - bord } else { bord };
    let y = match r.rangee() {
        0 => bord,
        1 => (z.hauteur - h) / 2,
        _ => z.hauteur - h - bord,
    };
    // Une fenêtre de jeu minuscule : la liste n'en sort pas.
    let (x, y) = (x.clamp(0, z.largeur - l), y.clamp(0, z.hauteur - h));
    Zone { x: z.x + x, y: z.y + y, largeur: l, hauteur: h }
}

/// Les deux zones touchent le même coin : seule la taille change.
fn meme_coin(a: &Zone, b: &Zone, r: &Reglages) -> bool {
    let coin = |z: &Zone| {
        let x = if r.a_droite() { z.x + z.largeur } else { z.x };
        let y = match r.rangee() {
            0 => z.y,
            1 => z.y + z.hauteur / 2,
            _ => z.y + z.hauteur,
        };
        (x, y)
    };
    let ((ax, ay), (bx, by)) = (coin(a), coin(b));
    ax == bx && (ay - by).abs() <= 1
}

/// Wayland ne laisse pas une fenêtre se placer : sa place se choisit à l'ouverture.
fn wayland(cx: &App) -> bool {
    cfg!(target_os = "linux") && cx.compositor_name() == "Wayland"
}

#[cfg_attr(not(target_os = "linux"), allow(unused_variables, reason = "sert sous Wayland"))]
fn options(zone: Zone, echelle: f32, r: &Reglages, cx: &App) -> WindowOptions {
    let unite = |v: i32| px(v as f32 / echelle);
    let taille = size(unite(zone.largeur), unite(zone.hauteur));
    #[allow(unused_mut, reason = "change sous Wayland")]
    let mut options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(unite(zone.x), unite(zone.y)),
            size: taille,
        })),
        // macOS dessinerait ses boutons sur le premier bonhomme.
        titlebar: (!cfg!(target_os = "macos")).then(|| TitlebarOptions {
            title: Some("OndCord en jeu".into()),
            appears_transparent: true,
            ..Default::default()
        }),
        focus: false,
        // Le système la montre une fois qu'elle laisse passer la souris.
        show: wayland(cx),
        kind: WindowKind::PopUp,
        is_resizable: false,
        is_movable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        // Jamais active : sans ceci, GPUI la ralentirait.
        inactive_frame_interval: None,
        ..Default::default()
    };
    #[cfg(target_os = "linux")]
    if wayland(cx) {
        use gpui_kit::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
        let coin = point(unite(zone.x), unite(zone.y));
        let ecran = cx.displays().into_iter().find(|e| e.bounds().contains(&coin));
        let bords = ecran.as_ref().map_or(Bounds::new(coin, taille), |e| e.bounds());
        // Accrochée au coin choisi, elle grandit du bon côté sans se rouvrir.
        // shortcut: au milieu, elle se centre sur l'écran et non sur le jeu, à revoir si un jeu en
        // fenêtre le demande.
        let (mut ancre, mut marge) = (Anchor::empty(), [px(0.); 4]);
        if r.a_droite() {
            ancre |= Anchor::RIGHT;
            marge[1] = bords.right() - coin.x - taille.width;
        } else {
            ancre |= Anchor::LEFT;
            marge[3] = coin.x - bords.left();
        }
        match r.rangee() {
            0 => (ancre, marge[0]) = (ancre | Anchor::TOP, coin.y - bords.top()),
            1 => {}
            _ => {
                ancre |= Anchor::BOTTOM;
                marge[2] = bords.bottom() - coin.y - taille.height;
            }
        }
        options.display_id = ecran.map(|e| e.id());
        options.kind = WindowKind::LayerShell(LayerShellOptions {
            namespace: "ondcord-en-jeu".into(),
            layer: Layer::Overlay,
            anchor: ancre,
            exclusive_zone: Some(px(-1.)),
            margin: Some(marge.into()),
            keyboard_interactivity: KeyboardInteractivity::None,
            ..Default::default()
        });
    }
    options
}

impl Gardien {
    /// Met tout d'accord : ce qui est suivi, ce qui est lu, ce qui est montré.
    pub(crate) fn accorder(&mut self, cx: &mut Context<Self>) {
        let Some(etat) = self.etat.upgrade() else { return };
        let reglages = preferences::surcouche(cx);
        let voulue = reglages.active && etat.read(cx).ligne.is_some();
        if !voulue {
            self.refuse = false;
            self.lacher();
        } else if self.bureau.is_none() && !self.refuse {
            self.suivre(cx);
        }
        let suivie = self.bureau.is_some();
        let devant = self.devant.filter(|_| suivie);
        let jeu = devant.filter(|d| etat.read(cx).jeux.est_un_jeu(d.pid));
        let pid = jeu.map(|d| d.pid);
        if pid != self.surveille
            && let Some(bureau) = &mut self.bureau
        {
            self.surveille = pid;
            bureau.surveiller(pid);
        }
        let jeu = jeu.filter(|_| !etat.read(cx).surcouche.cachee);
        let avant = &etat.read(cx).surcouche;
        if (avant.suivie, avant.affichee) != (suivie, jeu.is_some()) {
            etat.update(cx, |etat, cx| {
                if suivie && !etat.surcouche.suivie {
                    // « Montrer à quoi je joue » peut être coupé : le premier relevé part d'ici.
                    etat.jeux.reveiller();
                }
                (etat.surcouche.suivie, etat.surcouche.affichee) = (suivie, jeu.is_some());
                etat.surcouche.cachee &= suivie;
                etat.accorder_lecture(cx);
            });
        }
        if jeu.is_none() {
            // Au retour, la liste s'ouvre avec les présents, sans rejouer les départs manqués.
            self.liste.update(cx, |liste, _| liste.vider());
        }
        let zone = jeu.and_then(|mut jeu| {
            jeu.echelle = self.echelle.unwrap_or(jeu.echelle);
            let presents = liste::presents(etat.read(cx));
            let taille = self.liste.update(cx, |liste, cx| {
                liste.suivre(presents, reglages, cx);
                liste.taille()
            })?;
            Some((placer(&jeu, &reglages, taille, MARGE * unite(&reglages)), jeu.echelle))
        });
        match zone {
            Some((zone, echelle)) => self.montrer(zone, echelle, &reglages, cx),
            None if suivie => self.cacher(cx),
            None => self.fermer(cx),
        }
    }

    fn lacher(&mut self) {
        (self.bureau, self.ecoute, self.devant, self.surveille) = (None, None, None, None);
    }

    /// Plus rien jusqu'au prochain appel : réessayer aussitôt échouerait de la même façon, sans fin.
    fn renoncer(&mut self, erreur: &dyn std::fmt::Display, cx: &mut Context<Self>) {
        eprintln!("surcouche impossible : {erreur}");
        self.refuse = true;
        self.lacher();
        self.accorder(cx);
    }

    fn suivre(&mut self, cx: &mut Context<Self>) {
        let (envoi, mut recus) = unbounded();
        let mut bureau = (self.fabrique)();
        let suivi = if bureau.possible() {
            bureau.suivre(Box::new(move |devant| _ = envoi.unbounded_send(devant)))
        } else {
            Err(media_api::ErreurMedia::NonPrisEnCharge("bureau sans fenêtre posée".into()))
        };
        if let Err(erreur) = suivi {
            eprintln!("surcouche impossible : {erreur}");
            self.refuse = true;
            return;
        }
        self.bureau = Some(bureau);
        self.ecoute = Some(cx.spawn(async move |gardien, cx| {
            while let Some(devant) = recus.next().await {
                if gardien.update(cx, |gardien, cx| gardien.change(devant, cx)).is_err() {
                    return;
                }
            }
        }));
    }

    fn change(&mut self, devant: Option<Devant>, cx: &mut Context<Self>) {
        let autre = devant.map(|d| d.pid) != self.devant.map(|d| d.pid);
        self.devant = devant;
        // Un programme lancé depuis le dernier relevé : peut-être un jeu.
        if autre
            && let Some(etat) = self.etat.upgrade()
            && devant.is_some_and(|d| !etat.read(cx).jeux.est_un_jeu(d.pid))
        {
            etat.read(cx).jeux.reveiller();
        }
        self.accorder(cx);
    }

    fn montrer(&mut self, zone: Zone, echelle: f32, r: &Reglages, cx: &mut Context<Self>) {
        if let (Some(fenetre), Some(avant)) = (self.fenetre, self.zone)
            && avant != zone
            && wayland(cx)
        {
            let taille = size(px(zone.largeur as f32 / echelle), px(zone.hauteur as f32 / echelle));
            if self.ancree == r.place
                && meme_coin(&avant, &zone, r)
                && fenetre.update(cx, |_, window, _| window.resize(taille)).is_ok()
            {
                self.zone = Some(zone);
                return;
            }
            self.fermer(cx);
        }
        let (Some(fenetre), Some(bureau)) = (self.fenetre, &self.bureau) else {
            return self.ouvrir(zone, echelle, r, cx);
        };
        if self.zone == Some(zone) {
            return;
        }
        let posee = self.posee;
        let place = fenetre.update(cx, |_, window, _| {
            if posee { bureau.placer(window, zone) } else { bureau.poser(window, zone) }
        });
        match place {
            Ok(Ok(())) => (self.posee, self.zone) = (true, Some(zone)),
            // Fermée par le système : la prochaine nouvelle la rouvrira.
            Err(_) => self.oublier(cx),
            Ok(Err(erreur)) => self.renoncer(&erreur, cx),
        }
    }

    fn ouvrir(&mut self, zone: Zone, echelle: f32, r: &Reglages, cx: &mut Context<Self>) {
        if self.ouverture.is_some() {
            return;
        }
        self.ancree = r.place;
        let liste = self.liste.clone();
        let options = options(zone, echelle, r, cx);
        let fenetre = cx.open_window(options, move |window, cx| {
            if wayland(cx) {
                window.set_input_region(Some(&[]));
            }
            liste
        });
        // Jamais interrompue : la fenêtre resterait ouverte sans personne pour la fermer.
        self.ouverture = Some(cx.spawn(async move |gardien, cx| {
            let fenetre = fenetre.await;
            let _ = gardien.update(cx, |gardien, cx| {
                gardien.ouverture = None;
                match fenetre {
                    Ok(fenetre) => {
                        gardien.fenetre = Some(fenetre);
                        // Sous Wayland, elle est déjà à sa place.
                        gardien.zone = wayland(cx).then_some(zone);
                        // La fenêtre des tests a toujours une échelle de 2.
                        if cfg!(all(target_os = "linux", not(test))) && !wayland(cx) {
                            let echelle = fenetre.update(cx, |_, window, _| window.scale_factor());
                            gardien.echelle = echelle.ok();
                        }
                        gardien.dire_la_fenetre(cx);
                    }
                    Err(erreur) => return gardien.renoncer(&erreur, cx),
                }
                gardien.accorder(cx);
            });
        }));
    }

    /// Cachée plutôt que fermée : elle revient sans attendre.
    fn cacher(&mut self, cx: &mut Context<Self>) {
        let (Some(fenetre), Some(bureau)) = (self.fenetre, &self.bureau) else { return };
        if self.zone.is_none() {
            // Jamais posée, le jeu a quitté le devant pendant son ouverture : X11 la montre déjà.
            if !self.posee {
                self.fermer(cx);
            }
            return;
        }
        let cachee = fenetre.update(cx, |_, window, _| bureau.cacher(window));
        match cachee {
            Ok(Ok(true)) => self.zone = None,
            _ => self.fermer(cx),
        }
    }

    fn fermer(&mut self, cx: &mut Context<Self>) {
        if let Some(fenetre) = self.fenetre {
            let _ = fenetre.update(cx, |_, window, _| window.remove_window());
            self.oublier(cx);
        }
    }

    fn oublier(&mut self, cx: &mut Context<Self>) {
        (self.fenetre, self.posee, self.zone) = (None, false, None);
        self.dire_la_fenetre(cx);
    }

    fn dire_la_fenetre(&self, cx: &mut Context<Self>) {
        let id = self.fenetre.map(|f| f.window_id());
        let _ = self.etat.update(cx, |etat, _| etat.surcouche.fenetre = id);
    }
}

#[cfg(test)]
pub(crate) mod essais;

#[cfg(test)]
mod banc;
