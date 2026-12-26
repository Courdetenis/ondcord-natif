//! De l'image de la source au flux H.264 : conversion, encodage, envoi. Un seul fil.

use std::{
    fs::File,
    io::Write,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread::sleep,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result};
use livekit::webrtc::{
    video_frame::{EncodedFrameType, EncodedVideoCodec, EncodedVideoFrame, FrameMetadata},
    video_source::{VideoResolution, native::NativeVideoSource},
};

use crate::{
    gpu::{Gpu, Import, Tampon, Toile},
    mesures::{Mesures, ajouter},
    nvenc::{Encodeur, Reglages},
};

/// Écran immobile : la dernière image repart à cette cadence. WebRTC ne transmet une demande
/// d'image clé que quand une image lui arrive ; sans cela, un nouveau spectateur ne verrait rien.
const REPETITION: Duration = Duration::from_millis(200);

/// Deux délimiteurs H.264, ajoutés à la fin de chaque image envoyée. Le décodeur NVIDIA du SDK
/// n'indique pas à NVDEC où finit une image : sans eux, il attend la suivante, soit une image de
/// retard, et 200 ms quand l'écran est immobile. Un seul ne suffit pas : NVDEC ne lit une unité que
/// quand la suivante commence. Les autres décodeurs les ignorent.
const FIN_IMAGE: [u8; 12] = [0, 0, 0, 1, 0x09, 0xF0, 0, 0, 0, 1, 0x09, 0xF0];

pub struct Chaine {
    // L'encodeur est détruit avant le contexte OpenGL qu'il utilise.
    encodeur: Encodeur,
    nv12: Toile,
    pub gpu: Gpu,
    reglages: Reglages,
    fichier: Option<File>,
    source: Option<NativeVideoSource>,
    pub mesures: Arc<Mesures>,
    paquet: Vec<u8>,
    cle: bool,
    debit: u32,
    derniere: Instant,
    commencee: bool,
}

impl Chaine {
    pub fn nouvelle(
        reglages: Reglages,
        fichier: Option<File>,
        source: Option<NativeVideoSource>,
        mesures: Arc<Mesures>,
    ) -> Result<Self> {
        let gpu = Gpu::nouveau()?;
        let nv12 = Toile::nouvelle(&gpu.gl, glow::R8, reglages.largeur, reglages.hauteur * 3 / 2)?;
        let encodeur = Encodeur::nouveau(nv12.texture.0.get(), glow::TEXTURE_2D, &reglages)?;
        eprintln!(
            "encodeur : NVENC, {} {}x{} {} i/s {} Mb/s, priorité haute : {}",
            gpu.nom,
            reglages.largeur,
            reglages.hauteur,
            reglages.ips,
            f64::from(reglages.debit) / 1e6,
            gpu.priorite_haute
        );
        mesures.debit_demande.store(reglages.debit.into(), Relaxed);
        Ok(Self {
            encodeur,
            nv12,
            gpu,
            debit: reglages.debit,
            reglages,
            fichier,
            source,
            mesures,
            paquet: Vec::new(),
            cle: true,
            derniere: Instant::now(),
            commencee: false,
        })
    }

    pub fn image(&mut self, source: &Import) -> Result<()> {
        let debut = Instant::now();
        self.gpu.convertir(source, &self.nv12);
        self.commencee = true;
        self.encoder(debut)
    }

    /// À appeler souvent quand la source ne donne rien.
    pub fn repos(&mut self) -> Result<()> {
        self.cle |= self.source.as_ref().is_some_and(NativeVideoSource::take_keyframe_request);
        if self.commencee && (self.cle || self.derniere.elapsed() >= REPETITION) {
            ajouter(&self.mesures.repetees, 1);
            self.encoder(Instant::now())?;
        }
        Ok(())
    }

    fn encoder(&mut self, debut: Instant) -> Result<()> {
        if let Some(source) = &self.source {
            self.cle |= source.take_keyframe_request();
            if let Some(demande) = source.take_rate_control_request() {
                let debit = (demande.target_bitrate_bps.min(self.reglages.debit.into()) as u32)
                    .max(200_000);
                if debit.abs_diff(self.debit) > self.debit / 50 {
                    self.encodeur.changer_debit(debit)?;
                    self.debit = debit;
                    self.mesures.debit_demande.store(debit.into(), Relaxed);
                }
            }
        }
        let horodatage = SystemTime::now().duration_since(UNIX_EPOCH)?.as_micros() as u64
            - debut.elapsed().as_micros() as u64;
        let (fichier, source, m) = (&mut self.fichier, &self.source, &self.mesures);
        let paquet = &mut self.paquet;
        let (largeur, hauteur) = (self.reglages.largeur, self.reglages.hauteur);
        let accepte = self.encodeur.encoder(self.cle, |octets, cle| -> Result<bool> {
            let duree = debut.elapsed().as_micros() as u64;
            ajouter(&m.encodees, 1);
            ajouter(&m.octets, octets.len() as u64);
            ajouter(&m.encodage_us, duree);
            m.encodage_max_us.fetch_max(duree, Relaxed);
            if cle {
                ajouter(&m.cles, 1);
            }
            if let Some(f) = fichier {
                f.write_all(octets).context("écriture du fichier H.264")?;
            }
            paquet.clear();
            paquet.extend_from_slice(octets);
            paquet.extend(FIN_IMAGE);
            Ok(source.as_ref().is_none_or(|s| {
                s.capture_encoded_frame(&EncodedVideoFrame {
                    codec: EncodedVideoCodec::H264,
                    payload: paquet,
                    timestamp_us: horodatage as i64,
                    frame_type: if cle { EncodedFrameType::Key } else { EncodedFrameType::Delta },
                    resolution: VideoResolution { width: largeur, height: hauteur },
                    frame_metadata: Some(FrameMetadata {
                        user_timestamp: Some(horodatage),
                        frame_id: None,
                        user_data: None,
                    }),
                })
            }))
        })??;
        // Une image refusée casse la suite : la prochaine doit être une image clé.
        self.cle = !accepte;
        if !accepte {
            ajouter(&self.mesures.perdues, 1);
        }
        self.derniere = debut;
        Ok(())
    }
}

/// Mire dessinée par la carte dans des DMA-BUF, relus comme ceux du portail.
pub fn synthetique(
    mut chaine: Chaine,
    (largeur, hauteur): (u32, u32),
    immobile_apres: Option<u32>,
    arret: &AtomicBool,
) -> Result<()> {
    let tampons = (0..3)
        .map(|_| {
            let (toile, fd, tampon): (_, _, Tampon) = chaine.gpu.exporter(largeur, hauteur)?;
            Ok((toile, chaine.gpu.importer(&tampon)?, fd))
        })
        .collect::<Result<Vec<_>>>()?;
    let periode = Duration::from_secs(1) / chaine.reglages.ips;
    let mut prochaine = Instant::now();
    let mut numero = 0u32;
    while !arret.load(Relaxed) {
        if immobile_apres.is_some_and(|n| numero >= n) {
            chaine.repos()?;
            sleep(Duration::from_millis(20));
            continue;
        }
        let (toile, import, _) = &tampons[numero as usize % tampons.len()];
        chaine.gpu.dessiner_mire(toile, numero);
        ajouter(&chaine.mesures.capturees, 1);
        chaine.image(import)?;
        numero += 1;
        prochaine += periode;
        let maintenant = Instant::now();
        if prochaine > maintenant {
            sleep(prochaine - maintenant);
        } else {
            // Trop tard pour les échéances passées : elles sont perdues.
            let retard = (maintenant - prochaine).as_nanos() / periode.as_nanos();
            ajouter(&chaine.mesures.perdues, retard as u64);
            prochaine += periode * retard as u32;
        }
    }
    Ok(())
}
