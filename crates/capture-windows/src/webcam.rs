//! Webcam par le lecteur de Media Foundation, en NV12, 720p à 30 images par seconde au plus.

use crate::{
    calcul::{Cadence, zone},
    conversion::depuis_lignes,
    encodeur::{chaine, lire_echantillon, paire, prendre_tableau},
    systeme::{erreur, horloge, preparer_mf},
};
use anyhow::{Context, Result, bail};
use media_api::{
    CaptureWebcam, ContenuImage, ErreurMedia, EvenementCapture, ImageVideo, RecepteurImages,
    Resultat, Webcam,
};
use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use windows::{
    Win32::{Foundation::ERROR_SHARING_VIOLATION, Media::MediaFoundation::*},
    core::{HRESULT, Interface, Ref, implement},
};

const TAILLE_MAX: (u32, u32) = (1280, 720);
const FLUX: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
/// Une caméra met parfois deux secondes à s'allumer. Muette plus longtemps, elle est perdue.
const SILENCE: Duration = Duration::from_secs(5);

fn cameras() -> Result<Vec<(IMFActivate, Webcam)>> {
    preparer_mf()?;
    let (mut attributs, mut tableau, mut nombre) = (None, std::ptr::null_mut(), 0);
    // SAFETY: sorties locales. Windows rend un tableau de `nombre` interfaces, confié à
    // `prendre_tableau`.
    let activations = unsafe {
        MFCreateAttributes(&mut attributs, 1).context("MFCreateAttributes")?;
        let attributs = attributs.context("MFCreateAttributes n'a rien rendu")?;
        attributs.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )?;
        MFEnumDeviceSources(&attributs, &mut tableau, &mut nombre)
            .context("MFEnumDeviceSources")?;
        prendre_tableau(tableau, nombre)
    };
    Ok(activations
        .into_iter()
        .filter_map(|a| {
            let id = chaine(&a, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK)?;
            let nom = chaine(&a, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME);
            Some((a, Webcam { id, nom: nom.unwrap_or_else(|| "Caméra".into()) }))
        })
        .collect())
}

enum Message {
    /// Rien quand la caméra n'avait pas d'image à donner.
    Image(Option<Echantillon>),
    /// Débranchée, prise par une autre application ou en panne.
    Perdue(windows::core::Error),
    Arret,
}

struct Echantillon(IMFSample);

// SAFETY: un échantillon de Media Foundation est libre de fil dans le MTA, gardé ouvert par
// `preparer_com`.
unsafe impl Send for Echantillon {}

#[implement(IMFSourceReaderCallback)]
struct Rappel(Sender<Message>);

impl IMFSourceReaderCallback_Impl for Rappel_Impl {
    fn OnReadSample(
        &self,
        etat: HRESULT,
        _flux: u32,
        drapeaux: u32,
        _instant: i64,
        echantillon: Ref<IMFSample>,
    ) -> windows::core::Result<()> {
        let fini = (MF_SOURCE_READERF_ERROR.0 | MF_SOURCE_READERF_ENDOFSTREAM.0) as u32;
        let message = match etat.ok() {
            Err(e) => Message::Perdue(e),
            Ok(()) if drapeaux & fini != 0 => {
                Message::Perdue(MF_E_VIDEO_RECORDING_DEVICE_INVALIDATED.into())
            }
            Ok(()) => Message::Image(echantillon.cloned().map(Echantillon)),
        };
        // Échoue seulement quand la capture s'arrête.
        let _ = self.0.send(message);
        Ok(())
    }

    fn OnFlush(&self, _flux: u32) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnEvent(&self, _flux: u32, _evenement: Ref<IMFMediaEvent>) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Caméra allumée. La lâcher éteint son voyant.
struct Camera {
    activation: IMFActivate,
    source: IMFMediaSource,
    lecteur: Option<IMFSourceReader>,
    /// Taille des images rendues.
    taille: (u32, u32),
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.lecteur = None;
        // SAFETY: les interfaces sont valides et ne servent plus.
        unsafe {
            let _ = self.source.Shutdown();
            let _ = self.activation.ShutdownObject();
        }
    }
}

impl Camera {
    fn allumer(id: Option<&str>, envoi: Sender<Message>) -> Result<Self> {
        let (activation, _) = cameras()?
            .into_iter()
            .find(|(_, webcam)| id.is_none_or(|id| webcam.id == id))
            .ok_or(ErreurMedia::Introuvable)?;
        // SAFETY: l'activation vient de MFEnumDeviceSources.
        let source = unsafe { activation.ActivateObject() }.context("ActivateObject")?;
        let mut camera = Self { activation, source, lecteur: None, taille: (0, 0) };
        let rappel: IMFSourceReaderCallback = Rappel(envoi).into();
        let mut attributs = None;
        // SAFETY: les interfaces sont valides, la sortie est locale.
        let lecteur = unsafe {
            MFCreateAttributes(&mut attributs, 2).context("MFCreateAttributes")?;
            let attributs = attributs.context("MFCreateAttributes n'a rien rendu")?;
            attributs.SetUnknown(&MF_SOURCE_READER_ASYNC_CALLBACK, &rappel)?;
            // Décode le MJPEG, passe en NV12 et réduit.
            attributs.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            MFCreateSourceReaderFromMediaSource(&camera.source, &attributs)
                .context("MFCreateSourceReaderFromMediaSource")?
        };
        camera.taille = regler(&lecteur)?;
        camera.lecteur = Some(lecteur);
        Ok(camera)
    }

    /// Demande une image, qui arrivera par [`Rappel`].
    fn demander(&self) -> Result<()> {
        let lecteur = self.lecteur.as_ref().context("lecteur absent")?;
        // SAFETY: en mode asynchrone, toutes les sorties doivent être nulles.
        unsafe { lecteur.ReadSample(FLUX, 0, None, None, None, None) }.context("ReadSample")
    }
}

/// Mode proposé par la caméra.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Mode {
    largeur: u32,
    hauteur: u32,
    images_par_seconde: f32,
}

fn lire_mode(t: &IMFMediaType) -> windows::core::Result<Mode> {
    // SAFETY: le type est valide, les clés sont constantes.
    let (taille, cadence) =
        unsafe { (t.GetUINT64(&MF_MT_FRAME_SIZE)?, t.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(0)) };
    let images_par_seconde = (cadence >> 32) as f32 / (cadence as u32).max(1) as f32;
    Ok(Mode { largeur: (taille >> 32) as u32, hauteur: taille as u32, images_par_seconde })
}

/// Fluide d'abord, puis le plus grand qui tient en 720p, puis le plus proche de 30 images par
/// seconde. Beaucoup de caméras ne donnent le 720p sans compression qu'à 10 images par seconde.
fn choisir(modes: &[Mode]) -> Option<usize> {
    let note = |m: &Mode| {
        let tient = m.largeur <= TAILLE_MAX.0 && m.hauteur <= TAILLE_MAX.1;
        let surface = i64::from(m.largeur) * i64::from(m.hauteur);
        let ecart = ((m.images_par_seconde - 30.0).abs() * 10.0) as i64;
        (m.images_par_seconde >= 24.0, tient, if tient { surface } else { -surface }, -ecart)
    };
    // À égalité, `max_by_key` garde le dernier : retournée, la liste donne le préféré du pilote.
    modes.iter().enumerate().rev().max_by_key(|(_, m)| note(m)).map(|(n, _)| n)
}

/// Choisit le mode de la caméra et la sortie NV12. Rend la taille des images.
fn regler(lecteur: &IMFSourceReader) -> Result<(u32, u32)> {
    // SAFETY: un indice trop grand rend une erreur, qui termine la liste.
    let types: Vec<_> = (0..)
        .map_while(|n| unsafe { lecteur.GetNativeMediaType(FLUX, n) }.ok())
        .filter_map(|t| Some((lire_mode(&t).ok().filter(|m| m.largeur * m.hauteur > 0)?, t)))
        .collect();
    let modes: Vec<Mode> = types.iter().map(|(m, _)| *m).collect();
    let (mode, natif) = &types[choisir(&modes).context("la caméra ne propose aucune image")?];
    let taille = if mode.largeur <= TAILLE_MAX.0 && mode.hauteur <= TAILLE_MAX.1 {
        (mode.largeur & !1, mode.hauteur & !1)
    } else {
        let z = zone((mode.largeur, mode.hauteur), TAILLE_MAX);
        (z.largeur, z.hauteur)
    };
    // SAFETY: les types sont valides et vivent pendant les appels.
    unsafe {
        let choix: IMFSourceReaderEx = lecteur.cast().context("IMFSourceReaderEx")?;
        choix.SetNativeMediaType(FLUX, natif).context("SetNativeMediaType")?;
        let sortie = MFCreateMediaType().context("MFCreateMediaType")?;
        sortie.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        sortie.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        sortie.SetUINT64(&MF_MT_FRAME_SIZE, paire(taille.0, taille.1))?;
        lecteur.SetCurrentMediaType(FLUX, None, &sortie).context("SetCurrentMediaType NV12")?;
        let obtenu = lire_mode(&lecteur.GetCurrentMediaType(FLUX).context("GetCurrentMediaType")?)?;
        Ok((obtenu.largeur, obtenu.hauteur))
    }
}

struct EnCours {
    envoi: Sender<Message>,
    fil: Option<JoinHandle<()>>,
}

impl Drop for EnCours {
    fn drop(&mut self) {
        let _ = self.envoi.send(Message::Arret);
        if let Some(fil) = self.fil.take() {
            let _ = fil.join();
        }
    }
}

#[derive(Default)]
pub struct Capture(Option<EnCours>);

impl CaptureWebcam for Capture {
    fn lister(&self) -> Resultat<Vec<Webcam>> {
        Ok(cameras().map_err(erreur)?.into_iter().map(|(_, webcam)| webcam).collect())
    }

    fn demarrer(&mut self, webcam: Option<String>, recepteur: RecepteurImages) -> Resultat<()> {
        self.arreter();
        self.0 = Some(demarrer(webcam, recepteur).map_err(expliquer)?);
        Ok(())
    }

    fn arreter(&mut self) {
        self.0 = None;
    }
}

fn expliquer(e: anyhow::Error) -> ErreurMedia {
    let prise = [
        MF_E_HW_MFT_FAILED_START_STREAMING,
        MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED,
        ERROR_SHARING_VIOLATION.to_hresult(),
    ];
    match e.downcast_ref::<windows::core::Error>() {
        Some(w) if prise.contains(&w.code()) => {
            ErreurMedia::Systeme("la caméra est déjà utilisée par une autre application".into())
        }
        _ => erreur(e),
    }
}

/// Rend la main à la première image : c'est là qu'une caméra déjà prise ou interdite le dit.
fn demarrer(webcam: Option<String>, mut recepteur: RecepteurImages) -> Result<EnCours> {
    let (envoi, reception) = mpsc::channel();
    let (pret, attente) = mpsc::channel();
    let rappel = envoi.clone();
    // La caméra naît et meurt sur ce fil.
    let fil = thread::Builder::new()
        .name("webcam".into())
        .spawn(move || {
            let mut allumee = false;
            let fin = Camera::allumer(webcam.as_deref(), rappel).and_then(|camera| {
                filmer(&camera, &reception, |image| {
                    if !allumee {
                        allumee = true;
                        let _ = pret.send(Ok(()));
                    }
                    recepteur(EvenementCapture::Image(image));
                })
            });
            match fin {
                Err(e) if allumee => {
                    tracing::warn!("webcam arrêtée : {e:#}");
                    recepteur(EvenementCapture::Terminee);
                }
                Err(e) => {
                    let _ = pret.send(Err(e));
                }
                Ok(()) => {}
            }
        })
        .context("fil de la webcam")?;
    let en_cours = EnCours { envoi, fil: Some(fil) };
    attente.recv().context("le fil de la webcam s'est arrêté")??;
    Ok(en_cours)
}

/// Jusqu'à la demande d'arrêt.
fn filmer(
    camera: &Camera,
    reception: &Receiver<Message>,
    mut emettre: impl FnMut(ImageVideo),
) -> Result<()> {
    let (largeur, hauteur) = camera.taille;
    let octets_attendus = (largeur * hauteur * 3 / 2) as usize;
    let mut cadence = Cadence::new(30);
    loop {
        camera.demander()?;
        let echantillon = match reception.recv_timeout(SILENCE) {
            Ok(Message::Image(Some(Echantillon(e)))) => e,
            Ok(Message::Image(None)) => continue,
            Ok(Message::Perdue(e)) => return Err(e).context("caméra perdue"),
            Ok(Message::Arret) => return Ok(()),
            Err(_) => bail!("la caméra n'envoie plus d'image"),
        };
        let instant = horloge();
        if instant < cadence.echeance() {
            continue;
        }
        cadence.emise(instant);
        let nv12 = lire_echantillon(&echantillon, |octets| {
            (octets.len() >= octets_attendus)
                .then(|| depuis_lignes(octets, largeur as usize, (largeur, hauteur)))
        })?;
        emettre(ImageVideo {
            largeur,
            hauteur,
            horodatage_us: instant / 10,
            contenu: ContenuImage::Nv12(Arc::new(nv12.context("image de la caméra incomplète")?)),
            garde: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::systeme::machine_jetable;

    fn mode(largeur: u32, hauteur: u32, images_par_seconde: f32) -> Mode {
        Mode { largeur, hauteur, images_par_seconde }
    }

    #[test]
    fn choix_du_mode() {
        // Le 720p sans compression à 10 images par seconde perd contre le 720p fluide.
        let courante = [
            mode(640, 480, 30.0),
            mode(1280, 720, 10.0),
            mode(1280, 720, 60.0),
            mode(1280, 720, 30.0),
            mode(1280, 720, 30.0),
            mode(1920, 1080, 30.0),
        ];
        assert_eq!(choisir(&courante), Some(3));
        // Rien de fluide en 720p : le plus petit au-dessus sera réduit.
        let grande = [mode(3840, 2160, 30.0), mode(1920, 1080, 30.0), mode(1280, 720, 5.0)];
        assert_eq!(choisir(&grande), Some(1));
        assert_eq!(choisir(&[mode(320, 240, 15.0)]), Some(0));
        assert_eq!(choisir(&[]), None);
    }

    #[test]
    fn camera_deja_prise() {
        let e = Err::<(), _>(windows::core::Error::from(MF_E_VIDEO_RECORDING_DEVICE_PREEMPTED))
            .context("caméra perdue")
            .unwrap_err();
        assert!(expliquer(e).to_string().contains("déjà utilisée"));
    }

    #[test]
    fn camera_reelle() {
        if !machine_jetable("webcam") {
            return;
        }
        let mut capture = Capture::default();
        let absente = Some("absente".into());
        let e = capture.demarrer(absente, Box::new(|_| ())).unwrap_err();
        let webcams = match capture.lister() {
            Ok(webcams) => webcams,
            Err(e) => return eprintln!("SAUTÉ, webcam : {e}"),
        };
        assert_eq!(e, ErreurMedia::Introuvable);
        if webcams.is_empty() {
            assert_eq!(capture.demarrer(None, Box::new(|_| ())), Err(ErreurMedia::Introuvable));
            return eprintln!("SAUTÉ, webcam : aucune caméra");
        }
        let (envoi, reception) = mpsc::channel();
        let recepteur: RecepteurImages = Box::new(move |e| drop(envoi.send(e)));
        if let Err(e) = capture.demarrer(None, recepteur) {
            return eprintln!("SAUTÉ, webcam : {e}");
        }
        let Ok(EvenementCapture::Image(image)) = reception.recv() else { panic!("aucune image") };
        assert!(image.largeur <= TAILLE_MAX.0 && image.hauteur <= TAILLE_MAX.1, "{image:?}");
        capture.arreter();
        while reception.try_recv().is_ok() {}
        assert_eq!(reception.try_recv().unwrap_err(), mpsc::TryRecvError::Disconnected);
    }
}
