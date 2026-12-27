//! Sons de la soundboard : décodés, découpés, ramenés au volume commun, réécrits en Ogg Opus.
//!
//! Le fichier d'origine peut être long ou piégé : seule la partie demandée est gardée en mémoire,
//! et le calcul s'arrête au bout de [`CALCUL_MAX`].

use anyhow::{Context, bail, ensure};
use ebur128::{EbuR128, Mode};
use ogg::{PacketWriteEndInfo, PacketWriter};
use opus::{Application, Bitrate, Channels};
use protocole::limites::{SON_PLAFOND_DBTP, SON_VOLUME_LUFS};
use std::{
    f64::consts::PI,
    io::Cursor,
    time::{Duration, Instant},
};
use symphonia::core::{
    codecs::audio::{AudioDecoder, well_known::CODEC_ID_OPUS},
    errors::Error,
    formats::{TrackType, probe::Hint},
    io::{MediaSource, MediaSourceStream},
};

const TAUX: u32 = 48_000;
const TAUX_ACCEPTES: std::ops::RangeInclusive<u32> = 8_000..=192_000;
/// Il faut tout décoder jusqu'au début demandé.
pub const FIN_MAX_MS: u32 = 10 * 60 * 1000;
const CALCUL_MAX: Duration = Duration::from_secs(20);
/// 20 ms, la trame habituelle d'Opus.
const TRAME: usize = 960;
/// La plus longue trame permise par Opus : 120 ms.
const TRAME_MAX: usize = 5760;
const DEBIT: i32 = 96_000;
/// Il faut 400 ms pour mesurer un volume : un son plus court est mesuré en boucle.
const MESURE_MIN: usize = 19_200;

/// Le son découpé en Ogg Opus 48 kHz mono, et sa durée.
pub fn convertir(
    source: impl MediaSource + 'static,
    debut_ms: u32,
    fin_ms: u32,
) -> anyhow::Result<(Vec<u8>, u32)> {
    let (mono, taux) = lire(source, debut_ms, fin_ms)?;
    let mono = reechantillonner(&mono, taux);
    let (volume, crete) = mesurer(&mono)?;
    ensure!(volume.is_finite(), "son silencieux");
    let mut gain = (f64::from(SON_VOLUME_LUFS) - volume).min(f64::from(SON_PLAFOND_DBTP) - crete);
    for _ in 0..5 {
        let facteur = 10_f64.powf(gain / 20.0) as f32;
        let son: Vec<f32> = mono.iter().map(|e| e * facteur).collect();
        let sortie = encoder(&son)?;
        // La compression déplace les crêtes : le plafond se juge sur ce qui sera entendu.
        let (relu, _) = lire(Cursor::new(sortie.clone()), 0, FIN_MAX_MS)?;
        ensure!(relu.len() == son.len(), "{} échantillons relus sur {}", relu.len(), son.len());
        let exces = mesurer(&relu)?.1 - f64::from(SON_PLAFOND_DBTP);
        if exces <= 0.0 {
            return Ok((sortie, u32::try_from(son.len() * 1000 / TAUX as usize)?));
        }
        gain -= exces + 0.05;
    }
    bail!("plafond impossible à tenir")
}

enum Decodeur {
    Opus(opus::Decoder),
    Autre(Box<dyn AudioDecoder>),
}

/// La partie demandée, en mono, avec son taux d'origine.
fn lire(
    source: impl MediaSource + 'static,
    debut_ms: u32,
    fin_ms: u32,
) -> anyhow::Result<(Vec<f32>, u32)> {
    let fin_calcul = Instant::now() + CALCUL_MAX;
    let source = MediaSourceStream::new(Box::new(source), Default::default());
    let mut fichier = symphonia::default::get_probe().probe(
        &Hint::new(),
        source,
        Default::default(),
        Default::default(),
    )?;
    let piste = fichier.default_track(TrackType::Audio).context("aucune piste")?;
    let parametres =
        piste.codec_params.as_ref().and_then(|p| p.audio()).context("format inconnu")?;
    let id = piste.id;
    // Symphonia ne retire pas lui-même le silence de démarrage d'Opus.
    let mut a_passer = usize::try_from(piste.delay.unwrap_or(0))?;
    let mut decodeur = if parametres.codec == CODEC_ID_OPUS {
        Decodeur::Opus(opus::Decoder::new(TAUX, Channels::Mono)?)
    } else {
        let decodeurs = symphonia::default::get_codecs();
        Decodeur::Autre(decodeurs.make_audio_decoder(parametres, &Default::default())?)
    };

    let (mut son, mut position, mut taux) = (Vec::new(), 0_u64, None);
    let (mut morceau, mut brut) = (Vec::new(), Vec::new());
    // Un fichier coupé à la fin donne ce qu'il contient.
    while let Ok(Some(paquet)) = fichier.next_packet() {
        ensure!(Instant::now() < fin_calcul, "décodage trop long");
        if paquet.track_id != id {
            continue;
        }
        morceau.clear();
        let taux_ici = match &mut decodeur {
            Decodeur::Opus(decodeur) => {
                brut.resize(TRAME_MAX, 0.0);
                let Ok(lus) = decodeur.decode_float(&paquet.data, &mut brut, false) else {
                    continue;
                };
                let debut = a_passer.min(lus);
                a_passer -= debut;
                let fin = lus.saturating_sub(usize::try_from(paquet.trim_end.get())?).max(debut);
                morceau.extend_from_slice(&brut[debut..fin]);
                TAUX
            }
            Decodeur::Autre(decodeur) => {
                let decode = match decodeur.decode(&paquet) {
                    Ok(decode) => decode,
                    Err(Error::DecodeError(_)) => continue,
                    Err(erreur) => return Err(erreur.into()),
                };
                let canaux = decode.spec().channels().count();
                ensure!(canaux > 0, "aucun canal");
                decode.copy_to_vec_interleaved::<f32>(&mut brut);
                morceau.extend(brut.chunks(canaux).map(|c| c.iter().sum::<f32>() / canaux as f32));
                decode.spec().rate()
            }
        };
        ensure!(*taux.get_or_insert(taux_ici) == taux_ici, "taux changeant");
        ensure!(TAUX_ACCEPTES.contains(&taux_ici), "taux de {taux_ici} Hz");
        let instant = |ms: u32| u64::from(ms) * u64::from(taux_ici) / 1000;
        let fin = instant(fin_ms);
        for echantillon in &morceau {
            if (instant(debut_ms)..fin).contains(&position) {
                son.push(if echantillon.is_finite() { *echantillon } else { 0.0 });
            }
            position += 1;
        }
        if position >= fin {
            break;
        }
    }
    ensure!(!son.is_empty(), "rien à garder");
    Ok((son, taux.context("aucun son")?))
}

/// Interpolation par sinus cardinal fenêtré : sans repli quand le taux baisse.
fn reechantillonner(son: &[f32], taux: u32) -> Vec<f32> {
    const LOBES: f64 = 24.0;
    if taux == TAUX {
        return son.to_vec();
    }
    let pas = f64::from(taux) / f64::from(TAUX);
    let coupure = (1.0 / pas).min(1.0) * 0.97;
    let portee = LOBES / coupure;
    let sortie = (son.len() as f64 / pas).round().max(1.0) as usize;
    (0..sortie)
        .map(|i| {
            let centre = i as f64 * pas;
            let debut = (centre - portee).ceil().max(0.0) as usize;
            let fin = ((centre + portee) as usize + 1).min(son.len());
            let somme: f64 = (debut..fin)
                .map(|k| {
                    let ecart = centre - k as f64;
                    let x = PI * ecart * coupure;
                    let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
                    let fenetre = 0.5 + 0.5 * (PI * ecart / portee).cos();
                    f64::from(son[k]) * coupure * sinc * fenetre
                })
                .sum();
            somme as f32
        })
        .collect()
}

/// Volume intégré en LUFS et crête réelle en dBTP.
fn mesurer(son: &[f32]) -> anyhow::Result<(f64, f64)> {
    let mut crete = EbuR128::new(1, TAUX, Mode::TRUE_PEAK)?;
    crete.add_frames_f32(son)?;
    // Vide le filtre de mesure.
    crete.add_frames_f32(&[0.0; 64])?;
    let boucle: Vec<f32> = son.iter().copied().cycle().take(son.len().max(MESURE_MIN)).collect();
    let mut volume = EbuR128::new(1, TAUX, Mode::I)?;
    volume.add_frames_f32(&boucle)?;
    Ok((volume.loudness_global()?, 20.0 * crete.true_peak(0)?.log10()))
}

fn encoder(son: &[f32]) -> anyhow::Result<Vec<u8>> {
    let mut encodeur = opus::Encoder::new(TAUX, Channels::Mono, Application::Audio)?;
    encodeur.set_bitrate(Bitrate::Bits(DEBIT))?;
    let avance = usize::try_from(encodeur.get_lookahead()?)?;
    let total = avance + son.len();

    let mut entete = b"OpusHead\x01\x01".to_vec();
    entete.extend(u16::try_from(avance)?.to_le_bytes());
    entete.extend(TAUX.to_le_bytes());
    entete.extend([0; 3]);
    let mut etiquettes = b"OpusTags\x07\0\0\0OndCord".to_vec();
    etiquettes.extend([0; 4]);

    let mut sortie = PacketWriter::new(Vec::new());
    sortie.write_packet(entete, 1, PacketWriteEndInfo::EndPage, 0)?;
    sortie.write_packet(etiquettes, 1, PacketWriteEndInfo::EndPage, 0)?;
    let trames = total.div_ceil(TRAME);
    for i in 0..trames {
        let mut trame: Vec<f32> = son.iter().skip(i * TRAME).take(TRAME).copied().collect();
        trame.resize(TRAME, 0.0);
        let paquet = encodeur.encode_vec_float(&trame, 4000)?;
        let suite = if i + 1 == trames {
            PacketWriteEndInfo::EndStream
        } else {
            PacketWriteEndInfo::NormalPacket
        };
        // La position de la dernière page dit où couper le silence ajouté pour finir la trame.
        sortie.write_packet(paquet, 1, suite, ((i + 1) * TRAME).min(total) as u64)?;
    }
    Ok(sortie.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MP3: &[u8] = include_bytes!("../essais/son.mp3");
    const FLAC: &[u8] = include_bytes!("../essais/son.flac");
    const VORBIS: &[u8] = include_bytes!("../essais/son.ogg");
    const OPUS: &[u8] = include_bytes!("../essais/son-opus.ogg");

    fn wav(taux: u32, canaux: u16, son: &[f32]) -> Vec<u8> {
        let octets = son.len() as u32 * 2 * u32::from(canaux);
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + octets).to_le_bytes());
        wav.extend(b"WAVEfmt \x10\0\0\0\x01\0");
        wav.extend(canaux.to_le_bytes());
        wav.extend(taux.to_le_bytes());
        wav.extend((taux * 2 * u32::from(canaux)).to_le_bytes());
        wav.extend((2 * canaux).to_le_bytes());
        wav.extend(b"\x10\0data");
        wav.extend(octets.to_le_bytes());
        for e in son {
            for _ in 0..canaux {
                wav.extend(((e * 32767.0) as i16).to_le_bytes());
            }
        }
        wav
    }

    fn sinus(taux: u32, frequence: f64, niveau: f64, duree_ms: u32) -> Vec<f32> {
        (0..taux * duree_ms / 1000)
            .map(|i| {
                (niveau * (2.0 * PI * frequence * f64::from(i) / f64::from(taux)).sin()) as f32
            })
            .collect()
    }

    fn relire(opus: Vec<u8>) -> (Vec<f32>, f64, f64) {
        let (son, taux) = lire(Cursor::new(opus), 0, FIN_MAX_MS).unwrap();
        assert_eq!(taux, TAUX);
        let (volume, crete) = mesurer(&son).unwrap();
        (son, volume, crete)
    }

    #[test]
    fn chaque_format_au_volume_commun() {
        let wav = wav(44_100, 2, &sinus(44_100, 1000.0, 0.02, 1000));
        for (nom, source) in
            [("wav", &wav[..]), ("mp3", MP3), ("flac", FLAC), ("vorbis", VORBIS), ("opus", OPUS)]
        {
            let (opus, duree) = convertir(Cursor::new(source.to_vec()), 200, 700).unwrap();
            assert_eq!(&opus[..4], b"OggS", "{nom}");
            assert_eq!(duree, 500, "{nom}");
            let (son, volume, crete) = relire(opus);
            assert_eq!(son.len(), 24_000, "{nom}");
            assert!((volume - f64::from(SON_VOLUME_LUFS)).abs() < 0.3, "{nom} : {volume} LUFS");
            assert!(crete <= f64::from(SON_PLAFOND_DBTP), "{nom} : {crete} dBTP");
            // Toujours la même note : ni ralentie, ni accélérée.
            let passages = son.windows(2).filter(|p| (p[0] < 0.0) != (p[1] < 0.0)).count();
            assert!((980..=1020).contains(&passages), "{nom} : {passages}");
        }
    }

    #[test]
    fn plafond_tenu_et_cas_limites() {
        // Des claquements : le volume commun dépasserait le plafond.
        let mut claquements = vec![0.0; 96_000];
        for i in (0..96_000).step_by(12_000) {
            claquements[i..i + 20].fill(0.9);
        }
        let (opus, _) = convertir(Cursor::new(wav(48_000, 1, &claquements)), 0, 2000).unwrap();
        let (_, volume, crete) = relire(opus);
        assert!(crete <= f64::from(SON_PLAFOND_DBTP) && crete > -3.0, "{crete} dBTP");
        assert!(volume < f64::from(SON_VOLUME_LUFS), "{volume} LUFS");
        // Trop court pour une mesure normale.
        let court = wav(8_000, 1, &sinus(8_000, 500.0, 0.5, 60));
        let (opus, duree) = convertir(Cursor::new(court.clone()), 0, 10_000).unwrap();
        assert_eq!(duree, 60);
        assert!((relire(opus).1 - f64::from(SON_VOLUME_LUFS)).abs() < 1.0);
        for (source, debut, fin) in [
            (court.clone(), 100, 200),
            (wav(48_000, 1, &[0.0; 48_000]), 0, 1000),
            (wav(4_000, 1, &[0.5; 4_000]), 0, 1000),
            (wav(48_000, 1, &[]), 0, 1000),
            (b"RIFF....WAVE".to_vec(), 0, 1000),
        ] {
            assert!(convertir(Cursor::new(source), debut, fin).is_err());
        }
    }

    #[test]
    fn changement_de_taux_sans_repli() {
        let amplitude =
            |son: &[f32]| son[2000..son.len() - 2000].iter().fold(0.0, |m, e| e.abs().max(m));
        for taux in [22_050, 44_100, 96_000, 192_000] {
            let son = reechantillonner(&sinus(taux, 5000.0, 0.5, 200), taux);
            assert_eq!(son.len(), 9600, "{taux}");
            assert!((amplitude(&son) - 0.5).abs() < 0.01, "{taux} : {}", amplitude(&son));
        }
        let ultrason = reechantillonner(&sinus(96_000, 30_000.0, 0.5, 200), 96_000);
        assert!(amplitude(&ultrason) < 0.001);
    }

    /// Un fichier abîmé donne un son ou un refus, jamais une panne ni une attente.
    #[test]
    fn fichiers_abimes() {
        let mut alea = 1_u64;
        let mut tirer = move |max: usize| {
            alea ^= alea << 13;
            alea ^= alea >> 7;
            alea ^= alea << 17;
            (alea % max as u64) as usize
        };
        for source in [MP3, FLAC, VORBIS, OPUS] {
            for tour in 0..60 {
                let mut abime = source.to_vec();
                for _ in 0..=tour % 8 {
                    let ou = tirer(abime.len());
                    abime[ou] = tirer(256) as u8;
                }
                abime.truncate(abime.len() - tirer(abime.len() / 2));
                let debut = Instant::now();
                let _ = convertir(Cursor::new(abime), 0, 1000);
                assert!(debut.elapsed() < CALCUL_MAX);
            }
        }
    }
}
