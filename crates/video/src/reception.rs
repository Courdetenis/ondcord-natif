//! Une vidéo reçue : décodée par le SDK, recopiée pour l'interface.

use crate::images::Cle;
use crate::partage::heure_us;
use crate::salon::{ecarts, stats};
use crate::{Commun, MesuresReception, maintenant_us};
use futures_util::StreamExt;
use livekit::prelude::*;
use livekit::webrtc::{
    native::yuv_helper::i420_to_nv12, prelude::BoxVideoFrame, stats::RtcStats,
    video_stream::native::NativeVideoStream,
};
use media_api::{ContenuImage, ImageVideo, Nv12};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering::Relaxed};
use tokio::task::JoinHandle;

/// La lâcher arrête la lecture.
pub struct Reception {
    pub piste: RemoteVideoTrack,
    compteurs: Arc<Latences>,
    tache: JoinHandle<()>,
    avant: [f64; 6],
}

#[derive(Default)]
struct Latences {
    somme_us: AtomicI64,
    nombre: AtomicU64,
}

/// Côtés d'une image reçue. En dessous, le NV12 serait vide ; au-delà, sa taille déborderait.
const COTES: std::ops::RangeInclusive<u32> = 2..=16_384;

impl Drop for Reception {
    fn drop(&mut self) {
        self.tache.abort();
    }
}

impl Reception {
    pub fn lancer(piste: RemoteVideoTrack, cle: Cle, commun: &Arc<Commun>) -> Self {
        let compteurs = Arc::new(Latences::default());
        let flux = NativeVideoStream::new(piste.rtc_track());
        let tache = tokio::spawn(lire(flux, cle, commun.clone(), compteurs.clone()));
        Self { piste, compteurs, tache, avant: [0.0; 6] }
    }

    pub async fn mesurer(&mut self, cle: Cle, lues: u64, duree: f64) -> MesuresReception {
        let mut mesures = MesuresReception {
            utilisateur: cle.0,
            genre: cle.1,
            decodeur: String::new(),
            largeur: 0,
            hauteur: 0,
            decodees_s: 0.0,
            lues_s: 0.0,
            decodage_ms: 0.0,
            debit_bits_s: 0,
            pertes: 0.0,
            gigue_ms: 0.0,
            latence_ms: None,
        };
        let mut total = self.avant;
        for stat in stats(self.piste.get_stats()).await {
            let RtcStats::InboundRtp(s) = stat else { continue };
            mesures.decodeur = s.inbound.decoder_implementation;
            mesures.largeur = s.inbound.frame_width;
            mesures.hauteur = s.inbound.frame_height;
            mesures.gigue_ms = s.received.jitter as f32 * 1000.0;
            total = [
                s.inbound.frames_decoded.into(),
                s.inbound.total_decode_time,
                s.inbound.bytes_received as f64,
                s.received.packets_received as f64,
                s.received.packets_lost as f64,
                0.0,
            ];
        }
        total[5] = lues as f64;
        let d = ecarts(&mut self.avant, total);
        mesures.decodees_s = (d[0] / duree) as f32;
        mesures.decodage_ms = (d[1] * 1000.0 / d[0].max(1.0)) as f32;
        mesures.debit_bits_s = (d[2] * 8.0 / duree) as u64;
        mesures.pertes = (d[4] / (d[3] + d[4]).max(1.0)) as f32;
        mesures.lues_s = (d[5] / duree) as f32;
        let (somme, nombre) =
            (self.compteurs.somme_us.swap(0, Relaxed), self.compteurs.nombre.swap(0, Relaxed));
        // Une horloge en avance donne une latence négative, une horloge en retard des secondes.
        let latence = somme as f32 / nombre.max(1) as f32 / 1000.0;
        mesures.latence_ms = (nombre > 0 && (0.0..5000.0).contains(&latence)).then_some(latence);
        mesures
    }
}

async fn lire(
    mut flux: NativeVideoStream,
    cle: Cle,
    commun: Arc<Commun>,
    compteurs: Arc<Latences>,
) {
    // Une image en attente, une que l'interface affiche, une qui se remplit.
    let mut tampons: [Arc<Nv12>; 3] = std::array::from_fn(|_| {
        Arc::new(Nv12 { y: Vec::new(), pas_y: 0, uv: Vec::new(), pas_uv: 0 })
    });
    while let Some(image) = flux.next().await {
        // Choisies par l'autre personne.
        if [image.buffer.width(), image.buffer.height()].iter().any(|c| !COTES.contains(c)) {
            continue;
        }
        let Some(tampon) = tampons.iter_mut().find(|t| Arc::strong_count(t) == 1) else {
            continue;
        };
        let Some(nv12) = Arc::get_mut(tampon) else { continue };
        let (largeur, hauteur) = copier(&image, nv12);
        if let Some(depart) = image.frame_metadata.and_then(|m| m.user_timestamp) {
            compteurs.somme_us.fetch_add((heure_us() as i64).wrapping_sub(depart as i64), Relaxed);
            compteurs.nombre.fetch_add(1, Relaxed);
        }
        let image = ImageVideo {
            largeur,
            hauteur,
            horodatage_us: maintenant_us(),
            contenu: ContenuImage::Nv12(tampon.clone()),
            garde: None,
        };
        commun.images.deposer(cle, image);
    }
}

/// Une copie en mémoire centrale par image : le SDK rend ses images décodées là.
fn copier(image: &BoxVideoFrame, nv12: &mut Nv12) -> (u32, u32) {
    // Le format NV12 veut des dimensions paires.
    let (largeur, hauteur) = (image.buffer.width() & !1, image.buffer.height() & !1);
    if let Some(source) = image.buffer.as_nv12() {
        let (y, uv) = source.data();
        (nv12.pas_y, nv12.pas_uv) = source.strides();
        nv12.y.clear();
        nv12.y.extend_from_slice(y);
        nv12.uv.clear();
        nv12.uv.extend_from_slice(uv);
    } else {
        // `to_i420` recopie même une image déjà en I420, ce que rendent les décodeurs.
        let copie;
        let source = if let Some(source) = image.buffer.as_i420() {
            source
        } else {
            copie = image.buffer.to_i420();
            &copie
        };
        let (y, u, v) = source.data();
        let (pas_y, pas_u, pas_v) = source.strides();
        (nv12.pas_y, nv12.pas_uv) = (largeur, largeur);
        nv12.y.resize((largeur * hauteur) as usize, 0);
        nv12.uv.resize((largeur * hauteur / 2) as usize, 0);
        i420_to_nv12(
            y,
            pas_y,
            u,
            pas_u,
            v,
            pas_v,
            &mut nv12.y,
            largeur,
            &mut nv12.uv,
            largeur,
            largeur as i32,
            hauteur as i32,
        );
    }
    (largeur, hauteur)
}

#[cfg(test)]
mod tests {
    use super::*;
    use livekit::webrtc::video_frame::{I420Buffer, VideoFrame, VideoRotation};

    fn image(largeur: u32, hauteur: u32) -> BoxVideoFrame {
        let mut buffer = I420Buffer::new(largeur, hauteur);
        let (y, u, v) = buffer.data_mut();
        for (i, octet) in y.iter_mut().enumerate() {
            *octet = i as u8;
        }
        u.fill(90);
        v.fill(160);
        VideoFrame {
            rotation: VideoRotation::VideoRotation0,
            timestamp_us: 0,
            frame_metadata: None,
            buffer: Box::new(buffer),
        }
    }

    fn vide() -> Nv12 {
        Nv12 { y: Vec::new(), pas_y: 0, uv: Vec::new(), pas_uv: 0 }
    }

    #[test]
    fn copie_i420_en_nv12_dans_le_meme_tampon() {
        let (mut nv12, mut place) = (vide(), None);
        for _ in 0..2 {
            // Largeur impaire : la dernière colonne et la dernière ligne sont coupées.
            assert_eq!(copier(&image(5, 5), &mut nv12), (4, 4));
            assert_eq!((nv12.pas_y, nv12.pas_uv), (4, 4));
            assert_eq!(nv12.y, [0, 1, 2, 3, 5, 6, 7, 8, 10, 11, 12, 13, 15, 16, 17, 18]);
            assert_eq!(nv12.uv, [90, 160].repeat(4));
            let ici = (nv12.y.as_ptr(), nv12.uv.as_ptr());
            assert_eq!(*place.get_or_insert(ici), ici);
        }
    }

    /// À lancer seul : le pic de mémoire du processus compte aussi.
    #[test]
    #[ignore = "mesure"]
    fn duree_copie() {
        let (image, mut nv12) = (image(1920, 1080), vide());
        let depart = std::time::Instant::now();
        for _ in 0..600 {
            copier(&image, &mut nv12);
        }
        println!("{:.2} ms par image 1080p", depart.elapsed().as_secs_f32() / 0.6);
    }
}
