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
    CaptureEcran, CaptureSonSysteme, CaptureWebcam, ContenuImage, DmaBuf, ErreurMedia, EtatTouche,
    EvenementCapture, GenreSource, ImageVideo, ModeSon, Notification, Notifications, Nv12,
    Raccourci, RaccourcisGlobaux, ReglagesCapture, ReglagesEncodage,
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
                let mut choix = [tampons(4, 1 << genre).unwrap()];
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
    numero_a_pres(image, 2)
}

fn numero_a_pres(image: &ImageVideo, tolerance: u8) -> u32 {
    let ContenuImage::Nv12(n) = &image.contenu else { panic!("image dans la carte") };
    let (l, h) = (image.largeur, image.hauteur);
    let rouge = pixel(n, l * 7 / 8, h * 7 / 8);
    assert!(
        rouge.iter().zip([63, 102, 240]).all(|(a, b)| a.abs_diff(b) <= tolerance),
        "rouge : {rouge:?}"
    );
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

/// Images d'un fichier H.264, décodées par ffmpeg, avec un décodeur qui n'est pas le nôtre.
fn decoder(h264: &[u8], (largeur, hauteur): (u32, u32)) -> Vec<ImageVideo> {
    let chemin = format!("{}/essai.h264", std::env::var("XDG_RUNTIME_DIR").unwrap());
    std::fs::write(&chemin, h264).unwrap();
    let sortie = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-i", &chemin, "-f", "rawvideo", "-pix_fmt", "nv12", "-"])
        .output()
        .unwrap();
    assert!(sortie.status.success() && sortie.stderr.is_empty(), "{sortie:?}");
    let (y, uv) = ((largeur * hauteur) as usize, (largeur * hauteur / 2) as usize);
    assert_eq!(sortie.stdout.len() % (y + uv), 0, "taille décodée inattendue");
    let nv12 = |c: &[u8]| Nv12 {
        y: c[..y].to_vec(),
        pas_y: largeur,
        uv: c[y..].to_vec(),
        pas_uv: largeur,
    };
    let image = |c| ImageVideo {
        largeur,
        hauteur,
        horodatage_us: 0,
        contenu: ContenuImage::Nv12(nv12(c).into()),
        garde: None,
    };
    sortie.stdout.chunks_exact(y + uv).map(image).collect()
}

#[test]
#[ignore = "à lancer avec essai.sh"]
fn encode_et_se_decode() {
    verifier_bac();
    let mut encodeur = crate::encodeur().expect("aucun encodeur matériel sur cette machine");
    eprintln!("encodeur : {:?}", encodeur.infos());
    let mut ecran = Ecran::default();
    let bureau_mire = mire((2560, 1440), 60, true, u32::MAX);
    bureau(&format!("{} 1", bureau_mire.noeud));
    let (_, recu) = demarrer(&mut ecran, reglages(false));
    // La seconde taille est plus petite que l'image, comme le permet le contrat.
    for (largeur, hauteur) in [(1920, 1080), (1280, 720)] {
        let r =
            ReglagesEncodage { largeur, hauteur, images_par_seconde: 60, debit_bits_s: 8_000_000 };
        encodeur.configurer(r).unwrap();
        let (mut flux, mut cles, mut attendus) = (Vec::new(), Vec::new(), Vec::new());
        for n in 0..60 {
            let i = image(&recu);
            match n {
                20 => encodeur.demander_image_cle(),
                40 => encodeur.changer_debit(2_000_000).unwrap(),
                _ => {}
            }
            let e = encodeur.encoder(&i).unwrap().unwrap();
            assert_eq!(e.horodatage_us, i.horodatage_us);
            // Aucun délimiteur : `video` les ajoute.
            assert!(!e.donnees.windows(4).any(|o| o == [0, 0, 1, 9]));
            if e.cle {
                cles.push(n);
                assert_eq!(e.donnees[..5], [0, 0, 0, 1, 0x67], "une image clé commence par le SPS");
            }
            flux.extend(e.donnees);
            attendus.push(i.horodatage_us);
        }
        assert_eq!(cles, [0, 20]);
        // La compression à 2 Mb/s déplace un peu les couleurs.
        let lues: Vec<u32> =
            decoder(&flux, (largeur, hauteur)).iter().map(|i| numero_a_pres(i, 8)).collect();
        assert_eq!(lues.len(), attendus.len());
        assert!(lues.windows(2).all(|p| p[1] > p[0]), "{lues:?}");
    }
}

/// Temps de processeur d'un fil de ce processus, en secondes.
fn cpu(nom: &str) -> f64 {
    let fils = std::fs::read_dir("/proc/self/task").unwrap();
    let tics: u64 = fils
        .filter_map(|f| std::fs::read_to_string(f.ok()?.path().join("stat")).ok())
        .filter(|s| s.contains(&format!("({nom})")))
        .map(|s| {
            let champs: Vec<_> = s.rsplit(')').next().unwrap().split_whitespace().collect();
            champs[11].parse::<u64>().unwrap() + champs[12].parse::<u64>().unwrap()
        })
        .sum();
    tics as f64 / 100.0
}

fn memoire() -> String {
    let etat = std::fs::read_to_string("/proc/self/status").unwrap();
    let lire = |cle: &str| {
        let ligne = etat.lines().find(|l| l.starts_with(cle)).unwrap();
        ligne.split_whitespace().nth(1).unwrap().parse::<u32>().unwrap() / 1024
    };
    format!("{} Mio dont {} propres", lire("VmRSS"), lire("RssAnon"))
}

/// Le bureau dans un autre processus, pour ne mesurer que nous.
#[test]
#[ignore = "lancé par `mesurer`"]
fn bureau_a_part() {
    verifier_bac();
    if std::env::var_os("ONDCORD_BUREAU").is_none() {
        return;
    }
    let mire = mire((2560, 1440), 60, true, u32::MAX);
    bureau(&format!("{} 1", mire.noeud));
    std::thread::sleep(Duration::from_secs(60));
}

#[test]
#[ignore = "à lancer avec essai.sh"]
fn mesurer() {
    verifier_bac();
    bureau("");
    let mut autre = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["essais::bureau_a_part", "--exact", "--ignored"])
        .env("ONDCORD_BUREAU", "1")
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_secs(2));
    eprintln!("avant : {}", memoire());
    let r = ReglagesEncodage {
        largeur: 1920,
        hauteur: 1080,
        images_par_seconde: 60,
        debit_bits_s: 8_000_000,
    };
    let mut ecran = Ecran::default();
    for en_memoire in [false, true] {
        let (_, recu) = demarrer(&mut ecran, reglages(en_memoire));
        let fil = std::thread::Builder::new().name("essai-encodeur".into());
        let fil = fil.spawn(move || {
            let mut encodeur = (!en_memoire).then(|| crate::encodeur().unwrap());
            if let Some(e) = &mut encodeur {
                e.configurer(r).unwrap();
            }
            image(&recu);
            let depart = (Instant::now(), cpu("ondcord-ecran"), cpu("essai-encodeur"));
            let (mut images, mut octets, mut age) = (0, 0, 0);
            while depart.0.elapsed() < Duration::from_secs(8) {
                let i = image(&recu);
                if let Some(e) = &mut encodeur {
                    octets += e.encoder(&i).unwrap().unwrap().donnees.len();
                }
                images += 1;
                age += crate::pw::maintenant_us() - i.horodatage_us;
            }
            let t = depart.0.elapsed().as_secs_f64();
            let part = |nom, avant| (cpu(nom) - avant) * 100.0 / t;
            eprintln!(
                "{} : {:.1} i/s, {:.2} Mb/s, {:.1} ms de la capture au résultat, capture {:.1} % \
                 et encodeur {:.1} % d'un cœur, {}",
                if en_memoire { "mémoire centrale" } else { "carte graphique" },
                f64::from(images) / t,
                octets as f64 * 8e-6 / t,
                age as f64 / f64::from(images) / 1000.0,
                part("ondcord-ecran", depart.1),
                part("essai-encodeur", depart.2),
                memoire(),
            );
        });
        fil.unwrap().join().unwrap();
    }
    ecran.arreter();
    eprintln!("après : {}", memoire());
    autre.kill().unwrap();
    autre.wait().unwrap();
}

/// Sans carte AMD ou Intel, VAAPI se retire proprement.
#[test]
#[ignore = "à lancer avec essai.sh"]
fn vaapi_se_retire_ou_se_configure() {
    verifier_bac();
    match crate::vaapi::Vaapi::nouveau() {
        Err(e) => eprintln!("VAAPI : {e:#}"),
        Ok(mut e) => eprintln!("VAAPI : {:?}", {
            use media_api::Encodeur;
            let r = ReglagesEncodage {
                largeur: 1920,
                hauteur: 1080,
                images_par_seconde: 60,
                debit_bits_s: 8_000_000,
            };
            (e.infos(), e.configurer(r))
        }),
    }
}

/// Niveau d'une fréquence dans la voie gauche, en dB par rapport au maximum (Goertzel).
fn niveau(son: &[f32], frequence: f64) -> f64 {
    let k = 2.0 * (std::f64::consts::TAU * frequence / 48_000.0).cos();
    let (mut a, mut b, mut n) = (0.0f64, 0.0f64, 0.0);
    for x in son.iter().step_by(2) {
        (a, b) = (f64::from(*x) + k * a - b, a);
        n += 1.0;
    }
    let puissance = (a * a + b * b - k * a * b).max(0.0);
    20.0 * (2.0 * puissance.sqrt() / n).max(1e-6).log10()
}

/// Un programme qui joue une note de 60 s à -20 dB, dans un sous-processus. Le lâcher le tue.
struct Joueur(std::process::Child);

impl Joueur {
    fn nouveau(frequence: u32, proprietes: &str) -> Self {
        let chemin = format!("{}/{frequence}.wav", std::env::var("XDG_RUNTIME_DIR").unwrap());
        let mut wav = Vec::from(*b"RIFF\0\0\0\x7fWAVEfmt \x10\0\0\0\x03\0\x02\0");
        wav.extend([48_000u32, 384_000].map(u32::to_le_bytes).concat());
        wav.extend(*b"\x08\0\x20\0data");
        wav.extend((60u32 * 384_000).to_le_bytes());
        for i in 0..60 * 48_000 {
            let phase = f64::from(i) * f64::from(frequence) / 48_000.0;
            let v = (0.1 * (phase * std::f64::consts::TAU).sin()) as f32;
            wav.extend([v; 2].map(f32::to_le_bytes).concat());
        }
        std::fs::write(&chemin, wav).unwrap();
        // Par un interpréteur : le son vient d'un enfant du processus choisi, comme dans un jeu
        // ouvert par son lanceur.
        let commande =
            format!("pw-play -P '{{ {proprietes} }}' {chemin} & trap 'kill $!' TERM; wait $!");
        Self(std::process::Command::new("bash").args(["-c", &commande]).spawn().unwrap())
    }
}

impl Drop for Joueur {
    fn drop(&mut self) {
        // SAFETY: signal à un enfant que nous n'avons pas encore attendu.
        unsafe { libc::kill(self.0.id() as i32, libc::SIGTERM) };
        self.0.wait().unwrap();
    }
}

/// Écoute une demi-seconde, après avoir jeté ce qui date d'avant.
fn ecouter(recu: &Receiver<Vec<f32>>) -> Vec<f32> {
    std::thread::sleep(Duration::from_millis(800));
    recu.try_iter().for_each(drop);
    let blocs: Vec<_> =
        std::iter::from_fn(|| recu.recv_timeout(Duration::from_secs(1)).ok()).take(50).collect();
    assert_eq!(blocs.len(), 50, "aucun son");
    assert!(blocs.iter().all(|b| b.len() == 960));
    blocs.concat()
}

fn verifier_notes(recu: &Receiver<Vec<f32>>, attendues: &[u32]) {
    let son = ecouter(recu);
    let niveaux = [440, 880, 1320].map(|f| (f, niveau(&son, f.into())));
    eprintln!("son : {niveaux:.1?}");
    for (f, n) in niveaux {
        if attendues.contains(&f) {
            assert!((n + 20.0).abs() < 0.5, "{f} Hz à {n:.1} dB au lieu de -20");
        } else {
            assert!(n < -70.0, "{f} Hz s'entend : {n:.1} dB");
        }
    }
}

#[test]
#[ignore = "à lancer avec essai.sh"]
fn son_sans_les_voix() {
    verifier_bac();
    let (tx, recu) = mpsc::channel();
    let recepteur =
        move |tx: mpsc::Sender<Vec<f32>>| Box::new(move |b: &[f32]| drop(tx.send(b.to_vec())));
    let mut son = crate::son::Son::default();
    let jeu = Joueur::nouveau(440, "");
    // Même programme et même nom que les autres : seule la marque distingue nos voix.
    let _voix = Joueur::nouveau(880, "ondcord.flux = voix");
    son.demarrer(ModeSon::ToutSaufOndCord, recepteur(tx.clone())).unwrap();
    verifier_notes(&recu, &[440]);
    // Un programme ouvert pendant le partage, puis un autre fermé.
    let musique = Joueur::nouveau(1320, "");
    verifier_notes(&recu, &[440, 1320]);
    drop(jeu);
    verifier_notes(&recu, &[1320]);
    // Une seule application, reconnue par son processus parent.
    let _jeu = Joueur::nouveau(440, "");
    son.demarrer(ModeSon::Application { processus: musique.0.id() }, recepteur(tx)).unwrap();
    verifier_notes(&recu, &[1320]);
    let depart = cpu("ondcord-son");
    std::thread::sleep(Duration::from_secs(3));
    eprintln!("son : {:.1} % d'un cœur hors fil temps réel", (cpu("ondcord-son") - depart) / 0.03);
    son.arreter();
    recu.try_iter().for_each(drop);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(recu.try_recv().unwrap_err(), mpsc::TryRecvError::Disconnected);
}

#[test]
#[ignore = "à lancer avec essai.sh"]
fn raccourcis_par_le_portail() {
    use EtatTouche::{Appuyee, Relachee};
    verifier_bac();
    let demandes = format!("{}/raccourcis", std::env::var("XDG_RUNTIME_DIR").unwrap());
    let raccourci = |id: &str, touches: &str| Raccourci {
        id: id.into(),
        description: "Parler".into(),
        touches: touches.into(),
    };
    let mut raccourcis = crate::raccourcis::Raccourcis::default();
    let enregistrer = |r: &mut crate::raccourcis::Raccourcis, liste| {
        let _ = std::fs::remove_file(&demandes);
        let (tx, recu) = mpsc::channel();
        r.enregistrer(liste, Box::new(move |id, etat| drop(tx.send((id.to_owned(), etat)))))
            .unwrap();
        // La liaison se fait en arrière-plan.
        let fin = Instant::now() + Duration::from_secs(5);
        while !std::fs::read_to_string(&demandes).is_ok_and(|t| t.ends_with('\n')) {
            assert!(Instant::now() < fin, "aucune demande au bureau");
            std::thread::sleep(Duration::from_millis(20));
        }
        (std::fs::read_to_string(&demandes).unwrap(), recu)
    };
    let suivant = |recu: &Receiver<(String, EtatTouche)>| {
        recu.recv_timeout(Duration::from_secs(3)).expect("aucune touche")
    };
    let jouer = |quoi: &str| {
        bureau(quoi);
        std::thread::sleep(Duration::from_millis(150));
    };

    bureau("");
    let liste = vec![raccourci("parler", "alt-1"), raccourci("muet", "ctrl-shift-m")];
    let (demande, recu) = enregistrer(&mut raccourcis, liste);
    assert_eq!(demande, "parler|Parler|ALT+1\nmuet|Parler|CTRL+SHIFT+m\n");
    jouer("Activated parler");
    assert_eq!(suivant(&recu), ("parler".into(), Appuyee));
    // Répétition du clavier.
    jouer("Activated parler");
    jouer("Deactivated parler");
    assert_eq!(suivant(&recu), ("parler".into(), Relachee));

    // Remplacer la liste touche enfoncée la relâche, et l'ancienne ne reçoit plus rien.
    jouer("Activated muet");
    assert_eq!(suivant(&recu), ("muet".into(), Appuyee));
    let (demande, nouveau) = enregistrer(&mut raccourcis, vec![raccourci("sourd", "f13")]);
    assert_eq!(demande, "sourd|Parler|F13\n");
    assert_eq!(suivant(&recu), ("muet".into(), Relachee));
    assert_eq!(recu.recv().unwrap_err(), mpsc::RecvError);

    // Le bureau ferme la session touche enfoncée.
    jouer("Activated sourd");
    assert_eq!(suivant(&nouveau), ("sourd".into(), Appuyee));
    let depart = cpu("ondcord-raccour");
    std::thread::sleep(Duration::from_secs(2));
    eprintln!("raccourcis : {:.1} % d'un cœur", (cpu("ondcord-raccour") - depart) / 0.02);
    jouer("fermer");
    assert_eq!(suivant(&nouveau), ("sourd".into(), Relachee));

    // Une liste vide retire tout, sans rien demander au bureau.
    raccourcis.enregistrer(vec![], Box::new(|_, _| {})).unwrap();

    // Le portail plante touche enfoncée : personne n'enverra le relâchement.
    let (_, recu) = enregistrer(&mut raccourcis, vec![raccourci("parler", "f13")]);
    jouer("Activated parler");
    assert_eq!(suivant(&recu), ("parler".into(), Appuyee));
    let portail: i32 = std::env::var("ONDCORD_PORTAIL").unwrap().parse().unwrap();
    let depart = Instant::now();
    // SAFETY: le portail du bac, lancé par essai.sh.
    assert_eq!(unsafe { libc::kill(portail, libc::SIGKILL) }, 0);
    assert_eq!(suivant(&recu), ("parler".into(), Relachee));
    eprintln!("touche relâchée {:.1?} après la mort du portail", depart.elapsed());

    // Revenu, il accepte de nouveau des raccourcis. Il s'arrêtera avec le bus.
    let relance = std::process::Command::new("bash")
        .args(["-c", "\"$PORTAIL_ESSAI\" 2>/dev/null &"])
        .status();
    assert!(relance.unwrap().success());
    std::thread::sleep(Duration::from_secs(1));
    let (_, recu) = enregistrer(&mut raccourcis, vec![raccourci("parler", "f13")]);
    jouer("Activated parler");
    assert_eq!(suivant(&recu), ("parler".into(), Appuyee));
}

/// Ce qu'une fausse webcam propose : JPEG ou nom de format de ffmpeg, taille, cadence.
#[derive(Clone, Copy)]
struct Mode(&'static str, (u32, u32), u32);

/// Une fausse webcam dans PipeWire. `marche` : elle filme, donc son voyant serait allumé.
struct FausseWebcam {
    marche: std::sync::Arc<std::sync::atomic::AtomicBool>,
    _fil: Fil,
}

/// Huit images converties par ffmpeg, avec les mêmes repères que la mire.
fn images_de_webcam(Mode(format, (l, h), _): Mode) -> Vec<Vec<u8>> {
    let dossier = format!("{}/webcam", std::env::var("XDG_RUNTIME_DIR").unwrap());
    std::fs::create_dir_all(&dossier).unwrap();
    let mut rvb = Vec::new();
    for n in 0..8 {
        rvb.extend((0..l * h).flat_map(|i| {
            let (x, y) = (i % l, i / l);
            if y < h / 18 && x < l / 2 {
                [if n >> (x * 32 / l) & 1 == 1 { 255 } else { 0 }; 3]
            } else if x >= l * 3 / 4 && y >= h * 3 / 4 {
                [255, 0, 0]
            } else {
                [(x * 100 / l) as u8, (y * 100 / h) as u8, 60]
            }
        }));
    }
    std::fs::write(format!("{dossier}/rvb"), rvb).unwrap();
    let commande = if format == "jpeg" {
        "-pix_fmt yuvj422p -q:v 2 -start_number 0 -f image2 image%d".into()
    } else {
        format!("-pix_fmt {format} -f rawvideo brut")
    };
    let etat = std::process::Command::new("bash")
        .current_dir(&dossier)
        .args([
            "-c",
            &format!("ffmpeg -v error -y -f rawvideo -pix_fmt rgb24 -s {l}x{h} -i rvb {commande}"),
        ])
        .status()
        .unwrap();
    assert!(etat.success());
    if format == "jpeg" {
        return (0..8).map(|n| std::fs::read(format!("{dossier}/image{n}")).unwrap()).collect();
    }
    let brut = std::fs::read(format!("{dossier}/brut")).unwrap();
    brut.chunks_exact(brut.len() / 8).map(<[u8]>::to_vec).collect()
}

fn fausse_webcam(nom: &'static str, modes: &[Mode]) -> FausseWebcam {
    let marche = std::sync::Arc::<std::sync::atomic::AtomicBool>::default();
    let images: Vec<_> = modes.iter().map(|m| (*m, images_de_webcam(*m))).collect();
    let etat = marche.clone();
    let fil = Fil::lancer("fausse-webcam", pw::channel::channel(), move |ordres, pret| {
        filmer(nom, images, etat, ordres, pret)
    });
    std::thread::sleep(Duration::from_millis(300));
    FausseWebcam { marche, _fil: fil.unwrap() }
}

fn filmer(
    nom: &str,
    images: Vec<(Mode, Vec<Vec<u8>>)>,
    marche: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ordres: pw::channel::Receiver<Ordre>,
    pret: &dyn Fn(),
) -> Result<()> {
    use std::sync::atomic::Ordering::SeqCst;
    let genre = |m: &Mode| match m.0 {
        "jpeg" => (MediaSubtype::Mjpg, VideoFormat::Unknown),
        "nv12" => (MediaSubtype::Raw, VideoFormat::NV12),
        "yuv420p" => (MediaSubtype::Raw, VideoFormat::I420),
        _ => (MediaSubtype::Raw, VideoFormat::YUY2),
    };
    let boucle = pw::main_loop::MainLoopRc::new(None)?;
    let coeur = pw::context::ContextRc::new(&boucle, None)?.connect_rc(None)?;
    let _ordres = ordres.attach(boucle.loop_(), {
        let boucle = boucle.clone();
        move |_| boucle.quit()
    });
    let flux = pw::stream::StreamRc::new(
        coeur,
        nom,
        properties! {
            *pw::keys::MEDIA_CLASS => "Video/Source",
            *pw::keys::MEDIA_ROLE => "Camera",
            *pw::keys::NODE_NAME => nom,
            *pw::keys::NODE_DESCRIPTION => format!("Webcam {nom}"),
            // Comme WirePlumber pour les vraies : sans lecteur, la caméra continue de filmer.
            "node.pause-on-idle" => "false",
        },
    )?;
    let offres = images
        .iter()
        .map(|(m, _)| {
            let (sous, format) = genre(m);
            let mut p = vec![
                propriete(FormatProperties::MediaType, id(MediaType::Video.as_raw())),
                propriete(FormatProperties::MediaSubtype, id(sous.as_raw())),
            ];
            if sous == MediaSubtype::Raw {
                p.push(propriete(FormatProperties::VideoFormat, id(format.as_raw())));
            }
            let taille = Rectangle { width: m.1.0, height: m.1.1 };
            p.push(propriete(FormatProperties::VideoSize, Value::Rectangle(taille)));
            let cadence = Fraction { num: m.2, denom: 1 };
            p.push(propriete(FormatProperties::VideoFramerate, Value::Fraction(cadence)));
            objet(SpaTypes::ObjectParamFormat, ParamType::EnumFormat, p)
        })
        .collect::<Result<Vec<_>>>()?;
    let choisi = Rc::new(Cell::new(None));
    let images = Rc::new(images);
    let _ecoute = flux
        .add_local_listener_with_user_data(())
        .state_changed(move |_, (), _, etat| marche.store(etat == StreamState::Streaming, SeqCst))
        .param_changed({
            let (choisi, images) = (choisi.clone(), images.clone());
            move |flux, (), quoi, param| {
                let (Some(param), true) = (param, quoi == ParamType::Format.as_raw()) else {
                    return;
                };
                let sous = spa::param::format_utils::parse_format(param).unwrap().1;
                let mut infos = spa::param::video::VideoInfoRaw::default();
                infos.parse(param).unwrap();
                let n = images
                    .iter()
                    .position(|(m, _)| {
                        genre(m).0 == sous
                            && m.1 == (infos.size().width, infos.size().height)
                            && (sous == MediaSubtype::Mjpg || genre(m).1 == infos.format())
                    })
                    .unwrap();
                choisi.set(Some(n));
                let taille = images[n].1.iter().map(Vec::len).max().unwrap() as i32;
                let p = |cle, v| Property::new(cle, Value::Int(v));
                let tampons = objet(
                    SpaTypes::ObjectParamBuffers,
                    ParamType::Buffers,
                    vec![
                        p(spa::sys::SPA_PARAM_BUFFERS_size, taille),
                        p(spa::sys::SPA_PARAM_BUFFERS_stride, 0),
                    ],
                );
                flux.update_params(&mut [pod(&tampons.unwrap()).unwrap()]).unwrap();
            }
        })
        .register()?;
    let mut refs = offres.iter().map(|o| pod(o)).collect::<Result<Vec<_>>>()?;
    flux.connect(
        Direction::Output,
        None,
        StreamFlags::DRIVER | StreamFlags::MAP_BUFFERS,
        &mut refs,
    )?;
    pret();
    let (numero, prochaine) = (Cell::new(0), Cell::new(Instant::now()));
    let minuterie = boucle.loop_().add_timer({
        let flux = flux.clone();
        move |_| {
            let Some(n) = choisi.get() else { return };
            if flux.state() != StreamState::Streaming || Instant::now() < prochaine.get() {
                return;
            }
            let (mode, images) = &images[n];
            prochaine.set(
                prochaine.get().max(Instant::now() - Duration::from_millis(50))
                    + Duration::from_secs(1) / mode.2,
            );
            if let Some(mut tampon) = flux.dequeue_buffer() {
                let image = &images[numero.get() % 8];
                numero.set(numero.get() + 1);
                let donnee = &mut tampon.datas_mut()[0];
                donnee.data().unwrap()[..image.len()].copy_from_slice(image);
                let morceau = donnee.chunk_mut();
                *morceau.offset_mut() = 0;
                *morceau.stride_mut() = 0;
                *morceau.size_mut() = image.len() as u32;
            }
            let _ = flux.trigger_process();
        }
    });
    let pas = Some(Duration::from_millis(5));
    minuterie.update_timer(pas, pas).into_result()?;
    boucle.run();
    flux.disconnect()?;
    Ok(())
}

#[test]
#[ignore = "à lancer avec essai.sh"]
fn webcam_choisie_puis_eteinte() {
    use std::sync::atomic::Ordering::SeqCst;
    verifier_bac();
    let mut webcam = crate::webcam::Cameras::default();
    let demarrer = |w: &mut crate::webcam::Cameras, id: Option<&str>| {
        let (tx, recu) = mpsc::channel();
        w.demarrer(id.map(Into::into), Box::new(move |e| drop(tx.send(e)))).map(|()| recu)
    };
    assert_eq!(webcam.lister().unwrap(), []);
    assert!(matches!(demarrer(&mut webcam, None).unwrap_err(), ErreurMedia::Introuvable));

    // Une caméra USB 2 : du 720p brut trop lent, fluide en JPEG seulement.
    let usb = fausse_webcam(
        "usb",
        &[
            Mode("yuyv422", (640, 480), 30),
            Mode("yuyv422", (1280, 720), 10),
            Mode("jpeg", (1280, 720), 30),
        ],
    );
    let telephone = fausse_webcam("telephone", &[Mode("yuv420p", (640, 480), 30)]);
    let bureau = fausse_webcam("bureau", &[Mode("nv12", (1280, 720), 30)]);
    let brute = fausse_webcam("brute", &[Mode("yuyv422", (640, 360), 15)]);
    let mut noms: Vec<_> = webcam.lister().unwrap().into_iter().map(|w| (w.id, w.nom)).collect();
    noms.sort();
    let attendus =
        ["brute", "bureau", "telephone", "usb"].map(|n| (n.to_owned(), format!("Webcam {n}")));
    assert_eq!(noms, attendus);
    assert!(matches!(demarrer(&mut webcam, Some("partie")).unwrap_err(), ErreurMedia::Introuvable));

    for (id, camera, taille, ips) in [
        ("usb", &usb, (1280, 720), 30.0),
        ("telephone", &telephone, (640, 480), 30.0),
        ("bureau", &bureau, (1280, 720), 30.0),
        ("brute", &brute, (640, 360), 15.0),
    ] {
        let recu = demarrer(&mut webcam, Some(id)).unwrap();
        assert!(camera.marche.load(SeqCst));
        let premiere = image(&recu);
        assert_eq!((premiere.largeur, premiere.hauteur), taille, "{id}");
        let mut precedent = numero_a_pres(&premiere, 3);
        let (depart, charge) = (Instant::now(), cpu("ondcord-webcam"));
        let mut images = 0;
        while depart.elapsed() < Duration::from_secs(2) {
            let suivante = numero_a_pres(&image(&recu), 3);
            assert_eq!(suivante, (precedent + 1) % 8, "{id} : image perdue");
            (precedent, images) = (suivante, images + 1);
        }
        let duree = depart.elapsed().as_secs_f64();
        let charge = (cpu("ondcord-webcam") - charge) / duree * 100.0;
        eprintln!("webcam {id} : {:.1} i/s, {charge:.1} % d'un cœur", f64::from(images) / duree);
        assert!((f64::from(images) / duree - ips).abs() < 1.5);
        let depart = Instant::now();
        webcam.arreter();
        let rendu = depart.elapsed();
        // L'ordre est déjà parti : reste le temps que la fausse caméra, sur un autre fil, le lise.
        while camera.marche.load(SeqCst) {
            assert!(depart.elapsed() < Duration::from_millis(100), "{id} : voyant encore allumé");
            std::thread::yield_now();
        }
        eprintln!("rendu en {rendu:.1?}, éteinte en {:.1?}", depart.elapsed());
        while let Ok(evenement) = recu.try_recv() {
            assert!(matches!(evenement, EvenementCapture::Image(_)));
        }
        assert_eq!(recu.try_recv().unwrap_err(), mpsc::TryRecvError::Disconnected);
    }

    // Débranchée pendant qu'elle filme.
    let recu = demarrer(&mut webcam, Some("usb")).unwrap();
    image(&recu);
    drop(usb);
    let fin = Instant::now() + Duration::from_secs(5);
    while matches!(recu.recv_timeout(Duration::from_secs(2)).unwrap(), EvenementCapture::Image(_)) {
        assert!(Instant::now() < fin);
    }
}

#[test]
#[ignore = "à lancer avec essai.sh"]
fn notifications_remplacees_par_cle() {
    verifier_bac();
    let bac = std::env::var("XDG_RUNTIME_DIR").unwrap();
    let mut bulles = crate::notifications::Bulles::default();
    let afficher = |b: &mut crate::notifications::Bulles, cle: &str, corps: &str| {
        let texte = |t: &str| t.to_owned();
        b.afficher(Notification { cle: texte(cle), titre: texte("Léa"), corps: texte(corps) })
            .unwrap();
    };
    // Sans effet : rien n'a encore été affiché.
    bulles.retirer("salon");
    afficher(&mut bulles, "salon", "Salut");
    afficher(&mut bulles, "lea", "Tu viens ?");
    afficher(&mut bulles, "salon", "<img src='http://x'> & co");
    bulles.retirer("lea");
    afficher(&mut bulles, "lea", "Bon");
    let debut = "OndCord|fr.ondcord.OndCord|fr.ondcord.OndCord|Léa";
    let attendu = format!(
        "affiche|1|{debut}|Salut\naffiche|2|{debut}|Tu viens ?\n\
         affiche|1|{debut}|&lt;img src='http://x'&gt; &amp; co\nferme|2\naffiche|3|{debut}|Bon\n"
    );
    let fin = Instant::now() + Duration::from_secs(5);
    loop {
        let recu = std::fs::read_to_string(format!("{bac}/notifications")).unwrap_or_default();
        if recu == attendu {
            break;
        }
        assert!(Instant::now() < fin, "reçu :\n{recu}");
        std::thread::sleep(Duration::from_millis(20));
    }
    // Le bureau trouve le nom et l'icône à côté, dans le dossier jetable.
    for fichier in [
        "applications/fr.ondcord.OndCord.desktop",
        "icons/hicolor/scalable/apps/fr.ondcord.OndCord.svg",
    ] {
        assert!(std::path::Path::new(&format!("{bac}/donnees/{fichier}")).exists(), "{fichier}");
    }
}

/// Un vrai compositeur : ses formats, ses tampons, son rythme. Le contenu n'est pas vérifié : ce KWin
/// sans écran livre des images noires, même en mémoire centrale et avec le rendu logiciel de Mesa.
#[test]
#[ignore = "à lancer avec essai.sh"]
fn ecran_de_kwin() {
    verifier_bac();
    let bac = std::env::var("XDG_RUNTIME_DIR").unwrap();
    let _ = std::fs::remove_file(format!("{bac}/bureau"));
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/essai-kwin.sh");
    let _kwin = Joueur(std::process::Command::new(script).spawn().unwrap());
    let fin = Instant::now() + Duration::from_secs(20);
    while !std::path::Path::new(&format!("{bac}/bureau")).exists() {
        assert!(Instant::now() < fin, "KWin n'a rien partagé : voir kwin.log et qml.log");
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_secs(1));
    let mut ecran = Ecran::default();
    for en_memoire in [false, true] {
        let (_, recu) = demarrer(&mut ecran, reglages(en_memoire));
        let (depart, charge, mut images) = (Instant::now(), cpu("ondcord-ecran"), 0);
        while depart.elapsed() < Duration::from_secs(3) {
            let image = image(&recu);
            assert_eq!((image.largeur, image.hauteur), (1920, 1080));
            assert_eq!(matches!(image.contenu, ContenuImage::Nv12(_)), en_memoire);
            images += 1;
        }
        let duree = depart.elapsed().as_secs_f64();
        let (cadence, charge) =
            (f64::from(images) / duree, (cpu("ondcord-ecran") - charge) / duree * 100.0);
        eprintln!("KWin, en mémoire {en_memoire} : {cadence:.1} i/s, {charge:.1} % d'un cœur");
        assert!(cadence > 55.0);
        ecran.arreter();
    }
}
