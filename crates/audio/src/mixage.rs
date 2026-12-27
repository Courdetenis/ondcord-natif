//! Tout ce qu'OndCord fait entendre, mélangé dans le fil audio. L'anti-écho écoute la sortie : il
//! connaît donc les voix comme la soundboard.

use crate::Commun;
use crate::chaine::{BLOC, CADENCE, Entree, LecteurVoix, Sortie};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

/// Réserve de chaque voix et de chaque partage reçus avant la carte son, en ms.
const RESERVE: f64 = 40.0;
const SONS_MAX: usize = 16;

/// Un son à jouer. `application` : le volume d'un son de l'application, que ni la sourdine ni le
/// volume de la soundboard ne changent.
struct Demande {
    stereo: bool,
    son: Arc<[f32]>,
    application: Option<f32>,
}

/// Bout interface de la soundboard.
pub struct Sons {
    demandes: Producer<Demande>,
    finis: Consumer<Arc<[f32]>>,
}

/// Bout audio de la soundboard.
pub struct Lecture {
    demandes: Consumer<Demande>,
    finis: Producer<Arc<[f32]>>,
    en_cours: [Option<(Demande, usize)>; SONS_MAX],
}

pub fn sons() -> (Sons, Lecture) {
    let (demandes, lit_demandes) = RingBuffer::new(SONS_MAX);
    // Jamais pleine : `jouer` la vide, et il n'y a pas plus de sons que de demandes et de places.
    let (finis, lit_finis) = RingBuffer::new(2 * SONS_MAX);
    (
        Sons { demandes, finis: lit_finis },
        Lecture { demandes: lit_demandes, finis, en_cours: Default::default() },
    )
}

impl Sons {
    pub fn jouer(&mut self, son: Arc<[f32]>) {
        self.demander(Demande { son, stereo: false, application: None });
    }

    pub fn jouer_stereo(&mut self, son: Arc<[f32]>) {
        self.demander(Demande { son, stereo: true, application: None });
    }

    pub fn jouer_application(&mut self, son: Arc<[f32]>, volume: f32) {
        self.demander(Demande { son, stereo: false, application: Some(volume.clamp(0.0, 2.0)) });
    }

    fn demander(&mut self, demande: Demande) {
        // La mémoire des sons finis se rend ici, pas dans le fil audio.
        while self.finis.pop().is_ok() {}
        // File pleine : 16 sons attendent déjà.
        let _ = self.demandes.push(demande);
    }

    /// Vrai dès qu'un son est joué jusqu'au bout, jusqu'au prochain [`Sons::jouer`].
    pub fn un_fini(&self) -> bool {
        !self.finis.is_empty()
    }
}

impl Lecture {
    fn prendre_demandes(&mut self) {
        while let Some(place) = self.en_cours.iter_mut().find(|p| p.is_none()) {
            let Ok(demande) = self.demandes.pop() else { return };
            *place = Some((demande, 0));
        }
    }

    fn ajouter(&mut self, melange: &mut [f32], gain: Rampe) {
        for place in &mut self.en_cours {
            let Some((Demande { son, stereo, application }, lu)) = place else { continue };
            let gain = application.map_or_else(|| gain.clone(), Rampe::fixe);
            let voies = if *stereo { 2 } else { 1 };
            let source = son[*lu..].chunks_exact(voies);
            for ((y, x), g) in melange.as_chunks_mut::<2>().0.iter_mut().zip(source).zip(gain) {
                y[0] += g * x[0];
                y[1] += g * x[voies - 1];
            }
            *lu += melange.len() / 2 * voies;
            if *lu >= son.len()
                && let Some((fini, _)) = place.take()
            {
                let _ = self.finis.push(fini.son);
            }
        }
    }
}

/// Passe d'un gain à l'autre sans claquement.
#[derive(Clone)]
pub struct Rampe {
    gain: f32,
    pas: f32,
}

impl Rampe {
    fn fixe(gain: f32) -> Self {
        Self { gain, pas: 0.0 }
    }

    /// `actuel` prend la valeur de `cible`, atteinte au bout de `trames`.
    pub fn vers(actuel: &mut f32, cible: f32, trames: usize) -> Self {
        let depart = std::mem::replace(actuel, cible);
        Self { gain: depart, pas: (cible - depart) / trames as f32 }
    }
}

impl Iterator for Rampe {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        self.gain += self.pas;
        Some(self.gain)
    }
}

/// Baisse ce qui dépasse 1 et remonte en 100 ms, au lieu de saturer.
#[derive(Default)]
pub struct Limiteur(f32);

impl Limiteur {
    /// Une trame, d'un ou de plusieurs canaux baissés ensemble.
    pub fn passer(&mut self, trame: &mut [f32]) {
        const DECLIN: f32 = 1.0 - 10.0 / CADENCE as f32;
        self.0 = trame.iter().fold(self.0 * DECLIN, |crete, x| crete.max(x.abs()));
        trame.iter_mut().for_each(|x| *x /= self.0.max(1.0));
    }
}

pub struct Mixage {
    voix: Vec<LecteurVoix>,
    /// Le son des partages, en stéréo.
    partages: Vec<LecteurVoix>,
    sons: Lecture,
    commun: Arc<Commun>,
    gain_voix: f32,
    gain_sons: f32,
    gain_partages: f32,
    limiteur: Limiteur,
    /// Reçoit une copie de tout ce qui sort d'ici, pour l'anti-écho.
    pub copie: Option<Entree>,
    tampon: Vec<f32>,
    melange: Vec<f32>,
}

impl Mixage {
    /// `voix` : files mono. `partages` : files stéréo.
    pub fn new(
        voix: Vec<Sortie>,
        partages: Vec<Sortie>,
        sons: Lecture,
        commun: Arc<Commun>,
    ) -> Self {
        let lecteurs = |files: Vec<Sortie>| {
            files.into_iter().map(|file| LecteurVoix::new(file, RESERVE)).collect()
        };
        Self {
            voix: lecteurs(voix),
            partages: lecteurs(partages),
            sons,
            commun,
            gain_voix: 0.0,
            gain_sons: 0.0,
            gain_partages: 0.0,
            limiteur: Limiteur::default(),
            copie: None,
            tampon: vec![0.0; 2 * BLOC],
            melange: vec![0.0; BLOC],
        }
    }

    /// Remplit des trames stéréo. Appelé par le fil audio.
    pub fn remplir(&mut self, sortie: &mut [f32], ns: i64) {
        self.sons.prendre_demandes();
        let ouvert = if self.commun.sourdine.load(Relaxed) { 0.0 } else { 1.0 };
        for morceau in sortie.chunks_mut(2 * BLOC) {
            let trames = morceau.len() / 2;
            let (voix, melange) = (&mut self.tampon[..trames], &mut self.melange[..trames]);
            melange.fill(0.0);
            let gain = ouvert * self.commun.volume_voix.lire();
            let gain = Rampe::vers(&mut self.gain_voix, gain, trames);
            for lecteur in &mut self.voix {
                if lecteur.rendre(voix, ns) {
                    for ((y, x), g) in melange.iter_mut().zip(&*voix).zip(gain.clone()) {
                        *y += g * x;
                    }
                }
            }
            let gain = ouvert * self.commun.volume_sons.lire();
            for (trame, x) in morceau.as_chunks_mut::<2>().0.iter_mut().zip(&*melange) {
                trame.fill(*x);
            }
            self.sons.ajouter(morceau, Rampe::vers(&mut self.gain_sons, gain, trames));
            let gain = ouvert * self.commun.volume_partages.lire();
            let gain = Rampe::vers(&mut self.gain_partages, gain, trames);
            let partage = &mut self.tampon[..2 * trames];
            for lecteur in &mut self.partages {
                if lecteur.rendre(partage, ns) {
                    let trames = partage.as_chunks::<2>().0.iter().zip(gain.clone());
                    for (y, (x, g)) in morceau.as_chunks_mut::<2>().0.iter_mut().zip(trames) {
                        y[0] += g * x[0];
                        y[1] += g * x[1];
                    }
                }
            }
            for trame in morceau.as_chunks_mut::<2>().0 {
                self.limiteur.passer(trame);
            }
        }
        if let Some(copie) = &mut self.copie {
            copie.deposer(sortie, ns);
        }
    }
}
