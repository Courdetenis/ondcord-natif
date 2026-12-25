//! Lecture et écriture des enregistrements.

use crate::chaine::{CADENCE, Noyau};
use anyhow::{Context, Result, ensure};
use std::path::Path;

/// Un canal en 48 kHz, quel que soit le format du fichier.
pub fn lire_mono(chemin: &Path) -> Result<Vec<f32>> {
    let mut lecteur = hound::WavReader::open(chemin)
        .with_context(|| format!("lecture de {}", chemin.display()))?;
    let format = lecteur.spec();
    ensure!((8000..=192_000).contains(&format.sample_rate), "cadence non prise en charge");
    let brut: Vec<f32> = match format.sample_format {
        hound::SampleFormat::Float => lecteur.samples::<f32>().collect::<Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let echelle = 1.0 / (1i64 << (format.bits_per_sample - 1)) as f32;
            let entiers = lecteur.samples::<i32>();
            entiers.map(|x| x.map(|x| x as f32 * echelle)).collect::<Result<_, _>>()?
        }
    };
    let canaux = format.channels as usize;
    ensure!(
        canaux > 0 && brut.len() >= canaux && brut.iter().all(|x| x.is_finite()),
        "WAV vide ou invalide"
    );
    let mono: Vec<f32> =
        brut.chunks_exact(canaux).map(|t| t.iter().sum::<f32>() / canaux as f32).collect();
    if format.sample_rate as usize == CADENCE {
        return Ok(mono);
    }
    // shortcut: pas de filtre anti-repliement au-dessus de 48 kHz, à ajouter si cela s'entend
    let pas = format.sample_rate as f64 / CADENCE as f64;
    let noyau = Noyau::new();
    Ok((0..(mono.len() as f64 / pas) as usize).map(|n| noyau.lire(&mono, n as f64 * pas)).collect())
}

pub type Ecrivain = hound::WavWriter<std::io::BufWriter<std::fs::File>>;

pub fn creer(chemin: &Path, canaux: u16) -> Result<Ecrivain> {
    let format = hound::WavSpec {
        channels: canaux,
        sample_rate: CADENCE as u32,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let fichier = std::fs::File::create_new(chemin)
        .with_context(|| format!("création de {} (choisir un dossier neuf)", chemin.display()))?;
    hound::WavWriter::new(std::io::BufWriter::new(fichier), format)
        .with_context(|| format!("écriture de {}", chemin.display()))
}

pub fn ecrire(chemin: &Path, canaux: u16, signal: &[f32]) -> Result<()> {
    let mut fichier = creer(chemin, canaux)?;
    for x in signal {
        fichier.write_sample(crate::chaine::vers_i16(*x))?;
    }
    Ok(fichier.finalize()?)
}
