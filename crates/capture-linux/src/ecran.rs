//! Images de l'écran ou de la fenêtre choisie dans le portail.
//!
//! Chaque image est aussitôt redessinée dans une texture à nous, réduite si besoin : le compositeur
//! récupère son tampon tout de suite, et `video` peut garder l'image aussi longtemps qu'il veut.

use std::{
    cell::RefCell,
    collections::{HashMap, hash_map::Entry},
    os::fd::OwnedFd,
    rc::Rc,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, ensure};
use media_api::{
    CaptureEcran, ChoixSource, ContenuImage, DmaBuf, ErreurMedia, EvenementCapture, GenreSource,
    ImageVideo, RecepteurImages, ReglagesCapture, Resultat, SourceEcran,
};
use pipewire::{
    self as pw,
    loop_::Timeout,
    properties::properties,
    spa::{
        self,
        param::{
            ParamType,
            format::{FormatProperties, MediaSubtype, MediaType},
            video::{VideoFlags, VideoFormat, VideoInfoRaw},
        },
        pod::{Pod, Value},
        utils::{Direction, Fraction, SpaTypes},
    },
    stream::{Stream, StreamFlags, StreamState},
};

use crate::{
    erreur,
    gpu::{Gpu, Import, Toile},
    portail::Session,
    pw::{
        Fil, Ordre, cadences, entete, horodatage_us, id, modificateurs, objet, pod, propriete,
        rectangles, tampons,
    },
};

/// Nom PipeWire, puis nom DRM, qui se lit dans l'autre sens.
const FORMATS: [(VideoFormat, u32); 4] = [
    (VideoFormat::BGRx, u32::from_le_bytes(*b"XR24")),
    (VideoFormat::BGRA, u32::from_le_bytes(*b"AR24")),
    (VideoFormat::RGBx, u32::from_le_bytes(*b"XB24")),
    (VideoFormat::RGBA, u32::from_le_bytes(*b"AB24")),
];

/// Trois images peuvent attendre chez `video`, une quatrième se remplit, une de marge.
const TEXTURES: usize = 5;
const APERCU: (u32, u32) = (320, 180);

#[derive(Default)]
pub struct Ecran {
    // Le fil d'abord : il rend l'accès à PipeWire avant la fin du partage.
    fil: Option<Fil>,
    session: Option<Session>,
}

impl CaptureEcran for Ecran {
    fn choix_source(&self) -> ChoixSource {
        ChoixSource::Systeme
    }

    fn lister(&self) -> Resultat<Vec<SourceEcran>> {
        Ok(Vec::new())
    }

    fn apercu(&self, source: &str) -> Resultat<ImageVideo> {
        let connue = self.session.as_ref().is_some_and(|s| identifiant(s) == source);
        let Some(fil) = self.fil.as_ref().filter(|_| connue) else {
            return Err(ErreurMedia::Introuvable);
        };
        let (dire, reponse) = mpsc::channel();
        fil.ordonner(Ordre::Apercu(dire));
        // Pas de réponse : la capture vient de finir, ou aucune image n'est encore arrivée.
        reponse.recv_timeout(Duration::from_secs(2)).map_err(|_| ErreurMedia::Introuvable)
    }

    fn demarrer(
        &mut self,
        reglages: ReglagesCapture,
        recepteur: RecepteurImages,
    ) -> Resultat<SourceEcran> {
        self.fil = None;
        match (&reglages.source, &self.session) {
            (Some(voulue), Some(session)) if identifiant(session) == *voulue => {}
            (Some(_), _) => return Err(ErreurMedia::Introuvable),
            (None, _) => {
                self.session = None;
                self.session = Some(Session::choisir(reglages.curseur).map_err(erreur)?);
            }
        }
        let session = self.session.as_ref().ok_or(ErreurMedia::Introuvable)?;
        let canal = pw::channel::channel();
        let cible = (session.acces(canal.0.clone()).map_err(erreur)?, session.noeud);
        let fil = Fil::lancer("ondcord-ecran", canal, move |ordres, pret| {
            capturer(cible, reglages, recepteur, ordres, pret)
        });
        self.fil = Some(fil.map_err(erreur)?);
        Ok(SourceEcran {
            id: identifiant(session),
            nom: match session.genre {
                GenreSource::Ecran => "Écran entier".into(),
                GenreSource::Fenetre { .. } => "Fenêtre".into(),
            },
            genre: session.genre.clone(),
        })
    }

    fn arreter(&mut self) {
        self.fil = None;
        self.session = None;
    }
}

fn identifiant(session: &Session) -> String {
    format!("portail-{}", session.noeud)
}

/// D'où viennent les pixels d'un tampon de PipeWire.
enum Source {
    /// La mémoire du compositeur, lue sur place.
    Import(Import),
    /// Le compositeur ne sait pas la partager : l'image est recopiée ici à chaque fois.
    Copie(Toile),
}

/// Une texture à nous, exportée une fois pour toutes.
struct Case {
    toile: Toile,
    dmabuf: DmaBuf,
    /// Seule référence : personne ne lit la texture.
    libre: Arc<()>,
}

struct Etat {
    gpu: Rc<Gpu>,
    reglages: ReglagesCapture,
    recepteur: RecepteurImages,
    format: VideoInfoRaw,
    /// Une source par tampon de PipeWire, gardée tant que le tampon existe.
    sources: HashMap<usize, Source>,
    cases: Vec<Case>,
    /// Case et date de la dernière image rendue, pour l'aperçu.
    derniere: Option<(usize, i64)>,
    prochaine: Instant,
    /// Dernière image arrivée trop tôt. Si rien ne la remplace, elle part à son heure : sinon, un
    /// écran qui s'immobilise resterait affiché avec une image de retard.
    attente: Option<*mut pw::sys::pw_buffer>,
    fin: Option<Fin>,
}

enum Fin {
    Demandee,
    /// Fenêtre fermée, écran débranché, partage arrêté par le bureau.
    Subie(Option<anyhow::Error>),
}

/// `acces` et `noeud` viennent du portail, qui limite l'un à l'autre.
pub fn capturer(
    (acces, noeud): (OwnedFd, u32),
    reglages: ReglagesCapture,
    recepteur: RecepteurImages,
    ordres: pw::channel::Receiver<Ordre>,
    pret: &dyn Fn(),
) -> Result<()> {
    let boucle = pw::main_loop::MainLoopRc::new(None)?;
    let contexte = pw::context::ContextRc::new(&boucle, None)?;
    let coeur = contexte.connect_fd_rc(acces, None)?;
    let gpu = Rc::new(Gpu::nouveau()?);
    let offres = formats(&gpu, reglages.images_par_seconde.max(1))?;
    let etat = Rc::new(RefCell::new(Etat {
        gpu,
        reglages,
        recepteur,
        format: VideoInfoRaw::default(),
        sources: HashMap::new(),
        cases: Vec::new(),
        derniere: None,
        prochaine: Instant::now(),
        attente: None,
        fin: None,
    }));

    let _ordres = ordres.attach(boucle.loop_(), {
        let etat = etat.clone();
        move |ordre| match ordre {
            Ordre::Arreter => etat.borrow_mut().fin = Some(Fin::Demandee),
            Ordre::Terminer => drop(etat.borrow_mut().fin.get_or_insert(Fin::Subie(None))),
            Ordre::Apercu(dire) => {
                if let Some(image) = etat.borrow().apercu() {
                    let _ = dire.send(image);
                }
            }
        }
    });

    let proprietes = properties! {
        *pw::keys::MEDIA_TYPE => "Video",
        *pw::keys::MEDIA_CATEGORY => "Capture",
        *pw::keys::MEDIA_ROLE => "Screen",
        *pw::keys::NODE_NAME => "ondcord-capture-ecran",
    };
    let flux = pw::stream::StreamRc::new(coeur, "ondcord-capture-ecran", proprietes)?;
    let _ecoute = flux
        .add_local_listener_with_user_data(etat.clone())
        .state_changed(|_, etat, _, nouveau| {
            let fin = match nouveau {
                StreamState::Error(e) => Fin::Subie(Some(anyhow!("PipeWire : {e}"))),
                StreamState::Unconnected => Fin::Subie(None),
                _ => return,
            };
            etat.borrow_mut().fin.get_or_insert(fin);
        })
        .param_changed(|flux, etat, id, param| {
            if let (Some(param), true) = (param, id == ParamType::Format.as_raw()) {
                let mut etat = etat.borrow_mut();
                if let Err(e) = format_choisi(flux, &mut etat, param) {
                    etat.fin.get_or_insert(Fin::Subie(Some(e)));
                }
            }
        })
        .remove_buffer(|_, etat, tampon| {
            let mut etat = etat.borrow_mut();
            etat.attente.take_if(|t| *t == tampon);
            etat.sources.remove(&(tampon as usize));
        })
        .process(|flux, etat| {
            let mut etat = etat.borrow_mut();
            // SAFETY: chaque tampon pris est rendu une seule fois, ou gardé dans `attente`.
            unsafe {
                let mut recent = flux.dequeue_raw_buffer();
                if recent.is_null() {
                    return;
                }
                loop {
                    let suivant = flux.dequeue_raw_buffer();
                    if suivant.is_null() {
                        break;
                    }
                    flux.queue_raw_buffer(recent);
                    recent = suivant;
                }
                if let Some(ancien) = etat.attente.replace(recent) {
                    flux.queue_raw_buffer(ancien);
                }
            }
            // Un bureau qui ignore la cadence maximale enverrait 144 ou 280 images par seconde.
            if etat.delai().is_none_or(|d| d < Duration::from_millis(2)) {
                etat.envoyer(flux);
            }
        })
        .register()?;

    let mut refs = offres.iter().map(|o| pod(o)).collect::<Result<Vec<_>>>()?;
    flux.connect(
        Direction::Input,
        Some(noeud),
        StreamFlags::AUTOCONNECT | StreamFlags::DONT_RECONNECT | StreamFlags::MAP_BUFFERS,
        &mut refs,
    )?;
    pret();

    // Aucun réveil sans image ni ordre.
    while etat.borrow().fin.is_none() {
        let delai = etat.borrow().delai();
        if delai.is_some_and(|d| d.is_zero()) {
            etat.borrow_mut().envoyer(&flux);
        } else {
            // Arrondi au-dessus : la boucle compte en millisecondes et tournerait à vide.
            let attente = delai.map(|d| d + Duration::from_millis(1));
            boucle.loop_().iterate(attente.map_or(Timeout::Infinite, Timeout::Finite));
        }
    }
    // La déconnexion rend les tampons, et leurs imports, tant que le contexte OpenGL existe.
    let _ = flux.disconnect();
    let mut etat = etat.borrow_mut();
    if let Some(Fin::Subie(cause)) = etat.fin.take() {
        if let Some(e) = cause {
            tracing::warn!("capture d'écran : {e:#}");
        }
        (etat.recepteur)(EvenementCapture::Terminee);
    }
    Ok(())
}

impl Etat {
    /// Temps avant l'envoi de l'image en attente.
    fn delai(&self) -> Option<Duration> {
        self.attente.map(|_| self.prochaine.saturating_duration_since(Instant::now()))
    }

    fn envoyer(&mut self, flux: &Stream) {
        let Some(tampon) = self.attente.take() else { return };
        let periode = Duration::from_secs(1) / self.reglages.images_par_seconde.max(1);
        self.prochaine = (self.prochaine + periode).max(Instant::now());
        // SAFETY: tampon pris dans `process`, rendu ici une seule fois.
        let resultat = unsafe {
            let resultat = self.traiter(tampon);
            flux.queue_raw_buffer(tampon);
            resultat
        };
        match resultat {
            Ok(Some(image)) => (self.recepteur)(EvenementCapture::Image(image)),
            Ok(None) => {}
            Err(e) => drop(self.fin.get_or_insert(Fin::Subie(Some(e)))),
        }
    }

    /// `None` : rien de neuf dans le tampon, ou toutes les textures sont encore lues.
    ///
    /// # Safety
    /// `tampon` vient de `dequeue_raw_buffer` et n'est pas encore rendu.
    unsafe fn traiter(&mut self, tampon: *mut pw::sys::pw_buffer) -> Result<Option<ImageVideo>> {
        // SAFETY: PipeWire garantit `n_datas` entrées valides, chacune avec son `chunk`.
        let (donnees, date) = unsafe {
            let brut = &*(*tampon).buffer;
            ensure!(brut.n_datas >= 1, "tampon vide");
            (std::slice::from_raw_parts(brut.datas, brut.n_datas as usize), horodatage_us(tampon))
        };
        // SAFETY: même garantie.
        let morceaux: Vec<_> = donnees.iter().map(|d| unsafe { *d.chunk }).collect();
        if morceaux[0].flags & spa::sys::SPA_CHUNK_FLAG_CORRUPTED as i32 != 0 {
            return Ok(None); // Par exemple un mouvement du curseur seul.
        }
        let (largeur, hauteur) = (self.format.size().width, self.format.size().height);
        let (nom, fourcc) = *FORMATS
            .iter()
            .find(|(f, _)| *f == self.format.format())
            .context("format d'image inattendu")?;

        let cle = tampon as usize;
        if donnees[0].type_ == spa::sys::SPA_DATA_DmaBuf {
            if !self.sources.contains_key(&cle) {
                let plans: Vec<_> = donnees
                    .iter()
                    .zip(&morceaux)
                    .map(|(d, m)| (d.fd as i32, m.offset, m.stride as u32))
                    .collect();
                let modificateur = self.format.modifier();
                let import = self.gpu.importer((largeur, hauteur), fourcc, modificateur, &plans)?;
                self.sources.insert(cle, Source::Import(import));
            }
        } else {
            let (debut, pas) = (morceaux[0].offset as usize, morceaux[0].stride as u32);
            let taille = pas as usize * hauteur as usize;
            ensure!(!donnees[0].data.is_null() && pas >= largeur * 4, "image illisible");
            ensure!(debut + taille <= donnees[0].maxsize as usize, "image tronquée");
            // SAFETY: MAP_BUFFERS a projeté `maxsize` octets, et le tampon est à nous.
            let pixels = unsafe {
                std::slice::from_raw_parts(donnees[0].data.cast::<u8>().add(debut), taille)
            };
            let copie = match self.sources.entry(cle) {
                Entry::Occupied(e) => e.into_mut(),
                Entry::Vacant(e) => {
                    e.insert(Source::Copie(Toile::rgba(&self.gpu, largeur, hauteur)?))
                }
            };
            if let Source::Copie(toile) = copie {
                let inverse = matches!(nom, VideoFormat::BGRx | VideoFormat::BGRA);
                self.gpu.televerser(toile, pixels, pas / 4, inverse);
            }
        }
        let source = match &self.sources[&cle] {
            Source::Import(i) => i.image(),
            Source::Copie(t) => t.image(),
        };

        let sortie =
            reduire((largeur, hauteur), (self.reglages.largeur_max, self.reglages.hauteur_max));
        if self.cases.first().is_none_or(|c| c.toile.taille() != sortie) {
            self.derniere = None;
            self.cases = (0..TEXTURES)
                .map(|_| {
                    let (toile, dmabuf) = self.gpu.exporter(sortie.0, sortie.1)?;
                    Ok(Case { toile, dmabuf, libre: Arc::new(()) })
                })
                .collect::<Result<_>>()?;
        }
        let Some(n) = self.cases.iter_mut().position(|c| Arc::get_mut(&mut c.libre).is_some())
        else {
            return Ok(None);
        };
        self.gpu.copier(source, &self.cases[n].toile);
        // Terminé avant de rendre l'image : ni le compositeur ni l'encodeur n'attendent nos dessins.
        self.gpu.attendre()?;
        self.derniere = Some((n, date));

        let case = &self.cases[n];
        let (contenu, garde) = if self.reglages.en_memoire {
            (ContenuImage::Nv12(Arc::new(self.gpu.lire_nv12(&case.toile, sortie)?)), None)
        } else {
            (ContenuImage::DmaBuf(case.dmabuf.clone()), Some(case.libre.clone() as _))
        };
        let (largeur, hauteur) = sortie;
        Ok(Some(ImageVideo { largeur, hauteur, horodatage_us: date, contenu, garde }))
    }

    fn apercu(&self) -> Option<ImageVideo> {
        let (n, horodatage_us) = self.derniere?;
        let toile = &self.cases[n].toile;
        let (largeur, hauteur) = reduire(toile.taille(), APERCU);
        let nv12 = self.gpu.lire_nv12(toile, (largeur, hauteur)).ok()?;
        let contenu = ContenuImage::Nv12(Arc::new(nv12));
        Some(ImageVideo { largeur, hauteur, horodatage_us, contenu, garde: None })
    }
}

/// Plus grande taille paire qui tient dans `max` en gardant les proportions, sans agrandir.
fn reduire((l, h): (u32, u32), max: (u32, u32)) -> (u32, u32) {
    let echelle = (f64::from(max.0) / f64::from(l)).min(f64::from(max.1) / f64::from(h)).min(1.0);
    let pair = |v: u32| (((f64::from(v) * echelle).round() as u32) & !1).max(2);
    (pair(l), pair(h))
}

/// D'abord les DMA-BUF que la carte sait lire, puis la mémoire centrale pour un compositeur qui ne
/// sait pas partager les siens, ou qui tourne sur une autre carte.
fn formats(gpu: &Gpu, ips: u32) -> Result<Vec<Vec<u8>>> {
    let offre = |format: VideoFormat, modificateur| {
        let mut p = vec![
            propriete(FormatProperties::MediaType, id(MediaType::Video.as_raw())),
            propriete(FormatProperties::MediaSubtype, id(MediaSubtype::Raw.as_raw())),
            propriete(FormatProperties::VideoFormat, id(format.as_raw())),
        ];
        p.extend(modificateur);
        p.extend([
            propriete(FormatProperties::VideoSize, rectangles((1920, 1080), (16384, 16384))),
            // Cadence variable : une image quand l'écran change, `ips` au plus.
            propriete(
                FormatProperties::VideoFramerate,
                Value::Fraction(Fraction { num: 0, denom: 1 }),
            ),
            propriete(FormatProperties::VideoMaxFramerate, cadences(1, ips)),
        ]);
        objet(SpaTypes::ObjectParamFormat, ParamType::EnumFormat, p)
    };
    let mut offres = Vec::new();
    for (format, fourcc) in FORMATS {
        // Pas d'extension DMA-BUF : il reste la mémoire centrale.
        let lus: Vec<i64> =
            gpu.modificateurs(fourcc).unwrap_or_default().iter().map(|m| *m as i64).collect();
        if !lus.is_empty() {
            offres.push(offre(format, Some(modificateurs(lus)))?);
        }
    }
    for (format, _) in FORMATS {
        offres.push(offre(format, None)?);
    }
    Ok(offres)
}

fn format_choisi(flux: &Stream, etat: &mut Etat, param: &Pod) -> Result<()> {
    etat.format.parse(param).context("format vidéo illisible")?;
    let types = if etat.format.flags().contains(VideoFlags::MODIFIER) {
        1 << spa::sys::SPA_DATA_DmaBuf
    } else {
        1 << spa::sys::SPA_DATA_MemFd | 1 << spa::sys::SPA_DATA_MemPtr
    };
    flux.update_params(&mut [pod(&tampons(4, types)?)?, pod(&entete()?)?])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garde_les_proportions_et_des_tailles_paires() {
        for (source, max, attendu) in [
            ((2560, 1440), (1920, 1080), (1920, 1080)),
            ((1280, 801), (1920, 1080), (1280, 800)),
            ((1080, 1920), (1920, 1080), (608, 1080)),
            ((3440, 1440), (1920, 1080), (1920, 804)),
            ((1, 1), (1920, 1080), (2, 2)),
        ] {
            assert_eq!(reduire(source, max), attendu, "{source:?}");
        }
    }
}
