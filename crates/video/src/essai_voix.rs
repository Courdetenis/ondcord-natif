//! La voix pendant un partage : ce que l'autre reçoit vraiment, avec et sans le son du système, et
//! sur un débit montant limité. À lancer par `essai-video.sh voix_pendant`.

use crate::essais::{Personne, demande};
use crate::factices::BRUIT;
use crate::*;
use livekit::options::AudioEncoding;
use livekit::webrtc::audio_frame::AudioFrame;
use livekit::webrtc::audio_source::RtcAudioSource;
use livekit::webrtc::audio_source::{AudioSourceOptions, native::NativeAudioSource};
use livekit::webrtc::stats::RtcStats;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::Duration;

/// Un fil montant étroit entre les clients et LiveKit : file d'attente de 100 ms, comme une box, puis
/// perte. Le descendant reste libre.
struct Goulot {
    /// Bits par seconde. Zéro : sans limite.
    debit: AtomicU64,
}

impl Goulot {
    fn ouvrir(ecoute: &str, livekit: &'static str) -> Arc<Self> {
        let goulot = Arc::new(Self { debit: AtomicU64::new(0) });
        let entree = Arc::new(UdpSocket::bind(ecoute).expect("port du goulot"));
        let commun = goulot.clone();
        std::thread::spawn(move || {
            let mut clients: HashMap<SocketAddr, std::sync::mpsc::Sender<(Instant, Vec<u8>)>> =
                HashMap::new();
            let mut tampon = [0; 2048];
            while let Ok((n, client)) = entree.recv_from(&mut tampon) {
                let file = clients.entry(client).or_insert_with(|| {
                    let sortie = Arc::new(UdpSocket::bind("127.0.0.1:0").expect("port"));
                    sortie.connect(livekit).expect("adresse");
                    let (retour, entree) = (sortie.clone(), entree.clone());
                    std::thread::spawn(move || {
                        let mut tampon = [0; 2048];
                        loop {
                            if let Ok(n) = retour.recv(&mut tampon) {
                                let _ = entree.send_to(&tampon[..n], client);
                            }
                        }
                    });
                    let (file, recus) = std::sync::mpsc::channel::<(Instant, Vec<u8>)>();
                    let commun = commun.clone();
                    std::thread::spawn(move || {
                        let mut libre = Instant::now();
                        while let Ok((arrivee, paquet)) = recus.recv() {
                            let debit = commun.debit.load(Relaxed);
                            if debit > 0 {
                                libre = libre.max(arrivee);
                                if libre - arrivee > Duration::from_millis(100) {
                                    continue;
                                }
                                libre += Duration::from_secs_f64(
                                    (paquet.len() + 28) as f64 * 8.0 / debit as f64,
                                );
                                std::thread::sleep(libre.saturating_duration_since(Instant::now()));
                            }
                            let _ = sortie.send(&paquet);
                        }
                    });
                    file
                });
                let _ = file.send((Instant::now(), tampon[..n].to_vec()));
            }
        });
        goulot
    }
}

/// Publie une voix de synthèse comme la crate `audio` : 64 kb/s, DTX et RED.
fn parler(qui: &Personne, fini: &Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    let source = NativeAudioSource::new(AudioSourceOptions::default(), 48_000, 1, 0);
    let piste =
        LocalAudioTrack::create_audio_track("parole", RtcAudioSource::Native(source.clone()));
    let options = TrackPublishOptions {
        source: TrackSource::Microphone,
        audio_encoding: Some(AudioEncoding { max_bitrate: 64_000 }),
        dtx: true,
        red: true,
        ..Default::default()
    };
    let moi = qui.salon.local_participant();
    let publiee = moi.publish_track(LocalTrack::Audio(piste), options);
    qui.moteur.block_on(publiee).expect("voix publiée");
    let fini = fini.clone();
    std::thread::spawn(move || {
        let (mut n, depart) = (0u64, Instant::now());
        while !fini.load(Relaxed) {
            let data: Vec<i16> = (0..480)
                .map(|k| {
                    let t = (n + k) as f32 / 48_000.0;
                    // Trois syllabes par seconde, hauteur mouvante.
                    let syllabe = (TAU * 1.5 * t).sin().abs().sqrt();
                    let phase = TAU * (140.0 * t + 4.0 * (TAU * 0.4 * t).sin());
                    let son: f32 = (1..20).map(|h| (phase * h as f32).sin() / h as f32).sum();
                    (6000.0 * syllabe * son) as i16
                })
                .collect();
            n += 480;
            let trame = AudioFrame {
                data: data.into(),
                sample_rate: 48_000,
                num_channels: 1,
                samples_per_channel: 480,
            };
            let _ = futures_util::FutureExt::now_or_never(source.capture_frame(&trame));
            let prochaine = depart + Duration::from_millis(n / 48);
            std::thread::sleep(prochaine.saturating_duration_since(Instant::now()));
        }
    })
}

/// Cumuls de la voix reçue : échantillons rendus, inventés, ajoutés, retirés, paquets perdus,
/// attente dans le tampon (s), trames sorties, octets.
fn releve(chez: &Personne) -> [f64; 8] {
    let publications =
        chez.salon.remote_participants().into_values().flat_map(|p| p.track_publications());
    let voix = publications.map(|(_, p)| p).find(|p| p.name() == "parole").expect("voix");
    let Some(RemoteTrack::Audio(piste)) = voix.track() else { panic!("pas abonné") };
    let stats = chez.moteur.block_on(crate::salon::stats(piste.get_stats()));
    let recu = stats.into_iter().find_map(|s| match s {
        RtcStats::InboundRtp(s) => Some(s),
        _ => None,
    });
    let s = recu.expect("statistiques");
    [
        s.inbound.total_samples_received as f64,
        s.inbound.concealed_samples as f64 - s.inbound.silent_concealed_samples as f64,
        s.inbound.inserted_samples_for_deceleration as f64,
        s.inbound.removed_samples_for_acceleration as f64,
        s.received.packets_lost as f64,
        s.inbound.jitter_buffer_delay,
        s.inbound.jitter_buffer_emitted_count as f64,
        s.inbound.bytes_received as f64,
    ]
}

fn mesurer(nom: &str, chez: &Personne) -> f64 {
    std::thread::sleep(Duration::from_secs(4));
    let avant = releve(chez);
    std::thread::sleep(Duration::from_secs(20));
    let apres = releve(chez);
    let d: [f64; 8] = std::array::from_fn(|i| apres[i] - avant[i]);
    let part = |x: f64| 100.0 * x / d[0];
    println!(
        "{nom:<38} inventé {:5.2} %, étiré {:5.2} %, comprimé {:5.2} %, {:3} perdus, tampon {:3.0} ms, \
         {:3.0} kb/s",
        part(d[1]),
        part(d[2]),
        part(d[3]),
        d[4],
        1000.0 * d[5] / d[6].max(1.0),
        d[7] * 8.0 / 20_000.0
    );
    part(d[1])
}

#[test]
#[ignore = "demande essai-video.sh"]
fn voix_pendant_un_partage() {
    let goulot = Goulot::ouvrir("127.0.0.1:27882", "127.0.0.1:27892");
    let (mut a, b) = (Personne::entrer(1), Personne::entrer(2));
    let fini = Arc::new(AtomicBool::new(false));
    let parole = parler(&a, &fini);
    // Comme la crate `audio` : la voix toujours, le son du partage quand on regarde.
    let abonner = |b: &Personne| {
        for personne in b.salon.remote_participants().into_values() {
            for (_, p) in personne.track_publications() {
                if p.kind() == TrackKind::Audio && !p.is_desired() {
                    let _contexte = b.moteur.enter();
                    p.set_subscribed(true);
                }
            }
        }
    };
    std::thread::sleep(Duration::from_secs(1));
    abonner(&b);
    BRUIT.store(true, Relaxed);
    for (limite, debit) in
        [("libre", 0), ("10 Mb/s", 10_000_000), ("5 Mb/s", 5_000_000), ("2 Mb/s", 2_000_000)]
    {
        goulot.debit.store(debit, Relaxed);
        mesurer(&format!("{limite}, voix seule"), &b);
        for son in [None, Some(ModeSon::ToutSaufOndCord)] {
            let nom = if son.is_some() { "avec" } else { "sans" };
            a.videos().partager(DemandePartage { son, ..demande(60) });
            a.attendre(|s| matches!(s, SignalVideo::PartageDemarre { .. }));
            b.videos().regarder(1, GenreVideo::Partage, true);
            std::thread::sleep(Duration::from_millis(500));
            abonner(&b);
            mesurer(&format!("{limite}, partage {nom} son"), &b);
            let envoi = a.videos().mesures().partage;
            println!("    vidéo : {:.1} Mb/s", envoi.map_or(0, |e| e.debit_bits_s) as f64 / 1e6);
            a.videos().arreter_partage();
            a.attendre(|s| matches!(s, SignalVideo::PartageArrete(_)));
        }
    }
    fini.store(true, Relaxed);
    let _ = parole.join();
    a.sortir();
    b.sortir();
}
