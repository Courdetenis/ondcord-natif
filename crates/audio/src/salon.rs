//! Le salon LiveKit : publie le micro, reçoit les voix et le son des partages, suit la connexion.

use crate::chaine::{BLOC, CADENCE, Entree, Sortie, file, maintenant};
use crate::mixage::{Lecture, Mixage, Rampe};
use crate::traitement::{self, Ordres};
use crate::{Commun, Personne, Signal};
use futures_channel::mpsc::UnboundedSender;
use futures_util::{FutureExt, StreamExt};
use livekit::options::AudioEncoding;
use livekit::prelude::*;
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::{AudioSourceOptions, native::NativeAudioSource};
use livekit::webrtc::audio_stream::native::NativeAudioStream;
use protocole::AccesVocal;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

/// Un salon ne dépasse pas dix personnes.
const VOIX_MAX: usize = 10;

/// Ce que l'interface confie au fil de l'appel.
pub struct Depart {
    pub acces: AccesVocal,
    pub ordres: Ordres,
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
    let Depart { acces, ordres, ordres_partages, lecture, commun, signaux, fini } = depart;
    let moteur = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| "Le vocal ne démarre pas.")?;

    let files = |canaux| -> (Vec<Entree>, Vec<Sortie>) {
        (0..VOIX_MAX).map(|_| file(canaux, CADENCE / 2)).unzip()
    };
    let ((places_voix, voix), (places_partages, partages)) = (files(1), files(2));
    let places = [places_voix, places_partages];
    let source = NativeAudioSource::new(AudioSourceOptions::default(), CADENCE as u32, 1, 0);
    let (absence, absences) = mpsc::unbounded_channel();

    let mixage = Mixage::new(voix, partages, lecture, commun.clone());
    let envoyer = {
        let source = source.clone();
        move |bloc: &[i16; BLOC]| {
            let trame = AudioFrame {
                data: bloc.as_slice().into(),
                sample_rate: CADENCE as u32,
                num_channels: 1,
                samples_per_channel: BLOC as u32,
            };
            // File de taille nulle : la trame part tout de suite, il n'y a rien à attendre.
            let _ = source.capture_frame(&trame).now_or_never();
        }
    };
    let fils = traitement::lancer(ordres, mixage, &commun, absence, envoyer)?;

    let suivi = suivre(acces, source, places, &commun, &signaux, absences, ordres_partages, fini);
    let resultat = moteur.block_on(suivi);
    commun.termine.store(true, Relaxed);
    // Les appareils sont rendus avant que l'interface apprenne la coupure.
    for fil in fils {
        let _ = fil.join();
    }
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
    let fait = publication.is_desired() == voulue && (!voulue || publication.is_subscribed());
    if !fait {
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
    type Suivie = (oneshot::Sender<()>, usize, i64, JoinHandle<Entree>);
    let mut receptions = HashMap::<TrackSid, Suivie>::new();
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
                    // Une place par personne, à sa piste la plus récente : plusieurs pistes
                    // prendraient celles des autres.
                    let ancienne = receptions
                        .iter()
                        .find(|(_, (_, r, de, _))| (*r, *de) == (rang, id))
                        .map(|(sid, _)| sid.clone());
                    if let Some((fin, _, _, reception)) =
                        ancienne.and_then(|sid| receptions.remove(&sid))
                    {
                        let _ = fin.send(());
                        places[rang].extend(reception.await);
                    }
                    let Some(entree) = places[rang].pop() else { continue };
                    let (fin, arret) = oneshot::channel();
                    let sid = piste.sid();
                    let personne = commun.personne(id);
                    let reception =
                        tokio::spawn(recevoir(piste, entree, personne, rang == 0, arret));
                    receptions.insert(sid, (fin, rang, id, reception));
                }
                Some(RoomEvent::TrackUnsubscribed { track, .. }) => {
                    // Le flux du SDK ne se ferme pas au simple départ d'un participant.
                    if let Some((fin, rang, _, reception)) = receptions.remove(&track.sid()) {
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

/// Une piste du réseau vers sa file, jusqu'à `arret`. Rend la file. `voix` : sinon,
/// c'est le son de son partage, qui a son volume et pas de niveau à l'écran.
async fn recevoir(
    piste: RemoteAudioTrack,
    mut entree: Entree,
    personne: Arc<Personne>,
    voix: bool,
    mut arret: oneshot::Receiver<()>,
) -> Entree {
    let canaux = entree.canaux;
    let mut flux = NativeAudioStream::new(piste.rtc_track(), CADENCE as i32, canaux as i32);
    let mut bloc = Vec::with_capacity(BLOC * canaux);
    let volume = || if voix { personne.volume.lire() } else { personne.volume_partage.lire() };
    let mut gain = volume();
    loop {
        let trame = tokio::select! {
            _ = &mut arret => break,
            Some(trame) = flux.next() => trame,
        };
        if voix {
            // Avant le volume : une personne baissée à zéro parle quand même à l'écran.
            let crete = trame.data.iter().fold(0, |c, x| x.unsigned_abs().max(c)) as f32 / 32768.0;
            personne.niveau.ecrire(crete.max(0.8 * personne.niveau.lire()));
        }
        let rampe = Rampe::vers(&mut gain, volume(), trame.data.len());
        bloc.clear();
        bloc.extend(trame.data.iter().zip(rampe).map(|(x, g)| g * *x as f32 / 32768.0));
        entree.deposer(&bloc, maintenant());
    }
    if voix {
        personne.niveau.ecrire(0.0);
    }
    entree
}
