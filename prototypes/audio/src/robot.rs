//! L'autre personne, sans micro ni enceintes : elle diffuse un fichier et enregistre ce qu'elle
//! reçoit. Aucun son ne touche la machine.

use crate::chaine::{BLOC, CADENCE, vers_i16};
use crate::salon::{Acces, publication};
use crate::{signaux, wav};
use anyhow::{Result, ensure};
use clap::Args;
use futures_util::StreamExt;
use livekit::prelude::*;
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::{AudioSourceOptions, native::NativeAudioSource};
use livekit::webrtc::audio_stream::native::NativeAudioStream;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Args)]
pub struct Options {
    #[command(flatten)]
    acces: Acces,
    /// Voix à diffuser en boucle. Sans fichier : une voix de synthèse.
    #[arg(long)]
    voix: Option<PathBuf>,
    /// Écoute seulement.
    #[arg(long)]
    muet: bool,
    /// N'enregistre que cette personne.
    #[arg(long)]
    ecoute: Option<String>,
    /// Où écrire `recu-<nom>-<prise>.wav`.
    #[arg(long, default_value = ".")]
    dossier: PathBuf,
    /// Durée en secondes.
    #[arg(long, default_value_t = 3600)]
    duree: u64,
}

pub async fn lancer(options: Options) -> Result<()> {
    std::fs::create_dir_all(&options.dossier)?;
    let (salon, mut evenements) = options.acces.entrer().await?;
    let nom = &options.acces.identite;
    println!("{nom} : dans le salon « {} »", options.acces.salon);
    if !options.muet {
        let mut voix = match &options.voix {
            Some(chemin) => wav::lire_mono(chemin)?,
            None => signaux::voix(11, 120.0, 30.0),
        };
        ensure!(voix.len() >= BLOC, "le fichier doit durer au moins 10 ms");
        signaux::niveau(&mut voix, -20.0);
        let source = NativeAudioSource::new(AudioSourceOptions::default(), CADENCE as u32, 1, 100);
        let piste =
            LocalAudioTrack::create_audio_track("voix", RtcAudioSource::Native(source.clone()));
        salon.local_participant().publish_track(LocalTrack::Audio(piste), publication()).await?;
        tokio::spawn(async move {
            let voix: Vec<i16> = voix.into_iter().map(vers_i16).collect();
            loop {
                for bloc in voix.as_chunks::<BLOC>().0 {
                    let trame = AudioFrame {
                        data: bloc.as_slice().into(),
                        sample_rate: CADENCE as u32,
                        num_channels: 1,
                        samples_per_channel: BLOC as u32,
                    };
                    if source.capture_frame(&trame).await.is_err() {
                        return;
                    }
                }
            }
        });
    }
    let fin = tokio::time::sleep(Duration::from_secs(options.duree));
    tokio::pin!(fin);
    let mut enregistrements = std::collections::HashMap::new();
    let mut prises = 0;
    loop {
        tokio::select! {
            () = &mut fin => break,
            _ = tokio::signal::ctrl_c() => break,
            evenement = evenements.recv() => match evenement {
                None | Some(RoomEvent::Disconnected { .. }) => break,
                Some(RoomEvent::TrackSubscribed { track: RemoteTrack::Audio(piste), participant, .. }) => {
                    let autre = participant.identity().to_string();
                    if options.ecoute.as_ref().is_some_and(|e| *e != autre) {
                        continue;
                    }
                    prises += 1;
                    let chemin = options.dossier.join(fichier_recu(&autre, prises));
                    let mut fichier = wav::creer(&chemin, 1)?;
                    let (arret, mut ordre) = tokio::sync::oneshot::channel();
                    let sid = piste.sid();
                    let tache = tokio::spawn(async move {
                        let mut flux =
                            NativeAudioStream::new(piste.rtc_track(), CADENCE as i32, 1);
                        loop {
                            let trame = tokio::select! {
                                _ = &mut ordre => break,
                                Some(trame) = flux.next() => trame,
                            };
                            for x in trame.data.iter() {
                                fichier.write_sample(*x)?;
                            }
                            // En-tête à jour : le fichier reste lisible si le programme est coupé.
                            if trame.data.is_empty() || fichier.duration() % 48_000 == 0 {
                                fichier.flush()?;
                            }
                        }
                        anyhow::Ok(fichier.finalize()?)
                    });
                    enregistrements.insert(sid, (arret, tache));
                    println!("{nom} : enregistre {autre} dans {}", chemin.display());
                }
                Some(RoomEvent::TrackUnsubscribed { track: RemoteTrack::Audio(piste), .. }) => {
                    if let Some((arret, tache)) = enregistrements.remove(&piste.sid()) {
                        let _ = arret.send(());
                        tache.await??;
                    }
                }
                Some(RoomEvent::ParticipantDisconnected(qui))
                    if options.ecoute.as_deref() == Some(qui.identity().as_str()) => break,
                _ => {}
            },
        }
    }
    salon.close().await?;
    for (arret, tache) in enregistrements.into_values() {
        let _ = arret.send(());
        tache.await??;
    }
    ensure!(options.ecoute.is_none() || prises > 0, "aucune piste reçue par le témoin");
    Ok(())
}

// Les identités distantes ne doivent jamais pouvoir désigner un chemin.
fn fichier_recu(identite: &str, prise: usize) -> String {
    let nom: String = identite
        .chars()
        .take(48)
        .map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' })
        .collect();
    format!("recu-{nom}-{prise}.wav")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn un_participant_ne_choisit_pas_le_dossier() {
        let nom = fichier_recu("../a/b:c", 1);
        assert_eq!(nom, "recu-___a_b_c-1.wav");
        assert_ne!(nom, fichier_recu("../a/b:c", 2));
    }
}
