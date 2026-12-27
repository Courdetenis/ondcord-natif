//! Lecture des sons : fichiers du serveur et fichiers choisis par la personne. Prend du temps et de
//! la mémoire : ni dans le fil audio, ni sur le fil de l'interface.

use crate::chaine::CADENCE;
use media_api::{ErreurMedia, Resultat};
use protocole::limites::SON_DUREE_MAX_MS;
use std::io::Cursor;
use std::ptr::NonNull;
use std::sync::Arc;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::AudioDecoder;
use symphonia::core::codecs::audio::well_known::{CODEC_ID_OPUS, CODEC_ID_VORBIS};
use symphonia::core::formats::TrackType;
use symphonia::core::formats::probe::Hint;
use symphonia::core::io::MediaSourceStream;

/// Un morceau entier, d'où tirer dix secondes : 115 Mo une fois lu.
const FICHIER_MAX_S: usize = 600;

/// Les encodeurs courants restent sous 1 Mo.
const TABLES_MAX: u64 = 64 << 20;

/// Fichier Opus du serveur vers 48 kHz stéréo entrelacée, pour `MoteurAudio::jouer_son_stereo`.
pub fn lire_opus(octets: &[u8]) -> Resultat<Arc<[f32]>> {
    // Une seconde de marge : la conversion arrondit au bloc Opus.
    lire(octets, SON_DUREE_MAX_MS as usize / 1000 + 1, 2)
}

/// Fichier choisi par la personne, pour l'aperçu et la découpe : MP3, WAV, OGG, FLAC.
pub fn lire_fichier(octets: &[u8]) -> Resultat<Arc<[f32]>> {
    lire(octets, FICHIER_MAX_S, 1)
}

fn lire(octets: &[u8], secondes: usize, voies: usize) -> Resultat<Arc<[f32]>> {
    // Un filet : aucune panique connue, mais ces décodeurs lisent des fichiers abîmés.
    let decode = std::panic::catch_unwind(|| decoder(octets, secondes, voies)).ok().flatten();
    let Some((signal, cadence)) = decode else {
        let raison = "Ce fichier n'est pas un son lisible. Formats acceptés : MP3, WAV, OGG et \
                      FLAC.";
        return Err(ErreurMedia::Systeme(raison.into()));
    };
    if signal.len() > secondes * voies * cadence as usize {
        let duree = if secondes < 60 {
            format!("{secondes} secondes")
        } else {
            format!("{} minutes", secondes / 60)
        };
        return Err(ErreurMedia::Systeme(format!("Ce son dure plus de {duree}.")));
    }
    Ok(vers_48k(signal, cadence))
}

enum Decodeur {
    Opus(Opus),
    Autre(Box<dyn AudioDecoder>),
}

/// Le signal entrelacé et sa cadence. S'arrête au paquet qui dépasse `secondes`. Un fichier coupé rend ce
/// qui précède la coupure.
fn decoder(octets: &[u8], secondes: usize, voies: usize) -> Option<(Vec<f32>, u32)> {
    let source = MediaSourceStream::new(Box::new(Cursor::new(octets)), Default::default());
    let mut format = symphonia::default::get_probe()
        .probe(&Hint::new(), source, Default::default(), Default::default())
        .ok()?;
    let piste = format.default_track(TrackType::Audio)?;
    let id = piste.id;
    let Some(CodecParameters::Audio(parametres)) = &piste.codec_params else { return None };
    let (mut decodeur, mut cadence, mut a_sauter) = if parametres.codec == CODEC_ID_OPUS {
        let opus = Opus::new(parametres.extra_data.as_deref()?, voies)?;
        (Decodeur::Opus(opus), Some(CADENCE as u32), piste.delay.unwrap_or(0) as usize)
    } else {
        if voies != 1 {
            return None;
        }
        if parametres.codec == CODEC_ID_VORBIS
            && tables_vorbis(parametres.extra_data.as_deref()?) > TABLES_MAX
        {
            return None;
        }
        let codecs = symphonia::default::get_codecs();
        let decodeur = codecs.make_audio_decoder(parametres, &Default::default()).ok()?;
        (Decodeur::Autre(decodeur), None, 0)
    };
    let (mut signal, mut bloc) = (Vec::new(), Vec::new());
    while let Ok(Some(paquet)) = format.next_packet() {
        if paquet.track_id != id {
            continue;
        }
        match &mut decodeur {
            Decodeur::Opus(opus) => {
                let trames = opus.decoder(&paquet.data);
                let fin = (trames.len() / voies).saturating_sub(paquet.trim_end.get() as usize);
                let debut = a_sauter.min(fin);
                a_sauter -= debut;
                signal.extend(trames[debut * voies..fin * voies].iter().map(|x| borner(*x)));
            }
            Decodeur::Autre(decodeur) => {
                let Ok(tampon) = decodeur.decode(&paquet) else { continue };
                let trouvee = tampon.spec().rate();
                // Un paquet abîmé peut annoncer n'importe quoi.
                if !(8_000..=192_000).contains(&trouvee)
                    || *cadence.get_or_insert(trouvee) != trouvee
                {
                    continue;
                }
                let canaux = tampon.num_planes().max(1);
                tampon.copy_to_vec_interleaved::<f32>(&mut bloc);
                let trames = bloc.chunks_exact(canaux);
                signal.extend(trames.map(|t| borner(t.iter().sum::<f32>() / canaux as f32)));
            }
        }
        if signal.len() > secondes * voies * cadence? as usize {
            break;
        }
    }
    cadence.filter(|_| !signal.is_empty()).map(|cadence| (signal, cadence))
}

/// Mémoire que Symphonia prendrait pour les tables de ce Vorbis, en octets, à la louche. Un fichier
/// de quelques Ko peut en demander 4 Go, réservés avant le premier paquet : l'allocation qui échoue
/// tue l'application, sans panique à rattraper.
fn tables_vorbis(entete: &[u8]) -> u64 {
    // Une table commence, à n'importe quel bit, par 24 bits de signature, 16 de dimensions et 24
    // d'entrées. Une signature tombée là par hasard ne fait que grossir le total.
    let (mut lus, mut total) = (0u64, 0u64);
    for rang in 0..entete.len() * 8 {
        lus = lus >> 1 | u64::from(entete[rang / 8] >> (rang % 8) & 1) << 63;
        if lus & 0xff_ffff == 0x56_4342 {
            let (dimensions, entrees) = (lus >> 24 & 0xffff, lus >> 40);
            total = total.saturating_add(4 * (dimensions + 8) * entrees);
        }
    }
    total
}

/// Un WAV en virgule flottante peut contenir l'infini : il rendrait l'appel muet.
fn borner(x: f32) -> f32 {
    if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 }
}

/// Rééchantillonne avec un sinus cardinal fenêtré, calculé pour chaque phase du rapport exact.
fn vers_48k(signal: Vec<f32>, cadence: u32) -> Arc<[f32]> {
    if cadence as usize == CADENCE {
        return signal.into();
    }
    let (mut pgcd, mut reste) = (CADENCE, cadence as usize);
    while reste != 0 {
        (pgcd, reste) = (reste, pgcd % reste);
    }
    let (phases, pas) = (CADENCE / pgcd, cadence as usize / pgcd);
    // Vers le bas, la coupure descend avec la cadence : rien ne se replie.
    let echelle = (pas as f64 / phases as f64).max(1.0);
    let prises = (4.0 * echelle).ceil() as usize * 8;
    let demi = prises / 2;
    let mut noyaux = vec![0f32; phases * prises];
    for (phase, noyau) in noyaux.chunks_exact_mut(prises).enumerate() {
        for (k, h) in noyau.iter_mut().enumerate() {
            let x = k as f64 - (demi - 1) as f64 - phase as f64 / phases as f64;
            let angle = std::f64::consts::PI * x / echelle;
            let sinc = if angle.abs() < 1e-9 { 1.0 } else { angle.sin() / angle };
            let fenetre = 0.5 + 0.5 * (std::f64::consts::PI * x / demi as f64).cos();
            *h = (sinc * fenetre) as f32;
        }
        let somme: f32 = noyau.iter().sum();
        noyau.iter_mut().for_each(|h| *h /= somme);
    }
    let trames = (signal.len() as u64 * phases as u64 / pas as u64) as usize;
    let mut etendu = vec![0.0; demi - 1];
    etendu.extend(signal);
    etendu.resize(etendu.len() + demi + 1, 0.0);
    (0..trames)
        .map(|n| {
            let place = n as u64 * pas as u64;
            let (base, phase) =
                ((place / phases as u64) as usize, (place % phases as u64) as usize);
            let voisins = etendu[base..][..prises].as_chunks::<8>().0;
            let noyau = noyaux[phase * prises..][..prises].as_chunks::<8>().0;
            // Huit sommes à la fois : le compilateur en fait des calculs vectoriels.
            let mut sommes = [0f32; 8];
            for (x, h) in voisins.iter().zip(noyau) {
                for (somme, (x, h)) in sommes.iter_mut().zip(x.iter().zip(h)) {
                    *somme += x * h;
                }
            }
            sommes.iter().sum()
        })
        .collect()
}

#[repr(C)]
struct Brut {
    _prive: [u8; 0],
}

// libopus, déjà dans libwebrtc.
unsafe extern "C" {
    fn opus_decoder_create(cadence: i32, canaux: i32, erreur: *mut i32) -> *mut Brut;
    fn opus_decoder_destroy(decodeur: *mut Brut);
    fn opus_decode_float(
        decodeur: *mut Brut,
        paquet: *const u8,
        octets: i32,
        sortie: *mut f32,
        trames: i32,
        reparer: i32,
    ) -> i32;
}

/// Décodeur Opus, en 48 kHz, une ou deux voies en sortie.
struct Opus {
    voies: usize,
    brut: NonNull<Brut>,
    gain: f32,
    /// Le plus long paquet permis : 120 ms.
    sortie: Vec<f32>,
}

impl Drop for Opus {
    fn drop(&mut self) {
        // SAFETY: rendu par `opus_decoder_create`, détruit une seule fois ici.
        unsafe { opus_decoder_destroy(self.brut.as_ptr()) }
    }
}

impl Opus {
    /// `entete` : le paquet « OpusHead ». `None` au-delà de deux canaux.
    fn new(entete: &[u8], voies: usize) -> Option<Self> {
        let (canaux, famille) = (*entete.get(9)?, *entete.get(18)?);
        if !(1..=2).contains(&canaux) || famille != 0 || !(1..=2).contains(&voies) {
            return None;
        }
        // Gain voulu par le fichier, en 256e de dB.
        let gain = i16::from_le_bytes([entete[16], entete[17]]) as f32 / 256.0;
        let mut erreur = 0;
        // SAFETY: arguments simples ; rend un objet à nous, ou nul.
        let brut = unsafe { opus_decoder_create(CADENCE as i32, voies as i32, &mut erreur) };
        Some(Self {
            voies,
            brut: NonNull::new(brut)?,
            gain: 10f32.powf(gain / 20.0),
            sortie: vec![0.0; CADENCE / 1000 * 120 * voies],
        })
    }

    /// Rien pour un paquet vide ou abîmé.
    fn decoder(&mut self, paquet: &[u8]) -> &[f32] {
        if paquet.is_empty() {
            return &[];
        }
        // SAFETY: `paquet` est lisible et chaque trame de sortie dispose de `voies` flottants.
        let trames = unsafe {
            opus_decode_float(
                self.brut.as_ptr(),
                paquet.as_ptr(),
                paquet.len() as i32,
                self.sortie.as_mut_ptr(),
                (self.sortie.len() / self.voies) as i32,
                0,
            )
        };
        let trames = &mut self.sortie[..trames.max(0) as usize * self.voies];
        trames.iter_mut().for_each(|x| *x *= self.gain);
        trames
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::essais::{Alea, PLUS_GROS, dbfs};
    use std::f64::consts::TAU;
    use std::time::Instant;

    /// Une demi-seconde de 1 kHz, crête 0,4 à gauche et 0,2 à droite.
    const SONS: [(&str, &[u8]); 4] = [
        ("Opus, 48 kHz", include_bytes!("../essais/opus.ogg")),
        ("MP3, 44,1 kHz", include_bytes!("../essais/son.mp3")),
        ("Vorbis, 44,1 kHz", include_bytes!("../essais/vorbis.ogg")),
        ("FLAC, 96 kHz", include_bytes!("../essais/son.flac")),
    ];

    /// WAV stéréo en virgule flottante.
    fn wav(cadence: u32, trames: impl Iterator<Item = [f32; 2]>) -> Vec<u8> {
        let donnees: Vec<u8> = trames.flatten().flat_map(f32::to_le_bytes).collect();
        let mut octets = Vec::from(*b"RIFF");
        octets.extend((36 + donnees.len() as u32).to_le_bytes());
        octets.extend(b"WAVEfmt \x10\0\0\0\x03\0\x02\0");
        octets.extend(cadence.to_le_bytes());
        octets.extend((8 * cadence).to_le_bytes());
        octets.extend(b"\x08\0\x20\0data");
        octets.extend((donnees.len() as u32).to_le_bytes());
        octets.extend(donnees);
        octets
    }

    fn sinus(cadence: u32, hz: f64) -> impl Iterator<Item = [f32; 2]> {
        (0..cadence / 2).map(move |n| {
            let x = (TAU * hz * n as f64 / cadence as f64).sin() as f32;
            [0.4 * x, 0.2 * x]
        })
    }

    /// Amplitude du sinus dans `son`, et niveau de tout le reste par rapport à lui, en dB.
    fn mesurer(son: &[f32], hz: f64) -> (f64, f32) {
        let onde = |n: usize| (TAU * hz * n as f64 / CADENCE as f64).sin_cos();
        let (mut a, mut b) = (0.0, 0.0);
        for (n, x) in son.iter().enumerate() {
            let (s, c) = onde(n);
            a += 2.0 * s * *x as f64 / son.len() as f64;
            b += 2.0 * c * *x as f64 / son.len() as f64;
        }
        let reste: Vec<f32> = son
            .iter()
            .enumerate()
            .map(|(n, x)| {
                let (s, c) = onde(n);
                (*x as f64 - a * s - b * c) as f32
            })
            .collect();
        (a.hypot(b), dbfs(&reste) - dbfs(son))
    }

    #[test]
    fn chaque_format_donne_du_48_khz_mono() {
        let wavs = [8_000, 22_050, 44_100, 192_000].map(|cadence| {
            (format!("WAV, {cadence} Hz"), wav(cadence, sinus(cadence, 1000.0)), -60.0)
        });
        let fichiers = SONS.map(|(nom, octets)| (nom.to_owned(), octets.to_vec(), -30.0));
        for (nom, octets, reste_max) in fichiers.into_iter().chain(wavs) {
            let depart = Instant::now();
            let son = lire_fichier(&octets).unwrap();
            let duree = depart.elapsed();
            // Sans les bords, où un fichier compressé étale l'attaque.
            let (amplitude, reste) = mesurer(&son[2400..21_600], 1000.0);
            println!(
                "{nom} : {} trames, amplitude {amplitude:.3}, reste {reste:.0} dB, {duree:?}",
                son.len()
            );
            assert!(son.len().abs_diff(24_000) <= 48, "{nom} : {} trames", son.len());
            assert!((amplitude - 0.3).abs() < 0.02 && reste < reste_max, "{nom}");
            // Ni silence d'encodeur au début, ni son coupé à la fin.
            assert!(dbfs(&son[..240]) > -20.0 && dbfs(&son[son.len() - 480..]) > -20.0, "{nom}");
        }
        assert_eq!(lire_opus(SONS[0].1).unwrap().len(), 48_000);
    }

    #[test]
    fn rien_ne_se_replie_en_descendant_a_48_khz() {
        let son = lire_fichier(&wav(96_000, sinus(96_000, 30_000.0))).unwrap();
        let niveau = dbfs(&son[2400..21_600]);
        println!("30 kHz dans un fichier à 96 kHz : {niveau:.0} dBFS");
        assert!(niveau < -70.0);
    }

    #[test]
    fn un_son_trop_long_ou_infini_ne_passe_pas() {
        let long = wav(8_000, (0..8_000 * 601).map(|_| [0.1; 2]));
        let erreur = lire_fichier(&long).unwrap_err().to_string();
        assert_eq!(erreur, "Ce son dure plus de 10 minutes.");
        let erreur = lire(&wav(8_000, (0..8_000 * 12).map(|_| [0.1; 2])), 11, 1).unwrap_err();
        assert_eq!(erreur.to_string(), "Ce son dure plus de 11 secondes.");
        let fou = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e30, -1e30];
        let son = lire_fichier(&wav(48_000, (0..4_800).map(|n| [fou[n % 5]; 2]))).unwrap();
        assert!(son.iter().all(|x| x.abs() <= 1.0));
    }

    /// `bombe.ogg` : `vorbis.ogg` avec plus de deux cents tables de 16 Mo, celle des essais du serveur.
    #[test]
    fn un_petit_fichier_ne_prend_pas_des_gigaoctets() {
        let bombe = include_bytes!("../essais/bombe.ogg");
        PLUS_GROS.set(0);
        assert!(lire_fichier(bombe).is_err() && lire_opus(bombe).is_err());
        println!("{} octets, {} Kio d'un coup", bombe.len(), PLUS_GROS.get() / 1024);
        assert!(PLUS_GROS.get() < 1 << 20);
    }

    /// `decoder` directement : une panique n'est pas rattrapée ici.
    #[test]
    fn un_fichier_abime_ne_panique_pas() {
        let petit_wav = wav(44_100, sinus(44_100, 1000.0));
        let mut alea = Alea::new(77);
        let mut hasard = |max: usize| alea.entre(0.0, max as f32) as usize;
        let (mut lus, mut refuses, mut lent) = (0, 0, std::time::Duration::ZERO);
        PLUS_GROS.set(0);
        for (nom, octets) in SONS.into_iter().chain([("WAV", &petit_wav[..])]) {
            for tour in 0..200 {
                let mut abime = octets.to_vec();
                // Un essai sur deux vise les en-têtes, là où se trouvent les tailles annoncées.
                let zone = if tour % 2 == 0 { 200.min(abime.len()) } else { abime.len() };
                for _ in 0..1 + hasard(12) {
                    abime[hasard(zone)] = hasard(256) as u8;
                }
                if tour % 3 == 0 {
                    abime.truncate(hasard(octets.len()));
                }
                let depart = Instant::now();
                match decoder(&abime, 11, 1) {
                    Some((son, cadence)) => {
                        lus += 1;
                        // Un paquet de plus que la limite au maximum.
                        assert!(son.len() < 12 * cadence as usize, "{nom}, tour {tour}");
                        vers_48k(son, cadence);
                    }
                    None => refuses += 1,
                }
                lent = lent.max(depart.elapsed());
            }
        }
        let plus_gros = PLUS_GROS.get() / 1024 / 1024;
        println!("{lus} lus, {refuses} refusés, {lent:?} au pire, {plus_gros} Mio d'un coup");
        assert!(plus_gros < 64);
        for rien in [&b""[..], b"OggS", b"RIFF\0\0\0\0WAVE", &[0; 5000], &[0xff; 5000]] {
            assert!(lire_fichier(rien).is_err() && lire_opus(rien).is_err());
        }
    }
}
