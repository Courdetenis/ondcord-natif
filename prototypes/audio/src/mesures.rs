//! Mesures sur des enregistrements alignés à l'échantillon près.

use crate::chaine::CADENCE;
use realfft::RealFftPlanner;
use realfft::num_complex::Complex;
use std::f32::consts::PI;
use std::ops::Range;

pub fn puissance(signal: &[f32]) -> f32 {
    signal.iter().map(|x| x * x).sum::<f32>() / signal.len().max(1) as f32
}

pub fn db(rapport: f32) -> f32 {
    10.0 * rapport.max(1e-12).log10()
}

pub fn dbfs(signal: &[f32]) -> f32 {
    db(puissance(signal))
}

/// Atténuation de l'écho en dB, là où personne ne parle près du micro.
pub fn erle(micro: &[f32], traite: &[f32], plage: Range<usize>) -> f32 {
    dbfs(&micro[plage.clone()]) - dbfs(&traite[plage])
}

/// Secondes pendant lesquelles l'écho s'entend encore au début de la plage : dernière tranche de
/// 100 ms qui dépasse -55 dBFS avec moins de 20 dB d'atténuation. `None` : jusqu'à la fin.
pub fn convergence(micro: &[f32], traite: &[f32], plage: Range<usize>) -> Option<f32> {
    let pas = CADENCE / 10;
    let fuite = plage
        .clone()
        .step_by(pas)
        .map(|n| n..(n + pas).min(plage.end))
        .filter(|t| dbfs(&traite[t.clone()]) > -55.0 && erle(micro, traite, t.clone()) < 20.0)
        .last();
    let duree = fuite.map_or(0.0, |t| (t.end - plage.start) as f32 / CADENCE as f32);
    (duree < 0.9 * plage.len() as f32 / CADENCE as f32).then_some(duree)
}

fn transformee(signal: &[f32]) -> Vec<Complex<f32>> {
    let fourier = RealFftPlanner::new().plan_fft_forward(signal.len());
    let mut spectre = fourier.make_output_vec();
    let _ = fourier.process(&mut signal.to_vec(), &mut spectre);
    spectre
}

/// Retard de `b` sur `a` en échantillons, entre 0 et `max`, et netteté du pic (1 : identiques).
/// Corrélation blanchie : une réverbération n'étale pas le pic.
pub fn retard(a: &[f32], b: &[f32], max: usize) -> (usize, f32) {
    let n = a.len().min(b.len());
    let taille = (n + max).next_power_of_two();
    let complete = |x: &[f32]| {
        let mut long = x[..n].to_vec();
        long.resize(taille, 0.0);
        transformee(&long)
    };
    let mut utiles = 0.0;
    let mut croise: Vec<Complex<f32>> = complete(a)
        .iter()
        .zip(complete(b))
        .enumerate()
        .map(|(k, (a, b))| {
            let produit = a.conj() * b;
            let frequence = k as f32 * CADENCE as f32 / taille as f32;
            // Hors de la bande de la voix, il n'y a que du bruit à blanchir.
            if produit.norm() < 1e-12 || !(150.0..6000.0).contains(&frequence) {
                return Complex::default();
            }
            utiles += 2.0;
            produit / produit.norm()
        })
        .collect();
    let inverse = RealFftPlanner::new().plan_fft_inverse(taille);
    let mut re = inverse.make_output_vec();
    let _ = inverse.process(&mut croise, &mut re);
    (0..=max).map(|k| (k, re[k] / utiles)).fold((0, 0.0), |m, x| if x.1 > m.1 { x } else { m })
}

#[derive(Debug, Clone, Copy)]
pub struct VoixLocale {
    /// STOI : 1 intacte, sous 0,75 des mots se perdent.
    pub intelligible: f32,
    /// Perte moyenne de la voix, en dB, sur les bandes où elle est audible.
    pub perte: f32,
    /// Part des instants parlés où la voix perd plus de 10 dB : elle est hachée.
    pub hachee: f32,
}

const FENETRE: usize = 1024;

/// Compare la voix locale seule à ce qui sort de la chaîne.
pub fn voix_locale(voix: &[f32], traite: &[f32], plage: Range<usize>) -> VoixLocale {
    let bandes = |signal: &[f32]| -> Vec<[f32; 16]> {
        plage
            .clone()
            .step_by(FENETRE / 2)
            .take_while(|n| n + FENETRE <= plage.end)
            .map(|n| spectre(&signal[n..n + FENETRE]))
            .collect()
    };
    let (seule, sortie) = (bandes(voix), bandes(traite));
    let mut maximum = [0f32; 16];
    for trame in &seule {
        for (m, p) in maximum.iter_mut().zip(trame) {
            *m = m.max(*p);
        }
    }
    let (mut pertes, mut poids) = (0.0, 0);
    let (mut parlees, mut hachees) = (0, 0);
    let fort = seule.iter().map(|t| t.iter().sum::<f32>()).fold(0.0, f32::max);
    for (avant, apres) in seule.iter().zip(&sortie) {
        let (total, reste) = (avant.iter().sum::<f32>(), apres.iter().sum::<f32>());
        if total < fort * 3e-3 {
            continue;
        }
        parlees += 1;
        hachees += usize::from(reste < total * 0.1);
        for ((a, b), m) in avant.iter().zip(apres).zip(maximum) {
            if *a > m * 3e-3 {
                pertes += (db(*a) - db(*b)).clamp(0.0, 30.0);
                poids += 1;
            }
        }
    }
    VoixLocale {
        intelligible: stoi(&voix[plage.clone()], &traite[plage]),
        perte: pertes / poids.max(1) as f32,
        hachee: 100.0 * hachees as f32 / parlees.max(1) as f32,
    }
}

/// Intelligibilité objective (Taal et al., 2011) : ressemblance des enveloppes de 15 tiers
/// d'octave, par tranches de 384 ms. Tout ce qui déforme la voix compte, écho compris.
pub fn stoi(voix: &[f32], traite: &[f32]) -> f32 {
    const TRAME: usize = 1228;
    const SEGMENT: usize = 30;
    let instants: Vec<usize> =
        (0..voix.len().min(traite.len()).saturating_sub(TRAME)).step_by(TRAME / 2).collect();
    let energies: Vec<f32> = instants.iter().map(|n| dbfs(&voix[*n..n + TRAME])).collect();
    let seuil = energies.iter().cloned().fold(f32::MIN, f32::max) - 40.0;
    let bandes = |signal: &[f32], n: usize| -> [f32; 15] {
        let mut trame = vec![0.0; 2 * TRAME];
        for (k, y) in trame[..TRAME].iter_mut().enumerate() {
            *y = signal[n + k] * (0.5 - 0.5 * (2.0 * PI * k as f32 / TRAME as f32).cos());
        }
        let spectre = transformee(&trame);
        std::array::from_fn(|b| {
            let centre = 150.0 * 2f32.powf(b as f32 / 3.0);
            let raie = |f: f32| (f * 2.0 * TRAME as f32 / CADENCE as f32).round() as usize;
            let bornes = raie(centre * 2f32.powf(-1.0 / 6.0))..raie(centre * 2f32.powf(1.0 / 6.0));
            spectre[bornes].iter().map(|x| x.norm_sqr()).sum::<f32>().sqrt()
        })
    };
    let trames: Vec<([f32; 15], [f32; 15])> = instants
        .iter()
        .zip(&energies)
        .filter(|(_, e)| **e > seuil)
        .map(|(n, _)| (bandes(voix, *n), bandes(traite, *n)))
        .collect();
    let (mut somme, mut compte) = (0.0, 0);
    for segment in trames.windows(SEGMENT) {
        for b in 0..15 {
            let x: Vec<f32> = segment.iter().map(|t| t.0[b]).collect();
            let y: Vec<f32> = segment.iter().map(|t| t.1[b]).collect();
            let norme = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
            let echelle = norme(&x) / norme(&y).max(1e-12);
            // Au-delà de -15 dB de rapport signal sur distorsion, c'est déjà perdu.
            let plafond = 1.0 + 10f32.powf(15.0 / 20.0);
            let y: Vec<f32> =
                y.iter().zip(&x).map(|(y, x)| (y * echelle).min(x * plafond)).collect();
            let centrer = |v: Vec<f32>| {
                let moyenne = v.iter().sum::<f32>() / v.len() as f32;
                v.into_iter().map(|x| x - moyenne).collect::<Vec<f32>>()
            };
            let (x, y) = (centrer(x), centrer(y));
            let produit: f32 = x.iter().zip(&y).map(|(x, y)| x * y).sum();
            somme += produit / (norme(&x) * norme(&y)).max(1e-12);
            compte += 1;
        }
    }
    somme / compte.max(1) as f32
}

/// Puissance dans 16 bandes de largeur croissante, de 100 Hz à 8 kHz.
fn spectre(trame: &[f32]) -> [f32; 16] {
    let fenetree: Vec<f32> = trame
        .iter()
        .enumerate()
        .map(|(n, x)| x * (0.5 - 0.5 * (2.0 * PI * n as f32 / FENETRE as f32).cos()))
        .collect();
    let mut bandes = [0.0; 16];
    for (k, raie) in transformee(&fenetree).iter().enumerate() {
        let f = k as f32 * CADENCE as f32 / FENETRE as f32;
        if (100.0..8000.0).contains(&f) {
            let rang = (16.0 * (f / 100.0).ln() / 80f32.ln()) as usize;
            bandes[rang.min(15)] += raie.norm_sqr() / FENETRE as f32;
        }
    }
    bandes
}

/// Part de l'énergie au-dessus de `frequence`, en dB.
pub fn part_aigue(signal: &[f32], frequence: f32) -> f32 {
    let spectre = transformee(signal);
    let limite = (frequence / CADENCE as f32 * signal.len() as f32) as usize;
    let energie = |plage: Range<usize>| spectre[plage].iter().map(|x| x.norm_sqr()).sum::<f32>();
    db(energie(limite..spectre.len()) / energie(1..limite))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signaux::{autre_horloge, echantillons, voix};

    #[test]
    fn le_retard_se_mesure_a_l_echantillon() {
        let source = voix(3, 120.0, 4.0);
        let noyau = crate::chaine::Noyau::new();
        for attendu in [0, 960, 7200, 14_400] {
            let decale = autre_horloge(&source, 0.0, attendu as f64, &noyau);
            assert_eq!(retard(&source, &decale, echantillons(0.5)).0, attendu);
        }
    }

    #[test]
    fn une_voix_intacte_ne_perd_rien_et_une_voix_coupee_perd_tout() {
        let source = voix(4, 200.0, 4.0);
        let intacte = voix_locale(&source, &source, 0..source.len());
        assert!(intacte.perte < 0.01 && intacte.hachee == 0.0, "{intacte:?}");
        let muette = voix_locale(&source, &vec![0.0; source.len()], 0..source.len());
        assert!(muette.perte > 25.0 && muette.hachee == 100.0, "{muette:?}");
    }
}
