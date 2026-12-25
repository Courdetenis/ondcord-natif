//! Écrit les WAV dans un fil à part : ni le fil audio ni celui du traitement n'attendent le disque.

use crate::chaine::CADENCE;
use crate::wav;
use anyhow::Result;
use rtrb::{Consumer, Producer, RingBuffer};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

pub struct Magnetophone {
    arret: Arc<AtomicBool>,
    fil: Option<JoinHandle<()>>,
}

pub type Piste = Producer<f32>;

/// Une piste par (fichier, nombre de canaux). Les pistes gardent dix secondes d'avance.
pub fn enregistrer(fichiers: Vec<(PathBuf, u16)>) -> Result<(Magnetophone, Vec<Piste>)> {
    let mut pistes = Vec::new();
    let mut ecrivains = Vec::new();
    for (chemin, canaux) in fichiers {
        let (piste, lecture) = RingBuffer::new(10 * CADENCE * canaux as usize);
        pistes.push(piste);
        ecrivains.push((wav::creer(&chemin, canaux)?, lecture));
    }
    let arret = Arc::new(AtomicBool::new(false));
    let fil = std::thread::Builder::new().name("ondcord-wav".into()).spawn({
        let arret = arret.clone();
        move || {
            if let Err(erreur) = ecrire(ecrivains, &arret) {
                eprintln!("enregistrement interrompu : {erreur:#}");
            }
        }
    })?;
    Ok((Magnetophone { arret, fil: Some(fil) }, pistes))
}

fn ecrire(mut ecrivains: Vec<(wav::Ecrivain, Consumer<f32>)>, arret: &AtomicBool) -> Result<()> {
    loop {
        let fini = arret.load(Ordering::Acquire);
        for (fichier, lecture) in &mut ecrivains {
            while let Ok(x) = lecture.pop() {
                fichier.write_sample(crate::chaine::vers_i16(x))?;
            }
        }
        if fini {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    for (fichier, _) in ecrivains {
        fichier.finalize()?;
    }
    Ok(())
}

impl Drop for Magnetophone {
    fn drop(&mut self) {
        self.arret.store(true, Ordering::Release);
        if let Some(fil) = self.fil.take() {
            let _ = fil.join();
        }
    }
}
