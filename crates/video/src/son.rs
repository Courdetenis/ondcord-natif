//! Le son du partage, du fil audio de la capture jusqu'à LiveKit.

use futures_util::FutureExt;
use livekit::webrtc::{
    audio_frame::AudioFrame,
    audio_source::{AudioSourceOptions, native::NativeAudioSource},
};
use media_api::{CaptureSonSysteme, ModeSon, Resultat};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::thread::{JoinHandle, park_timeout};
use std::time::Duration;

pub const CADENCE: u32 = 48_000;
/// 10 ms en stéréo.
const BLOC: usize = CADENCE as usize / 100 * 2;

/// Le lâcher arrête la capture du son.
pub struct Son {
    capture: Box<dyn CaptureSonSysteme>,
    fini: Arc<AtomicBool>,
    fil: Option<JoinHandle<()>>,
}

/// Tout à faux : aucun traitement de voix. File nulle : la capture donne le rythme.
pub fn source() -> NativeAudioSource {
    NativeAudioSource::new(AudioSourceOptions::default(), CADENCE, 2, 0)
}

impl Son {
    pub fn demarrer(
        capture: Box<dyn CaptureSonSysteme>,
        mode: ModeSon,
        source: NativeAudioSource,
    ) -> Resultat<Self> {
        let (mut entree, mut sortie) = rtrb::RingBuffer::<f32>::new(20 * BLOC);
        let fini = Arc::new(AtomicBool::new(false));
        let fil = std::thread::Builder::new()
            .name("ondcord-son-partage".into())
            .spawn({
                let fini = fini.clone();
                move || {
                    while !fini.load(Relaxed) {
                        while let Ok(lu) = sortie.read_chunk(BLOC) {
                            let entiers = |x: f32| (x * 32767.0) as i16;
                            let trame = AudioFrame {
                                data: lu.into_iter().map(entiers).collect(),
                                sample_rate: CADENCE,
                                num_channels: 2,
                                samples_per_channel: CADENCE / 100,
                            };
                            // Sans file, l'envoi se termine tout de suite.
                            let _ = source.capture_frame(&trame).now_or_never();
                        }
                        // Le rappel de la capture réveille ce fil.
                        park_timeout(Duration::from_millis(100));
                    }
                }
            })
            .map_err(|erreur| media_api::ErreurMedia::Systeme(erreur.to_string()))?;
        let reveil = fil.thread().clone();
        // Fil audio : ni verrou, ni allocation. File pleine : le bloc est perdu.
        let recepteur = move |bloc: &[f32]| {
            if let Ok(place) = entree.write_chunk_uninit(bloc.len()) {
                place.fill_from_iter(bloc.iter().copied());
            }
            reveil.unpark();
        };
        // Construit avant le démarrage : en cas d'échec, le fil s'arrête aussi.
        let mut son = Self { capture, fini, fil: Some(fil) };
        son.capture.demarrer(mode, Box::new(recepteur))?;
        Ok(son)
    }
}

impl Drop for Son {
    fn drop(&mut self) {
        self.capture.arreter();
        self.fini.store(true, Relaxed);
        if let Some(fil) = self.fil.take() {
            fil.thread().unpark();
            let _ = fil.join();
        }
    }
}
