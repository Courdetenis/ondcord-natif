//! Trois flux PipeWire dans le même groupe : le serveur les fait avancer ensemble, sur une seule
//! horloge, et rééchantillonne lui-même l'appareil qui n'est pas maître.

use super::{Appareil, Appareils, Plan, Produit, Recoit};
use crate::chaine::{CADENCE, maintenant};
use anyhow::{Context, Result, anyhow, bail};
use pipewire as pw;
use pw::properties::PropertiesBox;
use pw::spa;
use pw::spa::pod::Pod;
use pw::spa::utils::Direction;
use pw::stream::{StreamFlags, StreamListener, StreamRc, StreamState};
use pw::types::ObjectType;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc;
use std::thread::JoinHandle;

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

pub fn lister() -> Result<Appareils> {
    initialiser()?;
    let boucle = pw::main_loop::MainLoopRc::new(None)?;
    let contexte = pw::context::ContextRc::new(&boucle, None)?;
    let coeur = contexte.connect_rc(None).context("PipeWire ne répond pas")?;
    let registre = coeur.get_registry_rc()?;
    let trouves = Rc::new(RefCell::new(Appareils::default()));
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
                liste.push(Appareil { id, nom, defaut: false });
            }
        })
        .register();
    boucle.run();

    let mut appareils = trouves.borrow().clone();
    let (micro, sortie) = &*defauts.borrow();
    appareils.micros.iter_mut().for_each(|a| a.defaut = a.id == *micro);
    appareils.sorties.iter_mut().for_each(|a| a.defaut = a.id == *sortie);
    Ok(appareils)
}

pub fn ouvrir(plan: Plan) -> Result<Flux> {
    let (arret, ordre_arret) = pw::channel::channel();
    let (pret, reponse) = mpsc::channel();
    let fil = std::thread::Builder::new().name("ondcord-pipewire".into()).spawn(move || {
        if let Err(erreur) = tourner(plan, ordre_arret, &pret) {
            let _ = pret.send(Err(erreur));
        }
    })?;
    let flux = Flux { arret, fil: Some(fil) };
    match reponse.recv_timeout(std::time::Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(flux),
        Ok(Err(erreur)) => Err(erreur),
        Err(_) => Err(anyhow!("les flux PipeWire ne démarrent pas")),
    }
}

enum Rappel {
    Entree(Recoit),
    Sortie(Produit),
}

fn tourner(
    plan: Plan,
    ordre_arret: pw::channel::Receiver<()>,
    pret: &mpsc::Sender<Result<()>>,
) -> Result<()> {
    initialiser()?;
    let boucle = pw::main_loop::MainLoopRc::new(None)?;
    let contexte = pw::context::ContextRc::new(&boucle, None)?;
    let coeur = contexte.connect_rc(None).context("PipeWire ne répond pas")?;
    let _arret = ordre_arret.attach(boucle.loop_(), {
        let boucle = boucle.clone();
        move |()| boucle.quit()
    });

    let reste = Rc::new(Cell::new(0));
    let mut flux: Vec<(StreamRc, StreamListener<Rappel>)> = Vec::new();
    let mut ouvrir = |nom: &str, cible: Option<String>, canaux: u32, ecoute, rappel| {
        reste.set(reste.get() + 1);
        flux.push(ouvrir_flux(&coeur, nom, cible, canaux, ecoute, rappel, &reste, pret)?);
        anyhow::Ok(())
    };
    if let Some((cible, rappel)) = plan.sortie {
        ouvrir("sortie", cible, 2, false, Rappel::Sortie(rappel))?;
    }
    if let Some((cible, rappel)) = plan.reference {
        ouvrir("reference", cible, 2, true, Rappel::Entree(rappel))?;
    }
    if let Some((cible, rappel)) = plan.micro {
        ouvrir("micro", cible, 1, false, Rappel::Entree(rappel))?;
    }
    boucle.run();
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn ouvrir_flux(
    coeur: &pw::core::CoreRc,
    nom: &str,
    cible: Option<String>,
    canaux: u32,
    ecoute_sortie: bool,
    rappel: Rappel,
    reste: &Rc<Cell<u32>>,
    pret: &mpsc::Sender<Result<()>>,
) -> Result<(StreamRc, StreamListener<Rappel>)> {
    let sens = match rappel {
        Rappel::Entree(_) => Direction::Input,
        Rappel::Sortie(_) => Direction::Output,
    };
    let mut proprietes = PropertiesBox::new();
    proprietes.insert("media.type", "Audio");
    proprietes
        .insert("media.category", if sens == Direction::Input { "Capture" } else { "Playback" });
    proprietes.insert("node.name", format!("ondcord-audio-{nom}"));
    proprietes.insert("node.description", format!("OndCord ({nom})"));
    proprietes.insert("node.group", format!("ondcord-audio-{}", std::process::id()));
    proprietes.insert("node.latency", "480/48000");
    if ecoute_sortie {
        proprietes.insert("stream.capture.sink", "true");
    }
    if let Some(cible) = cible {
        proprietes.insert("target.object", cible);
        // Un appareil choisi puis débranché ne doit pas être remplacé en silence par un autre.
        proprietes.insert("node.dont-fallback", "true");
        proprietes.insert("node.dont-reconnect", "true");
    }
    let flux = StreamRc::new(coeur.clone(), &format!("ondcord-audio-{nom}"), proprietes)?;
    let ecoute = flux
        .add_local_listener_with_user_data(rappel)
        .state_changed({
            let (reste, pret, nom) = (reste.clone(), pret.clone(), nom.to_owned());
            let parti = Cell::new(false);
            move |_, _, _, etat| match etat {
                StreamState::Streaming if !parti.replace(true) => {
                    reste.set(reste.get() - 1);
                    if reste.get() == 0 {
                        let _ = pret.send(Ok(()));
                    }
                }
                StreamState::Error(erreur) => {
                    eprintln!("flux « {nom} » : {erreur}");
                    let _ = pret.send(Err(anyhow!("flux « {nom} » : {erreur}")));
                }
                _ => {}
            }
        })
        .process(move |flux, rappel| {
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
            match rappel {
                Rappel::Entree(recevoir) => {
                    let (debut, fin) = (debut / 4, (debut + taille) / 4);
                    if let Some(recues) = trames.get(debut..fin) {
                        recevoir(recues, ns);
                    }
                }
                Rappel::Sortie(produire) => {
                    let place = trames.len() / canaux as usize;
                    let n = if demande == 0 { place } else { demande.min(place) };
                    produire(&mut trames[..n * canaux as usize], ns);
                    let morceau = donnees.chunk_mut();
                    *morceau.offset_mut() = 0;
                    *morceau.stride_mut() = 4 * canaux as i32;
                    *morceau.size_mut() = 4 * canaux * n as u32;
                }
            }
        })
        .register()?;

    let mut format = spa::param::audio::AudioInfoRaw::new();
    format.set_format(spa::param::audio::AudioFormat::F32LE);
    format.set_rate(CADENCE as u32);
    format.set_channels(canaux);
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
