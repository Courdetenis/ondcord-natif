//! Les flux PipeWire d'un appel sont dans le même groupe : le serveur les fait avancer ensemble, sur
//! une seule horloge, et rééchantillonne lui-même l'appareil qui n'est pas maître.
//!
//! WirePlumber choisit l'appareil : il suit celui par défaut, remplace un appareil débranché et y
//! revient quand il est rebranché.

use super::Role;
use crate::chaine::{CADENCE, maintenant};
use anyhow::{Context, Result, anyhow, bail};
use media_api::{Peripherique, Peripheriques};
use pipewire as pw;
use pw::properties::PropertiesBox;
use pw::spa;
use pw::spa::pod::Pod;
use pw::spa::utils::Direction;
use pw::stream::{StreamFlags, StreamListener, StreamRc};
use pw::types::ObjectType;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;

/// Un flux ouvert. Il s'arrête quand cette valeur disparaît.
pub struct Flux {
    arret: pw::channel::Sender<()>,
    fil: Option<JoinHandle<()>>,
}

impl Drop for Flux {
    fn drop(&mut self) {
        let _ = self.arret.send(());
        if let Some(fil) = self.fil.take() {
            let _ = fil.join();
        }
    }
}

impl Flux {
    /// Faux si PipeWire s'est arrêté.
    pub fn vivant(&self) -> bool {
        self.fil.as_ref().is_some_and(|fil| !fil.is_finished())
    }
}

unsafe extern "C" {
    /// `webrtc::InitializePipeWire()`, dans libwebrtc.a.
    #[link_name = "_ZN6webrtc18InitializePipeWireEv"]
    fn webrtc_initialiser_pipewire() -> bool;
}

/// À appeler avant toute fonction PipeWire.
///
/// libwebrtc.a définit ses propres `pw_init`, `pw_stream_new` et autres, qui prennent la place de
/// ceux de libpipewire dans le binaire. Ils valent zéro tant que WebRTC ne les a pas remplis :
/// sans cet appel, `pw::init()` saute à l'adresse 0.
fn initialiser() -> Result<()> {
    // SAFETY: fonction sans argument, protégée par WebRTC contre les appels simultanés.
    if !unsafe { webrtc_initialiser_pipewire() } {
        bail!("libpipewire-0.3 est introuvable");
    }
    pw::init();
    Ok(())
}

pub fn lister() -> Result<Peripheriques> {
    initialiser()?;
    let boucle = pw::main_loop::MainLoopRc::new(None)?;
    let contexte = pw::context::ContextRc::new(&boucle, None)?;
    let coeur = contexte.connect_rc(None).context("PipeWire ne répond pas")?;
    let registre = coeur.get_registry_rc()?;
    let trouves = Rc::new(RefCell::new(Peripheriques::default()));
    let defauts = Rc::new(RefCell::new((String::new(), String::new())));
    let metadonnees = Rc::new(RefCell::new(Vec::new()));

    // Un aller-retour pour les objets, un second pour les valeurs des métadonnées.
    let attendu = Rc::new(Cell::new(coeur.sync(0)?));
    let tours = Rc::new(Cell::new(0));
    let _fin = coeur
        .add_listener_local()
        .done({
            let (attendu, tours, boucle) = (attendu.clone(), tours.clone(), boucle.clone());
            let coeur = coeur.downgrade();
            move |_, seq| {
                if seq != attendu.get() {
                    return;
                }
                tours.set(tours.get() + 1);
                match coeur.upgrade().filter(|_| tours.get() < 2).map(|c| c.sync(0)) {
                    Some(Ok(suivant)) => attendu.set(suivant),
                    _ => boucle.quit(),
                }
            }
        })
        .register();
    let _objets = registre
        .add_listener_local()
        .global({
            let (trouves, defauts) = (trouves.clone(), defauts.clone());
            let registre = registre.downgrade();
            move |objet| {
                let Some(proprietes) = &objet.props else { return };
                if objet.type_ == ObjectType::Metadata
                    && proprietes.get("metadata.name") == Some("default")
                {
                    let Some(registre) = registre.upgrade() else { return };
                    let Ok(donnees) = registre.bind::<pw::metadata::Metadata, _>(objet) else {
                        return;
                    };
                    let defauts = defauts.clone();
                    let ecoute = donnees
                        .add_listener_local()
                        .property(move |_, cle, _, valeur| {
                            let nom = valeur.and_then(|v| {
                                let v: serde_json::Value = serde_json::from_str(v).ok()?;
                                Some(v.get("name")?.as_str()?.to_owned())
                            });
                            match (cle, nom) {
                                (Some("default.audio.source"), Some(n)) => {
                                    defauts.borrow_mut().0 = n
                                }
                                (Some("default.audio.sink"), Some(n)) => defauts.borrow_mut().1 = n,
                                _ => {}
                            }
                            0
                        })
                        .register();
                    // L'écoute d'abord : elle doit disparaître avant ce qu'elle écoute.
                    metadonnees.borrow_mut().push((ecoute, donnees));
                }
                let classe = proprietes.get("media.class").unwrap_or_default();
                let mut trouves = trouves.borrow_mut();
                let liste = match classe {
                    "Audio/Source" | "Audio/Source/Virtual" => &mut trouves.micros,
                    "Audio/Sink" => &mut trouves.sorties,
                    "Audio/Duplex" => &mut trouves.sorties,
                    _ => return,
                };
                let id = proprietes.get("node.name").unwrap_or_default().to_owned();
                let nom = proprietes.get("node.description").unwrap_or(&id).to_owned();
                liste.push(Peripherique { id, nom, par_defaut: false });
            }
        })
        .register();
    boucle.run();

    let mut appareils = trouves.borrow().clone();
    let (micro, sortie) = &*defauts.borrow();
    appareils.micros.iter_mut().for_each(|a| a.par_defaut = a.id == *micro);
    appareils.sorties.iter_mut().for_each(|a| a.par_defaut = a.id == *sortie);
    Ok(appareils)
}

/// Sous Linux, un micro refusé ressemble à un micro absent.
pub fn refus(_erreur: &anyhow::Error) -> bool {
    false
}

/// WirePlumber suit lui-même les appareils.
pub fn resoudre(_sortie: bool, voulue: &Option<String>) -> Option<String> {
    voulue.clone()
}

/// `cible` : `None` pour le périphérique par défaut. Réussit même sans appareil : le flux attend
/// qu'il y en ait un.
pub fn ouvrir(role: Role, cible: Option<String>) -> Result<Flux> {
    let (arret, ordre_arret) = pw::channel::channel();
    let (pret, reponse) = mpsc::channel();
    let fil =
        std::thread::Builder::new().name(format!("ondcord-{}", role.nom())).spawn(move || {
            if let Err(erreur) = tourner(role, cible, ordre_arret, &pret) {
                let _ = pret.send(Err(erreur));
            }
        })?;
    let flux = Flux { arret, fil: Some(fil) };
    reponse.recv().context("le flux PipeWire ne démarre pas")??;
    Ok(flux)
}

fn tourner(
    role: Role,
    cible: Option<String>,
    ordre_arret: pw::channel::Receiver<()>,
    pret: &mpsc::Sender<Result<()>>,
) -> Result<()> {
    initialiser()?;
    let boucle = pw::main_loop::MainLoopRc::new(None)?;
    let contexte = pw::context::ContextRc::new(&boucle, None)?;
    let coeur = contexte.connect_rc(None).context("PipeWire ne répond pas")?;
    let quitter = {
        let boucle = boucle.clone();
        move || boucle.quit()
    };
    let _arret = ordre_arret.attach(boucle.loop_(), {
        let quitter = quitter.clone();
        move |()| quitter()
    });
    let _panne = coeur
        .add_listener_local()
        .error(move |id, _, _, _| {
            if id == pw::core::PW_ID_CORE {
                quitter();
            }
        })
        .register();
    let relie = Arc::new(AtomicBool::new(false));
    let flux = ouvrir_flux(&coeur, role, cible, relie.clone())?;
    let _liens = suivre_liens(&coeur, flux.0.clone(), relie)?;
    let _ = pret.send(Ok(()));
    boucle.run();
    Ok(())
}

/// Tient `relie` à jour : vrai quand un appareil alimente ce flux.
///
/// Sans appareil, un flux du groupe avance quand même et ne livre que du silence.
fn suivre_liens(
    coeur: &pw::core::CoreRc,
    flux: StreamRc,
    relie: Arc<AtomicBool>,
) -> Result<(pw::registry::Listener, pw::registry::RegistryRc)> {
    let registre = coeur.get_registry_rc()?;
    let liens = Rc::new(RefCell::new(HashSet::new()));
    let ecoute = registre
        .add_listener_local()
        .global({
            let (liens, relie) = (liens.clone(), relie.clone());
            move |objet| {
                let Some(proprietes) = &objet.props else { return };
                let entree = proprietes.get("link.input.node").and_then(|id| id.parse().ok());
                if objet.type_ == ObjectType::Link && entree == Some(flux.node_id()) {
                    liens.borrow_mut().insert(objet.id);
                    relie.store(true, Relaxed);
                }
            }
        })
        .global_remove(move |id| {
            if liens.borrow_mut().remove(&id) && liens.borrow().is_empty() {
                relie.store(false, Relaxed);
            }
        })
        .register();
    Ok((ecoute, registre))
}

fn ouvrir_flux(
    coeur: &pw::core::CoreRc,
    role: Role,
    cible: Option<String>,
    relie: Arc<AtomicBool>,
) -> Result<(StreamRc, StreamListener<Role>)> {
    let (nom, canaux) = (role.nom(), role.canaux());
    let sens = match role {
        Role::Micro(_) | Role::Reference(_) => Direction::Input,
        Role::Sortie(_) => Direction::Output,
    };
    let mut proprietes = PropertiesBox::new();
    proprietes.insert("media.type", "Audio");
    proprietes
        .insert("media.category", if sens == Direction::Input { "Capture" } else { "Playback" });
    // Le son d'un partage exclut les nœuds qui portent cette marque.
    proprietes.insert("ondcord.flux", "voix");
    proprietes.insert("node.name", format!("ondcord-audio-{nom}"));
    proprietes.insert("node.description", format!("OndCord ({nom})"));
    proprietes.insert("node.group", format!("ondcord-audio-{}", std::process::id()));
    proprietes.insert("node.latency", "480/48000");
    if matches!(role, Role::Reference(_)) {
        proprietes.insert("stream.capture.sink", "true");
    }
    if let Some(cible) = cible {
        proprietes.insert("target.object", cible);
    }
    let flux = StreamRc::new(coeur.clone(), &format!("ondcord-audio-{nom}"), proprietes)?;
    let ecoute = flux
        .add_local_listener_with_user_data(role)
        .process(move |flux, role| {
            let ns = maintenant();
            let Some(mut tampon) = flux.dequeue_buffer() else { return };
            let demande = tampon.requested() as usize;
            let Some(donnees) = tampon.datas_mut().first_mut() else { return };
            let (debut, taille) =
                (donnees.chunk().offset() as usize, donnees.chunk().size() as usize);
            let Some(octets) = donnees.data() else { return };
            // SAFETY: le format négocié est F32LE et tout motif de 32 bits est un f32 valide.
            // `align_to` met de côté ce qui ne serait pas aligné.
            let (_, trames, _) = unsafe { octets.align_to_mut::<f32>() };
            match role {
                Role::Micro(recevoir) | Role::Reference(recevoir) => {
                    let (debut, fin) = (debut / 4, (debut + taille) / 4);
                    if let Some(recues) = trames.get(debut..fin)
                        && relie.load(Relaxed)
                    {
                        recevoir(recues, ns);
                    }
                }
                Role::Sortie(produire) => {
                    let place = trames.len() / canaux as usize;
                    let n = if demande == 0 { place } else { demande.min(place) };
                    produire(&mut trames[..n * canaux as usize], ns);
                    let morceau = donnees.chunk_mut();
                    *morceau.offset_mut() = 0;
                    *morceau.stride_mut() = 4 * canaux as i32;
                    *morceau.size_mut() = 4 * canaux as u32 * n as u32;
                }
            }
        })
        .register()?;

    let mut format = spa::param::audio::AudioInfoRaw::new();
    format.set_format(spa::param::audio::AudioFormat::F32LE);
    format.set_rate(CADENCE as u32);
    format.set_channels(canaux.into());
    let mut positions = [0; spa::param::audio::MAX_CHANNELS];
    if canaux == 1 {
        positions[0] = spa::sys::SPA_AUDIO_CHANNEL_MONO;
    } else {
        positions[0] = spa::sys::SPA_AUDIO_CHANNEL_FL;
        positions[1] = spa::sys::SPA_AUDIO_CHANNEL_FR;
    }
    format.set_position(positions);
    let objet = spa::pod::Value::Object(spa::pod::Object {
        type_: spa::sys::SPA_TYPE_OBJECT_Format,
        id: spa::sys::SPA_PARAM_EnumFormat,
        properties: format.into(),
    });
    let octets =
        spa::pod::serialize::PodSerializer::serialize(std::io::Cursor::new(Vec::new()), &objet)
            .map_err(|e| anyhow!("format audio : {e:?}"))?
            .0
            .into_inner();
    let pod = Pod::from_bytes(&octets).context("format audio")?;
    flux.connect(
        sens,
        None,
        StreamFlags::AUTOCONNECT | StreamFlags::MAP_BUFFERS | StreamFlags::RT_PROCESS,
        &mut [pod],
    )?;
    Ok((flux, ecoute))
}

// shortcut: le fil de traitement garde la priorité normale, passer par rtkit si des blocs tardent
pub fn prioriser() {}
