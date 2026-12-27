//! Essais sur un PipeWire et un bus D-Bus privés, lancés par `essai.sh`. Une mire tient le rôle du
//! bureau : rien ne vient de la machine.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    os::fd::AsRawFd,
    rc::Rc,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

use anyhow::{Result, ensure};
use media_api::{
    CaptureEcran, ContenuImage, DmaBuf, ErreurMedia, EvenementCapture, GenreSource, ImageVideo,
    Nv12, ReglagesCapture,
};
use pipewire::{
    self as pw,
    properties::properties,
    spa::{
        self,
        param::{
            ParamType,
            format::{FormatProperties, MediaSubtype, MediaType},
            video::VideoFormat,
        },
        pod::{Property, PropertyFlags, Value},
        utils::{Direction, Fraction, Rectangle, SpaTypes},
    },
    stream::{StreamFlags, StreamState},
};

use crate::{
    ecran::Ecran,
    gpu::{Gpu, Toile},
    pw::{Fil, Ordre, id, objet, pod, propriete, tampons},
};

/// Les essais ne tournent que dans le bac à sable de `essai.sh`.
fn verifier_bac() {
    let dossier = std::env::var("XDG_RUNTIME_DIR").unwrap_or_default();
    assert!(dossier.contains("ondcord-bac"), "à lancer avec crates/capture-linux/essai.sh");
}

/// Le nœud vidéo d'un bureau. Le lâcher le fait disparaître, comme une fenêtre qui se ferme.
struct Mire {
    noeud: u32,
    _fil: Fil,
}

fn mire(taille: (u32, u32), ips: u32, dmabuf: bool, images: u32) -> Mire {
    let (dire, noeud) = mpsc::channel();
    let fil = Fil::lancer("mire", pw::channel::channel(), move |ordres, pret| {
        dessiner_mire(taille, ips, dmabuf, images, dire, ordres, pret)
    })
    .unwrap();
    Mire { noeud: noeud.recv_timeout(Duration::from_secs(5)).unwrap(), _fil: fil }
}

/// Damier de couleurs, un rectangle rouge en bas à droite, et le numéro de l'image en binaire en
/// haut à gauche : 16 cases blanches ou noires de 1/32 de la largeur.
struct Peintre {
    gpu: Rc<Gpu>,
    fonds: Vec<Toile>,
}

impl Peintre {
    fn nouveau((l, h): (u32, u32)) -> Result<Self> {
        let gpu = Rc::new(Gpu::nouveau()?);
        let fonds = (0..4)
            .map(|n| {
                let toile = Toile::rgba(&gpu, l, h)?;
                let pixels: Vec<u8> = (0..l * h)
                    .flat_map(|i| {
                        let (x, y) = ((i % l + n * 9) / 12, i / l / 12);
                        let c =
                            (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(2_246_822_519)) >> 8;
                        [(c & 0x7f) as u8, (c >> 8 & 0x7f) as u8, (c >> 16 & 0x7f) as u8, 255]
                    })
                    .collect();
                gpu.televerser(&toile, &pixels, l, false);
                Ok(toile)
            })
            .collect::<Result<_>>()?;
        Ok(Self { gpu, fonds })
    }

    fn peindre(&self, toile: &Toile, numero: u32) {
        let (l, h) = toile.taille();
        self.gpu.copier(self.fonds[numero as usize % 4].image(), toile);
        for bit in 0..16 {
            let blanc = (numero >> bit & 1) as f32;
            self.gpu.remplir(toile, [bit * l / 32, 0, l / 32, h / 18], [blanc; 3]);
        }
        self.gpu.remplir(toile, [l * 3 / 4, h * 3 / 4, l / 4, h / 4], [1.0, 0.0, 0.0]);
    }
}

fn dessiner_mire(
    (largeur, hauteur): (u32, u32),
    ips: u32,
    dmabuf: bool,
    images: u32,
    dire: mpsc::Sender<u32>,
    ordres: pw::channel::Receiver<Ordre>,
    pret: &dyn Fn(),
) -> Result<()> {
    let boucle = pw::main_loop::MainLoopRc::new(None)?;
    let contexte = pw::context::ContextRc::new(&boucle, None)?;
    let coeur = contexte.connect_rc(None)?;
    let peintre = Rc::new(Peintre::nouveau((largeur, hauteur))?);
    let modele = peintre.gpu.exporter(largeur, hauteur)?.1;
    ensure!(modele.fourcc == u32::from_le_bytes(*b"AB24") && modele.plans.len() == 1, "export");
    let _ordres = ordres.attach(boucle.loop_(), {
        let boucle = boucle.clone();
        move |_| boucle.quit()
    });
    let flux = pw::stream::StreamRc::new(
        coeur,
        "ondcord-essai-mire",
        properties! {
            *pw::keys::MEDIA_CLASS => "Stream/Output/Video",
            *pw::keys::NODE_NAME => "ondcord-essai-mire",
        },
    )?;
    let toiles: Rc<RefCell<HashMap<usize, (Toile, DmaBuf)>>> = Rc::default();
    let taille = largeur * hauteur * 4;
    let _ecoute = flux
        .add_local_listener_with_user_data(())
        .state_changed(move |flux, (), _, _| {
            if flux.node_id() != u32::MAX {
                let _ = dire.send(flux.node_id());
            }
        })
        .param_changed(move |flux, (), id, param| {
            if param.is_some() && id == ParamType::Format.as_raw() {
                let genre =
                    if dmabuf { spa::sys::SPA_DATA_DmaBuf } else { spa::sys::SPA_DATA_MemFd };
                let mut choix = vec![tampons(4, 1 << genre).unwrap()];
                if !dmabuf {
                    choix[0] = objet(
                        SpaTypes::ObjectParamBuffers,
                        ParamType::Buffers,
                        vec![
                            Property::new(
                                spa::sys::SPA_PARAM_BUFFERS_size,
                                Value::Int(taille as i32),
                            ),
                            Property::new(
                                spa::sys::SPA_PARAM_BUFFERS_stride,
                                Value::Int(largeur as i32 * 4),
                            ),
                        ],
                    )
                    .unwrap();
                }
                flux.update_params(&mut [pod(&choix[0]).unwrap()]).unwrap();
            }
        })
        .add_buffer({
            let (peintre, toiles) = (peintre.clone(), toiles.clone());
            move |_, (), tampon| {
                let (toile, partage) = peintre.gpu.exporter(largeur, hauteur).unwrap();
                if dmabuf {
                    // SAFETY: PipeWire vient de créer ce tampon et attend que nous le remplissions.
                    unsafe {
                        let donnee = &mut *(*(*tampon).buffer).datas;
                        donnee.type_ = spa::sys::SPA_DATA_DmaBuf;
                        donnee.flags = spa::sys::SPA_DATA_FLAG_READWRITE;
                        donnee.fd = partage.plans[0].fd.as_raw_fd().into();
                        donnee.maxsize = taille;
                        let morceau = &mut *donnee.chunk;
                        morceau.offset = partage.plans[0].decalage;
                        morceau.stride = partage.plans[0].pas as i32;
                        morceau.size = taille;
                    }
                }
                toiles.borrow_mut().insert(tampon as usize, (toile, partage));
            }
        })
        .remove_buffer({
            let toiles = toiles.clone();
            move |_, (), tampon| drop(toiles.borrow_mut().remove(&(tampon as usize)))
        })
        .register()?;

    let mut offre = vec![
        propriete(FormatProperties::MediaType, id(MediaType::Video.as_raw())),
        propriete(FormatProperties::MediaSubtype, id(MediaSubtype::Raw.as_raw())),
        propriete(FormatProperties::VideoFormat, id(VideoFormat::RGBA.as_raw())),
        propriete(
            FormatProperties::VideoSize,
            Value::Rectangle(Rectangle { width: largeur, height: hauteur }),
        ),
        propriete(FormatProperties::VideoFramerate, Value::Fraction(Fraction { num: 0, denom: 1 })),
        propriete(FormatProperties::VideoMaxFramerate, crate::pw::cadences(1, ips)),
    ];
    if dmabuf {
        offre.push(Property {
            key: FormatProperties::VideoModifier.as_raw(),
            flags: PropertyFlags::MANDATORY,
            value: Value::Long(modele.modificateur as i64),
        });
    }
    let offre = objet(SpaTypes::ObjectParamFormat, ParamType::EnumFormat, offre)?;
    let memoire = if dmabuf { StreamFlags::ALLOC_BUFFERS } else { StreamFlags::MAP_BUFFERS };
    flux.connect(Direction::Output, None, StreamFlags::DRIVER | memoire, &mut [pod(&offre)?])?;
    pret();

    let numero = Cell::new(0);
    let minuterie = boucle.loop_().add_timer({
        let flux = flux.clone();
        move |_| {
            if flux.state() != StreamState::Streaming || numero.get() >= images {
                return;
            }
            // SAFETY: tampon pris puis rendu dans le même appel.
            unsafe {
                let tampon = flux.dequeue_raw_buffer();
                if tampon.is_null() {
                    return;
                }
                if let Some((toile, _)) = toiles.borrow().get(&(tampon as usize)) {
                    peintre.peindre(toile, numero.get());
                    peintre.gpu.attendre().unwrap();
                    if !dmabuf {
                        let donnee = &mut *(*(*tampon).buffer).datas;
                        let pixels =
                            std::slice::from_raw_parts_mut(donnee.data.cast(), taille as usize);
                        peintre.gpu.lire_rgba(toile, pixels);
                        let morceau = &mut *donnee.chunk;
                        (morceau.offset, morceau.stride, morceau.size) =
                            (0, largeur as i32 * 4, taille);
                    }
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
    Ok(())
}

/// Pixel au milieu d'une case : Y, Cb, Cr.
fn pixel(n: &Nv12, x: u32, y: u32) -> [u8; 3] {
    let uv = (y / 2 * n.pas_uv + x / 2 * 2) as usize;
    [n.y[(y * n.pas_y + x) as usize], n.uv[uv], n.uv[uv + 1]]
}

/// Numéro écrit dans la mire, après avoir vérifié le rouge en BT.709.
fn numero(image: &ImageVideo) -> u32 {
    let ContenuImage::Nv12(n) = &image.contenu else { panic!("image dans la carte") };
    let (l, h) = (image.largeur, image.hauteur);
    let rouge = pixel(n, l * 7 / 8, h * 7 / 8);
    assert!(rouge.iter().zip([63, 102, 240]).all(|(a, b)| a.abs_diff(b) <= 2), "rouge : {rouge:?}");
    (0..16).map(|b| u32::from(pixel(n, b * l / 32 + l / 64, h / 36)[0] > 128) << b).sum()
}

fn reglages(en_memoire: bool) -> ReglagesCapture {
    ReglagesCapture {
        source: None,
        largeur_max: 1920,
        hauteur_max: 1080,
        images_par_seconde: 60,
        curseur: true,
        en_memoire,
    }
}

/// Le faux bureau de `essai.py` donne ce nœud quand le portail lui demande une source.
fn bureau(ordre: &str) {
    let dossier = std::env::var("XDG_RUNTIME_DIR").unwrap();
    std::fs::write(format!("{dossier}/bureau"), ordre).unwrap();
}

fn image(recu: &Receiver<EvenementCapture>) -> ImageVideo {
    match recu.recv_timeout(Duration::from_secs(5)).expect("aucune image") {
        EvenementCapture::Image(image) => image,
        EvenementCapture::Terminee => panic!("partage terminé"),
    }
}

fn demarrer(
    ecran: &mut Ecran,
    reglages: ReglagesCapture,
) -> (media_api::SourceEcran, Receiver<EvenementCapture>) {
    let (tx, rx) = mpsc::channel();
    let source = ecran.demarrer(reglages, Box::new(move |e| drop(tx.send(e)))).unwrap();
    (source, rx)
}

#[test]
#[ignore = "à lancer avec essai.sh"]
fn ecran_par_le_portail() {
    verifier_bac();
    let mut ecran = Ecran::default();
    let bureau_mire = mire((2560, 1440), 60, true, u32::MAX);
    bureau(&format!("{} 2", bureau_mire.noeud));

    // Dans la carte graphique, réduite à 1080p, relue par un second contexte comme par l'encodeur.
    let (source, recu) = demarrer(&mut ecran, reglages(false));
    assert_eq!(source.genre, GenreSource::Fenetre { processus: None });
    let gpu = Rc::new(Gpu::nouveau().unwrap());
    let mut precedent = None;
    let mut gardees = Vec::new();
    for _ in 0..30 {
        let i = image(&recu);
        assert_eq!((i.largeur, i.hauteur), (1920, 1080));
        let ContenuImage::DmaBuf(d) = &i.contenu else { panic!("image en mémoire centrale") };
        let import =
            gpu.importer((i.largeur, i.hauteur), d.fourcc, d.modificateur, &crate::gpu::plans(d));
        let toile = Toile::rgba(&gpu, i.largeur, i.hauteur).unwrap();
        gpu.copier(import.unwrap().image(), &toile);
        let nv12 = gpu.lire_nv12(&toile, (1920, 1080)).unwrap();
        let lue = ImageVideo { contenu: ContenuImage::Nv12(nv12.into()), ..i.clone() };
        let n = numero(&lue);
        assert!(precedent.is_none_or(|p| n > p), "{n} après {precedent:?}");
        precedent = Some(n);
        // `video` en garde trois à la fois.
        gardees.push(i);
        if gardees.len() > 3 {
            gardees.remove(0);
        }
    }
    let petite = ecran.apercu(&source.id).unwrap();
    assert_eq!((petite.largeur, petite.hauteur), (320, 180));
    assert!(numero(&petite) >= precedent.unwrap());
    assert_eq!(ecran.apercu("autre").unwrap_err(), ErreurMedia::Introuvable);

    // Repli vers la mémoire centrale : le bureau ne redemande rien, il refuserait.
    bureau("annuler");
    let suite = ReglagesCapture { source: Some(source.id.clone()), ..reglages(true) };
    let (meme, recu) = demarrer(&mut ecran, suite.clone());
    assert_eq!(meme, source);
    assert!(numero(&image(&recu)) > precedent.unwrap());

    // La fenêtre se ferme.
    drop(bureau_mire);
    let fin = std::iter::from_fn(|| recu.recv_timeout(Duration::from_secs(5)).ok());
    assert!(fin.into_iter().any(|e| matches!(e, EvenementCapture::Terminee)));

    // La personne annule le choix.
    let refus = ecran.demarrer(reglages(false), Box::new(|_| {}));
    assert_eq!(refus.unwrap_err(), ErreurMedia::Annule);
    let perdue = ecran.demarrer(suite, Box::new(|_| {}));
    assert_eq!(perdue.unwrap_err(), ErreurMedia::Introuvable);
}

#[test]
#[ignore = "à lancer avec essai.sh"]
fn arret_demande_par_le_bureau() {
    verifier_bac();
    let mut ecran = Ecran::default();
    // Un compositeur qui ne sait pas partager ses textures : l'image vient de la mémoire centrale.
    let bureau_mire = mire((1280, 720), 60, false, u32::MAX);
    bureau(&format!("{} 1", bureau_mire.noeud));
    let (source, recu) = demarrer(&mut ecran, reglages(true));
    assert_eq!(source.genre, GenreSource::Ecran);
    let premier = numero(&image(&recu));
    assert!(numero(&image(&recu)) > premier);
    bureau("fermer");
    let fin = std::iter::from_fn(|| recu.recv_timeout(Duration::from_secs(5)).ok());
    assert!(fin.into_iter().any(|e| matches!(e, EvenementCapture::Terminee)));

    // Arrêt par OndCord : plus aucun appel, pas de `Terminee`.
    bureau(&format!("{} 1", bureau_mire.noeud));
    let (_, recu) = demarrer(&mut ecran, reglages(false));
    image(&recu);
    ecran.arreter();
    while let Ok(e) = recu.try_recv() {
        assert!(matches!(e, EvenementCapture::Image(_)));
    }
    assert_eq!(recu.try_recv().unwrap_err(), mpsc::TryRecvError::Disconnected);
}

/// Un écran qui s'immobilise montre sa dernière image, même arrivée trop tôt.
#[test]
#[ignore = "à lancer avec essai.sh"]
fn derniere_image_d_un_ecran_immobile() {
    verifier_bac();
    let mut ecran = Ecran::default();
    let bureau_mire = mire((640, 360), 200, true, 100);
    bureau(&format!("{} 1", bureau_mire.noeud));
    let debut = Instant::now();
    let (_, recu) = demarrer(&mut ecran, reglages(true));
    let mut vues = Vec::new();
    while let Ok(EvenementCapture::Image(i)) = recu.recv_timeout(Duration::from_millis(700)) {
        vues.push(numero(&i));
    }
    assert_eq!(vues.last(), Some(&99), "{vues:?}");
    let secondes = debut.elapsed().as_secs_f32();
    assert!(vues.len() as f32 <= 60.0 * secondes, "{} images en {secondes} s", vues.len());
}
