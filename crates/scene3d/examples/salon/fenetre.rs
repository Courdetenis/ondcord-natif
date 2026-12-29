use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

use super::Gpu;

struct Salon {
    essai: Option<u8>,
    participants: usize,
    vue: Option<(Arc<Window>, Gpu)>,
    origine: Instant,
    prochain: Instant,
    masque: bool,
    suspendu: bool,
    pause: Option<(Instant, u64)>,
    total: u64,
    debut: Instant,
    images: u64,
    cumul: Duration,
    maximum: Duration,
}

impl Salon {
    fn visible(&mut self) -> bool {
        let Some((fenetre, _)) = &self.vue else { return false };
        let taille = fenetre.inner_size();
        let visible = !self.masque
            && !self.suspendu
            && taille.width > 0
            && taille.height > 0
            && fenetre.is_minimized() != Some(true)
            && fenetre.is_visible() != Some(false);
        if !visible {
            self.pause.get_or_insert((Instant::now(), self.total));
        } else if let Some((debut, compteur)) = self.pause.take() {
            println!(
                "Fenêtre masquée pendant {:.2} s, {} images dessinées",
                debut.elapsed().as_secs_f32(),
                self.total - compteur
            );
            self.reinitialise();
            self.prochain = Instant::now();
        }
        visible
    }

    fn reinitialise(&mut self) {
        self.debut = Instant::now();
        self.images = 0;
        self.cumul = Duration::ZERO;
        self.maximum = Duration::ZERO;
    }

    fn dessine(&mut self) {
        if !self.visible() {
            return;
        }
        let Some((fenetre, gpu)) = &mut self.vue else { return };
        let debut = Instant::now();
        gpu.affiche(self.origine.elapsed().as_secs_f32(), self.participants);
        let duree = debut.elapsed();
        self.total += 1;
        self.images += 1;
        self.cumul += duree;
        self.maximum = self.maximum.max(duree);
        let periode =
            Duration::from_secs_f64(if fenetre.has_focus() { 1. / 60. } else { 1. / 30. });
        self.prochain += periode;
        if self.prochain <= debut {
            self.prochain = debut + periode;
        }
        let secondes = self.debut.elapsed().as_secs_f64();
        if secondes >= 2. {
            let ips = self.images as f64 / secondes;
            let titre = format!(
                "OndCord · Salon · {} personnes · {:.1} i/s · {:.2} ms/image · {} images",
                self.participants,
                ips,
                1000. / ips,
                self.total
            );
            fenetre.set_title(&titre);
            println!(
                "{titre} · appel de rendu moyen {:.2} ms, maximum {:.2} ms",
                self.cumul.as_secs_f64() * 1000. / self.images as f64,
                self.maximum.as_secs_f64() * 1000.
            );
            self.reinitialise();
        }
    }
}

impl ApplicationHandler for Salon {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        self.suspendu = false;
        if self.vue.is_none() {
            let attributs = Window::default_attributes()
                .with_title("OndCord · Salon")
                .with_inner_size(PhysicalSize::new(1280, 600));
            let window = match events.create_window(attributs) {
                Ok(fenetre) => Arc::new(fenetre),
                Err(erreur) => {
                    eprintln!("Création de la fenêtre impossible, {erreur}");
                    events.exit();
                    return;
                }
            };
            let gpu = Gpu::new(Some(window.clone()));
            self.vue = Some((window, gpu));
            self.origine = Instant::now();
            self.reinitialise();
        }
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.suspendu = true;
        self.visible();
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, evenement: WindowEvent) {
        match evenement {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed
                    && event.logical_key == Key::Named(NamedKey::Escape) =>
            {
                events.exit()
            }
            WindowEvent::Occluded(masque) => {
                self.masque = masque;
                self.visible();
            }
            WindowEvent::Resized(taille) => {
                if taille.width > 0
                    && taille.height > 0
                    && let Some((_, gpu)) = &mut self.vue
                {
                    gpu.resize(taille.width, taille.height);
                }
                self.visible();
            }
            WindowEvent::RedrawRequested => self.dessine(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if let (Some(etape), Some((fenetre, _))) = (&mut self.essai, &self.vue) {
            let secondes = self.origine.elapsed().as_secs();
            match (*etape, secondes) {
                (0, 3..) => {
                    *etape = 1;
                    fenetre.set_minimized(true);
                }
                (1, 5..) => {
                    *etape = 2;
                    fenetre.set_minimized(false);
                }
                (_, 8..) => {
                    events.exit();
                    return;
                }
                _ => {}
            }
        }
        if !self.visible() {
            events.set_control_flow(if self.essai.is_some() {
                ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(100))
            } else {
                ControlFlow::Wait
            });
        } else if Instant::now() >= self.prochain {
            if let Some((fenetre, _)) = &self.vue {
                fenetre.request_redraw();
            }
            events.set_control_flow(ControlFlow::Wait);
        } else {
            events.set_control_flow(ControlFlow::WaitUntil(self.prochain));
        }
    }
}

#[allow(clippy::expect_used)]
pub fn lance(n: usize) {
    let events = EventLoop::new().expect("Création de la boucle de fenêtre");
    let maintenant = Instant::now();
    let mut salon = Salon {
        essai: std::env::args().any(|a| a == "--essai").then_some(0),
        participants: n,
        vue: None,
        origine: maintenant,
        prochain: maintenant,
        masque: false,
        suspendu: false,
        pause: None,
        total: 0,
        debut: maintenant,
        images: 0,
        cumul: Duration::ZERO,
        maximum: Duration::ZERO,
    };
    events.run_app(&mut salon).expect("Exécution de la fenêtre");
}
