//! Deuxième client sur la connexion Wayland de GPUI. Il mesure quand chaque image arrive vraiment
//! à l'écran (`wp_presentation`) et porte la piste 1 : une sous-surface placée sous la fenêtre.

use std::{
    any::Any,
    os::fd::{AsFd as _, OwnedFd},
    sync::{Arc, Mutex, PoisonError},
};

use anyhow::{Context as _, Result, bail, ensure};
use gpui_kit::Window;
use media_api::{ContenuImage, ImageVideo, ZoneVideo};
use raw_window_handle::{HasDisplayHandle as _, RawDisplayHandle, RawWindowHandle};
use wayland_backend::client::{Backend, ObjectId};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy as _, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::{self, WlBuffer},
        wl_compositor::WlCompositor,
        wl_region::WlRegion,
        wl_registry::{self, WlRegistry},
        wl_subcompositor::WlSubcompositor,
        wl_subsurface::WlSubsurface,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::{
    linux_dmabuf::zv1::client::{
        zwp_linux_buffer_params_v1::{Flags, ZwpLinuxBufferParamsV1},
        zwp_linux_dmabuf_v1::{self, ZwpLinuxDmabufV1},
    },
    presentation_time::client::{
        wp_presentation::WpPresentation,
        wp_presentation_feedback::{self, WpPresentationFeedback},
    },
    viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
};

use crate::mesures::Compteurs;

type Garde = Option<Arc<dyn Any + Send + Sync>>;

struct Etat {
    compteurs: Arc<Compteurs>,
    /// (format DRM, modificateur) que le compositeur sait lire.
    formats: Vec<(u32, u64)>,
}

/// Connexion partagée avec GPUI, qui garde la main sur sa surface.
pub struct Ecran {
    connexion: Connection,
    file: QueueHandle<Etat>,
    surface: WlSurface,
    presentation: WpPresentation,
    compositeur: WlCompositor,
    sous_compositeur: WlSubcompositor,
    viewporter: WpViewporter,
    dmabuf: ZwpLinuxDmabufV1,
    pub formats: Vec<(u32, u64)>,
}

impl Ecran {
    /// `None` hors de Wayland.
    pub fn new(window: &Window, compteurs: Arc<Compteurs>) -> Result<Option<Self>> {
        let affichage = window.display_handle()?.as_raw();
        let fenetre = raw_window_handle::HasWindowHandle::window_handle(window)?.as_raw();
        let (RawDisplayHandle::Wayland(affichage), RawWindowHandle::Wayland(fenetre)) =
            (affichage, fenetre)
        else {
            return Ok(None);
        };
        // SAFETY: GPUI garde sa connexion et sa surface ouvertes jusqu'à la fermeture de la
        // fenêtre, et le programme se termine sans repasser par ici.
        let (connexion, surface) = unsafe {
            let connexion = Connection::from_backend(Backend::from_foreign_display(
                affichage.display.as_ptr().cast(),
            ));
            let id = ObjectId::from_ptr(WlSurface::interface(), fenetre.surface.as_ptr().cast())?;
            let surface = WlSurface::from_id(&connexion, id)?;
            (connexion, surface)
        };
        let (globales, mut evenements) = registry_queue_init::<Etat>(&connexion)?;
        let file = evenements.handle();
        let mut etat = Etat { compteurs, formats: Vec::new() };
        let mut ecran = Self {
            presentation: globales.bind(&file, 1..=1, ())?,
            compositeur: globales.bind(&file, 4..=6, ())?,
            sous_compositeur: globales.bind(&file, 1..=1, ())?,
            viewporter: globales.bind(&file, 1..=1, ())?,
            // La version 3 annonce les modificateurs un par un, plus simple que la table de la 4.
            dmabuf: globales.bind(&file, 3..=3, ())?,
            connexion,
            file,
            surface,
            formats: Vec::new(),
        };
        evenements.roundtrip(&mut etat)?;
        ecran.formats = std::mem::take(&mut etat.formats);
        std::thread::Builder::new()
            .name("wayland-video".into())
            .spawn(move || ecouter(evenements, etat))?;
        Ok(Some(ecran))
    }

    /// À appeler pendant le dessin : suit la prochaine image envoyée par GPUI.
    pub fn suivre(&self, horodatage_us: i64) {
        self.presentation.feedback(&self.surface, &self.file, horodatage_us);
    }
}

fn ecouter(mut evenements: EventQueue<Etat>, mut etat: Etat) {
    while evenements.blocking_dispatch(&mut etat).is_ok() {}
}

/// Piste 1. Les images vont de la source au compositeur sans réveiller GPUI.
pub struct SousSurface {
    ecran: Arc<Ecran>,
    surface: WlSurface,
    position: WlSubsurface,
    cadrage: WpViewport,
    tampons: Mutex<Vec<Tampon>>,
    zone: Mutex<Option<ZoneVideo>>,
}

struct Tampon {
    fd: Arc<OwnedFd>,
    tampon: WlBuffer,
    garde: Arc<Mutex<Garde>>,
}

impl SousSurface {
    pub fn new(ecran: Arc<Ecran>) -> Self {
        let surface = ecran.compositeur.create_surface(&ecran.file, ());
        let position =
            ecran.sous_compositeur.get_subsurface(&surface, &ecran.surface, &ecran.file, ());
        position.place_below(&ecran.surface);
        position.set_desync();
        // Les clics traversent la vidéo et arrivent à GPUI.
        let vide = ecran.compositeur.create_region(&ecran.file, ());
        surface.set_input_region(Some(&vide));
        vide.destroy();
        let cadrage = ecran.viewporter.get_viewport(&surface, &ecran.file, ());
        Self {
            ecran,
            surface,
            position,
            cadrage,
            tampons: Mutex::new(Vec::new()),
            zone: Mutex::new(None),
        }
    }

    /// Depuis le fil de l'interface, en pixels logiques. La position s'applique avec la prochaine
    /// image de GPUI, la taille avec la prochaine image de la vidéo.
    pub fn placer(&self, zone: ZoneVideo) {
        let mut actuelle = self.zone.lock().unwrap_or_else(PoisonError::into_inner);
        if *actuelle != Some(zone) {
            *actuelle = Some(zone);
            self.position.set_position(zone.x as i32, zone.y as i32);
            self.cadrage
                .set_destination((zone.largeur as i32).max(1), (zone.hauteur as i32).max(1));
        }
    }

    /// Depuis le fil de la source.
    pub fn presenter(&self, image: ImageVideo) -> Result<()> {
        if self.zone.lock().unwrap_or_else(PoisonError::into_inner).is_none() {
            return Ok(());
        }
        let ContenuImage::DmaBuf(dmabuf) = &image.contenu else {
            bail!("la sous-surface attend un DMA-BUF");
        };
        ensure!(!dmabuf.plans.is_empty(), "DMA-BUF sans plan");
        let mut tampons = self.tampons.lock().unwrap_or_else(PoisonError::into_inner);
        let fd = &dmabuf.plans[0].fd;
        let rang = match tampons.iter().position(|t| Arc::ptr_eq(&t.fd, fd)) {
            Some(rang) => rang,
            None => {
                let parametres = self.ecran.dmabuf.create_params(&self.ecran.file, ());
                for (rang, plan) in dmabuf.plans.iter().enumerate() {
                    parametres.add(
                        plan.fd.as_fd(),
                        rang as u32,
                        plan.decalage,
                        plan.pas,
                        (dmabuf.modificateur >> 32) as u32,
                        dmabuf.modificateur as u32,
                    );
                }
                let garde = Arc::new(Mutex::new(None));
                let tampon = parametres.create_immed(
                    image.largeur as i32,
                    image.hauteur as i32,
                    dmabuf.fourcc,
                    Flags::empty(),
                    &self.ecran.file,
                    garde.clone(),
                );
                parametres.destroy();
                tampons.push(Tampon { fd: fd.clone(), tampon, garde });
                tampons.len() - 1
            }
        };
        let tampon = tampons.get(rang).context("tampon perdu")?;
        *tampon.garde.lock().unwrap_or_else(PoisonError::into_inner) = image.garde.clone();
        self.surface.attach(Some(&tampon.tampon), 0, 0);
        self.surface.damage_buffer(0, 0, i32::MAX, i32::MAX);
        self.ecran.presentation.feedback(&self.surface, &self.ecran.file, image.horodatage_us);
        self.surface.commit();
        self.ecran.connexion.flush()?;
        Ok(())
    }
}

impl Dispatch<WpPresentationFeedback, i64> for Etat {
    fn event(
        etat: &mut Self,
        _: &WpPresentationFeedback,
        evenement: wp_presentation_feedback::Event,
        horodatage_us: &i64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match evenement {
            // L'horloge est `CLOCK_MONOTONIC`, comme celle des images.
            wp_presentation_feedback::Event::Presented {
                tv_sec_hi, tv_sec_lo, tv_nsec, ..
            } => {
                let secondes = (i64::from(tv_sec_hi) << 32) | i64::from(tv_sec_lo);
                let a_l_ecran = secondes * 1_000_000 + i64::from(tv_nsec) / 1000;
                etat.compteurs.montree(*horodatage_us, a_l_ecran);
            }
            wp_presentation_feedback::Event::Discarded => etat.compteurs.ecartee(),
            _ => {}
        }
    }
}

impl Dispatch<WlBuffer, Arc<Mutex<Garde>>> for Etat {
    fn event(
        _: &mut Self,
        _: &WlBuffer,
        evenement: wl_buffer::Event,
        garde: &Arc<Mutex<Garde>>,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = evenement {
            garde.lock().unwrap_or_else(PoisonError::into_inner).take();
        }
    }
}

impl Dispatch<ZwpLinuxDmabufV1, ()> for Etat {
    fn event(
        etat: &mut Self,
        _: &ZwpLinuxDmabufV1,
        evenement: zwp_linux_dmabuf_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_linux_dmabuf_v1::Event::Modifier { format, modifier_hi, modifier_lo } = evenement
        {
            let modificateur = (u64::from(modifier_hi) << 32) | u64::from(modifier_lo);
            etat.formats.push((format, modificateur));
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Etat {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Etat: WlCompositor);
delegate_noop!(Etat: WlSubcompositor);
delegate_noop!(Etat: WlSubsurface);
delegate_noop!(Etat: WlRegion);
delegate_noop!(Etat: WpViewporter);
delegate_noop!(Etat: WpViewport);
delegate_noop!(Etat: ZwpLinuxBufferParamsV1);
delegate_noop!(Etat: ignore WpPresentation);
delegate_noop!(Etat: ignore WlSurface);
