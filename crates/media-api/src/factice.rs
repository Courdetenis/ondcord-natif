//! Implémentations sans matériel, pour l'interface et les tests.

use crate::*;
use std::{
    f32::consts::TAU,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// Répète une action à intervalle fixe jusqu'à sa destruction.
struct Boucle {
    arret: Arc<AtomicBool>,
    fil: Option<JoinHandle<()>>,
}

impl Boucle {
    fn lancer(intervalle: Duration, mut action: impl FnMut(u32) + Send + 'static) -> Self {
        let arret = Arc::new(AtomicBool::new(false));
        let stop = arret.clone();
        let fil = thread::spawn(move || {
            let debut = Instant::now();
            let mut tour = 0u32;
            while !stop.load(Ordering::Relaxed) {
                action(tour);
                tour += 1;
                // Calé sur le départ : le retard d'un tour ne s'ajoute pas aux suivants.
                thread::sleep(
                    (debut + intervalle * tour).saturating_duration_since(Instant::now()),
                );
            }
        });
        Self { arret, fil: Some(fil) }
    }
}

impl Drop for Boucle {
    fn drop(&mut self) {
        self.arret.store(true, Ordering::Relaxed);
        if let Some(fil) = self.fil.take() {
            let _ = fil.join();
        }
    }
}

/// Dégradé qui défile, avec une barre blanche.
pub fn image_test(largeur: u32, hauteur: u32, tour: u32, horodatage_us: i64) -> ImageVideo {
    let (l, h) = (largeur as usize, hauteur as usize);
    let barre = (tour as usize * 8) % l.max(1);
    let mut y = vec![0; l * h];
    for (ligne, pixels) in y.chunks_exact_mut(l.max(1)).enumerate() {
        pixels.fill(16 + ((ligne + tour as usize) % 200) as u8);
        pixels[barre..(barre + 16).min(l)].fill(235);
    }
    ImageVideo {
        largeur,
        hauteur,
        horodatage_us,
        contenu: ContenuImage::Nv12(Arc::new(Nv12 {
            y,
            pas_y: largeur,
            uv: vec![128; l * h.div_ceil(2)],
            pas_uv: largeur,
        })),
        garde: None,
    }
}

#[derive(Default)]
pub struct CaptureEcranFactice(Option<Boucle>);

impl CaptureEcran for CaptureEcranFactice {
    fn choix_source(&self) -> ChoixSource {
        ChoixSource::Application
    }

    fn lister(&self) -> Resultat<Vec<SourceEcran>> {
        let source =
            |id: &str, nom: &str, genre| SourceEcran { id: id.into(), nom: nom.into(), genre };
        Ok(vec![
            source("ecran", "Écran entier", GenreSource::Ecran),
            source("fenetre", "Fenêtre de test", GenreSource::Fenetre { processus: None }),
        ])
    }

    fn apercu(&self, _source: &str) -> Resultat<ImageVideo> {
        Ok(image_test(320, 180, 0, 0))
    }

    fn demarrer(
        &mut self,
        reglages: ReglagesCapture,
        mut recepteur: RecepteurImages,
    ) -> Resultat<SourceEcran> {
        self.arreter();
        let voulue = reglages.source.as_deref().unwrap_or("ecran");
        let source =
            self.lister()?.into_iter().find(|s| s.id == voulue).ok_or(ErreurMedia::Introuvable)?;
        let debut = Instant::now();
        let intervalle = Duration::from_secs(1) / reglages.images_par_seconde.max(1);
        self.0 = Some(Boucle::lancer(intervalle, move |tour| {
            let horodatage = debut.elapsed().as_micros() as i64;
            let image = image_test(reglages.largeur_max, reglages.hauteur_max, tour, horodatage);
            recepteur(EvenementCapture::Image(image));
        }));
        Ok(source)
    }

    fn arreter(&mut self) {
        self.0 = None;
    }
}

/// La à 440 Hz.
#[derive(Default)]
pub struct CaptureSonFactice(Option<Boucle>);

impl CaptureSonSysteme for CaptureSonFactice {
    fn demarrer(&mut self, _mode: ModeSon, mut recepteur: RecepteurSon) -> Resultat<()> {
        self.arreter();
        let mut phase = 0.0f32;
        self.0 = Some(Boucle::lancer(Duration::from_millis(10), move |_| {
            let mut bloc = [0.0; 960];
            for paire in bloc.as_chunks_mut::<2>().0 {
                paire.fill((phase * TAU).sin() * 0.1);
                phase = (phase + 440.0 / 48_000.0).fract();
            }
            recepteur(&bloc);
        }));
        Ok(())
    }

    fn arreter(&mut self) {
        self.0 = None;
    }
}

/// Rend des octets sans valeur H.264 : pour tester l'enchaînement, pas le décodage.
#[derive(Default)]
pub struct EncodeurFactice {
    reglages: Option<ReglagesEncodage>,
    cle_demandee: bool,
}

impl Encodeur for EncodeurFactice {
    fn infos(&self) -> InfosEncodeur {
        InfosEncodeur { nom: "Factice".into(), materiel: false }
    }

    fn configurer(&mut self, reglages: ReglagesEncodage) -> Resultat<()> {
        self.reglages = Some(reglages);
        self.cle_demandee = true;
        Ok(())
    }

    fn encoder(&mut self, image: &ImageVideo) -> Resultat<Option<ImageEncodee>> {
        let r =
            self.reglages.ok_or_else(|| ErreurMedia::Systeme("encodeur non configuré".into()))?;
        let octets = r.debit_bits_s / 8 / r.images_par_seconde.max(1);
        Ok(Some(ImageEncodee {
            donnees: vec![0; octets as usize],
            horodatage_us: image.horodatage_us,
            cle: std::mem::take(&mut self.cle_demandee),
        }))
    }

    fn demander_image_cle(&mut self) {
        self.cle_demandee = true;
    }

    fn changer_debit(&mut self, bits_s: u32) -> Resultat<()> {
        if let Some(r) = &mut self.reglages {
            r.debit_bits_s = bits_s;
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct SurfaceFactice {
    visible: bool,
    mesures: MesuresRendu,
}

impl SurfaceVideo for SurfaceFactice {
    fn placer(&mut self, zone: Option<ZoneVideo>) {
        self.visible = zone.is_some();
    }

    fn presenter(&mut self, _image: ImageVideo) {
        if self.visible {
            self.mesures.images_affichees += 1;
        }
    }

    fn mesures(&self) -> MesuresRendu {
        self.mesures
    }
}

/// Le micro et les personnes distantes « parlent » par vagues de quelques secondes.
pub struct MoteurAudioFactice {
    debut: Instant,
    reglages: ReglagesAudio,
    coupe: bool,
    touche: bool,
}

impl Default for MoteurAudioFactice {
    fn default() -> Self {
        Self {
            debut: Instant::now(),
            reglages: ReglagesAudio::default(),
            coupe: false,
            touche: false,
        }
    }
}

impl MoteurAudioFactice {
    fn vague(&self, decalage: f32) -> f32 {
        let t = self.debut.elapsed().as_secs_f32() + decalage;
        ((t * 0.8).sin() * (0.7 + 0.3 * (t * 9.0).sin())).max(0.0)
    }
}

impl MoteurAudio for MoteurAudioFactice {
    fn peripheriques(&self) -> Resultat<Peripheriques> {
        let un = |id: &str, nom: &str| {
            vec![Peripherique { id: id.into(), nom: nom.into(), par_defaut: true }]
        };
        Ok(Peripheriques {
            micros: un("micro", "Micro de test"),
            sorties: un("sortie", "Sortie de test"),
        })
    }

    fn regler(&mut self, reglages: ReglagesAudio) -> Resultat<()> {
        self.reglages = reglages;
        Ok(())
    }

    fn couper_micro(&mut self, coupe: bool) {
        self.coupe = coupe;
    }

    fn sourdine(&mut self, _active: bool) {}

    fn touche_parler(&mut self, appuyee: bool) {
        self.touche = appuyee;
    }

    fn volume(&mut self, _canal: Canal, _volume: f32) {}

    fn niveaux_micro(&self) -> NiveauxMicro {
        let capte = (self.vague(0.0) * self.reglages.niveau_micro).min(1.0);
        let ouvert = !self.coupe
            && match self.reglages.ouverture {
                OuvertureMicro::Voix => capte > 0.05,
                OuvertureMicro::Touche => self.touche,
            };
        NiveauxMicro { capte, envoye: if ouvert { capte } else { 0.0 }, parle: ouvert }
    }

    fn niveau_personne(&self, utilisateur: i64) -> f32 {
        self.vague((utilisateur % 100) as f32 * 1.7)
    }

    fn jouer_son(&mut self, _echantillons: Arc<[f32]>) {}
    fn jouer_son_stereo(&mut self, _echantillons: Arc<[f32]>) {}
}

/// Accepte tout, ne déclenche rien.
#[derive(Default)]
pub struct RaccourcisFactices;

impl RaccourcisGlobaux for RaccourcisFactices {
    fn enregistrer(
        &mut self,
        _raccourcis: Vec<Raccourci>,
        _recepteur: RecepteurTouches,
    ) -> Resultat<()> {
        Ok(())
    }
}

/// Garde les notifications affichées, pour les vérifier dans un test.
#[derive(Default)]
pub struct NotificationsFactices(pub Vec<Notification>);

impl Notifications for NotificationsFactices {
    fn sur_clic(&mut self, _: RecepteurClics) {}

    fn afficher(&mut self, notification: Notification) -> Resultat<()> {
        self.retirer(&notification.cle);
        self.0.push(notification);
        Ok(())
    }

    fn retirer(&mut self, cle: &str) {
        self.0.retain(|n| n.cle != cle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn de_la_capture_a_l_encodage() {
        let (tx, rx) = mpsc::channel();
        let mut capture = CaptureEcranFactice::default();
        let reglages = ReglagesCapture {
            source: Some("fenetre".into()),
            largeur_max: 64,
            hauteur_max: 36,
            images_par_seconde: 100,
            curseur: true,
            en_memoire: true,
        };
        capture.demarrer(reglages, Box::new(move |e| drop(tx.send(e)))).unwrap();

        let mut encodeur = EncodeurFactice::default();
        let r = ReglagesEncodage {
            largeur: 64,
            hauteur: 36,
            images_par_seconde: 100,
            debit_bits_s: 80_000,
        };
        encodeur.configurer(r).unwrap();
        let mut cles = vec![];
        for _ in 0..3 {
            let Ok(EvenementCapture::Image(image)) = rx.recv_timeout(Duration::from_secs(5)) else {
                panic!("aucune image");
            };
            let encodee = encodeur.encoder(&image).unwrap().unwrap();
            assert_eq!(encodee.donnees.len(), 100);
            cles.push(encodee.cle);
        }
        assert_eq!(cles, [true, false, false]);

        capture.arreter();
        while rx.try_recv().is_ok() {}
        assert_eq!(rx.try_recv().unwrap_err(), mpsc::TryRecvError::Disconnected);
    }

    #[test]
    fn micro_coupe_rien_n_est_envoye() {
        let mut moteur = MoteurAudioFactice::default();
        moteur.couper_micro(true);
        let niveaux = moteur.niveaux_micro();
        assert_eq!((niveaux.envoye, niveaux.parle), (0.0, false));
    }
}
