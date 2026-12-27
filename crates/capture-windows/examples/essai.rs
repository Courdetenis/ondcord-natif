//! Essai sur un vrai Windows 11, étape par étape : capture encodée, son, webcam, touche,
//! notification. Écrit `essai.h264` et `essai.wav` dans le dossier courant. N'envoie rien.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    essai::lancer();
}

#[cfg(windows)]
mod essai {
    use media_api::*;
    use std::{
        error::Error,
        fs::File,
        io::Write,
        sync::mpsc::{self, RecvTimeoutError},
        thread::sleep,
        time::{Duration, Instant},
    };

    type Etape = fn() -> Result<(), Box<dyn Error>>;

    pub fn lancer() {
        let etapes: [(&str, Etape); 5] = [
            ("Écran principal et son du PC pendant 10 s", partage),
            ("Aperçu de chaque fenêtre", apercus),
            ("Webcam pendant 3 s", webcam),
            ("Touche F8 pendant 10 s : appuie, tiens, relâche", touche),
            ("Notification à voir en bas à droite : affichée, remplacée, retirée", notification),
        ];
        for (n, (nom, etape)) in etapes.into_iter().enumerate() {
            println!("\n{}. {nom}", n + 1);
            match etape() {
                Ok(()) => println!("   fini"),
                Err(e) => println!("   RATÉ : {e}"),
            }
        }
    }

    fn partage() -> Result<(), Box<dyn Error>> {
        let mut capture = capture_windows::capture_ecran();
        let ecran = capture.lister()?.into_iter().next().ok_or("aucun écran")?;
        let mut encodeur = capture_windows::encodeur()?;
        println!("   encodeur : {}", encodeur.infos().nom);

        let (envoi, sons) = mpsc::channel();
        let mut son = capture_windows::capture_son();
        let depart = son.demarrer(
            ModeSon::ToutSaufOndCord,
            Box::new(move |bloc| drop(envoi.send(bloc.to_vec()))),
        );
        if let Err(e) = depart {
            println!("   son RATÉ : {e}");
        }

        let (envoi, images) = mpsc::channel();
        let reglages = ReglagesCapture {
            source: Some(ecran.id.clone()),
            largeur_max: 1920,
            hauteur_max: 1080,
            images_par_seconde: 60,
            curseur: true,
            en_memoire: false,
        };
        capture.demarrer(reglages, Box::new(move |e| drop(envoi.send(e))))?;
        let mut fichier = File::create("essai.h264")?;
        let (mut taille, mut temps, mut octets) = ((0, 0), vec![], 0);
        let (mut captees, mut cles, mut sans_sortie) = (0, 0, 0);
        let debut = Instant::now();
        while debut.elapsed() < Duration::from_secs(10) {
            let mut image = match images.recv_timeout(Duration::from_millis(200)) {
                Ok(EvenementCapture::Image(image)) => image,
                Ok(EvenementCapture::Terminee) => return Err("capture arrêtée".into()),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(e) => return Err(e.into()),
            };
            captees += 1;
            // Comme `video` : seule la dernière image compte.
            while let Ok(EvenementCapture::Image(suivante)) = images.try_recv() {
                captees += 1;
                image = suivante;
            }
            if taille != (image.largeur, image.hauteur) {
                taille = (image.largeur, image.hauteur);
                encodeur.configurer(ReglagesEncodage {
                    largeur: taille.0,
                    hauteur: taille.1,
                    images_par_seconde: 60,
                    debit_bits_s: 8_000_000,
                })?;
            }
            if captees % 120 == 0 {
                encodeur.demander_image_cle();
            }
            let depart = Instant::now();
            let Some(encodee) = encodeur.encoder(&image)? else {
                sans_sortie += 1;
                continue;
            };
            temps.push(depart.elapsed());
            octets += encodee.donnees.len();
            cles += u32::from(encodee.cle);
            fichier.write_all(&encodee.donnees)?;
        }
        let apercu = capture.apercu(&ecran.id)?;
        capture.arreter();
        son.arreter();
        temps.sort_unstable();
        println!(
            "   {} x {} : {captees} captées, {} encodées dont {cles} clés, {sans_sortie} appels sans \
             sortie, {:.1} Mb/s",
            taille.0,
            taille.1,
            temps.len(),
            octets as f64 * 8.0 / 10e6
        );
        println!(
            "   conversion et encodage : médiane {:?}, 95 % sous {:?}, pire {:?}",
            temps.get(temps.len() / 2),
            temps.get(temps.len() * 95 / 100),
            temps.last()
        );
        println!("   aperçu pendant la capture : {} x {}", apercu.largeur, apercu.hauteur);

        let sons: Vec<f32> = sons.try_iter().flatten().collect();
        let crete = sons.iter().fold(0.0f32, |c, v| c.max(v.abs()));
        println!("   son : {:.1} s, crête {crete:.3}", sons.len() as f32 / 96_000.0);
        ecrire_wav(&sons)?;
        Ok(())
    }

    /// 48 kHz, stéréo, virgule flottante de 32 bits.
    fn ecrire_wav(sons: &[f32]) -> std::io::Result<()> {
        let octets = size_of_val(sons) as u32;
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + octets).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([3u16, 2].map(u16::to_le_bytes).concat());
        wav.extend([48_000u32, 48_000 * 8].map(u32::to_le_bytes).concat());
        wav.extend([8u16, 32].map(u16::to_le_bytes).concat());
        wav.extend(b"data");
        wav.extend(octets.to_le_bytes());
        wav.extend(sons.iter().flat_map(|v| v.to_le_bytes()));
        std::fs::write("essai.wav", wav)
    }

    fn apercus() -> Result<(), Box<dyn Error>> {
        let capture = capture_windows::capture_ecran();
        for source in capture.lister()? {
            let debut = Instant::now();
            match capture.apercu(&source.id) {
                Ok(i) => println!(
                    "   {} x {} en {:?} : {}",
                    i.largeur,
                    i.hauteur,
                    debut.elapsed(),
                    source.nom
                ),
                Err(e) => println!("   sans aperçu ({e}) : {}", source.nom),
            }
        }
        Ok(())
    }

    fn webcam() -> Result<(), Box<dyn Error>> {
        let mut webcam = capture_windows::webcam();
        for camera in webcam.lister()? {
            println!("   caméra : {}", camera.nom);
        }
        let (envoi, images) = mpsc::channel();
        let debut = Instant::now();
        webcam.demarrer(None, Box::new(move |e| drop(envoi.send(e))))?;
        println!("   première image en {:?}", debut.elapsed());
        sleep(Duration::from_secs(3));
        webcam.arreter();
        println!("   le voyant doit être éteint");
        let images: Vec<_> = images.try_iter().collect();
        println!("   {} images, dernière : {:?}", images.len(), images.last());
        Ok(())
    }

    fn touche() -> Result<(), Box<dyn Error>> {
        let mut raccourcis = capture_windows::raccourcis();
        let f8 =
            Raccourci { id: "parler".into(), description: "Parler".into(), touches: "f8".into() };
        raccourcis.enregistrer(vec![f8], Box::new(|id, etat| println!("   {id} : {etat:?}")))?;
        sleep(Duration::from_secs(10));
        Ok(())
    }

    fn notification() -> Result<(), Box<dyn Error>> {
        let mut notifications = capture_windows::notifications();
        for corps in ["Premier message", "Ce texte remplace le premier"] {
            notifications.afficher(Notification {
                cle: "essai".into(),
                titre: "Essai d'OndCord".into(),
                corps: corps.into(),
            })?;
            sleep(Duration::from_secs(4));
        }
        notifications.retirer("essai");
        sleep(Duration::from_secs(1));
        println!("   seul l'écran fait foi : une erreur d'affichage n'arrive pas jusqu'ici");
        Ok(())
    }
}
