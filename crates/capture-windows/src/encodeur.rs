//! Encodeur H.264 matériel de Media Foundation, utilisé en mode asynchrone.
//!
//! Toutes les méthodes s'appellent depuis un seul fil. Un second fil ne fait qu'attendre les
//! événements de l'encodeur et les transmet : https://learn.microsoft.com/windows/win32/medfound/asynchronous-mfts

use crate::{
    conversion::Convertisseur,
    gpu::{Gpu, Partagee},
    h264::EnTetes,
    systeme::{erreur, preparer_mf},
};
use anyhow::{Context, Result, bail};
use media_api::{
    ContenuImage, ErreurMedia, ImageEncodee, ImageVideo, InfosEncodeur, ReglagesEncodage, Resultat,
};
use std::{
    collections::VecDeque,
    mem::{ManuallyDrop, take},
    slice,
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::LUID,
        Graphics::Direct3D11::{
            D3D11_BIND_RENDER_TARGET, D3D11_BIND_VIDEO_ENCODER, D3D11_USAGE_DEFAULT,
            ID3D11Texture2D,
        },
        Media::MediaFoundation::*,
        System::{Com::CoTaskMemFree, Variant::VARIANT},
    },
    core::{GUID, Interface, PWSTR},
};

/// Encodeurs H.264 matériels, le préféré de Windows en premier. `carte` : seulement ceux-là.
pub fn lister(carte: Option<LUID>) -> Result<Vec<IMFActivate>> {
    preparer_mf()?;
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
    let (mut tableau, mut nombre) = (std::ptr::null_mut(), 0);
    // SAFETY: Windows rend un tableau de `nombre` interfaces, confié à `prendre_tableau`.
    unsafe {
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
        Ok(prendre_tableau(tableau, nombre))
    }
}

/// Prend un tableau rendu par Media Foundation, puis le libère.
///
/// # Safety
///
/// `tableau` est nul ou contient `nombre` interfaces, allouées par CoTaskMemAlloc et jamais lues.
pub unsafe fn prendre_tableau(tableau: *mut Option<IMFActivate>, nombre: u32) -> Vec<IMFActivate> {
    if tableau.is_null() {
        return vec![];
    }
    // SAFETY: promis par l'appelant. Chaque interface est prise une seule fois.
    unsafe {
        let liste = (0..nombre as usize).filter_map(|i| tableau.add(i).read()).collect();
        CoTaskMemFree(Some(tableau.cast()));
        liste
    }
}

pub fn chaine(attributs: &IMFActivate, cle: &GUID) -> Option<String> {
    let (mut texte, mut longueur) = (PWSTR::null(), 0);
    // SAFETY: en cas de succès, `texte` est une chaîne terminée par zéro, à libérer par l'appelant.
    unsafe {
        attributs.GetAllocatedString(cle, &mut texte, &mut longueur).ok()?;
        let copie = texte.to_string().ok();
        CoTaskMemFree(Some(texte.as_ptr().cast()));
        copie
    }
}

fn nommer(activation: &IMFActivate) -> String {
    let marque = match chaine(activation, &MFT_ENUM_HARDWARE_VENDOR_ID_Attribute).as_deref() {
        Some("VEN_10DE") => "NVIDIA".into(),
        Some("VEN_1002") => "AMD".into(),
        Some("VEN_8086") => "Intel".into(),
        _ => chaine(activation, &MFT_FRIENDLY_NAME_Attribute).unwrap_or_else(|| "matériel".into()),
    };
    format!("Media Foundation, {marque}")
}

pub struct Encodeur {
    gpu: Gpu,
    gestionnaire: IMFDXGIDeviceManager,
    nom: String,
    file: Option<File<Puce>>,
    cle: bool,
}

// SAFETY: les objets de Media Foundation et Direct3D 11 utilisés ici sont libres de fil dans le MTA,
// gardé ouvert par `preparer_com`, et `&mut self` empêche deux appels à la fois.
unsafe impl Send for Encodeur {}

impl Encodeur {
    pub fn nouveau() -> Result<Self> {
        let gpu = Gpu::de_partage()?;
        let candidats = candidats(&gpu)?;
        let premier = candidats.first().ok_or_else(|| {
            ErreurMedia::NonPrisEnCharge("aucun encodeur H.264 matériel sur ce PC".into())
        })?;
        let (mut jeton, mut gestionnaire) = (0, None);
        // SAFETY: les sorties sont locales, le jeton vient de la création de ce gestionnaire.
        let gestionnaire: IMFDXGIDeviceManager = unsafe {
            MFCreateDXGIDeviceManager(&mut jeton, &mut gestionnaire)
                .context("MFCreateDXGIDeviceManager")?;
            let g = gestionnaire.context("MFCreateDXGIDeviceManager n'a rien rendu")?;
            g.ResetDevice(&gpu.appareil, jeton).context("ResetDevice")?;
            g
        };
        Ok(Self { nom: nommer(premier), gpu, gestionnaire, file: None, cle: false })
    }

    /// Essaie les encodeurs matériels de la carte dans l'ordre de Windows.
    fn ouvrir(&mut self, reglages: ReglagesEncodage) -> Result<()> {
        // Certaines cartes limitent le nombre d'encodeurs ouverts.
        self.file = None;
        let mut echec = None;
        for activation in candidats(&self.gpu)? {
            let nom = nommer(&activation);
            match Puce::ouvrir(activation, &self.gpu, &self.gestionnaire, reglages) {
                Ok((puce, evenements)) => {
                    (self.nom, self.file) = (nom, Some(File::nouvelle(puce, evenements)));
                    return Ok(());
                }
                Err(e) => {
                    tracing::warn!("encodeur {nom} refusé : {e:#}");
                    echec = Some(e);
                }
            }
        }
        Err(echec.context("aucun encodeur H.264 matériel")?)
    }
}

/// Encodeurs de la carte, ou tous si Windows ne sait pas les rattacher à une carte.
fn candidats(gpu: &Gpu) -> Result<Vec<IMFActivate>> {
    let de_la_carte = lister(Some(gpu.luid))?;
    if de_la_carte.is_empty() { lister(None) } else { Ok(de_la_carte) }
}

impl media_api::Encodeur for Encodeur {
    fn infos(&self) -> InfosEncodeur {
        InfosEncodeur { nom: self.nom.clone(), materiel: true }
    }

    fn configurer(&mut self, reglages: ReglagesEncodage) -> Resultat<()> {
        self.ouvrir(reglages).map_err(erreur)
    }

    fn encoder(&mut self, image: &ImageVideo) -> Resultat<Option<ImageEncodee>> {
        let file = self
            .file
            .as_mut()
            .ok_or_else(|| ErreurMedia::Systeme("encodeur non configuré".into()))?;
        file.encoder(image, &mut self.cle).map_err(erreur)
    }

    fn demander_image_cle(&mut self) {
        self.cle = true;
    }

    fn changer_debit(&mut self, bits_s: u32) -> Resultat<()> {
        let Some(file) = &self.file else { return Ok(()) };
        regler(&file.moteur.codec, &debit(bits_s)).context("changement de débit").map_err(erreur)
    }
}

enum Evenement {
    /// L'encodeur accepte une image de plus.
    Besoin,
    /// L'encodeur a une image à rendre.
    Sortie,
    Panne(windows::core::Error),
}

/// Ce que [`File`] demande à l'encodeur, pour l'essayer sans carte graphique.
trait Moteur {
    /// Une fois par [`Evenement::Besoin`]. Faux : plus de texture libre, l'image n'est pas partie.
    fn donner(&mut self, image: &ImageVideo, instant_us: i64, cle: bool) -> Result<bool>;
    /// Une fois par [`Evenement::Sortie`]. `None` : l'encodeur a seulement changé de format.
    fn prendre(&mut self) -> Result<Option<ImageEncodee>>;
}

/// Rend chaque image dans l'appel qui la donne, sans jamais garder un retard d'une image.
struct File<M> {
    moteur: M,
    evenements: Receiver<Evenement>,
    /// Images que l'encodeur accepte tout de suite.
    credits: u32,
    /// Moments des images données et pas encore rendues.
    en_cours: VecDeque<i64>,
    pretes: VecDeque<ImageEncodee>,
    /// L'encodeur ne rend une image qu'après avoir reçu la suivante : inutile de l'attendre.
    retient: bool,
    dernier_instant: i64,
    refus: u32,
}

/// Au-delà, l'appel rend la main sans son image. Un encodeur en met moins de 10 ms.
const PATIENCE: Duration = Duration::from_millis(100);
/// Refus de suite avant de déclarer l'encodeur en panne : environ 2 s.
const REFUS_MAX: u32 = 20;

impl<M: Moteur> File<M> {
    fn nouvelle(moteur: M, evenements: Receiver<Evenement>) -> Self {
        Self {
            moteur,
            evenements,
            credits: 0,
            en_cours: VecDeque::new(),
            pretes: VecDeque::new(),
            retient: false,
            dernier_instant: i64::MIN,
            refus: 0,
        }
    }

    /// `cle` redevient faux quand la demande est partie.
    fn encoder(&mut self, image: &ImageVideo, cle: &mut bool) -> Result<Option<ImageEncodee>> {
        self.attendre(Duration::ZERO, |_| false)?;
        if self.en_cours.is_empty() {
            self.retient = false;
        } else if !self.retient {
            self.attendre(PATIENCE, |f| f.en_cours.is_empty())?;
            self.retient = !self.en_cours.is_empty();
        }
        // Rattrapage : passer cette image évite de rendre toutes les suivantes en retard.
        if !self.retient
            && let Some(prete) = self.pretes.pop_front()
        {
            return Ok(Some(prete));
        }

        self.attendre(PATIENCE, |f| f.credits > 0)?;
        // L'encodeur veut des temps strictement croissants, même pour une image répétée.
        let instant = image.horodatage_us.max(self.dernier_instant.saturating_add(1));
        if self.credits == 0 || !self.moteur.donner(image, instant, *cle)? {
            self.refus += 1;
            if self.refus > REFUS_MAX {
                bail!("l'encodeur ne répond plus");
            }
            return Ok(self.pretes.pop_front());
        }
        (self.refus, *cle, self.dernier_instant) = (0, false, instant);
        self.credits -= 1;
        self.en_cours.push_back(instant);
        if !self.retient {
            self.attendre(PATIENCE, |f| f.en_cours.is_empty())?;
        }
        Ok(self.pretes.pop_front())
    }

    /// Traite les événements déjà arrivés, puis les suivants jusqu'à `fini` ou la fin du délai.
    fn attendre(&mut self, delai: Duration, fini: impl Fn(&Self) -> bool) -> Result<()> {
        let limite = Instant::now() + delai;
        let mut evenement = self.evenements.try_recv().ok();
        loop {
            while let Some(e) = evenement {
                match e {
                    Evenement::Besoin => self.credits += 1,
                    Evenement::Panne(e) => return Err(e).context("événement de l'encodeur"),
                    Evenement::Sortie => {
                        if let Some(image) = self.moteur.prendre()? {
                            // Sans B-frame, les sorties suivent l'ordre des entrées. Une image
                            // sautée par l'encodeur est oubliée ici.
                            self.en_cours.retain(|t| *t > image.horodatage_us);
                            self.pretes.push_back(image);
                        }
                    }
                }
                evenement = self.evenements.try_recv().ok();
            }
            if fini(self) {
                return Ok(());
            }
            let reste = limite.saturating_duration_since(Instant::now());
            evenement = match self.evenements.recv_timeout(reste) {
                Ok(e) => Some(e),
                Err(RecvTimeoutError::Timeout) => return Ok(()),
                Err(RecvTimeoutError::Disconnected) => bail!("l'encodeur s'est arrêté"),
            };
        }
    }
}

/// Encodeur ouvert, à une taille donnée.
struct Puce {
    activation: IMFActivate,
    transformation: IMFTransform,
    codec: ICodecAPI,
    entree: u32,
    sortie: u32,
    reglages: ReglagesEncodage,
    en_tetes: EnTetes,
    gpu: Gpu,
    convertisseur: Convertisseur,
    reserve: IMFVideoSampleAllocatorEx,
    /// Textures de la capture déjà ouvertes, la plus récente à la fin.
    textures: VecDeque<Partagee>,
    ecoute: Option<JoinHandle<()>>,
}

/// Textures NV12 que l'encodeur peut tenir en même temps, environ 3 Mo chacune en 1080p.
const RESERVE: u32 = 16;
/// Un peu plus que la réserve de la capture.
const TEXTURES: usize = 8;

impl Puce {
    fn ouvrir(
        activation: IMFActivate,
        gpu: &Gpu,
        gestionnaire: &IMFDXGIDeviceManager,
        reglages: ReglagesEncodage,
    ) -> Result<(Self, Receiver<Evenement>)> {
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
                tracing::info!("MF_LOW_LATENCY refusé : {e}");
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
                tracing::info!("réglage {} refusé : {e}", p.0);
            }
        }

        let mut en_tetes = EnTetes::default();
        // SAFETY: le tampon a la taille annoncée.
        unsafe {
            if let Ok(t) = transformation.GetOutputCurrentType(sortie)
                && let Ok(taille) = t.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER)
            {
                let mut octets = vec![0; taille as usize];
                t.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut octets, None)?;
                en_tetes.memoriser(&octets);
            }
        }

        let convertisseur = Convertisseur::nouveau(gpu)?;
        let reserve = creer_reserve(gestionnaire, &format)?;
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
        let (envoi, evenements) = mpsc::channel();
        let ecoute = Some(ecouter(generateur, envoi)?);
        let (activation, _) = fermeture.annuler().context("activation perdue")?;
        let puce = Self {
            activation,
            transformation,
            codec,
            entree,
            sortie,
            reglages,
            en_tetes,
            gpu: gpu.clone(),
            convertisseur,
            reserve,
            textures: VecDeque::new(),
            ecoute,
        };
        Ok((puce, evenements))
    }

    /// Met la texture de `image` à la fin de `textures`.
    fn ouvrir_texture(&mut self, image: &ImageVideo) -> Result<()> {
        let ContenuImage::D3d11(voulue) = &image.contenu else {
            bail!(ErreurMedia::NonPrisEnCharge(
                "l'encodeur matériel ne lit que les images de la carte graphique".into()
            ));
        };
        let place = self.textures.iter().position(|t| Arc::ptr_eq(&t.partage, &voulue.partage));
        let texture = match place.and_then(|p| self.textures.remove(p)) {
            Some(connue) => connue,
            None => Partagee::ouvrir(&self.gpu, voulue.partage.clone())?,
        };
        if self.textures.len() == TEXTURES {
            self.textures.pop_front();
        }
        self.textures.push_back(texture);
        Ok(())
    }
}

impl Moteur for Puce {
    fn donner(&mut self, image: &ImageVideo, instant_us: i64, cle: bool) -> Result<bool> {
        // SAFETY: l'allocateur est initialisé.
        let echantillon = match unsafe { self.reserve.AllocateSample() } {
            Err(e) if e.code() == MF_E_SAMPLEALLOCATOR_EMPTY => return Ok(false),
            autre => autre.context("AllocateSample")?,
        };
        let (cible, tranche) = texture_de(&echantillon)?;
        self.ouvrir_texture(image)?;
        let source = self.textures.back().context("texture perdue")?;
        let sortie = (self.reglages.largeur, self.reglages.hauteur);
        let conversion = source.verrouiller(|| {
            let contenu = (image.largeur, image.hauteur);
            self.convertisseur.convertir(&source.texture, contenu, (&cible, tranche), sortie)
        });
        let Some(conversion) = conversion else { return Ok(false) };
        conversion?;
        if cle && let Err(e) = regler(&self.codec, &IMAGE_CLE) {
            tracing::warn!("image clé refusée : {e}");
        }
        let duree = 10_000_000 / i64::from(self.reglages.images_par_seconde.max(1));
        // SAFETY: l'échantillon contient une texture NV12 de la taille négociée. L'encodeur garde
        // sa propre référence ; la texture revient à l'allocateur quand il la lâche.
        unsafe {
            echantillon.SetSampleTime(instant_us * 10)?;
            echantillon.SetSampleDuration(duree)?;
            self.transformation.ProcessInput(self.entree, &echantillon, 0)
        }
        .context("ProcessInput")?;
        Ok(true)
    }

    fn prendre(&mut self) -> Result<Option<ImageEncodee>> {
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
                renegocier(&self.transformation, self.sortie, &self.reglages)?;
                return Ok(None);
            }
            autre => autre.context("ProcessOutput")?,
        }
        let echantillon = echantillon.context("ProcessOutput n'a rien rendu")?;
        // SAFETY: l'échantillon est valide.
        let instant = unsafe { echantillon.GetSampleTime() }.context("GetSampleTime")?;
        let (donnees, cle) =
            self.en_tetes.completer(lire_echantillon(&echantillon, <[u8]>::to_vec)?);
        Ok(Some(ImageEncodee { donnees, horodatage_us: instant / 10, cle }))
    }
}

/// Montre les octets d'un échantillon, réunis en un seul bloc.
pub fn lire_echantillon<T>(echantillon: &IMFSample, lire: impl FnOnce(&[u8]) -> T) -> Result<T> {
    // SAFETY: le tampon reste verrouillé pendant la lecture de `longueur` octets.
    unsafe {
        let tampon = echantillon.ConvertToContiguousBuffer().context("Convert")?;
        let (mut debut, mut longueur) = (std::ptr::null_mut(), 0);
        tampon.Lock(&mut debut, None, Some(&mut longueur)).context("Lock")?;
        let resultat = lire(slice::from_raw_parts(debut, longueur as usize));
        tampon.Unlock().context("Unlock")?;
        Ok(resultat)
    }
}

impl Drop for Puce {
    fn drop(&mut self) {
        eteindre(&self.activation, &self.transformation);
        // SAFETY: l'allocateur est valide et ne sert plus.
        let _ = unsafe { self.reserve.UninitializeSampleAllocator() };
        // L'arrêt réveille le fil d'événements avec MF_E_SHUTDOWN. Un pilote fautif ne doit pas
        // bloquer le programme : au-delà de 2 s, le fil est abandonné.
        let limite = Instant::now() + Duration::from_secs(2);
        while self.ecoute.as_ref().is_some_and(|fil| !fil.is_finished()) {
            if Instant::now() > limite {
                tracing::warn!("le fil d'événements de l'encodeur ne s'arrête pas");
                break;
            }
            thread::sleep(Duration::from_millis(5));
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
fn ecouter(generateur: IMFMediaEventGenerator, envoi: Sender<Evenement>) -> Result<JoinHandle<()>> {
    struct Partage(IMFMediaEventGenerator);
    // SAFETY: le générateur d'événements d'un MFT asynchrone s'utilise depuis n'importe quel fil du
    // MTA, gardé ouvert par `preparer_com`.
    unsafe impl Send for Partage {}
    let partage = Partage(generateur);
    thread::Builder::new()
        .name("encodeur".into())
        .spawn(move || {
            let Partage(generateur) = { partage };
            loop {
                // SAFETY: le générateur est valide. GetEvent attend, puis rend MF_E_SHUTDOWN à
                // l'arrêt.
                let evenement = unsafe {
                    generateur
                        .GetEvent(MF_EVENT_FLAG_NONE)
                        .and_then(|e| e.GetStatus()?.ok().and_then(|()| e.GetType()))
                };
                let message = match evenement.map(|t| MF_EVENT_TYPE(t as i32)) {
                    Ok(METransformNeedInput) => Evenement::Besoin,
                    Ok(METransformHaveOutput) => Evenement::Sortie,
                    Ok(_) => continue,
                    // Après un arrêt voulu, plus personne ne lit ce message.
                    Err(e) => {
                        let _ = envoi.send(Evenement::Panne(e));
                        return;
                    }
                };
                if envoi.send(message).is_err() {
                    return;
                }
            }
        })
        .context("fil de l'encodeur")
}

fn creer_reserve(
    gestionnaire: &IMFDXGIDeviceManager,
    format: &IMFMediaType,
) -> Result<IMFVideoSampleAllocatorEx> {
    let rendu = D3D11_BIND_RENDER_TARGET.0 as u32;
    let mut erreur = None;
    // Certains pilotes refusent la seconde liaison sur une texture où l'on dessine.
    for liaisons in [rendu | D3D11_BIND_VIDEO_ENCODER.0 as u32, rendu] {
        let mut brute = std::ptr::null_mut();
        // SAFETY: l'IID est celui du type lu juste après, `from_raw` prend la référence rendue.
        let reserve = unsafe {
            MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut brute)
                .context("MFCreateVideoSampleAllocatorEx")?;
            IMFVideoSampleAllocatorEx::from_raw(brute)
        };
        let mut attributs = None;
        // SAFETY: toutes les interfaces sont valides, la sortie est locale.
        let essai = unsafe {
            reserve.SetDirectXManager(gestionnaire).context("SetDirectXManager")?;
            MFCreateAttributes(&mut attributs, 2).context("MFCreateAttributes")?;
            let attributs = attributs.context("MFCreateAttributes n'a rien rendu")?;
            attributs.SetUINT32(&MF_SA_D3D11_USAGE, D3D11_USAGE_DEFAULT.0 as u32)?;
            attributs.SetUINT32(&MF_SA_D3D11_BINDFLAGS, liaisons)?;
            reserve.InitializeSampleAllocatorEx(4, RESERVE, &attributs, format)
        };
        match essai {
            Ok(()) => return Ok(reserve),
            Err(e) => erreur = Some(e),
        }
    }
    Err(erreur.context("aucun essai")?).context("InitializeSampleAllocatorEx")
}

fn texture_de(echantillon: &IMFSample) -> Result<(ID3D11Texture2D, u32)> {
    // SAFETY: l'échantillon vient de l'allocateur : il a un tampon, qui contient une texture D3D11.
    unsafe {
        let tampon = echantillon.GetBufferByIndex(0).context("GetBufferByIndex")?;
        // Certains encodeurs lisent cette longueur, laissée à zéro par l'allocateur.
        if let Ok(longueur) = tampon.GetMaxLength() {
            let _ = tampon.SetCurrentLength(longueur);
        }
        let dxgi: IMFDXGIBuffer = tampon.cast().context("IMFDXGIBuffer")?;
        let mut brute = std::ptr::null_mut();
        dxgi.GetResource(&ID3D11Texture2D::IID, &mut brute).context("GetResource")?;
        let texture = ID3D11Texture2D::from_raw(brute);
        Ok((texture, dxgi.GetSubresourceIndex().context("GetSubresourceIndex")?))
    }
}

enum Valeur {
    Entier(u32),
    Vrai,
}

type Propriete = (&'static str, GUID, Valeur);

const IMAGE_CLE: Propriete = ("image clé", CODECAPI_AVEncVideoForceKeyFrame, Valeur::Entier(1));

fn debit(bits_s: u32) -> Propriete {
    ("débit", CODECAPI_AVEncCommonMeanBitRate, Valeur::Entier(bits_s))
}

fn proprietes(r: &ReglagesEncodage) -> [Propriete; 6] {
    let constant = eAVEncCommonRateControlMode_CBR.0 as u32;
    [
        ("débit constant", CODECAPI_AVEncCommonRateControlMode, Valeur::Entier(constant)),
        debit(r.debit_bits_s),
        // En octets : un quart de seconde, pour qu'une image clé ne fasse pas de pic trop long.
        ("tampon", CODECAPI_AVEncCommonBufferSize, Valeur::Entier(r.debit_bits_s / 32)),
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

/// Deux nombres dans un attribut de 64 bits : une taille, ou une fraction.
pub fn paire(haut: u32, bas: u32) -> u64 {
    u64::from(haut) << 32 | u64::from(bas)
}

fn type_video(sous_type: &GUID, r: &ReglagesEncodage) -> Result<IMFMediaType> {
    // SAFETY: `t` est un type neuf, les clés et les valeurs vivent pendant les appels.
    unsafe {
        let t = MFCreateMediaType().context("MFCreateMediaType")?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, sous_type)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, paire(r.largeur, r.hauteur))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, paire(r.images_par_seconde.max(1), 1))?;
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

/// L'encodeur propose lui-même son nouveau format.
fn renegocier(transformation: &IMFTransform, sortie: u32, r: &ReglagesEncodage) -> Result<()> {
    // SAFETY: la transformation est valide, le type rendu vit pendant le second appel.
    let propose = unsafe {
        transformation
            .GetOutputAvailableType(sortie, 0)
            .and_then(|t| transformation.SetOutputType(sortie, &t, 0))
    };
    propose.or_else(|_| negocier(transformation, sortie, r))
}

fn negocier(transformation: &IMFTransform, sortie: u32, r: &ReglagesEncodage) -> Result<()> {
    let mut erreur = None;
    // Le profil élevé donne la meilleure image à débit égal.
    for profil in
        [eAVEncH264VProfile_High, eAVEncH264VProfile_Main, eAVEncH264VProfile_ConstrainedBase]
    {
        let t = type_video(&MFVideoFormat_H264, r)?;
        // SAFETY: le type est complet et vit pendant l'appel.
        let essai = unsafe {
            t.SetUINT32(&MF_MT_AVG_BITRATE, r.debit_bits_s)?;
            t.SetUINT32(&MF_MT_MPEG2_PROFILE, profil.0 as u32)?;
            transformation.SetOutputType(sortie, &t, 0)
        };
        match essai {
            Ok(()) => return Ok(()),
            Err(e) => erreur = Some(e),
        }
    }
    Err(erreur.context("aucun essai")?).context("SetOutputType H264")
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_api::factice::image_test;

    /// Rend chaque image après `delais[n]` ms, ou seulement quand la suivante arrive.
    struct Simule {
        envoi: Sender<Evenement>,
        sorties: (Sender<ImageEncodee>, Receiver<ImageEncodee>),
        retenue: Option<ImageEncodee>,
        retient: bool,
        delais: VecDeque<u64>,
    }

    fn file(retient: bool, delais: &[u64]) -> File<Simule> {
        let (envoi, evenements) = mpsc::channel();
        envoi.send(Evenement::Besoin).unwrap();
        let delais = delais.iter().copied().collect();
        let sorties = mpsc::channel();
        File::nouvelle(Simule { envoi, sorties, retenue: None, retient, delais }, evenements)
    }

    impl Moteur for Simule {
        fn donner(&mut self, _: &ImageVideo, horodatage_us: i64, cle: bool) -> Result<bool> {
            let neuve = ImageEncodee { donnees: vec![], horodatage_us, cle };
            let image = if self.retient { self.retenue.replace(neuve) } else { Some(neuve) };
            let delai = Duration::from_millis(self.delais.pop_front().unwrap_or(0));
            let (envoi, sorties) = (self.envoi.clone(), self.sorties.0.clone());
            thread::spawn(move || {
                thread::sleep(delai);
                // Le test est peut-être déjà fini.
                if let Some(image) = image {
                    let _ = sorties.send(image);
                    let _ = envoi.send(Evenement::Sortie);
                }
                let _ = envoi.send(Evenement::Besoin);
            });
            Ok(true)
        }

        fn prendre(&mut self) -> Result<Option<ImageEncodee>> {
            Ok(Some(self.sorties.1.recv()?))
        }
    }

    /// Moments rendus pour les images 1, 2, 3…
    fn encoder(file: &mut File<Simule>, images: std::ops::RangeInclusive<i64>) -> Vec<Option<i64>> {
        images
            .map(|t| {
                let image = image_test(16, 16, 0, t);
                file.encoder(&image, &mut false).unwrap().map(|i| i.horodatage_us)
            })
            .collect()
    }

    #[test]
    fn chaque_image_sort_dans_son_appel() {
        let mut file = file(false, &[5, 5, 5]);
        assert_eq!(encoder(&mut file, 1..=6), (1..=6).map(Some).collect::<Vec<_>>());
    }

    #[test]
    fn un_retard_se_rattrape() {
        // L'image 2 met 150 ms : elle sort à l'appel suivant, qui passe l'image 3.
        let mut file = file(false, &[0, 150]);
        assert_eq!(encoder(&mut file, 1..=5), [Some(1), None, Some(2), Some(4), Some(5)]);
    }

    #[test]
    fn encodeur_qui_garde_une_image() {
        let mut file = file(true, &[]);
        assert_eq!(encoder(&mut file, 1..=2), [None, None]);
        assert!(file.retient);
        // Plus d'attente : chaque appel rend l'image d'avant.
        let debut = Instant::now();
        let mut rendues = vec![];
        for t in 3..=8 {
            thread::sleep(Duration::from_millis(20));
            rendues.extend(encoder(&mut file, t..=t));
        }
        assert!(debut.elapsed() < Duration::from_millis(400), "{:?}", debut.elapsed());
        assert!(rendues.windows(2).all(|r| r[0] < r[1]), "{rendues:?}");
        assert!(rendues[5] >= Some(6), "{rendues:?}");
    }

    #[test]
    fn temps_croissants_et_cle_gardee_jusqu_au_depart() {
        let mut file = file(false, &[]);
        let image = image_test(16, 16, 0, 7);
        let mut cle = true;
        let premiere = file.encoder(&image, &mut cle).unwrap().unwrap();
        assert_eq!((premiere.horodatage_us, premiere.cle, cle), (7, true, false));
        // La même image, répétée devant un écran immobile.
        let seconde = file.encoder(&image, &mut cle).unwrap().unwrap();
        assert_eq!((seconde.horodatage_us, seconde.cle), (8, false));
    }

    #[test]
    fn encodeur_muet() {
        let (_envoi, evenements) = mpsc::channel();
        let (envoi, sorties) = (mpsc::channel().0, mpsc::channel());
        let moteur =
            Simule { envoi, sorties, retenue: None, retient: false, delais: VecDeque::new() };
        let mut file = File::nouvelle(moteur, evenements);
        let image = image_test(16, 16, 0, 0);
        let mut cle = true;
        file.refus = REFUS_MAX - 1;
        assert_eq!(file.encoder(&image, &mut cle).unwrap(), None);
        assert!(cle);
        assert!(file.encoder(&image, &mut cle).is_err());
    }

    /// Sans carte graphique, l'absence d'encodeur se dit au lieu de faire semblant.
    #[test]
    fn encodeur_materiel() {
        use media_api::Encodeur as _;
        let mut encodeur = match Encodeur::nouveau().map_err(erreur) {
            Ok(encodeur) => encodeur,
            Err(e) => return eprintln!("SAUTÉ, encodeur matériel : {e}"),
        };
        assert!(encodeur.infos().materiel);
        let image = image_test(16, 16, 0, 0);
        assert!(encodeur.encoder(&image).is_err(), "encodeur non configuré");
    }
}
