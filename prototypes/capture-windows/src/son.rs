//! Son du système par processus (loopback WASAPI), et un son de test.

use crate::{journal::version_windows, note};
use anyhow::{Context, Result, bail};
use std::{
    ffi::c_void,
    mem::ManuallyDrop,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{self, Sender, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Media::Audio::*,
        System::{
            Com::{
                BLOB, CLSCTX_ALL, CoCreateInstance,
                StructuredStorage::{
                    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
                },
            },
            Threading::{
                AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW,
                WaitForSingleObject,
            },
            Variant::VT_BLOB,
        },
    },
    core::{HRESULT, Interface, Ref, implement, w},
};

/// Premier Windows avec le loopback par processus.
pub const BUILD_MINIMAL: u32 = 20348;

/// 10 ms en 48 kHz stéréo entrelacé.
pub const VALEURS: usize = 960;
pub type Bloc = [i16; VALEURS];

/// Seul le lecteur attend. Le producteur temps réel ne prend aucun verrou.
pub fn attendre(file: &mut rtrb::Consumer<Bloc>, fin: Option<Instant>) -> Option<Bloc> {
    loop {
        if let Ok(bloc) = file.pop() {
            return Some(bloc);
        }
        if file.is_abandoned() {
            std::sync::atomic::fence(std::sync::atomic::Ordering::Acquire);
            return file.pop().ok();
        }
        if fin.is_some_and(|limite| Instant::now() >= limite) {
            return None;
        }
        thread::sleep(Duration::from_millis(2));
    }
}

const FORMAT: WAVEFORMATEX = WAVEFORMATEX {
    wFormatTag: WAVE_FORMAT_PCM as u16,
    nChannels: 2,
    nSamplesPerSec: 48_000,
    nAvgBytesPerSec: 192_000,
    nBlockAlign: 4,
    wBitsPerSample: 16,
    cbSize: 0,
};

#[derive(Debug, Clone, Copy)]
pub enum Mode {
    /// Tout le PC sauf ce processus et ses enfants.
    Sauf(u32),
    /// Ce processus et ses enfants.
    Seulement(u32),
}

pub struct CaptureSon {
    arret: Arc<AtomicBool>,
    fil: Option<JoinHandle<()>>,
}

impl CaptureSon {
    /// `recepteur` est appelé sur le fil audio : ni verrou, ni allocation, ni journal.
    pub fn demarrer(mode: Mode, recepteur: impl FnMut(&Bloc) + Send + 'static) -> Result<Self> {
        let (_, build) = version_windows();
        if build < BUILD_MINIMAL {
            bail!(
                "Windows build {build} : le son par application demande le build {BUILD_MINIMAL}, \
                 donc Windows 11"
            );
        }
        let arret = Arc::new(AtomicBool::new(false));
        let stop = arret.clone();
        let (pret, attente) = mpsc::channel();
        let fil = thread::spawn(move || {
            if let Err(e) = capturer(mode, recepteur, &stop, &pret) {
                // Après le démarrage, plus personne n'écoute `pret`.
                if let Err(mpsc::SendError(Err(e))) = pret.send(Err(e)) {
                    note!("Son arrêté : {e:#}");
                }
            }
        });
        let capture = Self { arret, fil: Some(fil) };
        attente.recv().context("le fil audio s'est arrêté")??;
        Ok(capture)
    }
}

impl Drop for CaptureSon {
    fn drop(&mut self) {
        self.arret.store(true, Relaxed);
        if let Some(fil) = self.fil.take() {
            let _ = fil.join();
        }
    }
}

struct Evenement(HANDLE);

impl Evenement {
    fn nouveau() -> Result<Self> {
        // SAFETY: événement anonyme à remise à zéro automatique.
        unsafe { CreateEventW(None, false, false, None) }.map(Self).context("CreateEventW")
    }
}

impl Drop for Evenement {
    fn drop(&mut self) {
        // SAFETY: le descripteur est à nous et n'est fermé qu'ici.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn capturer(
    mode: Mode,
    mut recepteur: impl FnMut(&Bloc),
    arret: &AtomicBool,
    pret: &Sender<Result<()>>,
) -> Result<()> {
    // Déclaré avant `client`, donc fermé après lui.
    let evenement = Evenement::nouveau()?;
    let client = activer(mode)?;
    // SAFETY: le client est neuf. Format, drapeaux et durées sont ceux de l'exemple
    // ApplicationLoopback de Microsoft, en 48 kHz. L'événement vit plus longtemps que le client.
    let capture: IAudioCaptureClient = unsafe {
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK
                    | AUDCLNT_STREAMFLAGS_EVENTCALLBACK
                    | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
                0,
                0,
                &FORMAT,
                None,
            )
            .context("IAudioClient::Initialize")?;
        client.SetEventHandle(evenement.0).context("SetEventHandle")?;
        client.GetService().context("IAudioCaptureClient")?
    };
    let mut tache = 0;
    // SAFETY: nom de tâche connu de Windows, sortie locale. Un refus laisse la priorité normale.
    let priorite = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut tache) };
    // SAFETY: le client est initialisé.
    unsafe { client.Start() }.context("IAudioClient::Start")?;
    let _ = pret.send(Ok(()));

    let resultat = lire(&capture, evenement.0, arret, &mut recepteur);

    // SAFETY: le client est démarré ; le descripteur de priorité vient de ce fil.
    unsafe {
        let _ = client.Stop();
        if let Ok(p) = priorite {
            let _ = AvRevertMmThreadCharacteristics(p);
        }
    }
    resultat
}

fn lire(
    capture: &IAudioCaptureClient,
    evenement: HANDLE,
    arret: &AtomicBool,
    recepteur: &mut impl FnMut(&Bloc),
) -> Result<()> {
    let mut bloc = [0i16; VALEURS];
    let mut rempli = 0;
    while !arret.load(Relaxed) {
        // SAFETY: l'événement est ouvert. Le délai laisse voir la demande d'arrêt.
        unsafe { WaitForSingleObject(evenement, 200) };
        // Un réveil peut couvrir plusieurs paquets.
        // SAFETY: la capture est démarrée.
        while unsafe { capture.GetNextPacketSize() }.context("GetNextPacketSize")? > 0 {
            let (mut debut, mut trames, mut drapeaux) = (std::ptr::null_mut(), 0, 0);
            // SAFETY: sorties locales. Chaque GetBuffer a son ReleaseBuffer.
            unsafe { capture.GetBuffer(&mut debut, &mut trames, &mut drapeaux, None, None) }
                .context("GetBuffer")?;
            let valeurs = trames as usize * 2;
            let muet = drapeaux & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || debut.is_null();
            let mut lues = 0;
            while lues < valeurs {
                let n = (valeurs - lues).min(VALEURS - rempli);
                let place = &mut bloc[rempli..rempli + n];
                if muet {
                    place.fill(0);
                } else {
                    // SAFETY: Windows garantit `trames` trames de 2 valeurs de 16 bits, alignées
                    // sur le format demandé, jusqu'à ReleaseBuffer.
                    place.copy_from_slice(unsafe {
                        std::slice::from_raw_parts(debut.cast::<i16>().add(lues), n)
                    });
                }
                lues += n;
                rempli += n;
                if rempli == VALEURS {
                    recepteur(&bloc);
                    rempli = 0;
                }
            }
            // SAFETY: rend exactement le paquet lu.
            unsafe { capture.ReleaseBuffer(trames) }.context("ReleaseBuffer")?;
        }
    }
    Ok(())
}

/// Client audio rendu par un autre fil.
struct Activation(windows::core::Result<IAudioClient>);

// SAFETY: IAudioClient est agile, et tout le programme tourne dans le MTA.
unsafe impl Send for Activation {}

/// `#[implement]` rend l'objet agile, ce que demande ActivateAudioInterfaceAsync.
#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Reponse(Mutex<Option<SyncSender<Activation>>>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Reponse_Impl {
    fn ActivateCompleted(
        &self,
        operation: Ref<IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let (mut etat, mut interface) = (HRESULT(0), None);
        // SAFETY: Windows appelle cette méthode une fois l'opération finie ; sorties locales.
        let resultat = unsafe { operation.ok()?.GetActivateResult(&mut etat, &mut interface) }
            .and_then(|()| etat.ok())
            .and_then(|()| interface.ok_or_else(windows::core::Error::empty)?.cast());
        if let Some(envoi) = self.0.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let _ = envoi.send(Activation(resultat));
        }
        Ok(())
    }
}

fn activer(mode: Mode) -> Result<IAudioClient> {
    let (processus, sens) = match mode {
        Mode::Sauf(p) => (p, PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE),
        Mode::Seulement(p) => (p, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE),
    };
    let mut parametres = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: processus,
                ProcessLoopbackMode: sens,
            },
        },
    };
    // `ManuallyDrop` : la destruction de PROPVARIANT libérerait `parametres`, qui est sur la pile.
    let variante = ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: size_of_val(&parametres) as u32,
                        pBlobData: (&raw mut parametres).cast(),
                    },
                },
            }),
        },
    });
    let (envoi, attente) = mpsc::sync_channel(1);
    let reponse: IActivateAudioInterfaceCompletionHandler = Reponse(Mutex::new(Some(envoi))).into();
    // SAFETY: `parametres`, `variante` et `reponse` vivent jusqu'à la fin de cette fonction ;
    // Windows garde en plus sa propre référence sur `reponse`.
    let _operation = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&*variante),
            &reponse,
        )
    }
    .context("ActivateAudioInterfaceAsync")?;
    // Sans délai maximal : Windows lit peut-être encore `parametres` avant sa réponse.
    let Activation(client) = attente.recv().context("activation du loopback sans réponse")?;
    client.context("activation du loopback par processus")
}

/// Joue un son pur sur la sortie par défaut, depuis ce processus. Bloque pendant `duree`.
pub fn jouer(frequence: f32, amplitude: f32, duree: Duration) -> Result<()> {
    // SAFETY: création standard d'un client de lecture partagé ; toutes les sorties sont locales.
    let (client, rendu, taille) = unsafe {
        let enumerateur: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .context("MMDeviceEnumerator")?;
        let sortie = enumerateur
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .context("aucune sortie audio par défaut")?;
        let client: IAudioClient =
            sortie.Activate(CLSCTX_ALL, None).context("IAudioClient de la sortie")?;
        client
            .Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY,
                1_000_000,
                0,
                &FORMAT,
                None,
            )
            .context("ouverture de la sortie")?;
        let rendu: IAudioRenderClient = client.GetService().context("IAudioRenderClient")?;
        let taille = client.GetBufferSize().context("GetBufferSize")?;
        client.Start().context("démarrage de la sortie")?;
        (client, rendu, taille)
    };
    let fin = Instant::now() + duree;
    let mut n = 0u32;
    while Instant::now() < fin {
        // SAFETY: GetBuffer rend la place de `libres` trames de 2 valeurs de 16 bits, écrites en
        // entier avant ReleaseBuffer.
        unsafe {
            let libres = taille - client.GetCurrentPadding().context("GetCurrentPadding")?;
            if libres > 0 {
                let debut: *mut c_void = rendu.GetBuffer(libres).context("GetBuffer")?.cast();
                let place =
                    std::slice::from_raw_parts_mut(debut.cast::<[i16; 2]>(), libres as usize);
                for trame in place {
                    let phase = (f64::from(n) * f64::from(frequence) / 48_000.0).fract();
                    let v = (phase * std::f64::consts::TAU).sin() as f32 * amplitude;
                    *trame = [(v * 32_767.0) as i16; 2];
                    n += 1;
                }
                rendu.ReleaseBuffer(libres, 0).context("ReleaseBuffer")?;
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
    // SAFETY: le client est démarré.
    unsafe { client.Stop() }.context("arrêt de la sortie")
}
