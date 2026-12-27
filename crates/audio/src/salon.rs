//! Le salon LiveKit : publie le micro, reçoit les voix, suit la connexion.

use crate::apm::{Apm, ReglagesApm};
use crate::appareils::{self, Cibles};
use crate::chaine::{BLOC, CADENCE, Chaine, Entree, file, maintenant};
use crate::mixage::{Lecture, Mixage, Rampe};
use crate::traitement::{self, Porte};
use crate::{Commun, Personne, Signal};
use futures_channel::mpsc::UnboundedSender;
use futures_util::StreamExt;
use livekit::options::AudioEncoding;
use livekit::prelude::*;
use livekit::webrtc::audio_source::{AudioSourceOptions, native::NativeAudioSource};
use livekit::webrtc::audio_stream::native::NativeAudioStream;
use protocole::AccesVocal;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::Receiver;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

/// Un salon ne dépasse pas dix personnes.
const VOIX_MAX: usize = 10;

/// Ce que l'interface confie au fil de l'appel.
pub struct Depart {
    pub acces: AccesVocal,
    pub apm: ReglagesApm,
    pub cibles: Cibles,
    pub ordres_apm: Receiver<ReglagesApm>,
    pub ordres_cibles: Receiver<Cibles>,
    pub lecture: Lecture,
    pub commun: Arc<Commun>,
    pub signaux: UnboundedSender<Signal>,
    /// Se termine quand l'interface raccroche.
    pub fini: oneshot::Receiver<()>,
}

/// Tient l'appel jusqu'à ce que l'interface raccroche ou que la connexion soit perdue.
pub fn tenir(depart: Depart) {
    let signaux = depart.signaux.clone();
    if let Err(raison) = lancer(depart) {
        let _ = signaux.unbounded_send(Signal::Coupe(raison));
    }
}

fn lancer(depart: Depart) -> Result<(), String> {
    let Depart { acces, apm, cibles, ordres_apm, ordres_cibles, lecture, commun, signaux, fini } =
        depart;
    let panne = |_: std::io::Error| "Le vocal ne démarre pas.".to_owned();
    let moteur =
        tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(panne)?;

    let (places, voix): (Vec<Entree>, Vec<_>) = (0..VOIX_MAX).map(|_| file(1, CADENCE / 2)).unzip();
    let (entree_micro, micro) = file(1, CADENCE);
    let (entree_reference, reference) = file(2, CADENCE);
    let (Some(apm), Some(porte)) = (Apm::new(apm), Porte::new()) else {
        return Err("Le traitement de la voix ne démarre pas.".into());
    };
    let chaine = Chaine::new(apm, micro, reference);
    let source = NativeAudioSource::new(AudioSourceOptions::default(), CADENCE as u32, 1, 0);
    let (absence, absences) = mpsc::unbounded_channel();

    let nommer = |nom: &str| std::thread::Builder::new().name(nom.into());
    let traitement = nommer("ondcord-traitement")
        .spawn({
            let (source, commun) = (source.clone(), commun.clone());
            move || traitement::tourner(chaine, porte, source, &commun, &ordres_apm)
        })
        .map_err(panne)?;
    let appareils = nommer("ondcord-appareils").spawn({
        let mixage = Mixage::new(voix, lecture, commun.clone());
        let (commun, reveil) = (commun.clone(), traitement.thread().clone());
        let entrees = [entree_micro, entree_reference];
        move || {
            appareils::tourner(cibles, &ordres_cibles, mixage, entrees, reveil, &commun, &absence)
        }
    });

    let resultat =
        moteur.block_on(suivre(acces, source, places, &commun, &signaux, absences, fini));
    commun.termine.store(true, Relaxed);
    // Les appareils sont rendus avant que l'interface apprenne la coupure.
    if let Ok(appareils) = appareils {
        let _ = appareils.join();
    }
    let _ = traitement.join();
    resultat
}

/// Rend la raison si ce n'est pas l'interface qui raccroche.
async fn suivre(
    acces: AccesVocal,
    source: NativeAudioSource,
    mut places: Vec<Entree>,
    commun: &Commun,
    signaux: &UnboundedSender<Signal>,
    mut absences: mpsc::UnboundedReceiver<Option<String>>,
    mut fini: oneshot::Receiver<()>,
) -> Result<(), String> {
    let piste = LocalAudioTrack::create_audio_track("voix", RtcAudioSource::Native(source));
    let publication = TrackPublishOptions {
        source: TrackSource::Microphone,
        audio_encoding: Some(AudioEncoding { max_bitrate: 64_000 }),
        dtx: true,
        red: true,
        ..Default::default()
    };
    let mut options = RoomOptions::default();
    options.publish_tracks = vec![(LocalTrack::Audio(piste), publication)];
    let connexion = tokio::select! {
        connexion = Room::connect(&acces.url, &acces.jeton.0, options) => Some(connexion),
        _ = &mut fini => None,
    };
    let Some(connexion) = connexion else {
        // Le SDK referme en tâche de fond un salon abandonné pendant la connexion.
        tokio::time::sleep(Duration::from_secs(1)).await;
        return Ok(());
    };
    // L'erreur du SDK peut citer l'adresse et donc le jeton : elle ne sort pas d'ici.
    let (salon, mut evenements) = connexion.map_err(|erreur| {
        if erreur.to_string().contains("client error") {
            "Le serveur vocal a refusé l'accès.".to_owned()
        } else {
            "Le serveur vocal est injoignable.".to_owned()
        }
    })?;

    let signaler = |signal| {
        let _ = signaux.unbounded_send(signal);
    };
    let mut sans_micro: Option<String> = None;
    let en_ligne = |sans_micro: &Option<String>| {
        signaler(Signal::Connecte);
        if let Some(raison) = sans_micro {
            signaler(Signal::SansMicro(raison.clone()));
        }
    };
    en_ligne(&sans_micro);
    let mut receptions = HashMap::new();
    let raison = loop {
        tokio::select! {
            _ = &mut fini => break None,
            Some(absence) = absences.recv() => {
                sans_micro = absence;
                // Pendant une coupure, le retour du réseau le dira.
                if salon.connection_state() == ConnectionState::Connected {
                    signaler(sans_micro.clone().map_or(Signal::Connecte, Signal::SansMicro));
                }
            }
            evenement = evenements.recv() => match evenement {
                None => break Some(DisconnectReason::UnknownReason),
                Some(RoomEvent::Disconnected { reason }) => break Some(reason.into()),
                Some(RoomEvent::Reconnecting) => signaler(Signal::Reconnexion),
                Some(RoomEvent::Reconnected) => en_ligne(&sans_micro),
                Some(RoomEvent::TrackSubscribed { track, publication, participant }) => {
                    let id = participant.identity().as_str().parse::<i64>();
                    match (track, publication.source(), id) {
                        (RemoteTrack::Audio(piste), TrackSource::Microphone, Ok(id)) => {
                            let Some(entree) = places.pop() else { continue };
                            let (fin, arret) = oneshot::channel();
                            let sid = piste.sid();
                            let reception = recevoir(piste, entree, commun.personne(id), arret);
                            receptions.insert(sid, (fin, tokio::spawn(reception)));
                        }
                        // shortcut: les partages et webcams ne sont pas reçus ici, à revoir avec
                        // le partage d'écran
                        _ => publication.set_subscribed(false),
                    }
                }
                Some(RoomEvent::TrackUnsubscribed { track, .. }) => {
                    // Le flux du SDK ne se ferme pas au simple départ d'un participant.
                    if let Some((fin, reception)) = receptions.remove(&track.sid()) {
                        let _ = fin.send(());
                        places.extend(reception.await);
                    }
                }
                _ => {}
            },
        }
    };
    let _ = salon.close().await;
    raison.map_or(Ok(()), |raison| Err(expliquer(raison).to_owned()))
}

fn expliquer(raison: DisconnectReason) -> &'static str {
    match raison {
        DisconnectReason::DuplicateIdentity => "Tu as rejoint ce salon depuis un autre appareil.",
        DisconnectReason::ParticipantRemoved => "Tu as été retiré du salon.",
        DisconnectReason::RoomDeleted | DisconnectReason::RoomClosed => "Le salon a été fermé.",
        DisconnectReason::ServerShutdown => "Le serveur vocal s'est arrêté.",
        _ => "La connexion au vocal est perdue.",
    }
}

/// Une voix du réseau vers sa file, à son volume, jusqu'à `arret`. Rend la file.
async fn recevoir(
    piste: RemoteAudioTrack,
    mut entree: Entree,
    personne: Arc<Personne>,
    mut arret: oneshot::Receiver<()>,
) -> Entree {
    let mut flux = NativeAudioStream::new(piste.rtc_track(), CADENCE as i32, 1);
    let mut bloc = Vec::with_capacity(BLOC);
    let mut gain = personne.volume.lire();
    loop {
        let trame = tokio::select! {
            _ = &mut arret => break,
            Some(trame) = flux.next() => trame,
        };
        // Avant le volume : une personne baissée à zéro parle quand même à l'écran.
        let crete = trame.data.iter().fold(0, |c, x| x.unsigned_abs().max(c)) as f32 / 32768.0;
        personne.niveau.ecrire(crete.max(0.8 * personne.niveau.lire()));
        let rampe = Rampe::vers(&mut gain, personne.volume.lire(), trame.data.len());
        bloc.clear();
        bloc.extend(trame.data.iter().zip(rampe).map(|(x, g)| g * *x as f32 / 32768.0));
        entree.deposer(&bloc, maintenant());
    }
    personne.niveau.ecrire(0.0);
    entree
}
