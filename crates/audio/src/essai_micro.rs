//! Le micro et la sortie sans appel : la même chaîne et le même mixage, sans salon.

use crate::chaine::{BLOC, CADENCE, maintenant};
use crate::mixage::{self, Mixage, Sons};
use crate::natif::{self, Role};
use crate::traitement::{self, Commandes};
use crate::{Commun, panne, peripheriques};
use media_api::{ErreurMedia, NiveauxMicro, OuvertureMicro, ReglagesAudio, Resultat};
use std::sync::atomic::{AtomicI16, AtomicI64, AtomicUsize, Ordering::*};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Ce que rejoue [`EssaiMicro::reecouter`].
const GARDE: usize = 5 * CADENCE;

/// Essai du micro et de la sortie sans appel. Le lâcher rend les appareils.
pub struct EssaiMicro {
    commun: Arc<Commun>,
    memoire: Arc<Memoire>,
    /// Jamais pris par le fil audio.
    sons: Mutex<Sons>,
    /// Lâché, il arrête les fils.
    _commandes: Commandes,
}

impl Drop for EssaiMicro {
    fn drop(&mut self) {
        self.commun.termine.store(true, Relaxed);
    }
}

impl EssaiMicro {
    /// Peut prendre quelques dizaines de millisecondes. `Introuvable` : aucun micro. `Refuse` :
    /// Windows bloque le micro.
    pub fn demarrer(mut reglages: ReglagesAudio) -> Resultat<EssaiMicro> {
        // Aucune touche à appuyer ici.
        reglages.ouverture = OuvertureMicro::Voix;
        if peripheriques()?.micros.is_empty() {
            return Err(ErreurMedia::Introuvable);
        }
        // Windows ne dit qu'à l'ouverture que le micro est refusé.
        let micro = natif::resoudre(false, &reglages.micro);
        drop(natif::ouvrir(Role::Micro(Box::new(|_, _| {})), micro).map_err(|erreur| {
            if natif::refus(&erreur) { ErreurMedia::Refuse } else { panne(erreur) }
        })?);
        let commun = Arc::new(Commun::default());
        commun.regler(&reglages);
        let memoire = Arc::new(Memoire::new());
        let (sons, lecture) = mixage::sons();
        let (commandes, ordres) = traitement::commandes(&reglages);
        let mixage = Mixage::new(vec![], vec![], lecture, commun.clone());
        let garder = {
            let memoire = memoire.clone();
            move |bloc: &[i16; BLOC]| memoire.garder(bloc, maintenant())
        };
        let (absence, _) = tokio::sync::mpsc::unbounded_channel();
        traitement::lancer(ordres, mixage, &commun, absence, garder)
            .map_err(ErreurMedia::Systeme)?;
        Ok(EssaiMicro { commun, memoire, sons: Mutex::new(sons), _commandes: commandes })
    }

    pub fn niveaux(&self) -> NiveauxMicro {
        self.commun.niveaux()
    }

    /// Rejoue les cinq dernières secondes captées, comme les autres les entendraient. Sans effet
    /// pendant une réécoute ; ce que le micro capte alors n'est pas gardé, on peut donc réécouter
    /// plusieurs fois le même passage.
    pub fn reecouter(&self) {
        if let Some(son) = self.memoire.lire(maintenant()) {
            self.sons.lock().unwrap_or_else(PoisonError::into_inner).jouer(son);
        }
    }
}

/// Les dernières secondes du micro, sans verrou ni allocation côté traitement.
struct Memoire {
    /// Un bloc de plus que lu : celui que le fil de traitement écrit peut-être.
    trames: Box<[AtomicI16]>,
    ecrites: AtomicUsize,
    /// Rien n'est gardé avant cet instant.
    pause: AtomicI64,
}

impl Memoire {
    fn new() -> Self {
        Self {
            trames: (0..GARDE + BLOC).map(|_| AtomicI16::new(0)).collect(),
            ecrites: AtomicUsize::new(0),
            pause: AtomicI64::new(i64::MIN),
        }
    }

    fn garder(&self, bloc: &[i16; BLOC], ns: i64) {
        if ns < self.pause.load(Acquire) {
            return;
        }
        let debut = self.ecrites.load(Relaxed);
        for (k, x) in bloc.iter().enumerate() {
            self.trames[(debut + k) % self.trames.len()].store(*x, Relaxed);
        }
        self.ecrites.store(debut + BLOC, Release);
    }

    /// `None` : rien à rejouer, ou déjà en train.
    fn lire(&self, ns: i64) -> Option<Arc<[f32]>> {
        let ecrites = self.ecrites.load(Acquire);
        let n = ecrites.min(GARDE);
        if n == 0 || ns < self.pause.load(Relaxed) {
            return None;
        }
        // Le temps de tout rejouer, et de laisser la carte son finir.
        let duree = n as i64 * 1_000_000_000 / CADENCE as i64 + 200_000_000;
        self.pause.store(ns + duree, Release);
        let trame = |k: usize| self.trames[k % self.trames.len()].load(Relaxed) as f32 / 32768.0;
        Some((ecrites - n..ecrites).map(trame).collect())
    }
}

/// Joue un son dans la sortie choisie, hors appel. Rend la main une fois la sortie ouverte ; plusieurs
/// sons se superposent. `volume` : de 0 à 2.
pub fn jouer_hors_appel(
    sortie: Option<String>,
    echantillons: Arc<[f32]>,
    volume: f32,
) -> Resultat<()> {
    let limite = Duration::from_secs_f32(echantillons.len() as f32 / CADENCE as f32 + 5.0);
    let commun = Arc::new(Commun::default());
    commun.volume_sons.ecrire(volume.clamp(0.0, 2.0));
    let (mut sons, lecture) = mixage::sons();
    sons.jouer(echantillons);
    let mut mixage = Mixage::new(vec![], vec![], lecture, commun);
    let role = Role::Sortie(Box::new(move |trames, ns| mixage.remplir(trames, ns)));
    let flux = natif::ouvrir(role, natif::resoudre(true, &sortie)).map_err(panne)?;
    let attendre = move || {
        let depart = Instant::now();
        while !sons.un_fini() && flux.vivant() && depart.elapsed() < limite {
            std::thread::sleep(Duration::from_millis(50));
        }
        // Le temps que la carte son joue ce qu'elle a déjà reçu.
        std::thread::sleep(Duration::from_millis(200));
        drop(flux);
    };
    let fil = std::thread::Builder::new().name("ondcord-apercu".into()).spawn(attendre);
    fil.map(drop).map_err(|erreur| ErreurMedia::Systeme(erreur.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_reecoute_rend_les_cinq_dernieres_secondes_et_se_repete() {
        let memoire = Memoire::new();
        assert!(memoire.lire(0).is_none());
        let bloc = |rang: usize| [rang as i16; BLOC];
        // Sept secondes : les deux premières sont oubliées.
        for rang in 0..700 {
            memoire.garder(&bloc(rang), rang as i64 * 10_000_000);
        }
        let fin = 7_000_000_000;
        let son = memoire.lire(fin).unwrap();
        assert_eq!(son.len(), GARDE);
        assert_eq!((son[0], son[GARDE - 1]), (200.0 / 32768.0, 699.0 / 32768.0));
        assert!(son.is_sorted());
        // Pendant la réécoute : ni deuxième lecture, ni enregistrement.
        assert!(memoire.lire(fin + 5_000_000_000).is_none());
        memoire.garder(&bloc(1000), fin + 5_000_000_000);
        assert_eq!(memoire.lire(fin + 5_200_000_000).unwrap(), son);
    }
}
