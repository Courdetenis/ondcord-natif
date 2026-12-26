//! Images d'un nœud PipeWire, reçues en DMA-BUF. Sert au portail et à la mire de test.

use std::{
    cell::RefCell,
    collections::HashMap,
    os::fd::{AsRawFd, OwnedFd},
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, ensure};
use pipewire::{
    self as pw,
    properties::properties,
    spa::{
        self,
        param::{
            ParamType,
            format::{FormatProperties, MediaSubtype, MediaType},
            video::{VideoFormat, VideoInfoRaw},
        },
        pod::{ChoiceValue, Object, Pod, Property, PropertyFlags, Value},
        utils::{Choice, ChoiceEnum, ChoiceFlags, Direction, Fraction, Id, Rectangle, SpaTypes},
    },
    stream::{Stream, StreamFlags, StreamState},
};

use crate::{
    chaine::Chaine,
    gpu::{Gpu, Import, Tampon, Toile},
    mesures::ajouter,
};

/// Nom PipeWire, puis nom DRM, qui se lit dans l'autre sens.
const FORMATS: [(VideoFormat, u32); 4] = [
    (VideoFormat::BGRx, u32::from_le_bytes(*b"XR24")),
    (VideoFormat::BGRA, u32::from_le_bytes(*b"AR24")),
    (VideoFormat::RGBx, u32::from_le_bytes(*b"XB24")),
    (VideoFormat::RGBA, u32::from_le_bytes(*b"AB24")),
];

pub enum Cible {
    /// Accès limité et nœud donnés par le portail ScreenCast.
    Portail { acces: OwnedFd, noeud: u32 },
    /// Nom d'un nœud vidéo, pour les essais.
    Noeud(String),
}

struct Etat {
    chaine: Chaine,
    format: VideoInfoRaw,
    /// Un import par tampon de PipeWire, gardé tant que le tampon existe.
    imports: HashMap<usize, Import>,
    periode: Duration,
    prochaine: Instant,
    /// Dernière image arrivée trop tôt. Si rien ne la remplace, elle est encodée au repos suivant :
    /// sinon, un écran qui s'immobilise resterait affiché avec une image de retard.
    attente: Option<*mut pw::sys::pw_buffer>,
    fin: Option<Result<()>>,
}

/// À appeler avant toute fonction de PipeWire, dans un programme qui contient le SDK LiveKit.
///
/// `libwebrtc.a` contient ses propres `pw_init`, `pw_stream_new`, etc. : des relais vers des
/// pointeurs nuls tant que sa capture d'écran ne les a pas remplis. L'éditeur de liens les préfère à
/// ceux de libpipewire, et le premier appel de la crate `pipewire` saute à l'adresse zéro. On remplit
/// donc ces pointeurs avec la fonction prévue pour cela. Si elle disparaît d'une version future de
/// WebRTC, l'édition de liens échoue : rien ne casse en silence.
pub fn demarrer_pipewire() -> Result<()> {
    unsafe extern "C" {
        #[link_name = "_ZN14modules_portal18InitializePipewireEPv"]
        fn initialiser_relais(bibliotheque: *mut libc::c_void);
    }
    static RELAIS: std::sync::Once = std::sync::Once::new();
    // SAFETY: la bibliothèque est déjà chargée, elle le reste, et les pointeurs sont remplis une fois.
    unsafe {
        let bibliotheque = libc::dlopen(c"libpipewire-0.3.so.0".as_ptr(), libc::RTLD_NOW);
        ensure!(!bibliotheque.is_null(), "libpipewire-0.3.so.0 introuvable");
        RELAIS.call_once(|| initialiser_relais(bibliotheque));
    }
    pw::init();
    Ok(())
}

pub fn capturer(cible: Cible, chaine: Chaine, ips: u32, arret: &'static AtomicBool) -> Result<()> {
    demarrer_pipewire()?;
    let boucle = pw::main_loop::MainLoopRc::new(None)?;
    let contexte = pw::context::ContextRc::new(&boucle, None)?;
    let mut proprietes = properties! {
        *pw::keys::MEDIA_TYPE => "Video",
        *pw::keys::MEDIA_CATEGORY => "Capture",
        *pw::keys::MEDIA_ROLE => "Screen",
        *pw::keys::NODE_NAME => "ondcord-capture-ecran",
    };
    let (noyau, noeud) = match cible {
        Cible::Portail { acces, noeud } => (contexte.connect_fd_rc(acces, None)?, Some(noeud)),
        Cible::Noeud(nom) => {
            proprietes.insert("target.object", nom);
            (contexte.connect_rc(None)?, None)
        }
    };

    let params = formats(&chaine.gpu, ips)?;
    let etat = Rc::new(RefCell::new(Etat {
        chaine,
        format: VideoInfoRaw::default(),
        imports: HashMap::new(),
        periode: Duration::from_secs(1) / ips,
        prochaine: Instant::now(),
        attente: None,
        fin: None,
    }));

    let flux = pw::stream::StreamRc::new(noyau, "ondcord-capture-ecran", proprietes)?;
    let _ecoute = flux
        .add_local_listener_with_user_data(etat.clone())
        .state_changed({
            let boucle = boucle.clone();
            move |_, etat, ancien, nouveau| {
                eprintln!("capture : {ancien:?} -> {nouveau:?}");
                let fin = match nouveau {
                    StreamState::Error(e) => Err(anyhow!("PipeWire : {e}")),
                    StreamState::Unconnected => Ok(()),
                    _ => return,
                };
                etat.borrow_mut().fin.get_or_insert(fin);
                boucle.quit();
            }
        })
        .param_changed(|flux, etat, id, param| {
            if let (Some(param), true) = (param, id == ParamType::Format.as_raw()) {
                let mut etat = etat.borrow_mut();
                if let Err(e) = format_choisi(flux, &mut etat, param) {
                    etat.fin = Some(Err(e));
                }
            }
        })
        .remove_buffer(|_, etat, tampon| {
            let mut etat = etat.borrow_mut();
            etat.attente.take_if(|t| *t == tampon);
            if let Some(import) = etat.imports.remove(&(tampon as usize)) {
                etat.chaine.gpu.liberer(import);
            }
        })
        .process(|flux, etat| {
            let mut etat = etat.borrow_mut();
            // SAFETY: chaque tampon pris est rendu, une seule fois, avant la fin de l'appel.
            unsafe {
                let mut recent = flux.dequeue_raw_buffer();
                if recent.is_null() {
                    return;
                }
                ajouter(&etat.chaine.mesures.capturees, 1);
                loop {
                    let suivant = flux.dequeue_raw_buffer();
                    if suivant.is_null() {
                        break;
                    }
                    flux.queue_raw_buffer(recent);
                    ajouter(&etat.chaine.mesures.capturees, 1);
                    ajouter(&etat.chaine.mesures.perdues, 1);
                    recent = suivant;
                }
                if let Some(ancien) = etat.attente.take() {
                    flux.queue_raw_buffer(ancien);
                    ajouter(&etat.chaine.mesures.ecartees, 1);
                }
                // Un bureau qui ignore la cadence maximale enverrait 144 ou 280 images par seconde.
                if Instant::now() + Duration::from_millis(2) < etat.prochaine {
                    etat.attente = Some(recent);
                    return;
                }
                encoder_et_rendre(flux, &mut etat, recent);
            }
        })
        .register()?;

    let mut refs = params.iter().map(|p| pod(p)).collect::<Result<Vec<_>>>()?;
    flux.connect(
        Direction::Input,
        noeud,
        StreamFlags::AUTOCONNECT | StreamFlags::DONT_RECONNECT,
        &mut refs,
    )?;

    let minuterie = boucle.loop_().add_timer({
        let (etat, boucle, flux) = (etat.clone(), boucle.clone(), flux.clone());
        move |_| {
            let mut etat = etat.borrow_mut();
            if let Some(tampon) = etat.attente.take() {
                // SAFETY: tampon pris dans `process` et pas encore rendu.
                unsafe { encoder_et_rendre(&flux, &mut etat, tampon) };
            }
            if let Err(e) = etat.chaine.repos() {
                etat.fin.get_or_insert(Err(e));
            }
            if etat.fin.is_some() || arret.load(Relaxed) {
                boucle.quit();
            }
        }
    });
    let pas = Some(Duration::from_millis(50));
    minuterie.update_timer(pas, pas).into_result()?;
    boucle.run();
    // La déconnexion rend les tampons, et leurs imports, tant que le contexte OpenGL existe.
    flux.disconnect()?;
    let fin = etat.borrow_mut().fin.take();
    fin.unwrap_or(Ok(()))
}

/// Une offre par format que la carte sait lire. Pas d'offre en mémoire centrale : si le bureau ne
/// sait pas partager une texture, la négociation échoue au lieu de recopier en silence.
fn formats(gpu: &Gpu, ips: u32) -> Result<Vec<Vec<u8>>> {
    let mut offres = Vec::new();
    for (format, fourcc) in FORMATS {
        let modificateurs: Vec<i64> =
            gpu.modificateurs(fourcc)?.into_iter().map(|m| m as i64).collect();
        let Some(&premier) = modificateurs.first() else { continue };
        let fraction = |num| Fraction { num, denom: 1 };
        offres.push(objet(
            SpaTypes::ObjectParamFormat,
            ParamType::EnumFormat,
            vec![
                propriete(FormatProperties::MediaType, id(MediaType::Video.as_raw())),
                propriete(FormatProperties::MediaSubtype, id(MediaSubtype::Raw.as_raw())),
                propriete(FormatProperties::VideoFormat, id(format.as_raw())),
                Property {
                    key: FormatProperties::VideoModifier.as_raw(),
                    flags: PropertyFlags::MANDATORY | PropertyFlags::DONT_FIXATE,
                    value: Value::Choice(ChoiceValue::Long(Choice(
                        ChoiceFlags::empty(),
                        ChoiceEnum::Enum { default: premier, alternatives: modificateurs },
                    ))),
                },
                propriete(
                    FormatProperties::VideoSize,
                    Value::Choice(ChoiceValue::Rectangle(Choice(
                        ChoiceFlags::empty(),
                        ChoiceEnum::Range {
                            default: Rectangle { width: 1920, height: 1080 },
                            min: Rectangle { width: 1, height: 1 },
                            max: Rectangle { width: 16384, height: 16384 },
                        },
                    ))),
                ),
                // Cadence variable : une image quand l'écran change, `ips` au plus.
                propriete(FormatProperties::VideoFramerate, Value::Fraction(fraction(0))),
                propriete(
                    FormatProperties::VideoMaxFramerate,
                    Value::Choice(ChoiceValue::Fraction(Choice(
                        ChoiceFlags::empty(),
                        ChoiceEnum::Range {
                            default: fraction(ips),
                            min: fraction(1),
                            max: fraction(ips),
                        },
                    ))),
                ),
            ],
        )?);
    }
    ensure!(!offres.is_empty(), "la carte n'importe aucun format DMA-BUF");
    Ok(offres)
}

fn format_choisi(flux: &Stream, etat: &mut Etat, param: &Pod) -> Result<()> {
    etat.format.parse(param).context("format vidéo illisible")?;
    let f = etat.format;
    eprintln!(
        "capture : {:?} {}x{}, modificateur {:#x}, {}/{} i/s au plus",
        f.format(),
        f.size().width,
        f.size().height,
        f.modifier(),
        f.max_framerate().num,
        f.max_framerate().denom,
    );
    let tampons = parametres_tampons(4)?;
    let entete = objet(
        SpaTypes::ObjectParamMeta,
        ParamType::Meta,
        vec![
            Property::new(spa::sys::SPA_PARAM_META_type, id(spa::sys::SPA_META_Header)),
            Property::new(
                spa::sys::SPA_PARAM_META_size,
                Value::Int(size_of::<spa::sys::spa_meta_header>() as i32),
            ),
        ],
    )?;
    flux.update_params(&mut [pod(&tampons)?, pod(&entete)?])?;
    Ok(())
}

unsafe fn encoder_et_rendre(flux: &Stream, etat: &mut Etat, tampon: *mut pw::sys::pw_buffer) {
    unsafe {
        if let Err(e) = traiter(etat, tampon) {
            ajouter(&etat.chaine.mesures.perdues, 1);
            etat.fin.get_or_insert(Err(e));
        }
        // L'encodage est terminé : le compositeur peut redessiner dans ce tampon.
        flux.queue_raw_buffer(tampon);
    }
}

unsafe fn traiter(etat: &mut Etat, tampon: *mut pw::sys::pw_buffer) -> Result<()> {
    etat.prochaine = (etat.prochaine + etat.periode).max(Instant::now());

    let (donnee, morceau, date) = unsafe {
        let brut = &*(*tampon).buffer;
        ensure!(brut.n_datas >= 1, "tampon vide");
        let donnee = &*brut.datas;
        ensure!(
            donnee.type_ == spa::sys::SPA_DATA_DmaBuf,
            "le bureau n'envoie pas de DMA-BUF (type {})",
            donnee.type_
        );
        ensure!(brut.n_datas == 1, "tampon à {} plans non géré", brut.n_datas);
        let metas = std::slice::from_raw_parts(brut.metas, brut.n_metas as usize);
        let date = metas
            .iter()
            .find(|m| m.type_ == spa::sys::SPA_META_Header)
            .map_or(0, |m| (*m.data.cast::<spa::sys::spa_meta_header>()).pts);
        (donnee, &*donnee.chunk, date)
    };
    if morceau.flags & spa::sys::SPA_CHUNK_FLAG_CORRUPTED as i32 != 0 {
        ajouter(&etat.chaine.mesures.ecartees, 1);
        return Ok(()); // Rien de neuf dans l'image, par exemple un mouvement du curseur seul.
    }
    if date > 0 {
        let age = (monotone_ns() - date).max(0) / 1000;
        ajouter(&etat.chaine.mesures.age_us, age as u64);
    }

    let cle = tampon as usize;
    if !etat.imports.contains_key(&cle) {
        let f = etat.format;
        let fourcc = FORMATS.iter().find(|(p, _)| *p == f.format()).context("format inattendu")?.1;
        let import = etat.chaine.gpu.importer(&Tampon {
            fd: donnee.fd as i32,
            largeur: f.size().width,
            hauteur: f.size().height,
            fourcc,
            modificateur: f.modifier(),
            decalage: morceau.offset,
            pas: morceau.stride as u32,
        })?;
        etat.imports.insert(cle, import);
    }
    etat.chaine.image(&etat.imports[&cle])
}

/// Nœud vidéo de test : la mire, en DMA-BUF, comme un compositeur. Ne touche pas à l'écran.
pub fn mire(
    nom: &str,
    (largeur, hauteur): (u32, u32),
    ips: u32,
    arret: &'static AtomicBool,
) -> Result<()> {
    demarrer_pipewire()?;
    let boucle = pw::main_loop::MainLoopRc::new(None)?;
    let contexte = pw::context::ContextRc::new(&boucle, None)?;
    let noyau = contexte.connect_rc(None)?;
    let gpu = Rc::new(Gpu::nouveau()?);
    let modele = gpu.exporter(largeur, hauteur)?.2;
    let format = FORMATS.iter().find(|f| f.1 == modele.fourcc).context("format exporté inconnu")?.0;

    let flux = pw::stream::StreamRc::new(
        noyau,
        nom,
        properties! {
            *pw::keys::MEDIA_CLASS => "Stream/Output/Video",
            *pw::keys::NODE_NAME => nom,
            *pw::keys::NODE_DESCRIPTION => "Mire de test OndCord",
        },
    )?;
    let toiles: Rc<RefCell<HashMap<usize, (Toile, OwnedFd)>>> = Rc::default();
    let erreur = Rc::new(RefCell::new(None));
    let _ecoute = flux
        .add_local_listener_with_user_data((erreur.clone(), boucle.clone()))
        .state_changed(|_, _, ancien, nouveau| eprintln!("mire : {ancien:?} -> {nouveau:?}"))
        .param_changed(|flux, (erreur, boucle), id, param| {
            if param.is_some()
                && id == ParamType::Format.as_raw()
                && let Err(e) = parametres_tampons(3).and_then(|tampons| {
                    flux.update_params(&mut [pod(&tampons)?])?;
                    Ok(())
                })
            {
                *erreur.borrow_mut() = Some(e);
                boucle.quit();
            }
        })
        .add_buffer({
            let (gpu, toiles) = (gpu.clone(), toiles.clone());
            move |_, (erreur, boucle), tampon| {
                let (toile, fd, t) = match gpu.exporter(largeur, hauteur) {
                    Ok(t) => t,
                    Err(e) => {
                        *erreur.borrow_mut() = Some(e);
                        boucle.quit();
                        return;
                    }
                };
                // SAFETY: PipeWire vient de créer ce tampon et attend que nous le remplissions.
                unsafe {
                    let donnee = &mut *(*(*tampon).buffer).datas;
                    donnee.type_ = spa::sys::SPA_DATA_DmaBuf;
                    donnee.flags = spa::sys::SPA_DATA_FLAG_READWRITE;
                    donnee.fd = fd.as_raw_fd().into();
                    donnee.maxsize = t.pas * hauteur;
                    let morceau = &mut *donnee.chunk;
                    morceau.offset = t.decalage;
                    morceau.stride = t.pas as i32;
                    morceau.size = t.pas * hauteur;
                }
                toiles.borrow_mut().insert(tampon as usize, (toile, fd));
            }
        })
        .remove_buffer({
            let toiles = toiles.clone();
            move |_, _, tampon| drop(toiles.borrow_mut().remove(&(tampon as usize)))
        })
        .register()?;

    let offre = objet(
        SpaTypes::ObjectParamFormat,
        ParamType::EnumFormat,
        vec![
            propriete(FormatProperties::MediaType, id(MediaType::Video.as_raw())),
            propriete(FormatProperties::MediaSubtype, id(MediaSubtype::Raw.as_raw())),
            propriete(FormatProperties::VideoFormat, id(format.as_raw())),
            Property {
                key: FormatProperties::VideoModifier.as_raw(),
                flags: PropertyFlags::MANDATORY,
                value: Value::Long(modele.modificateur as i64),
            },
            propriete(
                FormatProperties::VideoSize,
                Value::Rectangle(Rectangle { width: largeur, height: hauteur }),
            ),
            propriete(
                FormatProperties::VideoFramerate,
                Value::Fraction(Fraction { num: 0, denom: 1 }),
            ),
            // Sans plafond : c'est au récepteur de se protéger.
            propriete(
                FormatProperties::VideoMaxFramerate,
                Value::Choice(ChoiceValue::Fraction(Choice(
                    ChoiceFlags::empty(),
                    ChoiceEnum::Range {
                        default: Fraction { num: ips, denom: 1 },
                        min: Fraction { num: 1, denom: 1 },
                        max: Fraction { num: ips, denom: 1 },
                    },
                ))),
            ),
        ],
    )?;
    flux.connect(
        Direction::Output,
        None,
        StreamFlags::DRIVER | StreamFlags::ALLOC_BUFFERS,
        &mut [pod(&offre)?],
    )?;

    let numero = std::cell::Cell::new(0);
    let minuterie = boucle.loop_().add_timer({
        let (flux, boucle) = (flux.clone(), boucle.clone());
        move |_| {
            if arret.load(Relaxed) {
                boucle.quit();
            }
            if flux.state() != StreamState::Streaming {
                return;
            }
            // SAFETY: tampon pris puis rendu dans le même appel.
            unsafe {
                let tampon = flux.dequeue_raw_buffer();
                if tampon.is_null() {
                    return; // Le récepteur garde tout : cette image est perdue.
                }
                if let Some((toile, _)) = toiles.borrow().get(&(tampon as usize)) {
                    gpu.dessiner_mire(toile, numero.get());
                    glow::HasContext::finish(&gpu.gl);
                }
                numero.set(numero.get() + 1);
                flux.queue_raw_buffer(tampon);
            }
            let _ = flux.trigger_process();
        }
    });
    let pas = Some(Duration::from_secs(1) / ips);
    minuterie.update_timer(pas, pas).into_result()?;
    boucle.run();
    flux.disconnect()?;
    erreur.borrow_mut().take().map_or(Ok(()), Err)
}

fn parametres_tampons(nombre: i32) -> Result<Vec<u8>> {
    objet(
        SpaTypes::ObjectParamBuffers,
        ParamType::Buffers,
        vec![
            Property::new(
                spa::sys::SPA_PARAM_BUFFERS_buffers,
                Value::Choice(ChoiceValue::Int(Choice(
                    ChoiceFlags::empty(),
                    ChoiceEnum::Range { default: nombre, min: 2, max: 8 },
                ))),
            ),
            Property::new(
                spa::sys::SPA_PARAM_BUFFERS_dataType,
                Value::Choice(ChoiceValue::Int(Choice(
                    ChoiceFlags::empty(),
                    ChoiceEnum::Flags { default: 1 << spa::sys::SPA_DATA_DmaBuf, flags: vec![] },
                ))),
            ),
        ],
    )
}

fn id(valeur: u32) -> Value {
    Value::Id(Id(valeur))
}

fn propriete(cle: FormatProperties, valeur: Value) -> Property {
    Property::new(cle.as_raw(), valeur)
}

pub fn objet(genre: SpaTypes, id: ParamType, properties: Vec<Property>) -> Result<Vec<u8>> {
    let objet = Value::Object(Object { type_: genre.as_raw(), id: id.as_raw(), properties });
    let tampon = std::io::Cursor::new(Vec::new());
    let fini = spa::pod::serialize::PodSerializer::serialize(tampon, &objet)
        .map_err(|e| anyhow!("paramètre PipeWire : {e:?}"))?;
    Ok(fini.0.into_inner())
}

pub fn pod(octets: &[u8]) -> Result<&Pod> {
    Pod::from_bytes(octets).context("paramètre PipeWire invalide")
}

fn monotone_ns() -> i64 {
    // SAFETY: écrit dans une structure locale.
    unsafe {
        let mut t: libc::timespec = std::mem::zeroed();
        libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t);
        t.tv_sec * 1_000_000_000 + t.tv_nsec
    }
}
