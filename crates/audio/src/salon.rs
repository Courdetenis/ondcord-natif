//! Le salon LiveKit : publie le micro, reçoit les voix et le son des partages, suit la connexion.

use crate::apm::{Apm, ReglagesApm};
use crate::appareils::{self, Cibles};
use crate::chaine::{BLOC, CADENCE, Chaine, Entree, Sortie, file, maintenant};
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
use std::collections::{HashMap, HashSet};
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
    /// Personne, et si on écoute le son de son partage.
    pub ordres_partages: mpsc::UnboundedReceiver<(i64, bool)>,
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
    let Depart {
        acces,
        apm,
        cibles,
        ordres_apm,
        ordres_cibles,
        ordres_partages,
        lecture,
        commun,
        signaux,
        fini,
    } = depart;
    let panne = |_: std::io::Error| "Le vocal ne démarre pas.".to_owned();
    let moteur =
        tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(panne)?;

    let files = |canaux| -> (Vec<Entree>, Vec<Sortie>) {
        (0..VOIX_MAX).map(|_| file(canaux, CADENCE / 2)).unzip()
    };
    let ((places_voix, voix), (places_partages, partages)) = (files(1), files(2));
    let places = [places_voix, places_partages];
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
        let mixage = Mixage::new(voix, partages, lecture, commun.clone());
        let (commun, reveil) = (commun.clone(), traitement.thread().clone());
        let entrees = [entree_micro, entree_reference];
        move || {
            appareils::tourner(cibles, &ordres_cibles, mixage, entrees, reveil, &commun, &absence)
        }
    });

    let suivi = suivre(acces, source, places, &commun, &signaux, absences, ordres_partages, fini);
    let resultat = moteur.block_on(suivi);
    commun.termine.store(true, Relaxed);
    // Les appareils sont rendus avant que l'interface apprenne la coupure.
    if let Ok(appareils) = appareils {
        let _ = appareils.join();
    }
    let _ = traitement.join();
    resultat
}

/// Rang de la réserve de files qui reçoit cette piste. `None` : la vidéo, affaire de `video`.
fn reserve(source: TrackSource) -> Option<usize> {
    match source {
        TrackSource::Microphone => Some(0),
        TrackSource::ScreenshareAudio => Some(1),
        _ => None,
    }
}

fn identifiant(participant: &RemoteParticipant) -> Option<i64> {
    participant.identity().as_str().parse().ok()
}

/// Toutes les voix, et le son des partages qu'on regarde. Redemande ce qui n'est pas encore là.
fn abonner(
    participant: &RemoteParticipant,
    publication: &RemoteTrackPublication,
    ecoutes: &HashSet<i64>,
) {
    let Some(id) = identifiant(participant) else { return };
    let voulue = match publication.source() {
        TrackSource::Microphone => true,
        TrackSource::ScreenshareAudio => ecoutes.contains(&id),
        _ => return,
    };
    if voulue != (publication.is_desired() && publication.is_subscribed()) {
        publication.set_subscribed(voulue);
    }
}

fn abonner_tous(salon: &Room, ecoutes: &HashSet<i64>) {
    for participant in salon.remote_participants().values() {
        for publication in participant.track_publications().values() {
            abonner(participant, publication, ecoutes);
        }
    }
}

/// Rend la raison si ce n'est pas l'interface qui raccroche.
#[allow(clippy::too_many_arguments, reason = "un seul appelant, juste au-dessus")]
async fn suivre(
    acces: AccesVocal,
    source: NativeAudioSource,
    mut places: [Vec<Entree>; 2],
    commun: &Commun,
    signaux: &UnboundedSender<Signal>,
    mut absences: mpsc::UnboundedReceiver<Option<String>>,
    mut ordres_partages: mpsc::UnboundedReceiver<(i64, bool)>,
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
    // Sinon toutes les vidéos et tous les partages arrivent, même sans personne pour les regarder.
    options.auto_subscribe = false;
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

    let salon = Arc::new(salon);
    *commun.salon() = Some(salon.clone());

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
    let mut ecoutes = HashSet::new();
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
            Some((id, actif)) = ordres_partages.recv() => {
                if actif { ecoutes.insert(id) } else { ecoutes.remove(&id) };
                abonner_tous(&salon, &ecoutes);
            }
            evenement = evenements.recv() => match evenement {
                None => break Some(DisconnectReason::UnknownReason),
                Some(RoomEvent::Disconnected { reason }) => break Some(reason.into()),
                Some(RoomEvent::Reconnecting) => signaler(Signal::Reconnexion),
                Some(RoomEvent::Reconnected) => {
                    // Après une reconnexion complète, le SDK annonce les pistes avant de pouvoir
                    // s'y abonner : ces demandes-là sont perdues.
                    abonner_tous(&salon, &ecoutes);
                    en_ligne(&sans_micro);
                }
                // Les pistes déjà là à l'arrivée.
                Some(RoomEvent::Connected { participants_with_tracks }) => {
                    for (participant, publications) in &participants_with_tracks {
                        publications.iter().for_each(|p| abonner(participant, p, &ecoutes));
                    }
                }
                Some(RoomEvent::TrackPublished { publication, participant }) => {
                    abonner(&participant, &publication, &ecoutes);
                }
                Some(RoomEvent::TrackSubscribed { track, publication, participant }) => {
                    let (RemoteTrack::Audio(piste), Some(rang), Some(id)) =
                        (track, reserve(publication.source()), identifiant(&participant))
                    else {
                        continue;
                    };
                    // La piste peut arriver après qu'on a cessé d'écouter.
                    if rang == 1 && !ecoutes.contains(&id) {
                        publication.set_subscribed(false);
                        continue;
                    }
                    let Some(entree) = places[rang].pop() else { continue };
                    let (fin, arret) = oneshot::channel();
                    let sid = piste.sid();
                    let personne = (rang == 0).then(|| commun.personne(id));
                    let reception = tokio::spawn(recevoir(piste, entree, personne, arret));
                    receptions.insert(sid, (fin, rang, reception));
                }
                Some(RoomEvent::TrackUnsubscribed { track, .. }) => {
                    // Le flux du SDK ne se ferme pas au simple départ d'un participant.
                    if let Some((fin, rang, reception)) = receptions.remove(&track.sid()) {
                        let _ = fin.send(());
                        places[rang].extend(reception.await);
                    }
                }
                _ => {}
            },
        }
    };
    // Rendu ici et non sur le fil de l'interface.
    commun.salon().take();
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

/// Une piste du réseau vers sa file, jusqu'à `arret`. Rend la file. `personne` : pour une voix, son
/// volume et son niveau ; celui des partages se règle au mixage.
async fn recevoir(
    piste: RemoteAudioTrack,
    mut entree: Entree,
    personne: Option<Arc<Personne>>,
    mut arret: oneshot::Receiver<()>,
) -> Entree {
    let canaux = entree.canaux;
    let mut flux = NativeAudioStream::new(piste.rtc_track(), CADENCE as i32, canaux as i32);
    let mut bloc = Vec::with_capacity(BLOC * canaux);
    let volume = || personne.as_ref().map_or(1.0, |p| p.volume.lire());
    let mut gain = volume();
    loop {
        let trame = tokio::select! {
            _ = &mut arret => break,
            Some(trame) = flux.next() => trame,
        };
        if let Some(personne) = &personne {
            // Avant le volume : une personne baissée à zéro parle quand même à l'écran.
            let crete = trame.data.iter().fold(0, |c, x| x.unsigned_abs().max(c)) as f32 / 32768.0;
            personne.niveau.ecrire(crete.max(0.8 * personne.niveau.lire()));
        }
        let rampe = Rampe::vers(&mut gain, volume(), trame.data.len());
        bloc.clear();
        bloc.extend(trame.data.iter().zip(rampe).map(|(x, g)| g * *x as f32 / 32768.0));
        entree.deposer(&bloc, maintenant());
    }
    if let Some(personne) = &personne {
        personne.niveau.ecrire(0.0);
    }
    entree
}
