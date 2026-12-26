//! Pièce virtuelle : capte ce que joue une sortie, lui ajoute l'écho d'une pièce et une voix
//! locale, et le rend sur une autre sortie qui sert de micro. Pour essayer A et B en direct
//! sans toucher aux vrais appareils.

use crate::chaine::*;
use crate::magnetophone::enregistrer;
use crate::natif::{self, Plan};
use crate::{signaux, wav};
use anyhow::{Result, ensure};
use clap::Args;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[derive(Args)]
pub struct Options {
    /// Sortie écoutée : les enceintes virtuelles.
    #[arg(long)]
    enceintes: String,
    /// Sortie où écrire le son du micro virtuel.
    #[arg(long)]
    vers: String,
    /// Niveau de l'écho par rapport à ce qui est joué, en dB.
    #[arg(long, default_value_t = -16.0, allow_hyphen_values = true)]
    couplage: f32,
    /// Moment où la voix locale parle, en secondes : `début-fin`.
    #[arg(long, value_parser = intervalle)]
    locale: Option<(f32, f32)>,
    /// Voix locale enregistrée. Sinon, une voix de synthèse.
    #[arg(long)]
    voix: Option<PathBuf>,
    /// Change le volume des enceintes de 12 dB à cet instant.
    #[arg(long)]
    plus_fort: Option<f32>,
    #[arg(long, default_value = ".")]
    dossier: PathBuf,
    #[arg(long, default_value_t = 60.0)]
    duree: f32,
}

fn intervalle(texte: &str) -> Result<(f32, f32)> {
    let (debut, fin) = texte.split_once('-').ok_or_else(|| anyhow::anyhow!("écrire début-fin"))?;
    Ok((debut.parse()?, fin.parse()?))
}

pub fn lancer(options: Options) -> Result<()> {
    ensure!(
        options.duree.is_finite() && options.duree > 0. && options.duree <= 7200.,
        "durée hors limites (0 à 7200 secondes)"
    );
    if let Some((debut, fin)) = options.locale {
        ensure!(
            0. <= debut && debut < fin && fin <= options.duree,
            "intervalle de parole hors de la pièce"
        );
    }
    std::fs::create_dir_all(&options.dossier)?;
    let appareils = natif::lister()?;
    let enceintes = natif::choisir(&appareils.sorties, &Some(options.enceintes))?;
    let vers = natif::choisir(&appareils.sorties, &Some(options.vers))?;

    let mut locale = vec![0.0; signaux::echantillons(options.duree)];
    if let Some((debut, fin)) = options.locale {
        let mut voix = match &options.voix {
            Some(chemin) => wav::lire_mono(chemin)?,
            None => signaux::voix(23, 210.0, fin - debut),
        };
        signaux::niveau(&mut voix, -24.0);
        let plage = signaux::echantillons(debut)..signaux::echantillons(fin);
        for (y, x) in locale[plage].iter_mut().zip(voix.iter().cycle()) {
            *y = *x;
        }
    }
    let mut piece = signaux::Piece::new(7, 0.3, 0.4).en_direct();
    let gain = signaux::gain(options.couplage) / 2.0;
    let plus_fort = options.plus_fort.map_or(usize::MAX, signaux::echantillons);

    let (magnetophone, mut pistes) = enregistrer(vec![(options.dossier.join("locale.wav"), 1)])?;
    let mut piste = pistes.remove(0);
    let (mut entree, sortie) = file(2, CADENCE);
    let mut lecteur = LecteurVoix::new(sortie, 25.0);
    let compteurs = Arc::new(Compteurs::default());
    let compteurs_audio = compteurs.clone();
    let mut tampon = vec![0.0; 2 * BLOC];
    let mut n = 0;
    let flux = natif::ouvrir(Plan {
        reference: Some((
            enceintes,
            Box::new(move |recu, ns| {
                entree.deposer(recu, ns);
            }),
        )),
        sortie: Some((
            vers,
            Box::new(move |sortie, ns| {
                for morceau in sortie.chunks_mut(2 * BLOC) {
                    let joue = &mut tampon[..morceau.len()];
                    if !lecteur.rendre(joue, ns, &compteurs_audio) {
                        joue.fill(0.0);
                    }
                    for (trame, x) in
                        morceau.as_chunks_mut::<2>().0.iter_mut().zip(joue.as_chunks::<2>().0)
                    {
                        let g = if n >= plus_fort { 3.98 } else { 1.0 };
                        let voix = locale.get(n).copied().unwrap_or(0.0);
                        let echo = gain * piece.passer(g * x[0], g * x[1]);
                        trame.fill((echo + voix).clamp(-1.0, 1.0));
                        let _ = piste.push(voix);
                        n += 1;
                    }
                }
            }),
        )),
        micro: None,
    })?;
    std::thread::sleep(Duration::from_secs_f32(options.duree));
    drop(flux);
    drop(magnetophone);
    let coupures = compteurs.reference_absente.load(std::sync::atomic::Ordering::Relaxed);
    println!("piece : {coupures} coupures dans l'écoute des enceintes");
    Ok(())
}
