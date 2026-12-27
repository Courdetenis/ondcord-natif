//! Sons de la soundboard : décodés, découpés, ramenés au volume commun, réécrits en Ogg Opus.
//!
//! Le fichier d'origine peut être long ou piégé : seule la partie demandée est gardée en mémoire,
//! et le calcul s'arrête au bout de [`CALCUL_MAX`]. Les décodeurs réservent de la mémoire avant de
//! lire le premier paquet, jusqu'à 4 Go pour un Vorbis de quelques Ko : ils tournent dans un
//! processus à part, borné par le système et sans aucun secret.

use anyhow::{Context, bail, ensure};
use ebur128::{EbuR128, Mode};
use ogg::{PacketWriteEndInfo, PacketWriter};
use opus::{Application, Bitrate, Channels};
use protocole::limites::{SON_PLAFOND_DBTP, SON_VOLUME_LUFS};
use std::{
    env,
    f64::consts::PI,
    fs::File,
    io::Cursor,
    path::Path,
    process::Command,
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
/// Bruits, claquements et cymbales demandent bien plus que la voix : à 96 kb/s, ils s'abîment.
const DEBIT_MONO: i32 = 192_000;
const DEBIT_STEREO: i32 = 320_000;
/// Il faut 400 ms pour mesurer un volume : un son plus court est mesuré en boucle.
const MESURE_MIN: usize = 19_200;

#[cfg(unix)]
const MEMOIRE_MAX: u64 = 512 * 1024 * 1024;
/// Commande interne du serveur, voir [`enfant`].
pub const COMMANDE: &str = "convertir-son";
const DUREE: &str = "duree_ms=";

/// Un ou deux canaux, entrelacés.
struct Pcm {
    son: Vec<f32>,
    canaux: usize,
}

/// Le passage à garder, et son volume choisi : 1 pour le volume commun.
#[derive(Clone, Copy, PartialEq)]
pub struct Decoupe {
    pub debut_ms: u32,
    pub fin_ms: u32,
    pub volume: f32,
}

/// Convertit `entree` dans `sortie` et rend la durée, sans risque pour le serveur.
pub fn convertir_a_part(entree: &Path, sortie: &Path, decoupe: Decoupe) -> anyhow::Result<u32> {
    let mut commande = Command::new(env::current_exe()?);
    #[cfg(not(test))]
    commande.arg(COMMANDE);
    #[cfg(test)]
    commande.args(["conversion::tests::processus", "--exact", "--ignored", "--nocapture"]);
    let fini = commande
        .env_clear()
        .env("ENTREE", entree)
        .env("SORTIE", sortie)
        .env("DEBUT_MS", decoupe.debut_ms.to_string())
        .env("FIN_MS", decoupe.fin_ms.to_string())
        .env("VOLUME", decoupe.volume.to_string())
        .output()?;
    if !fini.status.success() {
        let erreurs = String::from_utf8_lossy(&fini.stderr);
        bail!("{} : {}", fini.status, erreurs.trim());
    }
    let texte = String::from_utf8(fini.stdout)?;
    let duree = texte.lines().find_map(|l| l.strip_prefix(DUREE)).context("durée absente")?;
    Ok(duree.parse()?)
}

/// Le processus lancé par [`convertir_a_part`]. Dépasser une borne le tue, lui seul.
pub fn enfant() -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        use rustix::process::{Resource, Rlimit, setrlimit};
        for (ressource, max) in [
            (Resource::As, MEMOIRE_MAX),
            (Resource::Cpu, CALCUL_MAX.as_secs() + 10),
            (Resource::Core, 0),
        ] {
            setrlimit(ressource, Rlimit { current: Some(max), maximum: Some(max) })?;
        }
    }
    let decoupe = Decoupe {
        debut_ms: env::var("DEBUT_MS")?.parse()?,
        fin_ms: env::var("FIN_MS")?.parse()?,
        volume: env::var("VOLUME")?.parse()?,
    };
    let entree = File::open(env::var_os("ENTREE").context("ENTREE absente")?)?;
    let (opus, duree) = convertir(entree, decoupe)?;
    std::fs::write(env::var_os("SORTIE").context("SORTIE absente")?, opus)?;
    println!("\n{DUREE}{duree}");
    Ok(())
}

/// Le son découpé en Ogg Opus 48 kHz, et sa durée. Un seul gain pour tout le passage : la dynamique
/// d'origine reste.
fn convertir(
    source: impl MediaSource + 'static,
    decoupe: Decoupe,
) -> anyhow::Result<(Vec<u8>, u32)> {
    let (source, taux) = lire(source, decoupe.debut_ms, decoupe.fin_ms)?;
    let source = reechantillonner(source, taux);
    let (volume, crete) = mesurer(&source)?;
    ensure!(volume.is_finite(), "son silencieux");
    let marge = f64::from(SON_PLAFOND_DBTP) - crete;
    let commun = (f64::from(SON_VOLUME_LUFS) - volume).min(marge);
    let mut gain = (commun + 20.0 * f64::from(decoupe.volume).log10()).min(marge);
    for _ in 0..5 {
        let facteur = 10_f64.powf(gain / 20.0) as f32;
        let son: Vec<f32> = source.son.iter().map(|e| e * facteur).collect();
        let son = Pcm { son, canaux: source.canaux };
        let sortie = encoder(&son)?;
        // La compression déplace les crêtes : le plafond se juge sur ce qui sera entendu.
        let (relu, _) = lire(Cursor::new(sortie.clone()), 0, FIN_MAX_MS)?;
        let (lus, voulus) = (relu.son.len(), son.son.len());
        ensure!(lus == voulus, "{lus} échantillons relus sur {voulus}");
        let exces = mesurer(&relu)?.1 - f64::from(SON_PLAFOND_DBTP);
        if exces <= 0.0 {
            return Ok((sortie, u32::try_from(voulus / son.canaux * 1000 / TAUX as usize)?));
        }
        gain -= exces + 0.05;
    }
    bail!("plafond impossible à tenir")
}

enum Decodeur {
    Opus(opus::Decoder),
    Autre(Box<dyn AudioDecoder>),
}

/// La partie demandée, avec son taux d'origine. Au-delà de deux canaux : en mono.
fn lire(
    source: impl MediaSource + 'static,
    debut_ms: u32,
    fin_ms: u32,
) -> anyhow::Result<(Pcm, u32)> {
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
    let mut canaux = None;
    let mut decodeur = if parametres.codec == CODEC_ID_OPUS {
        // Le nombre de canaux suit la version, dans l'en-tête « OpusHead ».
        let stereo = parametres.extra_data.as_ref().is_some_and(|e| e.get(9) == Some(&2));
        canaux = Some(if stereo { 2 } else { 1 });
        let choix = if stereo { Channels::Stereo } else { Channels::Mono };
        Decodeur::Opus(opus::Decoder::new(TAUX, choix)?)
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
                let canaux = canaux.unwrap_or(1);
                brut.resize(TRAME_MAX * canaux, 0.0);
                let Ok(lus) = decodeur.decode_float(&paquet.data, &mut brut, false) else {
                    continue;
                };
                let debut = a_passer.min(lus);
                a_passer -= debut;
                let fin = lus.saturating_sub(usize::try_from(paquet.trim_end.get())?).max(debut);
                morceau.extend_from_slice(&brut[debut * canaux..fin * canaux]);
                TAUX
            }
            Decodeur::Autre(decodeur) => {
                let decode = match decodeur.decode(&paquet) {
                    Ok(decode) => decode,
                    Err(Error::DecodeError(_)) => continue,
                    Err(erreur) => return Err(erreur.into()),
                };
                let recus = decode.spec().channels().count();
                ensure!(recus > 0, "aucun canal");
                decode.copy_to_vec_interleaved::<f32>(&mut brut);
                let ici = if recus == 2 { 2 } else { 1 };
                ensure!(*canaux.get_or_insert(ici) == ici, "canaux changeants");
                if ici == 2 {
                    morceau.extend_from_slice(&brut);
                } else {
                    morceau
                        .extend(brut.chunks(recus).map(|c| c.iter().sum::<f32>() / recus as f32));
                }
                decode.spec().rate()
            }
        };
        ensure!(*taux.get_or_insert(taux_ici) == taux_ici, "taux changeant");
        ensure!(TAUX_ACCEPTES.contains(&taux_ici), "taux de {taux_ici} Hz");
        let instant = |ms: u32| u64::from(ms) * u64::from(taux_ici) / 1000;
        let fin = instant(fin_ms);
        for trame in morceau.chunks(canaux.unwrap_or(1)) {
            if (instant(debut_ms)..fin).contains(&position) {
                son.extend(trame.iter().map(|e| if e.is_finite() { *e } else { 0.0 }));
            }
            position += 1;
        }
        if position >= fin {
            break;
        }
    }
    ensure!(!son.is_empty(), "rien à garder");
    Ok((Pcm { son, canaux: canaux.unwrap_or(1) }, taux.context("aucun son")?))
}

/// Interpolation par sinus cardinal fenêtré : sans repli quand le taux baisse.
fn reechantillonner(source: Pcm, taux: u32) -> Pcm {
    const LOBES: f64 = 24.0;
    if taux == TAUX {
        return source;
    }
    let Pcm { son, canaux } = source;
    let trames = son.len() / canaux;
    let pas = f64::from(taux) / f64::from(TAUX);
    let coupure = (1.0 / pas).min(1.0) * 0.97;
    let portee = LOBES / coupure;
    let sortie = (trames as f64 / pas).round().max(1.0) as usize;
    let son = (0..sortie * canaux)
        .map(|rang| {
            let (i, canal) = (rang / canaux, rang % canaux);
            let centre = i as f64 * pas;
            let debut = (centre - portee).ceil().max(0.0) as usize;
            let fin = ((centre + portee) as usize + 1).min(trames);
            let somme: f64 = (debut..fin)
                .map(|k| {
                    let ecart = centre - k as f64;
                    let x = PI * ecart * coupure;
                    let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
                    let fenetre = 0.5 + 0.5 * (PI * ecart / portee).cos();
                    f64::from(son[k * canaux + canal]) * coupure * sinc * fenetre
                })
                .sum();
            somme as f32
        })
        .collect();
    Pcm { son, canaux }
}

/// Volume intégré en LUFS et crête réelle en dBTP. Le volume est la moyenne des canaux : un même son
/// en mono ou en stéréo donne le même.
fn mesurer(Pcm { son, canaux }: &Pcm) -> anyhow::Result<(f64, f64)> {
    let canaux = *canaux;
    let mut crete = EbuR128::new(canaux as u32, TAUX, Mode::TRUE_PEAK)?;
    crete.add_frames_f32(son)?;
    // Vide le filtre de mesure.
    crete.add_frames_f32(&vec![0.0; 64 * canaux])?;
    let boucle: Vec<f32> =
        son.iter().copied().cycle().take(son.len().max(MESURE_MIN * canaux)).collect();
    let mut volume = EbuR128::new(canaux as u32, TAUX, Mode::I)?;
    volume.add_frames_f32(&boucle)?;
    let mut plus_haute = 0.0_f64;
    for canal in 0..canaux {
        plus_haute = plus_haute.max(crete.true_peak(canal as u32)?);
    }
    let volume = volume.loudness_global()? - 10.0 * (canaux as f64).log10();
    Ok((volume, 20.0 * plus_haute.log10()))
}

fn encoder(Pcm { son, canaux }: &Pcm) -> anyhow::Result<Vec<u8>> {
    let canaux = *canaux;
    let (choix, debit) = match canaux {
        2 => (Channels::Stereo, DEBIT_STEREO),
        _ => (Channels::Mono, DEBIT_MONO),
    };
    let mut encodeur = opus::Encoder::new(TAUX, choix, Application::Audio)?;
    encodeur.set_bitrate(Bitrate::Bits(debit))?;
    let avance = usize::try_from(encodeur.get_lookahead()?)?;
    let total = avance + son.len() / canaux;

    let mut entete = b"OpusHead\x01".to_vec();
    entete.push(u8::try_from(canaux)?);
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
        let longueur = TRAME * canaux;
        let mut trame: Vec<f32> = son.iter().skip(i * longueur).take(longueur).copied().collect();
        trame.resize(longueur, 0.0);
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

    fn extrait(debut_ms: u32, fin_ms: u32) -> Decoupe {
        Decoupe { debut_ms, fin_ms, volume: 1.0 }
    }

    fn mono(son: Vec<f32>) -> Pcm {
        Pcm { son, canaux: 1 }
    }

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

    fn relire(opus: Vec<u8>) -> (Pcm, f64, f64) {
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
            let (opus, duree) = convertir(Cursor::new(source.to_vec()), extrait(200, 700)).unwrap();
            assert_eq!(&opus[..4], b"OggS", "{nom}");
            assert_eq!(duree, 500, "{nom}");
            let (son, volume, crete) = relire(opus);
            assert_eq!(son.son.len(), 24_000 * son.canaux, "{nom}");
            assert!((volume - f64::from(SON_VOLUME_LUFS)).abs() < 0.3, "{nom} : {volume} LUFS");
            assert!(crete <= f64::from(SON_PLAFOND_DBTP), "{nom} : {crete} dBTP");
            // Toujours la même note : ni ralentie, ni accélérée.
            let passages =
                premier(&son).windows(2).filter(|p| (p[0] < 0.0) != (p[1] < 0.0)).count();
            assert!((980..=1020).contains(&passages), "{nom} : {passages}");
        }
    }

    fn premier(son: &Pcm) -> Vec<f32> {
        son.son.iter().step_by(son.canaux).copied().collect()
    }

    /// À gauche une note, à droite une autre, en 44,1 kHz : chacune reste de son côté.
    #[test]
    fn stereo_et_volume_choisi() {
        let (gauche, droite) = (sinus(44_100, 500.0, 0.1, 1000), sinus(44_100, 2000.0, 0.05, 1000));
        let mut octets = wav(44_100, 2, &gauche);
        let debut = octets.len() - gauche.len() * 4;
        for (trame, e) in octets[debut..].chunks_mut(4).zip(&droite) {
            trame[2..].copy_from_slice(&((e * 32767.0) as i16).to_le_bytes());
        }
        let avec = |volume| {
            let decoupe = Decoupe { volume, ..extrait(0, 1000) };
            relire(convertir(Cursor::new(octets.clone()), decoupe).unwrap().0)
        };
        let (son, commun, _) = avec(1.0);
        assert_eq!((son.canaux, son.son.len()), (2, 96_000));
        for (cote, note) in [(0, 500), (1, 2000)] {
            let canal: Vec<f32> = son.son.iter().skip(cote).step_by(2).copied().collect();
            let passages = canal.windows(2).filter(|p| (p[0] < 0.0) != (p[1] < 0.0)).count();
            assert!(passages.abs_diff(2 * note) <= 40, "{note} Hz : {passages}");
        }
        assert!((commun - f64::from(SON_VOLUME_LUFS)).abs() < 0.3, "{commun}");
        assert!((avec(0.5).1 - commun + 6.02).abs() < 0.3);
        let (_, fort, crete) = avec(1.5);
        assert!((fort - commun - 3.52).abs() < 0.3, "{fort}");
        assert!(crete <= f64::from(SON_PLAFOND_DBTP));
        assert!(avec(0.0).2 < -200.0);
    }

    #[test]
    fn plafond_tenu_et_cas_limites() {
        // Des claquements : le volume commun dépasserait le plafond.
        let mut claquements = vec![0.0; 96_000];
        for i in (0..96_000).step_by(12_000) {
            claquements[i..i + 20].fill(0.9);
        }
        let (opus, _) =
            convertir(Cursor::new(wav(48_000, 1, &claquements)), extrait(0, 2000)).unwrap();
        let (_, volume, crete) = relire(opus);
        assert!(crete <= f64::from(SON_PLAFOND_DBTP) && crete > -3.0, "{crete} dBTP");
        assert!(volume < f64::from(SON_VOLUME_LUFS), "{volume} LUFS");
        // Trop court pour une mesure normale.
        let court = wav(8_000, 1, &sinus(8_000, 500.0, 0.5, 60));
        let (opus, duree) = convertir(Cursor::new(court.clone()), extrait(0, 10_000)).unwrap();
        assert_eq!(duree, 60);
        assert!((relire(opus).1 - f64::from(SON_VOLUME_LUFS)).abs() < 1.0);
        for (source, debut, fin) in [
            (court.clone(), 100, 200),
            (wav(48_000, 1, &[0.0; 48_000]), 0, 1000),
            (wav(4_000, 1, &[0.5; 4_000]), 0, 1000),
            (wav(48_000, 1, &[]), 0, 1000),
            (b"RIFF....WAVE".to_vec(), 0, 1000),
        ] {
            assert!(convertir(Cursor::new(source), extrait(debut, fin)).is_err());
        }
    }

    #[test]
    fn changement_de_taux_sans_repli() {
        let amplitude = |son: &Pcm| {
            let son = &son.son;
            son[2000..son.len() - 2000].iter().fold(0.0, |m, e| e.abs().max(m))
        };
        for taux in [22_050, 44_100, 96_000, 192_000] {
            let son = reechantillonner(mono(sinus(taux, 5000.0, 0.5, 200)), taux);
            assert_eq!(son.son.len(), 9600, "{taux}");
            assert!((amplitude(&son) - 0.5).abs() < 0.01, "{taux} : {}", amplitude(&son));
        }
        let ultrason = reechantillonner(mono(sinus(96_000, 30_000.0, 0.5, 200)), 96_000);
        assert!(amplitude(&ultrason) < 0.001);
    }

    /// Lancé par [`convertir_a_part`] pendant les essais.
    #[test]
    #[ignore = "processus des autres essais"]
    fn processus() {
        enfant().unwrap();
    }

    #[cfg(unix)]
    /// Un Vorbis valide, avec des tables de 16 Mo ajoutées devant les siennes.
    fn bombe() -> Vec<u8> {
        let mut lecteur = ogg::PacketReader::new(Cursor::new(VORBIS));
        let mut sortie = PacketWriter::new(Vec::new());
        let mut rang = 0;
        while let Some(paquet) = lecteur.read_packet().unwrap() {
            let (fin, position) = (paquet.last_in_stream(), paquet.absgp_page());
            let mut donnees = paquet.data;
            if rang == 2 {
                let bits_de = |v: u64, n: u32| (0..n).map(move |i| v >> i & 1 == 1);
                let ajoutees = 255 - usize::from(donnees[7]);
                let mut bits: Vec<bool> = Vec::new();
                for _ in 0..ajoutees {
                    // Signature, 31 dimensions, 131 072 entrées, longueurs triées, toutes de 17.
                    for (v, n) in [(0x56_4342, 24), (31, 16), (1 << 17, 24), (1, 1), (16, 5)] {
                        bits.extend(bits_de(v, n));
                    }
                    // Les 131 072 d'un coup, puis des vecteurs d'une seule valeur d'un bit.
                    for (v, n) in [(1 << 17, 18), (1, 4), (0, 32), (0, 32), (0, 4), (0, 1), (0, 1)]
                    {
                        bits.extend(bits_de(v, n));
                    }
                }
                bits.extend(donnees[8..].iter().flat_map(|o| bits_de((*o).into(), 8)));
                donnees.truncate(7);
                donnees.push(255);
                donnees.extend(
                    bits.chunks(8)
                        .map(|c| c.iter().enumerate().fold(0, |o, (i, b)| o | u8::from(*b) << i)),
                );
            }
            let suite = match (rang < 3, fin) {
                (_, true) => PacketWriteEndInfo::EndStream,
                (true, _) => PacketWriteEndInfo::EndPage,
                _ => PacketWriteEndInfo::NormalPacket,
            };
            sortie.write_packet(donnees, 1, suite, position).unwrap();
            rang += 1;
        }
        sortie.into_inner()
    }

    #[cfg(unix)]
    #[test]
    fn bombe_arretee_sans_toucher_au_serveur() {
        let dossier = env::temp_dir().join(format!("ondcord-test-son-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let (entree, sortie) = (dossier.join("entree"), dossier.join("sortie"));
        std::fs::write(&entree, VORBIS).unwrap();
        assert_eq!(convertir_a_part(&entree, &sortie, extrait(200, 700)).unwrap(), 500);
        assert!(std::fs::read(&sortie).unwrap().starts_with(b"OggS"));
        let bombe = bombe();
        assert!(bombe.len() < 20_000, "{}", bombe.len());
        std::fs::write(&entree, bombe).unwrap();
        let erreur = convertir_a_part(&entree, &sortie, extrait(200, 700)).unwrap_err().to_string();
        std::fs::remove_dir_all(&dossier).unwrap();
        assert!(erreur.contains("memory allocation"), "{erreur}");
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
                let _ = convertir(Cursor::new(abime), extrait(0, 1000));
                assert!(debut.elapsed() < CALCUL_MAX);
            }
        }
    }
}
