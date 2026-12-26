//! Fil qui crée les images à 60 par seconde et les passe à l'affichage.

use std::{
    sync::{Arc, Condvar, Mutex, PoisonError, atomic::Ordering::Relaxed},
    thread::JoinHandle,
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result};
use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use media_api::{ContenuImage, ImageVideo, Nv12};
use smallvec::smallvec;

use crate::{
    mesures::{Compteurs, cpu_du_fil, maintenant_us},
    mire::{HAUTEUR, IMAGES_PAR_SECONDE, LARGEUR, Peintre, nv12_vers_bgra},
};

pub enum Image {
    Video(ImageVideo),
    /// Piste 3 : les pixels, dans l'ordre BVRA attendu par `paint_image`.
    Pixels {
        pixels: Arc<RenderImage>,
        horodatage_us: i64,
    },
}

pub type Fabrique = Box<dyn FnMut(u64) -> Result<Option<Image>> + Send>;
pub type Sortie = Box<dyn FnMut(Image) -> Result<()> + Send>;

/// `conversion` : part de NV12, comme avec un vrai décodeur. Sinon, les pixels arrivent prêts.
pub fn pixels_cpu(conversion: bool) -> Fabrique {
    let peintre = Peintre::default();
    let pixels = (LARGEUR * HAUTEUR) as usize;
    let (mut y, mut uv) = (vec![0; pixels], vec![0; pixels / 2]);
    Box::new(move |numero| {
        let octets = if conversion {
            peintre.nv12(numero, &mut y, &mut uv);
            nv12_vers_bgra(&y, &uv)
        } else {
            peintre.bgra(numero)
        };
        let image =
            RgbaImage::from_raw(LARGEUR, HAUTEUR, octets).context("taille d'image fausse")?;
        let pixels = Arc::new(RenderImage::new(smallvec![Frame::new(image)]));
        Ok(Some(Image::Pixels { pixels, horodatage_us: maintenant_us() }))
    })
}

/// Comme un décodeur logiciel : quatre tampons NV12 réutilisés.
pub fn nv12_cpu() -> Fabrique {
    let peintre = Peintre::default();
    let pixels = (LARGEUR * HAUTEUR) as usize;
    let mut tampons = std::array::from_fn::<_, 4, _>(|_| {
        Arc::new(Nv12 {
            y: vec![0; pixels],
            pas_y: LARGEUR,
            uv: vec![0; pixels / 2],
            pas_uv: LARGEUR,
        })
    });
    Box::new(move |numero| {
        let Some(tampon) = tampons.iter_mut().find(|t| Arc::strong_count(t) == 1) else {
            return Ok(None);
        };
        let nv12 = Arc::get_mut(tampon).context("tampon encore lu")?;
        peintre.nv12(numero, &mut nv12.y, &mut nv12.uv);
        Ok(Some(Image::Video(ImageVideo {
            largeur: LARGEUR,
            hauteur: HAUTEUR,
            horodatage_us: maintenant_us(),
            contenu: ContenuImage::Nv12(tampon.clone()),
            garde: None,
        })))
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Etat {
    Visible,
    /// La source s'arrête, comme le fera le décodage.
    Masquee,
    Finie,
}

/// Entre le fil de la source et celui de l'interface.
pub struct Partage {
    pub compteurs: Arc<Compteurs>,
    en_attente: Mutex<Option<Image>>,
    etat: Mutex<Etat>,
    reprise: Condvar,
    fil: Mutex<Option<JoinHandle<()>>>,
    reveil: async_channel::Sender<()>,
    /// Texte posé sur la vidéo quand on regarde un vrai partage. Vide dans le banc.
    message: Mutex<String>,
}

impl Partage {
    /// Le récepteur se déclenche à chaque nouvelle image.
    pub fn new() -> (Arc<Self>, async_channel::Receiver<()>) {
        let (reveil, reveille) = async_channel::bounded(1);
        let partage = Self {
            compteurs: Default::default(),
            en_attente: Default::default(),
            etat: Mutex::new(Etat::Visible),
            reprise: Condvar::new(),
            fil: Default::default(),
            reveil,
            message: Default::default(),
        };
        (Arc::new(partage), reveille)
    }

    /// La plus récente remplace celle que l'interface n'a pas eu le temps de prendre.
    pub fn deposer(&self, image: Image) {
        *self.en_attente.lock().unwrap_or_else(PoisonError::into_inner) = Some(image);
        let _ = self.reveil.try_send(());
    }

    pub fn prendre(&self) -> Option<Image> {
        self.en_attente.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    pub fn montrer(&self, visible: bool) {
        self.changer(if visible { Etat::Visible } else { Etat::Masquee });
    }

    pub fn visible(&self) -> bool {
        *self.etat.lock().unwrap_or_else(PoisonError::into_inner) == Etat::Visible
    }

    pub fn dire(&self, message: impl Into<String>) {
        *self.message.lock().unwrap_or_else(PoisonError::into_inner) = message.into();
    }

    /// Pendant un vrai partage seulement : le texte passe des étapes aux mesures.
    pub fn mesurer(&self, bilan: String) {
        if self.compteurs.generees.load(Relaxed) > 0 && !self.message().is_empty() {
            self.dire(bilan);
        }
    }

    pub fn message(&self) -> String {
        self.message.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Attend la fin de la source : la quitter en plein appel du pilote plante à la sortie.
    pub fn quitter(&self) -> ! {
        self.changer(Etat::Finie);
        if let Some(fil) = self.fil.lock().unwrap_or_else(PoisonError::into_inner).take()
            && fil.join().is_err()
        {
            std::process::exit(1);
        }
        std::process::exit(0)
    }

    fn changer(&self, etat: Etat) {
        *self.etat.lock().unwrap_or_else(PoisonError::into_inner) = etat;
        self.reprise.notify_all();
    }

    /// Faux quand c'est fini.
    fn attendre_visible(&self) -> bool {
        let etat = self.etat.lock().unwrap_or_else(PoisonError::into_inner);
        let etat = self.reprise.wait_while(etat, |etat| *etat == Etat::Masquee);
        *etat.unwrap_or_else(PoisonError::into_inner) != Etat::Finie
    }
}

pub fn lancer(partage: Arc<Partage>, mut fabrique: Fabrique, mut sortie: Sortie) -> Result<()> {
    let suivi = partage.clone();
    let mut boucle = move || -> Result<()> {
        let periode = Duration::from_secs(1) / IMAGES_PAR_SECONDE;
        let mut echeance = Instant::now();
        let mut numero = 0;
        while partage.attendre_visible() {
            let compteurs = &partage.compteurs;
            match fabrique(numero)? {
                Some(image) => {
                    compteurs.generees.fetch_add(1, Relaxed);
                    sortie(image)?;
                }
                None => {
                    compteurs.sautees.fetch_add(1, Relaxed);
                }
            }
            compteurs.source_cpu_us.store(cpu_du_fil().as_micros() as u64, Relaxed);
            numero += 1;
            echeance += periode;
            match echeance.checked_duration_since(Instant::now()) {
                Some(attente) => std::thread::sleep(attente),
                // En retard ou de retour après une pause : repart de maintenant.
                None => echeance = Instant::now(),
            }
        }
        Ok(())
    };
    let fil = std::thread::Builder::new().name("source-video".into()).spawn(move || {
        if let Err(erreur) = boucle() {
            eprintln!("source arrêtée : {erreur:#}");
            std::process::exit(1);
        }
    })?;
    *suivi.fil.lock().unwrap_or_else(PoisonError::into_inner) = Some(fil);
    Ok(())
}
