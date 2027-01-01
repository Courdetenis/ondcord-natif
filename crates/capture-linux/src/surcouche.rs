//! La surcouche en jeu : suit la fenêtre de devant par X11, et pose la nôtre par-dessus.
//!
//! Wayland ne dit à personne quelle fenêtre est devant. Les jeux y passent presque tous par XWayland,
//! qui le dit comme un serveur X11 ; un jeu natif de Wayland n'est pas vu. La surcouche demande aussi
//! `zwlr_layer_shell_v1`, que GNOME n'a pas.

use std::{
    os::fd::AsRawFd,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU32, Ordering::SeqCst},
    },
    thread::{self, JoinHandle},
};

use anyhow::{Context, Result, bail};
use media_api::{Devant, ErreurMedia, Fenetre, RecepteurDevant, Resultat, Surcouche, Zone};
use raw_window_handle::RawWindowHandle;
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        shape::{self, ConnectionExt as _},
        xproto::{
            AtomEnum, ChangeWindowAttributesAux, ClipOrdering, ConfigureWindowAux,
            ConnectionExt as _, EventMask, StackMode, Window,
        },
    },
    rust_connection::RustConnection,
};

use crate::{erreur, notifications::protocole_wayland};

x11rb::atom_manager! {
    Noms: NomsDemandes {
        _NET_ACTIVE_WINDOW,
        _NET_WM_PID,
    }
}

#[derive(Default)]
pub struct SurcoucheLinux(Option<Suivi>);

struct Suivi {
    fil: Option<JoinHandle<()>>,
    /// 0 : aucun.
    surveille: Arc<AtomicU32>,
    /// Écrire dedans réveille le fil ; le fermer l'arrête.
    reveil: Option<std::io::PipeWriter>,
    /// Avec le numéro de l'écran X11.
    poses: Mutex<Option<(RustConnection, usize)>>,
}

impl Drop for Suivi {
    fn drop(&mut self) {
        self.reveil = None;
        if let Some(fil) = self.fil.take() {
            let _ = fil.join();
        }
    }
}

fn sous_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

impl Surcouche for SurcoucheLinux {
    fn possible(&self) -> bool {
        !sous_wayland() || protocole_wayland("zwlr_layer_shell_v1").unwrap_or(false)
    }

    fn suivre(&mut self, recepteur: RecepteurDevant) -> Resultat<()> {
        self.0 = None;
        if !self.possible() {
            return Err(ErreurMedia::NonPrisEnCharge("bureau sans surcouche".into()));
        }
        self.0 = Some(suivre(recepteur).map_err(erreur)?);
        Ok(())
    }

    fn surveiller(&mut self, pid: Option<u32>) {
        if let Some(suivi) = &mut self.0 {
            suivi.surveille.store(pid.unwrap_or(0), SeqCst);
            if let Some(reveil) = &mut suivi.reveil {
                let _ = std::io::Write::write(reveil, &[0]);
            }
        }
    }

    fn poser(&self, fenetre: &dyn Fenetre, zone: Zone) -> Resultat<()> {
        self.regler(fenetre, zone, true).map_err(erreur)
    }

    fn placer(&self, fenetre: &dyn Fenetre, zone: Zone) -> Resultat<()> {
        self.regler(fenetre, zone, false).map_err(erreur)
    }

    fn cacher(&self, _: &dyn Fenetre) -> Resultat<bool> {
        Ok(false)
    }
}

impl SurcoucheLinux {
    /// Sous Wayland, rien : l'interface ouvre sa fenêtre au bon endroit, et y coupe elle-même la
    /// souris.
    fn regler(&self, fenetre: &dyn Fenetre, z: Zone, neuve: bool) -> Result<()> {
        let id: Window = match fenetre.window_handle().context("fenêtre")?.as_raw() {
            RawWindowHandle::Xcb(f) => f.window.get(),
            RawWindowHandle::Xlib(f) => f.window as Window,
            _ => return Ok(()),
        };
        let suivi = self.0.as_ref().context("surcouche arrêtée")?;
        let mut poses = suivi.poses.lock().unwrap_or_else(PoisonError::into_inner);
        if poses.is_none() {
            *poses = Some(x11rb::connect(None).context("X11")?);
        }
        let Some((c, ecran)) = poses.as_ref() else { return Ok(()) };
        if neuve {
            // Sans compositeur, pas de transparence : ce serait un rectangle plein sur le jeu.
            let nom = format!("_NET_WM_CM_S{ecran}");
            let atome = c.intern_atom(false, nom.as_bytes())?.reply()?.atom;
            if c.get_selection_owner(atome)?.reply()?.owner == x11rb::NONE {
                bail!("bureau sans transparence");
            }
            // Une forme vide : la souris va à la fenêtre du dessous. GPUI ouvre déjà celle-ci hors du
            // gestionnaire de fenêtres, donc sans focus.
            let (ordre, vide) = (ClipOrdering::UNSORTED, shape::SK::INPUT);
            c.shape_rectangles(shape::SO::SET, vide, ordre, id, 0, 0, &[])?;
        }
        let place = ConfigureWindowAux::new()
            .x(z.x)
            .y(z.y)
            .width(z.largeur.max(1) as u32)
            .height(z.hauteur.max(1) as u32)
            .stack_mode(StackMode::ABOVE);
        c.configure_window(id, &place)?;
        c.map_window(id)?;
        c.flush().context("X11")
    }
}

fn suivre(recepteur: RecepteurDevant) -> Result<Suivi> {
    let (c, ecran) = x11rb::connect(None).context("X11")?;
    let racine = c.setup().roots[ecran].root;
    let noms = Noms::new(&c)?.reply()?;
    c.change_window_attributes(
        racine,
        &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE),
    )?
    .check()?;
    let ressources = x11rb::resource_manager::new_from_default(&c).ok();
    let points = ressources.and_then(|r| r.get_value::<f32>("Xft.dpi", "").ok().flatten());
    let echelle = points.filter(|p| *p > 0.).unwrap_or(96.) / 96.;
    let (lecture, reveil) = std::io::pipe().context("réveil")?;
    let surveille = Arc::new(AtomicU32::new(0));
    let vu = surveille.clone();
    let bureau = Bureau { c, racine, noms, echelle, suivie: None };
    let fil = thread::Builder::new()
        .name("surcouche".into())
        .spawn(move || {
            if let Err(e) = bureau.tourner(recepteur, &lecture, &vu) {
                tracing::warn!("fenêtre de devant : {e:#}");
            }
        })
        .context("fil de la surcouche")?;
    Ok(Suivi { fil: Some(fil), surveille, reveil: Some(reveil), poses: Mutex::default() })
}

struct Bureau {
    c: RustConnection,
    racine: Window,
    noms: Noms,
    echelle: f32,
    /// Celle dont on reçoit les déplacements.
    suivie: Option<Window>,
}

impl Bureau {
    fn tourner(
        mut self,
        mut recepteur: RecepteurDevant,
        reveil: &std::io::PipeReader,
        surveille: &AtomicU32,
    ) -> Result<()> {
        let mut dit = None;
        let mut premiere = true;
        loop {
            let (fenetre, vu) = match self.lire() {
                Ok(Some((fenetre, vu))) => (Some(fenetre), Some(vu)),
                // Une fenêtre fermée pendant la lecture rend une erreur.
                Ok(None) | Err(_) => (None, None),
            };
            if premiere || vu != dit {
                (dit, premiere) = (vu, false);
                recepteur(vu);
            }
            let voulue = fenetre.filter(|_| vu.is_some_and(|v| v.pid == surveille.load(SeqCst)));
            if voulue != self.suivie {
                for (f, masque) in
                    [(self.suivie, EventMask::NO_EVENT), (voulue, EventMask::STRUCTURE_NOTIFY)]
                {
                    if let Some(f) = f {
                        let voulu = ChangeWindowAttributesAux::new().event_mask(masque);
                        self.c.change_window_attributes(f, &voulu)?;
                    }
                }
                self.suivie = voulue;
            }
            self.c.flush()?;
            if !self.attendre(reveil)? {
                return Ok(());
            }
        }
    }

    /// Jusqu'au prochain signal utile. Faux : il faut s'arrêter.
    fn attendre(&self, reveil: &std::io::PipeReader) -> Result<bool> {
        loop {
            let mut utile = false;
            while let Some(e) = self.c.poll_for_event()? {
                utile |= match e {
                    Event::PropertyNotify(p) => p.atom == self.noms._NET_ACTIVE_WINDOW,
                    Event::ConfigureNotify(_) | Event::UnmapNotify(_) | Event::MapNotify(_) => true,
                    _ => false,
                };
            }
            if utile {
                return Ok(true);
            }
            let attendu = |fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            let mut deux = [attendu(self.c.stream().as_raw_fd()), attendu(reveil.as_raw_fd())];
            // SAFETY: deux descripteurs ouverts, tenus par les emprunts de cette fonction.
            if unsafe { libc::poll(deux.as_mut_ptr(), 2, -1) } < 0 {
                continue;
            }
            if deux[1].revents & libc::POLLIN != 0 {
                let mut lu = [0; 16];
                std::io::Read::read(&mut &*reveil, &mut lu)?;
                return Ok(true);
            }
            if deux[1].revents != 0 || deux[0].revents & (libc::POLLERR | libc::POLLHUP) != 0 {
                return Ok(false);
            }
        }
    }

    fn nombre(&self, fenetre: Window, nom: u32, genre: AtomEnum) -> Result<Option<u32>> {
        let reponse = self.c.get_property(false, fenetre, nom, genre, 0, 1)?.reply()?;
        Ok(reponse.value32().and_then(|mut v| v.next()))
    }

    fn lire(&self) -> Result<Option<(Window, Devant)>> {
        let active = self.nombre(self.racine, self.noms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW)?;
        let Some(fenetre) = active.filter(|f| *f != 0) else { return Ok(None) };
        let pid = self.nombre(fenetre, self.noms._NET_WM_PID, AtomEnum::CARDINAL)?;
        let Some(pid) = pid else { return Ok(None) };
        let taille = self.c.get_geometry(fenetre)?.reply()?;
        let coin = self.c.translate_coordinates(fenetre, self.racine, 0, 0)?.reply()?;
        let bureau = self.c.get_geometry(self.racine)?.reply()?;
        let (x, y) = (i32::from(coin.dst_x), i32::from(coin.dst_y));
        let (droite, bas) = (x + i32::from(taille.width), y + i32::from(taille.height));
        let (x, y) = (x.max(0), y.max(0));
        let zone = Zone {
            x,
            y,
            largeur: droite.min(bureau.width.into()) - x,
            hauteur: bas.min(bureau.height.into()) - y,
        };
        let visible = zone.largeur > 0 && zone.hauteur > 0;
        Ok(visible.then_some((fenetre, Devant { pid, zone, echelle: self.echelle })))
    }
}
