//! Webcams, par les nœuds que PipeWire crée pour chacune : une autre application peut lire la même
//! caméra en même temps, ce que `/dev/video0` ne permet pas.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use media_api::{
    CaptureWebcam, ContenuImage, ErreurMedia, EvenementCapture, ImageVideo, Nv12, RecepteurImages,
    Resultat, Webcam,
};
use pipewire::{
    self as pw,
    loop_::Timeout,
    main_loop::MainLoopRc,
    node::{Node, NodeState},
    properties::{PropertiesBox, properties},
    registry::{GlobalObject, RegistryRc},
    spa::{
        self,
        node::command::{NodeCommand, NodeCommandId},
        param::{
            ParamType,
            format::{FormatProperties, MediaSubtype, MediaType},
            format_utils::parse_format,
            video::{VideoFormat, VideoInfoRaw},
        },
        pod::{Pod, Value},
        utils::{Direction, Rectangle, SpaTypes},
    },
    stream::{Stream, StreamFlags, StreamState},
    types::ObjectType,
};
use zune_jpeg::{JpegDecoder, zune_core::bytestream::ZCursor, zune_core::colorspace::ColorSpace};

use crate::{
    erreur,
    pw::{
        Fil, Fin, Ordre, cadences, entete, horodatage_us, id, initialiser, objet, pod, propriete,
        rectangles, tampons, un_parmi,
    },
};

/// shortcut: une caméra qui n'a rien d'aussi petit est refusée, par exemple un boîtier d'acquisition
/// limité au 1080p. À réduire ici si quelqu'un en a un.
const TAILLE_MAX: (u32, u32) = (1280, 720);
const IPS_MAX: u32 = 30;
/// Certaines caméras mettent plus d'une seconde à s'allumer.
const PREMIERE_IMAGE: Duration = Duration::from_secs(8);

#[derive(Default)]
pub struct Cameras(Option<Fil>);

impl CaptureWebcam for Cameras {
    fn lister(&self) -> Resultat<Vec<Webcam>> {
        let lister = || {
            initialiser()?;
            let boucle = MainLoopRc::new(None)?;
            let coeur = pw::context::ContextRc::new(&boucle, None)?.connect_rc(None)?;
            let registre = coeur.get_registry_rc()?;
            let cameras = chercher(&boucle, &coeur, &registre)?;
            anyhow::Ok(cameras.into_iter().map(|c| c.webcam).collect())
        };
        lister().map_err(erreur)
    }

    fn demarrer(&mut self, webcam: Option<String>, recepteur: RecepteurImages) -> Resultat<()> {
        self.arreter();
        let fil = Fil::lancer("ondcord-webcam", pw::channel::channel(), move |ordres, pret| {
            capturer(webcam, recepteur, ordres, pret)
        });
        self.0 = Some(fil.map_err(erreur)?);
        Ok(())
    }

    fn arreter(&mut self) {
        self.0 = None;
    }
}

struct Camera {
    webcam: Webcam,
    priorite: i32,
    objet: GlobalObject<PropertiesBox>,
}

/// Les caméras connues de PipeWire, dans son ordre de préférence.
fn chercher(
    boucle: &MainLoopRc,
    coeur: &pw::core::CoreRc,
    registre: &RegistryRc,
) -> Result<Vec<Camera>> {
    let trouvees = Rc::new(RefCell::new(Vec::new()));
    let fini = Rc::new(Cell::new(false));
    let _annonces = registre
        .add_listener_local()
        .global({
            let trouvees = trouvees.clone();
            move |objet| {
                let Some(p) = objet.props.filter(|_| objet.type_ == ObjectType::Node) else {
                    return;
                };
                // Certains bureaux donnent la même classe à un écran partagé, avec un autre rôle.
                let camera = p.get(*pw::keys::MEDIA_CLASS) == Some("Video/Source")
                    && p.get(*pw::keys::MEDIA_ROLE).is_none_or(|r| r == "Camera");
                if let (true, Some(id)) = (camera, p.get(*pw::keys::NODE_NAME)) {
                    let nom = p.get(*pw::keys::NODE_DESCRIPTION).unwrap_or(id);
                    trouvees.borrow_mut().push(Camera {
                        webcam: Webcam { id: id.to_owned(), nom: nom.to_owned() },
                        priorite: p
                            .get("priority.session")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(0),
                        objet: objet.to_owned(),
                    });
                }
            }
        })
        .register();
    let _fin = coeur
        .add_listener_local()
        .done({
            let fini = fini.clone();
            move |_, _| fini.set(true)
        })
        .register();
    // Tout ce qui existe est annoncé avant la réponse.
    coeur.sync(0)?;
    ensure!(attendre(boucle, Duration::from_secs(5), || fini.get()), "PipeWire ne répond pas");
    let mut cameras = trouvees.take();
    cameras.sort_by_key(|c| -c.priorite);
    Ok(cameras)
}

fn attendre(boucle: &MainLoopRc, delai: Duration, pret: impl Fn() -> bool) -> bool {
    let limite = Instant::now() + delai;
    while !pret() {
        let reste = limite.saturating_duration_since(Instant::now());
        if reste.is_zero() {
            return false;
        }
        boucle.loop_().iterate(Timeout::Finite(reste + Duration::from_millis(1)));
    }
    true
}

struct Etat {
    recepteur: RecepteurImages,
    format: VideoInfoRaw,
    jpeg: bool,
    couleurs: Couleurs,
    /// Plans du dernier JPEG, gardés pour ne pas les allouer à chaque image.
    plans: [Vec<u8>; 3],
    recue: bool,
    fin: Option<Fin>,
}

fn capturer(
    voulue: Option<String>,
    recepteur: RecepteurImages,
    ordres: pw::channel::Receiver<Ordre>,
    pret: &dyn Fn(),
) -> Result<()> {
    let boucle = MainLoopRc::new(None)?;
    let coeur = pw::context::ContextRc::new(&boucle, None)?.connect_rc(None)?;
    let registre = coeur.get_registry_rc()?;
    let camera = chercher(&boucle, &coeur, &registre)?
        .into_iter()
        .find(|c| voulue.as_ref().is_none_or(|v| *v == c.webcam.id))
        .ok_or(ErreurMedia::Introuvable)?;
    let noeud: Node = registre.bind(&camera.objet)?;
    let marche = Rc::new(Cell::new(Marche::Active));
    let _suivi = noeud
        .add_listener_local()
        .info({
            let marche = marche.clone();
            move |infos| {
                marche.set(match infos.state() {
                    NodeState::Idle => Marche::SansLecteur,
                    NodeState::Suspended => Marche::Eteinte,
                    _ => Marche::Active,
                })
            }
        })
        .register();
    let etat = Rc::new(RefCell::new(Etat {
        recepteur,
        format: VideoInfoRaw::default(),
        jpeg: false,
        couleurs: Couleurs::nouvelles(false, false),
        plans: Default::default(),
        recue: false,
        fin: None,
    }));
    let _ordres = ordres.attach(boucle.loop_(), {
        let etat = etat.clone();
        move |_| etat.borrow_mut().fin = Some(Fin::Demandee)
    });

    let flux = pw::stream::StreamRc::new(
        coeur.clone(),
        "ondcord-webcam",
        properties! {
            *pw::keys::MEDIA_TYPE => "Video",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::MEDIA_ROLE => "Camera",
            *pw::keys::NODE_NAME => "ondcord-webcam",
        },
    )?;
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
        .process(|flux, etat| {
            // SAFETY: chaque tampon pris est rendu une seule fois, après sa lecture.
            unsafe {
                loop {
                    let tampon = flux.dequeue_raw_buffer();
                    if tampon.is_null() {
                        break;
                    }
                    let mut etat = etat.borrow_mut();
                    match etat.lire(tampon) {
                        Ok(image) => {
                            etat.recue = true;
                            (etat.recepteur)(EvenementCapture::Image(image));
                        }
                        // Beaucoup de caméras coupent leur première image.
                        Err(e) => tracing::debug!("image de la webcam : {e:#}"),
                    }
                    flux.queue_raw_buffer(tampon);
                }
            }
        })
        .register()?;
    let offres = offres()?;
    let mut refs = offres.iter().map(|o| pod(o)).collect::<Result<Vec<_>>>()?;
    flux.connect(
        Direction::Input,
        Some(camera.objet.id),
        StreamFlags::AUTOCONNECT | StreamFlags::DONT_RECONNECT | StreamFlags::MAP_BUFFERS,
        &mut refs,
    )?;

    let arrivee = || etat.borrow().recue || etat.borrow().fin.is_some();
    if !attendre(&boucle, PREMIERE_IMAGE, arrivee) {
        etat.borrow_mut().fin = Some(Fin::Subie(Some(anyhow!("la webcam n'envoie rien"))));
    }
    let demarree = etat.borrow().fin.is_none();
    if demarree {
        pret();
        while etat.borrow().fin.is_none() {
            boucle.loop_().iterate(Timeout::Infinite);
        }
    }

    let _ = flux.disconnect();
    eteindre(&boucle, &noeud, &marche);
    let mut etat = etat.borrow_mut();
    if let Some(Fin::Subie(cause)) = etat.fin.take() {
        if !demarree {
            return Err(cause.unwrap_or_else(|| ErreurMedia::Introuvable.into()));
        }
        if let Some(e) = cause {
            tracing::warn!("webcam : {e:#}");
        }
        (etat.recepteur)(EvenementCapture::Terminee);
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Marche {
    Active,
    SansLecteur,
    Eteinte,
}

/// Éteint la caméra si personne d'autre ne la lit. Le gestionnaire de session la laisserait tourner
/// encore cinq secondes, voyant allumé.
fn eteindre(boucle: &MainLoopRc, noeud: &Node, marche: &Cell<Marche>) {
    // Toujours active après ce délai : une autre application s'en sert, ou elle a été débranchée.
    attendre(boucle, Duration::from_millis(500), || marche.get() != Marche::Active);
    if marche.get() == Marche::SansLecteur {
        noeud.send_command(&NodeCommand::new(NodeCommandId::SUSPEND));
        attendre(boucle, Duration::from_secs(1), || marche.get() == Marche::Eteinte);
    }
}

/// Du mieux au moins bien. Une caméra USB 2 ne donne souvent du 720p fluide qu'en JPEG : à taille et
/// cadence égales, l'image brute évite le décodage.
fn offres() -> Result<Vec<Vec<u8>>> {
    let offre = |jpeg: bool, taille: Value, ips_min: u32| {
        let genre = if jpeg { MediaSubtype::Mjpg } else { MediaSubtype::Raw };
        let mut p = vec![
            propriete(FormatProperties::MediaType, id(MediaType::Video.as_raw())),
            propriete(FormatProperties::MediaSubtype, id(genre.as_raw())),
        ];
        if !jpeg {
            let formats = [VideoFormat::YUY2, VideoFormat::NV12, VideoFormat::I420];
            p.push(propriete(FormatProperties::VideoFormat, un_parmi(formats.map(|f| f.as_raw()))));
        }
        p.push(propriete(FormatProperties::VideoSize, taille));
        p.push(propriete(FormatProperties::VideoFramerate, cadences(ips_min, IPS_MAX)));
        objet(SpaTypes::ObjectParamFormat, ParamType::EnumFormat, p)
    };
    let mut offres = Vec::new();
    for (width, height) in [TAILLE_MAX, (960, 540), (640, 480)] {
        for jpeg in [false, true] {
            offres.push(offre(jpeg, Value::Rectangle(Rectangle { width, height }), 24)?);
        }
    }
    for jpeg in [false, true] {
        offres.push(offre(jpeg, rectangles(TAILLE_MAX, TAILLE_MAX), 1)?);
    }
    Ok(offres)
}

fn format_choisi(flux: &Stream, etat: &mut Etat, param: &Pod) -> Result<()> {
    etat.format = VideoInfoRaw::default();
    etat.format.parse(param).context("format vidéo illisible")?;
    etat.jpeg = parse_format(param).context("format vidéo illisible")?.1 == MediaSubtype::Mjpg;
    // La norme JPEG fixe les couleurs. Ailleurs, une caméra qui ne dit rien suit la télévision
    // d'avant la haute définition.
    etat.couleurs = Couleurs::nouvelles(
        !etat.jpeg && etat.format.color_matrix() == spa::sys::SPA_VIDEO_COLOR_MATRIX_BT709,
        etat.jpeg || etat.format.color_range() == spa::sys::SPA_VIDEO_COLOR_RANGE_0_255,
    );
    let types = 1 << spa::sys::SPA_DATA_MemFd | 1 << spa::sys::SPA_DATA_MemPtr;
    flux.update_params(&mut [pod(&tampons(4, types)?)?, pod(&entete()?)?])?;
    Ok(())
}

impl Etat {
    /// # Safety
    /// `tampon` vient de `dequeue_raw_buffer` et n'est pas encore rendu.
    unsafe fn lire(&mut self, tampon: *mut pw::sys::pw_buffer) -> Result<ImageVideo> {
        // SAFETY: PipeWire garantit `n_datas` entrées valides, chacune avec son `chunk`, et
        // MAP_BUFFERS a projeté `maxsize` octets, à nous jusqu'à ce que le tampon soit rendu.
        let (donnees, horodatage_us) = unsafe {
            let brut = &*(*tampon).buffer;
            let mut donnees = Vec::with_capacity(brut.n_datas as usize);
            for i in 0..brut.n_datas as usize {
                let d = &*brut.datas.add(i);
                ensure!(!d.data.is_null() && !d.chunk.is_null(), "image illisible");
                let octets = std::slice::from_raw_parts(d.data.cast::<u8>(), d.maxsize as usize);
                let (debut, taille) = ((*d.chunk).offset as usize, (*d.chunk).size as usize);
                let octets = octets.get(debut..).and_then(|o| o.get(..taille));
                donnees
                    .push((octets.context("image tronquée")?, (*d.chunk).stride.max(0) as usize));
            }
            (donnees, horodatage_us(tampon))
        };
        let (premier, pas) = *donnees.first().context("tampon vide")?;
        let (taille, nv12) = if self.jpeg {
            self.jpeg(premier)?
        } else {
            let taille =
                (self.format.size().width as usize & !1, self.format.size().height as usize & !1);
            let (l, h) = taille;
            ensure!(l > 0 && h > 0, "image vide");
            // Plans suivants : dans leur propre bloc, ou à la suite du premier.
            let suite = |i: usize, debut: usize| match donnees.get(i) {
                Some((octets, _)) => *octets,
                None => premier.get(debut..).unwrap_or_default(),
            };
            let nouveau = |octets, saut, pas, sous| Plan::nouveau(octets, saut, pas, sous, taille);
            let plans = match self.format.format() {
                VideoFormat::YUY2 => {
                    let pas = if pas == 0 { l * 2 } else { pas };
                    [
                        nouveau(premier, 2, pas, (0, 0))?,
                        nouveau(premier.get(1..).unwrap_or_default(), 4, pas, (1, 0))?,
                        nouveau(premier.get(3..).unwrap_or_default(), 4, pas, (1, 0))?,
                    ]
                }
                VideoFormat::NV12 => {
                    let pas = if pas == 0 { l } else { pas };
                    let uv = suite(1, pas * h);
                    [
                        nouveau(premier, 1, pas, (0, 0))?,
                        nouveau(uv, 2, pas, (1, 1))?,
                        nouveau(uv.get(1..).unwrap_or_default(), 2, pas, (1, 1))?,
                    ]
                }
                VideoFormat::I420 => {
                    let pas = if pas == 0 { l } else { pas };
                    [
                        nouveau(premier, 1, pas, (0, 0))?,
                        nouveau(suite(1, pas * h), 1, pas / 2, (1, 1))?,
                        nouveau(suite(2, pas * h * 5 / 4), 1, pas / 2, (1, 1))?,
                    ]
                }
                autre => bail!("format {autre:?} inattendu"),
            };
            (taille, self.couleurs.convertir(plans, taille))
        };
        Ok(ImageVideo {
            largeur: taille.0 as u32,
            hauteur: taille.1 as u32,
            horodatage_us,
            contenu: ContenuImage::Nv12(Arc::new(nv12)),
            garde: None,
        })
    }

    /// Décode sans passer par du RVB : les plans d'un JPEG sont déjà ceux d'une vidéo.
    fn jpeg(&mut self, octets: &[u8]) -> Result<((usize, usize), Nv12)> {
        let erreur = |e| anyhow!("JPEG : {e:?}");
        let mut decodeur = JpegDecoder::new(ZCursor::new(octets));
        decodeur.decode_headers().map_err(erreur)?;
        ensure!(decodeur.input_colorspace() == Some(ColorSpace::YCbCr), "JPEG sans couleurs");
        let (l, h) = decodeur.dimensions().context("JPEG sans taille")?;
        // La caméra a promis cette taille ; une autre ferait allouer sans limite.
        let promise = (self.format.size().width as usize, self.format.size().height as usize);
        ensure!((l, h) == promise, "JPEG de {l} × {h}");
        let taille = (l & !1, h & !1);
        ensure!(taille.0 > 0 && taille.1 > 0, "image vide");

        let mut brut = decodeur.raw_output();
        let disposition = brut.layout().context("JPEG sans plans")?;
        for (plan, d) in self.plans.iter_mut().zip(&disposition) {
            plan.resize(d.byte_size, 0);
        }
        brut.decode_into_planes(&mut self.plans.each_mut().map(|p| p.as_mut_slice()))
            .map_err(erreur)?;
        let max = |f: fn(&zune_jpeg::PlaneInfo) -> usize| disposition[..3].iter().map(f).max();
        let (hmax, vmax) = (
            max(|d| d.horizontal_sampling_factor).unwrap_or(1),
            max(|d| d.vertical_sampling_factor).unwrap_or(1),
        );
        let plan = |i: usize| {
            let d = &disposition[i];
            let reduction = |max: usize, f: usize| {
                let r = max / f.max(1);
                ensure!(r * f == max && r.is_power_of_two(), "échantillonnage JPEG inconnu");
                Ok(r.ilog2())
            };
            let sous = (
                reduction(hmax, d.horizontal_sampling_factor)?,
                reduction(vmax, d.vertical_sampling_factor)?,
            );
            Plan::nouveau(&self.plans[i], 1, d.stride, sous, taille)
        };
        let nv12 = self.couleurs.convertir([plan(0)?, plan(1)?, plan(2)?], taille);
        Ok((taille, nv12))
    }
}

/// Où lire une composante.
#[derive(Clone, Copy)]
struct Plan<'a> {
    octets: &'a [u8],
    /// D'un échantillon au suivant.
    saut: usize,
    /// D'une ligne à la suivante.
    pas: usize,
    /// Réduction par rapport à l'image, en puissances de deux.
    sous: (u32, u32),
}

impl<'a> Plan<'a> {
    fn nouveau(
        octets: &'a [u8],
        saut: usize,
        pas: usize,
        sous: (u32, u32),
        (l, h): (usize, usize),
    ) -> Result<Self> {
        let dernier = ((h - 1) >> sous.1) * pas + ((l - 1) >> sous.0) * saut;
        ensure!(octets.len() > dernier, "image tronquée");
        Ok(Self { octets, saut, pas, sous })
    }

    fn lire(&self, x: usize, y: usize) -> i32 {
        self.octets[(y >> self.sous.1) * self.pas + (x >> self.sous.0) * self.saut].into()
    }
}

/// Passage au BT.709 en plage limitée, que tout le reste d'OndCord suppose. Une ligne par composante
/// produite : facteurs de Y, Cb et Cr, puis constante, en 65 536es.
struct Couleurs([[i32; 4]; 3]);

impl Couleurs {
    fn nouvelles(bt709: bool, pleine: bool) -> Self {
        let (kr, kb) = if bt709 { (0.2126, 0.0722) } else { (0.299, 0.114) };
        let (noir, ey, ec) = if pleine { (0.0, 255.0, 255.0) } else { (16.0, 219.0, 224.0) };
        let passer = |y: f64, pb: f64, pr: f64| {
            let (r, b) = (y + 2.0 * (1.0 - kr) * pr, y + 2.0 * (1.0 - kb) * pb);
            let v = (y - kr * r - kb * b) / (1.0 - kr - kb);
            let (kr, kb) = (0.2126, 0.0722);
            let y = kr * r + (1.0 - kr - kb) * v + kb * b;
            [219.0 * y, 112.0 * (b - y) / (1.0 - kb), 112.0 * (r - y) / (1.0 - kr)]
        };
        let (y, cb, cr) =
            (passer(1.0 / ey, 0.0, 0.0), passer(0.0, 1.0 / ec, 0.0), passer(0.0, 0.0, 1.0 / ec));
        let origine = passer(-noir / ey, 0.0, 0.0);
        let fixe = |v: f64| (v * 65_536.0).round() as i32;
        Self(std::array::from_fn(|i| {
            let constante = origine[i] + [16.0, 128.0, 128.0][i] + 0.5;
            [fixe(y[i]), fixe(cb[i]), fixe(cr[i]), fixe(constante)]
        }))
    }

    /// `l` et `h` pairs.
    fn convertir(&self, [y, cb, cr]: [Plan; 3], (l, h): (usize, usize)) -> Nv12 {
        let (mut sortie_y, mut sortie_uv) = (vec![0; l * h], vec![0; l * h / 2]);
        let lignes = sortie_y.chunks_exact_mut(l * 2).zip(sortie_uv.chunks_exact_mut(l));
        for (n, (deux, uv)) in lignes.enumerate() {
            let (haut, bas) = deux.split_at_mut(l);
            let j = n * 2;
            for i in (0..l).step_by(2) {
                let carre = |p: &Plan| {
                    let somme =
                        p.lire(i, j) + p.lire(i + 1, j) + p.lire(i, j + 1) + p.lire(i + 1, j + 1);
                    (somme + 2) / 4 - 128
                };
                let (b, r) = (carre(&cb), carre(&cr));
                let passer = |[ky, kb, kr, k]: [i32; 4], y: i32| {
                    ((ky * y + kb * b + kr * r + k) >> 16).clamp(0, 255) as u8
                };
                for d in 0..2 {
                    haut[i + d] = passer(self.0[0], y.lire(i + d, j));
                    bas[i + d] = passer(self.0[0], y.lire(i + d, j + 1));
                }
                (uv[i], uv[i + 1]) = (passer(self.0[1], 0), passer(self.0[2], 0));
            }
        }
        Nv12 { y: sortie_y, pas_y: l as u32, uv: sortie_uv, pas_uv: l as u32 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rouge pur : valeurs des normes, avant et après.
    #[test]
    fn passe_les_couleurs_en_bt709() {
        for (bt709, pleine, [y, cb, cr]) in [
            (false, false, [81, 90, 240]),
            (false, true, [76, 85, 255]),
            (true, false, [63, 102, 240]),
        ] {
            let plan = |v: &'static [u8]| Plan::nouveau(v, 0, 0, (0, 0), (2, 2)).unwrap();
            let plans = [y, cb, cr].map(|v: u8| plan(Vec::leak(vec![v])));
            let n = Couleurs::nouvelles(bt709, pleine).convertir(plans, (2, 2));
            for (obtenu, attendu) in [n.y[0], n.uv[0], n.uv[1]].iter().zip([63, 102, 240]) {
                assert!(obtenu.abs_diff(attendu) <= 1, "{bt709} {pleine} : {:?} {:?}", n.y, n.uv);
            }
        }
        // Blanc et noir ne bougent pas, et une image coupée est refusée.
        let c = Couleurs::nouvelles(false, true);
        let gris = [128u8];
        for (entree, attendu) in [(255u8, 235), (0, 16)] {
            let y = [entree];
            let p = |v| Plan::nouveau(v, 0, 0, (0, 0), (2, 2)).unwrap();
            assert_eq!(c.convertir([p(&y), p(&gris), p(&gris)], (2, 2)).y, [attendu; 4]);
        }
        assert!(Plan::nouveau(&[0; 7], 1, 4, (0, 0), (4, 2)).is_err());
        assert!(Plan::nouveau(&[0; 8], 1, 4, (0, 0), (4, 2)).is_ok());
    }
}
