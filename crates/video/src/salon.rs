//! Sur le fil `ondcord-video` : suit le salon, s'abonne à ce qui est regardé, mesure.

use crate::boite::{Boite, Fin};
use crate::images::Cle;
use crate::partage::{self, Compteurs};
use crate::reception::Reception;
use crate::{Commun, DemandePartage, GenreVideo, MesuresEnvoi, MesuresVideo, SignalVideo};
use crate::{verrou, webcam};
use livekit::prelude::*;
use livekit::webrtc::stats::RtcStats;
use media_api::InfosEncodeur;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::thread::JoinHandle;
use std::time::Duration;
use tokio::runtime::Handle;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::{Instant, MissedTickBehavior, interval, timeout};

pub enum Ordre {
    Partager(DemandePartage),
    ArreterPartage,
    Webcam(Option<Option<String>>),
    /// Ce que l'interface regarde a changé.
    Regarder,
}

const PERDU: &str = "La connexion au vocal est perdue.";

/// Tourne jusqu'à la fermeture des ordres ou la fin du salon.
pub async fn tenir(
    commun: Arc<Commun>,
    mut ordres: UnboundedReceiver<Ordre>,
    mut evenements: UnboundedReceiver<RoomEvent>,
) {
    let mut suivi = Suivi {
        commun: commun.clone(),
        publiees: HashSet::new(),
        receptions: HashMap::new(),
        partage: None,
        webcam: None,
        fils: Vec::new(),
        dernieres: Instant::now(),
    };
    let mut seconde = interval(Duration::from_secs(1));
    seconde.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut revenu = false;
    let fin: Fin = loop {
        suivi.accorder(std::mem::take(&mut revenu));
        if commun.salon.connection_state() == ConnectionState::Disconnected {
            break Some(PERDU.into());
        }
        tokio::select! {
            ordre = ordres.recv() => match ordre {
                None => break None,
                Some(ordre) => suivi.obeir(ordre),
            },
            evenement = evenements.recv() => match evenement {
                None | Some(RoomEvent::Disconnected { .. }) => break Some(PERDU.into()),
                Some(RoomEvent::Reconnected) => revenu = true,
                // Tout le reste se lit dans l'état du salon, au tour suivant.
                Some(_) => {}
            },
            _ = seconde.tick(), if suivi.actif() => suivi.mesurer().await,
        }
    };
    suivi.fermer(fin).await;
}

/// Un partage ou une webcam en cours d'envoi.
struct EnCours {
    boite: Arc<Boite>,
    compteurs: Arc<Compteurs>,
    avant: [f64; 6],
}

struct Suivi {
    commun: Arc<Commun>,
    /// Ce que l'interface croit publié par les autres.
    publiees: HashSet<Cle>,
    receptions: HashMap<Cle, Reception>,
    partage: Option<EnCours>,
    webcam: Option<EnCours>,
    fils: Vec<JoinHandle<()>>,
    dernieres: Instant,
}

impl Suivi {
    /// Compare l'état du salon à ce que l'interface regarde. Survit ainsi aux reconnexions, où les
    /// publications et les abonnements sont tous à refaire. `revenu` : le SDK perd les abonnements
    /// demandés avant la fin de la reconnexion, il faut les redemander.
    fn accorder(&mut self, revenu: bool) {
        let mut presentes = HashSet::new();
        for participant in self.commun.salon.remote_participants().values() {
            let Ok(utilisateur) = participant.identity().as_str().parse::<i64>() else { continue };
            for publication in participant.track_publications().values() {
                let genre = match (publication.kind(), publication.source()) {
                    (TrackKind::Video, TrackSource::Screenshare) => GenreVideo::Partage,
                    (TrackKind::Video, TrackSource::Camera) => GenreVideo::Webcam,
                    _ => continue,
                };
                let cle = (utilisateur, genre);
                presentes.insert(cle);
                let regardee = self.commun.images.regardee(cle);
                let perdue = revenu && regardee && !publication.is_subscribed();
                if perdue || publication.is_desired() != regardee {
                    publication.set_subscribed(regardee);
                }
                match publication.track() {
                    Some(RemoteTrack::Video(piste)) if regardee => {
                        if self.receptions.get(&cle).is_none_or(|r| r.piste.sid() != piste.sid()) {
                            let reception = Reception::lancer(piste, cle, &self.commun);
                            self.receptions.insert(cle, reception);
                        }
                    }
                    _ => drop(self.receptions.remove(&cle)),
                }
            }
        }
        self.receptions.retain(|cle, _| presentes.contains(cle));
        for &(utilisateur, genre) in self.publiees.difference(&presentes) {
            self.commun.images.vider((utilisateur, genre));
            self.commun.signaler(SignalVideo::Retiree { utilisateur, genre });
        }
        for &(utilisateur, genre) in presentes.difference(&self.publiees) {
            self.commun.signaler(SignalVideo::Publiee { utilisateur, genre });
        }
        self.publiees = presentes;
        if !self.actif() {
            *verrou(&self.commun.mesures) = MesuresVideo::default();
        }
    }

    fn obeir(&mut self, ordre: Ordre) {
        self.fils.retain(|fil| !fil.is_finished());
        match ordre {
            Ordre::Regarder => {}
            Ordre::ArreterPartage => arreter(&mut self.partage, None),
            Ordre::Partager(demande) => {
                arreter(&mut self.partage, None);
                let echec = SignalVideo::PartageArrete(Some("Le partage ne démarre pas.".into()));
                self.partage =
                    self.lancer("ondcord-partage", echec, move |commun, runtime, en_cours| {
                        let EnCours { boite, compteurs, .. } = en_cours;
                        partage::tourner(&commun, &runtime, demande, boite, compteurs);
                    });
            }
            Ordre::Webcam(camera) => {
                arreter(&mut self.webcam, None);
                let Some(camera) = camera else { return };
                let echec = SignalVideo::WebcamArretee(Some("La caméra ne démarre pas.".into()));
                self.webcam =
                    self.lancer("ondcord-webcam", echec, move |commun, runtime, en_cours| {
                        webcam::publier(&commun, &runtime, camera, &en_cours.boite);
                    });
            }
        }
    }

    fn lancer(
        &mut self,
        nom: &str,
        echec: SignalVideo,
        travail: impl FnOnce(Arc<Commun>, Handle, &EnCours) + Send + 'static,
    ) -> Option<EnCours> {
        let nouveau =
            || EnCours { boite: Arc::default(), compteurs: Arc::default(), avant: [0.0; 6] };
        let ici = nouveau();
        let la_bas = EnCours {
            boite: ici.boite.clone(),
            compteurs: ici.compteurs.clone(),
            avant: ici.avant,
        };
        let (commun, runtime) = (self.commun.clone(), Handle::current());
        let fil = std::thread::Builder::new()
            .name(nom.into())
            .spawn(move || travail(commun, runtime, &la_bas));
        match fil {
            Ok(fil) => {
                self.fils.push(fil);
                Some(ici)
            }
            Err(_) => {
                self.commun.signaler(echec);
                None
            }
        }
    }

    fn actif(&self) -> bool {
        self.partage.is_some() || self.webcam.is_some() || !self.receptions.is_empty()
    }

    async fn mesurer(&mut self) {
        let duree = self.dernieres.elapsed().as_secs_f64().max(0.1);
        self.dernieres = Instant::now();
        let mut mesures = MesuresVideo::default();
        let pistes = self.commun.salon.local_participant().track_publications();
        for (en_cours, source, sortie) in [
            (&mut self.partage, TrackSource::Screenshare, &mut mesures.partage),
            (&mut self.webcam, TrackSource::Camera, &mut mesures.webcam),
        ] {
            // La capture s'est arrêtée d'elle-même.
            if en_cours.as_ref().is_some_and(|e| e.boite.fin().is_some()) {
                *en_cours = None;
            }
            let publication = pistes.values().find(|p| p.source() == source);
            if let (Some(en_cours), Some(LocalTrack::Video(piste))) =
                (en_cours, publication.and_then(LocalTrackPublication::track))
            {
                *sortie = Some(en_cours.mesurer(&piste, duree).await);
            }
        }
        for (cle, reception) in &mut self.receptions {
            let lues = self.commun.images.lues(*cle);
            mesures.receptions.push(reception.mesurer(*cle, lues, duree).await);
        }
        mesures.receptions.sort_by_key(|r| (r.utilisateur, r.genre == GenreVideo::Webcam));
        *verrou(&self.commun.mesures) = mesures;
    }

    /// Rend la capture et la caméra, retire les pistes. Le salon reste ouvert : il est à `audio`.
    async fn fermer(mut self, fin: Fin) {
        self.receptions.clear();
        arreter(&mut self.partage, fin.clone());
        arreter(&mut self.webcam, fin);
        for publication in self
            .commun
            .salon
            .remote_participants()
            .values()
            .flat_map(|p| p.track_publications().into_values())
        {
            if publication.kind() == TrackKind::Video && publication.is_desired() {
                publication.set_subscribed(false);
            }
        }
        // Ces fils publient par cet exécuteur : il tourne jusqu'à leur fin.
        let attente = tokio::task::spawn_blocking(move || {
            for fil in self.fils {
                let _ = fil.join();
            }
        });
        let _ = attente.await;
    }
}

fn arreter(en_cours: &mut Option<EnCours>, fin: Fin) {
    if let Some(en_cours) = en_cours.take() {
        en_cours.boite.finir(fin);
    }
}

impl EnCours {
    async fn mesurer(&mut self, piste: &LocalVideoTrack, duree: f64) -> MesuresEnvoi {
        let c = &self.compteurs;
        let infos = verrou(&c.encodeur).clone();
        let materiel = infos.as_ref().is_some_and(|i| i.materiel);
        let mut mesures = MesuresEnvoi {
            encodeur: infos.unwrap_or(InfosEncodeur { nom: "Logiciel".into(), materiel: false }),
            largeur: c.largeur.load(Relaxed),
            hauteur: c.hauteur.load(Relaxed),
            capturees_s: 0.0,
            envoyees_s: 0.0,
            perdues_s: 0.0,
            encodage_ms: 0.0,
            debit_bits_s: 0,
            debit_vise_bits_s: 0,
            pertes: 0.0,
            aller_retour_ms: 0.0,
        };
        let mut total = [0.0; 6];
        total[0] = self.boite.capturees.load(Relaxed) as f64;
        total[1] = self.boite.perdues.load(Relaxed) as f64;
        total[4] = c.encodees.load(Relaxed) as f64;
        total[5] = c.encodage_us.load(Relaxed) as f64 / 1e6;
        for stat in stats(piste.get_stats()).await {
            match stat {
                RtcStats::OutboundRtp(s) => {
                    total[2] = s.outbound.frames_sent.into();
                    total[3] = s.sent.bytes_sent as f64;
                    if !materiel {
                        total[4] = s.outbound.frames_encoded.into();
                        total[5] = s.outbound.total_encode_time;
                        mesures.largeur = s.outbound.frame_width;
                        mesures.hauteur = s.outbound.frame_height;
                    }
                    mesures.debit_vise_bits_s = s.outbound.target_bitrate as u64;
                }
                RtcStats::RemoteInboundRtp(s) => {
                    mesures.pertes = s.remote_inbound.fraction_lost as f32;
                    mesures.aller_retour_ms = s.remote_inbound.round_trip_time as f32 * 1000.0;
                }
                _ => {}
            }
        }
        let d = ecarts(&mut self.avant, total);
        mesures.capturees_s = (d[0] / duree) as f32;
        mesures.perdues_s = (d[1] / duree) as f32;
        mesures.envoyees_s = (d[2] / duree) as f32;
        mesures.debit_bits_s = (d[3] * 8.0 / duree) as u64;
        mesures.encodage_ms = (d[5] * 1000.0 / d[4].max(1.0)) as f32;
        mesures
    }
}

/// Ce qui s'est ajouté depuis la dernière mesure. Les compteurs de WebRTC repartent de zéro quand la
/// connexion est refaite.
pub fn ecarts<const N: usize>(avant: &mut [f64; N], total: [f64; N]) -> [f64; N] {
    let avant = std::mem::replace(avant, total);
    std::array::from_fn(|i| (total[i] - avant[i]).max(0.0))
}

/// Les statistiques d'une piste, vides si le SDK ne répond pas.
pub async fn stats(demande: impl Future<Output = RoomResult<Vec<RtcStats>>>) -> Vec<RtcStats> {
    match timeout(Duration::from_millis(500), demande).await {
        Ok(Ok(stats)) => stats,
        _ => Vec::new(),
    }
}
