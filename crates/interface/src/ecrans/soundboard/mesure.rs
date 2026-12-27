//! Courbe et volume d'un fichier choisi, calculés ici pour les montrer avant l'envoi. Le serveur
//! refait la mesure : c'est la sienne qui compte.

use std::sync::Arc;

use protocole::limites::SON_VOLUME_LUFS;

pub(super) const FREQUENCE: f32 = 48_000.;
/// Le serveur ne dépasse pas ce sommet, quitte à rester sous le volume commun.
const PLAFOND_DB: f32 = -1.;
/// En dessous, la norme ne compte plus rien.
const SILENCE: f32 = -70.;

/// Volume du passage choisi, avant et après.
#[derive(Debug, Clone)]
pub(super) struct Volume {
    /// Sommets du passage, de 0 à 1.
    pub courbe: Vec<f32>,
    pub lufs: f32,
    /// Ce que le serveur changera, en décibels.
    pub gain: f32,
    /// Hauteur de la courbe d'arrivée rapportée à l'autre.
    pub echelle: f32,
    /// Plus haut sommet du passage, de 0 à 1.
    sommet: f32,
}

impl Volume {
    /// Valeurs de la maquette.
    pub(super) fn exemple(courbe: Vec<f32>, lufs: f32, gain: f32, echelle: f32) -> Self {
        Self { courbe, lufs, gain, echelle, sommet: echelle }
    }

    pub fn silencieux(&self) -> bool {
        self.lufs <= SILENCE
    }

    /// Facteur appliqué au volume choisi (1 : volume commun), sous le même plafond que le serveur.
    pub fn au_volume(&self, volume: f32) -> f32 {
        (self.echelle * volume).min(10f32.powf(PLAFOND_DB / 20.) / self.sommet.max(1e-6))
    }
}

/// Le plus haut sommet de chacune des `barres` parts égales.
pub(super) fn sommets(echantillons: &[f32], barres: usize) -> Vec<f32> {
    let part = |i: usize| echantillons.len() * i / barres;
    let sommet = |s: &[f32]| s.iter().fold(0f32, |m, x| m.max(x.abs())).min(1.);
    (0..barres).map(|i| sommet(&echantillons[part(i)..part(i + 1)])).collect()
}

pub(super) fn passage(echantillons: &Arc<[f32]>, (debut, fin): (f32, f32)) -> &[f32] {
    let rang = |s: f32| ((s * FREQUENCE) as usize).min(echantillons.len());
    &echantillons[rang(debut).min(rang(fin))..rang(fin)]
}

pub(super) fn mesurer(passage: &[f32], barres: usize) -> Volume {
    let lufs = lufs(passage);
    let sommet = passage.iter().fold(0f32, |m, x| m.max(x.abs()));
    let gain = (SON_VOLUME_LUFS - lufs).min(PLAFOND_DB - 20. * sommet.max(1e-6).log10());
    Volume { courbe: sommets(passage, barres), lufs, gain, echelle: 10f32.powf(gain / 20.), sommet }
}

/// Un filtre du second ordre appliqué sur place.
fn filtrer(signal: &mut [f32], b: [f32; 3], a: [f32; 3]) {
    let (mut z1, mut z2) = (0., 0.);
    for x in signal {
        let entre = *x;
        *x = b[0] * entre + z1;
        z1 = b[1] * entre - a[1] * *x + z2;
        z2 = b[2] * entre - a[2] * *x;
    }
}

/// Volume perçu selon ITU-R BS.1770, une seule voie : pondération K, blocs de 400 ms qui se
/// recouvrent aux trois quarts, silences écartés.
fn lufs(passage: &[f32]) -> f32 {
    let mut signal = passage.to_vec();
    // Les coefficients de la norme pour 48 kHz.
    filtrer(&mut signal, [1.535_124_9, -2.691_696_2, 1.198_392_9], [1., -1.690_659_3, 0.732_480_8]);
    filtrer(&mut signal, [1., -2., 1.], [1., -1.990_047_5, 0.990_072_25]);
    let (bloc, pas) = ((0.4 * FREQUENCE) as usize, (0.1 * FREQUENCE) as usize);
    let puissance = |s: &[f32]| {
        s.iter().map(|x| f64::from(*x) * f64::from(*x)).sum::<f64>() as f32 / s.len().max(1) as f32
    };
    let puissances: Vec<f32> = match signal.len() >= bloc {
        true => signal.windows(bloc).step_by(pas).map(puissance).collect(),
        false => vec![puissance(&signal)],
    };
    let volume = |p: f32| -0.691 + 10. * p.max(1e-12).log10();
    let moyenne = |seuil: f32| {
        let gardes = puissances.iter().filter(|p| volume(**p) > seuil);
        let (somme, n) = gardes.fold((0., 0), |(s, n), p| (s + p, n + 1));
        volume(somme / n.max(1) as f32)
    };
    let premiere = moyenne(SILENCE);
    moyenne((premiere - 10.).max(SILENCE)).max(SILENCE)
}

/// Un son pur, pour les essais : niveau en décibels, durée en secondes.
#[cfg(test)]
pub(super) fn son_pur(decibels: f32, secondes: f32) -> Arc<[f32]> {
    let sommet = 10f32.powf(decibels / 20.);
    let onde = |i: usize| sommet * (i as f32 * std::f32::consts::TAU * 997. / FREQUENCE).sin();
    (0..(secondes * FREQUENCE) as usize).map(onde).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_volume_choisi_reste_sous_le_plafond() {
        let v = Volume { sommet: 0.5, echelle: 1., ..Volume::exemple(Vec::new(), -14., 0., 1.) };
        assert_eq!(v.au_volume(0.5), 0.5);
        assert_eq!(v.au_volume(0.), 0.);
        // Sommet à 0,5 : 1,5 fois le volume commun reste sous -1 dB.
        assert_eq!(v.au_volume(1.5), 1.5);
        let fort = Volume { sommet: 0.8, ..v };
        assert!((fort.au_volume(1.5) * 0.8 - 10f32.powf(-1. / 20.)).abs() < 1e-6);
    }

    #[test]
    fn volume_de_la_norme() {
        // Un sinus de 997 Hz à 0 dB mesure −3,01 LUFS sur une voie.
        for (decibels, attendu) in [(0., -3.01), (-20., -23.01)] {
            let mesure = lufs(&son_pur(decibels, 3.));
            assert!((mesure - attendu).abs() < 0.1, "{mesure} au lieu de {attendu}");
        }
        // Un silence après le son ne le fait pas paraître plus faible, un son très court se mesure.
        let mut avec_silence = son_pur(-20., 3.).to_vec();
        avec_silence.resize(avec_silence.len() * 3, 0.);
        assert!((lufs(&avec_silence) + 23.).abs() < 0.3);
        assert!((lufs(&son_pur(-20., 0.2)) + 23.).abs() < 0.5);
        assert!(mesurer(&[0.; 48_000], 55).silencieux());
    }

    #[test]
    fn le_plafond_limite_la_hausse() {
        let fort = mesurer(&son_pur(0., 1.), 55);
        assert!((fort.gain + 11.).abs() < 0.1, "{}", fort.gain);
        // Un claquement isolé empêche de monter autant que voulu.
        let mut pointe = son_pur(-40., 1.).to_vec();
        pointe[100] = 0.9;
        let pointe = mesurer(&pointe, 55);
        assert!(pointe.gain < 0. && pointe.lufs < -30., "{pointe:?}");
        let echantillons = son_pur(0., 1.);
        assert_eq!(passage(&echantillons, (0.5, 2.)).len(), 24_000);
        assert_eq!(sommets(&[0.1, -0.5, 0.2, 0.3], 2), [0.5, 0.3]);
    }
}
