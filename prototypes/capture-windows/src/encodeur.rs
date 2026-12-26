//! Encodeur H.264 matériel de Media Foundation, utilisé en mode asynchrone.
//!
//! Toutes les méthodes s'appellent depuis un seul fil. Un second fil ne fait qu'attendre les
//! événements de l'encodeur et les transmet : https://learn.microsoft.com/windows/win32/medfound/asynchronous-mfts

use crate::{
    h264::{Analyse, EnTetes, analyser},
    note,
    partage::Message,
};
use anyhow::{Context, Result, bail};
use std::{
    collections::VecDeque,
    mem::{ManuallyDrop, take},
    slice,
    sync::mpsc::Sender,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::LUID, Media::MediaFoundation::*, System::Com::CoTaskMemFree,
        System::Variant::VARIANT,
    },
    core::{GUID, Interface, PWSTR},
};

#[derive(Debug, Clone, Copy)]
pub struct Reglages {
    pub largeur: u32,
    pub hauteur: u32,
    pub images_par_seconde: u32,
    pub debit: u32,
}

pub struct ImageH264 {
    pub donnees: Vec<u8>,
    /// Moment de la capture, sur [`horloge`](crate::journal::horloge).
    pub instant: i64,
    pub analyse: Analyse,
    pub duree_encodage: Duration,
}

/// Encodeurs H.264 matériels, le préféré de Windows en premier. `carte` : seulement ceux-là.
pub fn lister(carte: Option<LUID>) -> Result<Vec<(IMFActivate, String)>> {
    let sortie = MFT_REGISTER_TYPE_INFO {
        guidMajorType: MFMediaType_Video,
        guidSubtype: MFVideoFormat_H264,
    };
    let drapeaux = MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER;
    let mut attributs = None;
    if let Some(luid) = carte {
        let mut octets = [0; 8];
        octets[..4].copy_from_slice(&luid.LowPart.to_le_bytes());
        octets[4..].copy_from_slice(&luid.HighPart.to_le_bytes());
        // SAFETY: la sortie est locale, l'attribut attend un LUID de 8 octets.
        unsafe {
            MFCreateAttributes(&mut attributs, 1).context("MFCreateAttributes")?;
            if let Some(a) = &attributs {
                a.SetBlob(&MFT_ENUM_ADAPTER_LUID, &octets).context("MFT_ENUM_ADAPTER_LUID")?;
            }
        }
    }
    let (mut tableau, mut nombre) = (std::ptr::null_mut::<Option<IMFActivate>>(), 0);
    // SAFETY: Windows rend un tableau de `nombre` interfaces. Chacune est prise une seule fois, puis
    // le tableau est libéré comme le demande la documentation de MFTEnum2.
    let activations: Vec<IMFActivate> = unsafe {
        MFTEnum2(
            MFT_CATEGORY_VIDEO_ENCODER,
            drapeaux,
            None,
            Some(&sortie),
            attributs.as_ref(),
            &mut tableau,
            &mut nombre,
        )
        .context("MFTEnum2")?;
        if tableau.is_null() {
            return Ok(vec![]);
        }
        let liste = (0..nombre as usize).filter_map(|i| tableau.add(i).read()).collect();
        CoTaskMemFree(Some(tableau.cast()));
        liste
    };
    Ok(activations
        .into_iter()
        .map(|a| {
            let nom = chaine(&a, &MFT_FRIENDLY_NAME_Attribute).unwrap_or_else(|| "sans nom".into());
            let vendeur = chaine(&a, &MFT_ENUM_HARDWARE_VENDOR_ID_Attribute);
            let nom = vendeur.map_or(nom.clone(), |v| format!("{nom} ({v})"));
            (a, nom)
        })
        .collect())
}

fn chaine(attributs: &IMFActivate, cle: &GUID) -> Option<String> {
    let (mut texte, mut longueur) = (PWSTR::null(), 0);
    // SAFETY: en cas de succès, `texte` est une chaîne terminée par zéro, à libérer par l'appelant.
    unsafe {
        attributs.GetAllocatedString(cle, &mut texte, &mut longueur).ok()?;
        let copie = texte.to_string().ok();
        CoTaskMemFree(Some(texte.as_ptr().cast()));
        copie
    }
}

fn paire(haut: u32, bas: u32) -> u64 {
    u64::from(haut) << 32 | u64::from(bas)
}

pub fn type_video(sous_type: &GUID, r: &Reglages) -> Result<IMFMediaType> {
    // SAFETY: `t` est un type neuf, les clés et les valeurs vivent pendant les appels.
    unsafe {
        let t = MFCreateMediaType().context("MFCreateMediaType")?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, sous_type)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, paire(r.largeur, r.hauteur))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, paire(r.images_par_seconde, 1))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, paire(1, 1))?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        // Mêmes couleurs que la conversion : BT.709, plage réduite.
        t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        Ok(t)
    }
}

pub struct Encodeur {
    pub nom: String,
    /// Type d'entrée accepté, pour l'allocateur de textures.
    pub format: IMFMediaType,
    activation: IMFActivate,
    transformation: IMFTransform,
    codec: ICodecAPI,
    entree: u32,
    sortie: u32,
    reglages: Reglages,
    en_tetes: EnTetes,
    /// Images confiées à l'encodeur et pas encore rendues.
    en_cours: VecDeque<(i64, Instant)>,
    evenements: Option<JoinHandle<()>>,
}

impl Encodeur {
    /// Essaie les encodeurs matériels de la carte dans l'ordre de Windows.
    pub fn nouveau(
        carte: LUID,
        gestionnaire: &IMFDXGIDeviceManager,
        reglages: Reglages,
        envoi: &Sender<Message>,
    ) -> Result<Self> {
        let mut encodeurs = lister(Some(carte))?;
        if encodeurs.is_empty() {
            note!("Aucun encodeur rattaché à la carte, recherche sans ce filtre");
            encodeurs = lister(None)?;
        }
        if encodeurs.is_empty() {
            bail!("aucun encodeur H.264 matériel sur ce PC");
        }
        let mut erreur = None;
        for (activation, nom) in encodeurs {
            match Self::ouvrir(activation, nom.clone(), gestionnaire, reglages, envoi) {
                Ok(e) => return Ok(e),
                Err(e) => {
                    note!("Encodeur {nom} refusé : {e:#}");
                    erreur = Some(e);
                }
            }
        }
        Err(erreur.context("aucun essai")?)
    }

    pub fn ouvrir(
        activation: IMFActivate,
        nom: String,
        gestionnaire: &IMFDXGIDeviceManager,
        reglages: Reglages,
        envoi: &Sender<Message>,
    ) -> Result<Self> {
        // SAFETY: l'activation vient de MFTEnum2.
        let transformation: IMFTransform =
            unsafe { activation.ActivateObject() }.context("ActivateObject")?;
        // À partir d'ici, `Fermeture` éteint l'encodeur si une étape échoue.
        let fermeture = Fermeture(Some((activation, transformation.clone())));

        // SAFETY: la transformation est valide, les valeurs vivent pendant les appels. Le pointeur
        // du gestionnaire est emprunté : l'encodeur prend sa propre référence.
        unsafe {
            let attributs = transformation.GetAttributes().context("GetAttributes")?;
            if attributs.GetUINT32(&MF_TRANSFORM_ASYNC).unwrap_or(0) == 0 {
                bail!("l'encodeur n'est pas asynchrone, donc pas matériel");
            }
            attributs.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1).context("ASYNC_UNLOCK")?;
            if attributs.GetUINT32(&MF_SA_D3D11_AWARE).unwrap_or(0) == 0 {
                bail!("l'encodeur ne lit pas les textures Direct3D 11");
            }
            if let Err(e) = attributs.SetUINT32(&MF_LOW_LATENCY, 1) {
                note!("  MF_LOW_LATENCY refusé : {e}");
            }
            transformation
                .ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, gestionnaire.as_raw() as usize)
                .context("MFT_MESSAGE_SET_D3D_MANAGER")?;
        }
        let (mut entree, mut sortie) = (0, 0);
        // SAFETY: les sorties sont locales. E_NOTIMPL veut dire que les flux portent le numéro 0.
        let _ = unsafe {
            transformation.GetStreamIDs(slice::from_mut(&mut entree), slice::from_mut(&mut sortie))
        };

        let codec: ICodecAPI = transformation.cast().context("ICodecAPI")?;
        // La documentation demande certains réglages avant les types ; des pilotes ne les acceptent
        // qu'après. D'où deux passages, le second pour les refusés.
        let refuses: Vec<_> =
            proprietes(&reglages).into_iter().filter(|p| regler(&codec, p).is_err()).collect();
        negocier(&transformation, sortie, &reglages)?;
        let format = type_video(&MFVideoFormat_NV12, &reglages)?;
        // SAFETY: le type est complet, le type de sortie est déjà choisi.
        unsafe { transformation.SetInputType(entree, &format, 0) }.context("SetInputType NV12")?;
        for p in &refuses {
            if let Err(e) = regler(&codec, p) {
                note!("  Réglage {} refusé : {e}", p.0);
            }
        }

        let mut en_tetes = EnTetes::default();
        // SAFETY: le tampon a la taille annoncée.
        unsafe {
            let actuel = transformation.GetOutputCurrentType(sortie);
            if let Ok(t) = actuel
                && let Ok(taille) = t.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER)
            {
                let mut octets = vec![0; taille as usize];
                t.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut octets, None)?;
                en_tetes.memoriser(&octets);
            }
        }

        let generateur: IMFMediaEventGenerator =
            transformation.cast().context("IMFMediaEventGenerator")?;
        // SAFETY: les types sont choisis. L'encodeur ne réclame rien avant START_OF_STREAM.
        unsafe {
            transformation
                .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
                .context("BEGIN_STREAMING")?;
            transformation
                .ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
                .context("START_OF_STREAM")?;
        }
        // Après les étapes qui peuvent échouer : le canal sert aussi à l'encodeur suivant. Les
        // événements déjà partis attendent dans la file de l'encodeur.
        let evenements = ecouter(generateur, envoi.clone());
        let (activation, _) = fermeture.annuler().context("activation perdue")?;
        Ok(Self {
            nom,
            format,
            activation,
            transformation,
            codec,
            entree,
            sortie,
            reglages,
            en_tetes,
            en_cours: VecDeque::new(),
            evenements: Some(evenements),
        })
    }

    /// Une seule image par événement `METransformNeedInput`.
    pub fn soumettre(&mut self, image: &IMFSample, instant: i64, cle: bool) -> Result<()> {
        if cle && let Err(e) = regler(&self.codec, &IMAGE_CLE) {
            note!("Image clé refusée : {e}");
        }
        let duree = 10_000_000 / i64::from(self.reglages.images_par_seconde);
        // SAFETY: l'échantillon contient une texture NV12 de la taille négociée. L'encodeur garde
        // sa propre référence ; la texture revient à l'allocateur quand il la lâche.
        unsafe {
            image.SetSampleTime(instant)?;
            image.SetSampleDuration(duree)?;
            self.transformation.ProcessInput(self.entree, image, 0).context("ProcessInput")?;
        }
        self.en_cours.push_back((instant, Instant::now()));
        Ok(())
    }

    /// À appeler une fois par événement `METransformHaveOutput`.
    pub fn recuperer(&mut self) -> Result<Option<ImageH264>> {
        // SAFETY: la transformation est valide et les types sont choisis.
        let infos = unsafe { self.transformation.GetOutputStreamInfo(self.sortie) }
            .context("GetOutputStreamInfo")?;
        let fournis =
            MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0;
        let vide = if infos.dwFlags & fournis as u32 == 0 {
            // SAFETY: création d'objets neufs.
            unsafe {
                let e = MFCreateSample().context("MFCreateSample")?;
                e.AddBuffer(&MFCreateMemoryBuffer(infos.cbSize)?)?;
                Some(e)
            }
        } else {
            None
        };
        let mut tampon = MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: self.sortie,
            pSample: ManuallyDrop::new(vide),
            ..Default::default()
        };
        let mut etat = 0;
        // SAFETY: un seul tampon, local, comme l'encodeur l'attend.
        let resultat = unsafe {
            self.transformation.ProcessOutput(0, slice::from_mut(&mut tampon), &mut etat)
        };
        // Les deux champs nous appartiennent au retour, même en cas d'erreur.
        let echantillon = ManuallyDrop::into_inner(take(&mut tampon.pSample));
        drop(ManuallyDrop::into_inner(take(&mut tampon.pEvents)));
        match resultat {
            Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                note!("L'encodeur change de format de sortie, nouvelle négociation");
                renegocier(&self.transformation, self.sortie, &self.reglages)?;
                return Ok(None);
            }
            autre => autre.context("ProcessOutput")?,
        }
        let echantillon = echantillon.context("ProcessOutput n'a rien rendu")?;
        // SAFETY: le tampon reste verrouillé pendant la lecture de `longueur` octets.
        let (donnees, instant) = unsafe {
            let instant = echantillon.GetSampleTime().context("GetSampleTime")?;
            let octets = echantillon.ConvertToContiguousBuffer().context("Convert")?;
            let (mut debut, mut longueur) = (std::ptr::null_mut(), 0);
            octets.Lock(&mut debut, None, Some(&mut longueur)).context("Lock")?;
            let donnees = slice::from_raw_parts(debut, longueur as usize).to_vec();
            octets.Unlock().context("Unlock")?;
            (donnees, instant)
        };
        // Sans B-frame, les sorties suivent l'ordre des entrées. Une image sautée par l'encodeur
        // est oubliée ici.
        let mut depart = Instant::now();
        while let Some((t, d)) = self.en_cours.pop_front() {
            if t >= instant {
                depart = d;
                break;
            }
        }
        let analyse = analyser(&donnees);
        Ok(Some(ImageH264 {
            donnees: self.en_tetes.completer(donnees, &analyse),
            instant,
            analyse,
            duree_encodage: depart.elapsed(),
        }))
    }

    pub fn changer_debit(&mut self, debit: u32) -> windows::core::Result<()> {
        regler(&self.codec, &("débit", CODECAPI_AVEncCommonMeanBitRate, Valeur::Entier(debit)))?;
        self.reglages.debit = debit;
        Ok(())
    }

    pub fn debit(&self) -> u32 {
        self.reglages.debit
    }

    /// Fait sortir les dernières images. Fini à l'arrivée de [`Message::Vide`].
    pub fn vider(&self) -> Result<()> {
        // SAFETY: la transformation est valide.
        unsafe {
            self.transformation.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0)?;
            self.transformation.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)?;
        }
        Ok(())
    }
}

impl Drop for Encodeur {
    fn drop(&mut self) {
        eteindre(&self.activation, &self.transformation);
        // L'arrêt réveille le fil d'événements avec MF_E_SHUTDOWN. Un pilote fautif ne doit pas
        // bloquer le programme : au-delà de 2 s, le fil est abandonné.
        let limite = Instant::now() + Duration::from_secs(2);
        while let Some(fil) = &self.evenements {
            if fil.is_finished() {
                self.evenements = None;
            } else if Instant::now() > limite {
                note!("Le fil d'événements de l'encodeur ne s'arrête pas");
                break;
            } else {
                thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

struct Fermeture(Option<(IMFActivate, IMFTransform)>);

impl Fermeture {
    fn annuler(mut self) -> Option<(IMFActivate, IMFTransform)> {
        self.0.take()
    }
}

impl Drop for Fermeture {
    fn drop(&mut self) {
        if let Some((activation, transformation)) = &self.0 {
            eteindre(activation, transformation);
        }
    }
}

fn eteindre(activation: &IMFActivate, transformation: &IMFTransform) {
    // SAFETY: les interfaces sont valides. Plus aucun appel à la transformation après Shutdown.
    unsafe {
        let _ = transformation.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
        let _ = transformation.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, 0);
        if let Ok(arret) = transformation.cast::<IMFShutdown>() {
            let _ = arret.Shutdown();
        }
        let _ = activation.ShutdownObject();
    }
}

#[allow(non_upper_case_globals)] // Noms de la crate `windows`.
fn ecouter(generateur: IMFMediaEventGenerator, envoi: Sender<Message>) -> JoinHandle<()> {
    struct Partage(IMFMediaEventGenerator);
    // SAFETY: le générateur d'événements d'un MFT asynchrone s'utilise depuis n'importe quel fil du
    // MTA, où tout ce programme tourne (voir CoIncrementMTAUsage dans main.rs).
    unsafe impl Send for Partage {}
    let partage = Partage(generateur);
    thread::spawn(move || {
        let Partage(generateur) = { partage };
        loop {
            // SAFETY: le générateur est valide. GetEvent attend, puis rend MF_E_SHUTDOWN à l'arrêt.
            let evenement = unsafe {
                generateur
                    .GetEvent(MF_EVENT_FLAG_NONE)
                    .and_then(|e| e.GetStatus()?.ok().and_then(|()| e.GetType()))
            };
            let message = match evenement.map(|t| MF_EVENT_TYPE(t as i32)) {
                Ok(METransformNeedInput) => Message::Besoin,
                Ok(METransformHaveOutput) => Message::Sortie,
                Ok(METransformDrainComplete) => Message::Vide,
                Ok(_) => continue,
                // Après un arrêt voulu, plus personne ne lit ce message.
                Err(e) => {
                    let _ = envoi.send(Message::Panne(e));
                    return;
                }
            };
            if envoi.send(message).is_err() {
                return;
            }
        }
    })
}

enum Valeur {
    Entier(u32),
    Vrai,
}

type Propriete = (&'static str, GUID, Valeur);

const IMAGE_CLE: Propriete = ("image clé", CODECAPI_AVEncVideoForceKeyFrame, Valeur::Entier(1));

fn proprietes(r: &Reglages) -> [Propriete; 6] {
    let constant = eAVEncCommonRateControlMode_CBR.0 as u32;
    [
        ("débit constant", CODECAPI_AVEncCommonRateControlMode, Valeur::Entier(constant)),
        ("débit", CODECAPI_AVEncCommonMeanBitRate, Valeur::Entier(r.debit)),
        // En octets : un quart de seconde, pour qu'une image clé ne fasse pas de pic trop long.
        ("tampon", CODECAPI_AVEncCommonBufferSize, Valeur::Entier(r.debit / 32)),
        ("faible latence", CODECAPI_AVLowLatencyMode, Valeur::Vrai),
        ("sans B-frame", CODECAPI_AVEncMPVDefaultBPictureCount, Valeur::Entier(0)),
        // Une image clé par minute au plus, les autres sur demande.
        (
            "intervalle des clés",
            CODECAPI_AVEncMPVGOPSize,
            Valeur::Entier(r.images_par_seconde * 60),
        ),
    ]
}

fn regler(codec: &ICodecAPI, (_, cle, valeur): &Propriete) -> windows::core::Result<()> {
    let valeur = match valeur {
        Valeur::Entier(v) => VARIANT::from(*v),
        Valeur::Vrai => VARIANT::from(true),
    };
    // SAFETY: la clé et la valeur vivent pendant l'appel.
    unsafe { codec.SetValue(cle, &valeur) }
}

/// L'encodeur propose lui-même son nouveau format.
fn renegocier(transformation: &IMFTransform, sortie: u32, r: &Reglages) -> Result<()> {
    // SAFETY: la transformation est valide, le type rendu vit pendant le second appel.
    let propose = unsafe {
        transformation
            .GetOutputAvailableType(sortie, 0)
            .and_then(|t| transformation.SetOutputType(sortie, &t, 0))
    };
    propose.or_else(|e| {
        note!("  Format proposé inutilisable : {e}");
        negocier(transformation, sortie, r)
    })
}

fn negocier(transformation: &IMFTransform, sortie: u32, r: &Reglages) -> Result<()> {
    let mut erreur = None;
    // Le profil élevé donne la meilleure image à débit égal.
    for (profil, nom) in [
        (eAVEncH264VProfile_High, "élevé"),
        (eAVEncH264VProfile_Main, "principal"),
        (eAVEncH264VProfile_ConstrainedBase, "de base"),
    ] {
        let t = type_video(&MFVideoFormat_H264, r)?;
        // SAFETY: le type est complet et vit pendant l'appel.
        let essai = unsafe {
            t.SetUINT32(&MF_MT_AVG_BITRATE, r.debit)?;
            t.SetUINT32(&MF_MT_MPEG2_PROFILE, profil.0 as u32)?;
            transformation.SetOutputType(sortie, &t, 0)
        };
        match essai {
            Ok(()) => return Ok(()),
            Err(e) => {
                note!("  Profil {nom} refusé : {e}");
                erreur = Some(e);
            }
        }
    }
    Err(erreur.context("aucun essai")?).context("SetOutputType H264")
}
