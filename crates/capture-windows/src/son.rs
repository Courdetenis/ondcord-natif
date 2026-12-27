//! Son du système par processus : loopback WASAPI, Windows build 20348 au minimum.

use crate::systeme::{build_windows, erreur, preparer_com};
use anyhow::{Context, Result};
use media_api::{CaptureSonSysteme, ErreurMedia, ModeSon, RecepteurSon, Resultat};
use std::{
    mem::ManuallyDrop,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{self, Sender, SyncSender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Media::Audio::*,
        System::{
            Com::{
                BLOB,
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

const BUILD_MINIMAL: u32 = 20348;

/// 10 ms en 48 kHz stéréo entrelacé.
const VALEURS: usize = 960;

const FORMAT: WAVEFORMATEX = WAVEFORMATEX {
    wFormatTag: WAVE_FORMAT_PCM as u16,
    nChannels: 2,
    nSamplesPerSec: 48_000,
    nAvgBytesPerSec: 192_000,
    nBlockAlign: 4,
    wBitsPerSample: 16,
    cbSize: 0,
};

#[derive(Default)]
pub struct CaptureSon(Option<EnCours>);

struct EnCours {
    arret: Arc<AtomicBool>,
    fil: Option<JoinHandle<()>>,
}

impl Drop for EnCours {
    fn drop(&mut self) {
        self.arret.store(true, Relaxed);
        if let Some(fil) = self.fil.take() {
            let _ = fil.join();
        }
    }
}

impl CaptureSonSysteme for CaptureSon {
    fn demarrer(&mut self, mode: ModeSon, recepteur: RecepteurSon) -> Resultat<()> {
        self.arreter();
        let build = build_windows();
        if build < BUILD_MINIMAL {
            return Err(ErreurMedia::NonPrisEnCharge(format!(
                "le son par application demande Windows 11, ce PC a le build {build}"
            )));
        }
        preparer_com();
        self.0 = Some(demarrer(mode, recepteur).map_err(erreur)?);
        Ok(())
    }

    fn arreter(&mut self) {
        self.0 = None;
    }
}

fn demarrer(mode: ModeSon, recepteur: RecepteurSon) -> Result<EnCours> {
    let arret = Arc::new(AtomicBool::new(false));
    let stop = arret.clone();
    let (pret, attente) = mpsc::channel();
    let fil = thread::Builder::new()
        .name("son du partage".into())
        .spawn(move || {
            let mut blocs = Blocs::nouveaux(recepteur);
            // Le premier échec revient à l'appelant. Ensuite la capture a déjà marché : elle
            // reprend, par exemple après un redémarrage du service audio.
            while let Err(e) = capturer(mode, &mut blocs, &stop, &pret) {
                if let Err(mpsc::SendError(Err(e))) = pret.send(Err(e)) {
                    tracing::warn!("son du partage interrompu, nouvel essai : {e:#}");
                    thread::sleep(Duration::from_millis(500));
                } else {
                    return;
                }
                if stop.load(Relaxed) {
                    return;
                }
            }
        })
        .context("fil audio")?;
    let en_cours = EnCours { arret, fil: Some(fil) };
    attente.recv().context("le fil audio s'est arrêté")??;
    Ok(en_cours)
}

/// Découpe les paquets de Windows en blocs de 10 ms, sans allocation.
struct Blocs {
    bloc: [f32; VALEURS],
    rempli: usize,
    recepteur: RecepteurSon,
}

impl Blocs {
    fn nouveaux(recepteur: RecepteurSon) -> Self {
        Self { bloc: [0.0; VALEURS], rempli: 0, recepteur }
    }

    fn ajouter(&mut self, valeurs: impl Iterator<Item = f32>) {
        for valeur in valeurs {
            self.bloc[self.rempli] = valeur;
            self.rempli += 1;
            if self.rempli == VALEURS {
                (self.recepteur)(&self.bloc);
                self.rempli = 0;
            }
        }
    }
}

struct Evenement(HANDLE);

impl Drop for Evenement {
    fn drop(&mut self) {
        // SAFETY: le descripteur est à nous et n'est fermé qu'ici.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn capturer(
    mode: ModeSon,
    blocs: &mut Blocs,
    arret: &AtomicBool,
    pret: &Sender<Result<()>>,
) -> Result<()> {
    // Déclaré avant `client`, donc fermé après lui.
    // SAFETY: événement anonyme à remise à zéro automatique.
    let evenement =
        Evenement(unsafe { CreateEventW(None, false, false, None) }.context("CreateEventW")?);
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

    let resultat = lire(&capture, evenement.0, arret, blocs);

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
    blocs: &mut Blocs,
) -> Result<()> {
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
            if drapeaux & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || debut.is_null() {
                blocs.ajouter(std::iter::repeat_n(0.0, valeurs));
            } else {
                // SAFETY: Windows garantit `trames` trames de 2 valeurs de 16 bits, alignées sur le
                // format demandé, jusqu'à ReleaseBuffer.
                let paquet = unsafe { std::slice::from_raw_parts(debut.cast::<i16>(), valeurs) };
                blocs.ajouter(paquet.iter().map(|&v| f32::from(v) / 32_768.0));
            }
            // SAFETY: rend exactement le paquet lu.
            unsafe { capture.ReleaseBuffer(trames) }.context("ReleaseBuffer")?;
        }
    }
    Ok(())
}

/// Client audio rendu par un autre fil.
struct Activation(windows::core::Result<IAudioClient>);

// SAFETY: IAudioClient est agile, et le MTA est gardé ouvert par `preparer_com`.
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

/// Les processus enfants suivent celui qui est désigné, dans les deux modes.
fn activer(mode: ModeSon) -> Result<IAudioClient> {
    let (processus, sens) = match mode {
        ModeSon::ToutSaufOndCord => {
            (std::process::id(), PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE)
        }
        ModeSon::Application { processus } => {
            (processus, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE)
        }
    };
    let parametres = Box::into_raw(Box::new(AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: processus,
                ProcessLoopbackMode: sens,
            },
        },
    }));
    // `ManuallyDrop` : la destruction de PROPVARIANT libérerait `parametres` à sa façon.
    let variante = Box::into_raw(Box::new(ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                        pBlobData: parametres.cast(),
                    },
                },
            }),
        },
    })));
    let (envoi, attente) = mpsc::sync_channel(1);
    let reponse: IActivateAudioInterfaceCompletionHandler = Reponse(Mutex::new(Some(envoi))).into();
    // SAFETY: `parametres` et `variante` vivent jusqu'à la réponse ; Windows garde sa propre
    // référence sur `reponse`.
    let operation = unsafe {
        ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(variante.cast_const().cast()),
            &reponse,
        )
    };
    let reponse = operation.map(|_| attente.recv_timeout(Duration::from_secs(5)));
    // Sans réponse, Windows peut encore lire ces quelques octets : ils sont abandonnés.
    if !matches!(reponse, Ok(Err(_))) {
        // SAFETY: Windows a répondu ou refusé : plus personne ne les lit. Ils viennent de
        // `Box::into_raw`.
        unsafe {
            drop(Box::from_raw(variante));
            drop(Box::from_raw(parametres));
        }
    }
    let Activation(client) = reponse
        .context("ActivateAudioInterfaceAsync")?
        .context("le service audio de Windows ne répond pas")?;
    client.context("activation du loopback par processus")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::systeme::machine_jetable;

    #[test]
    fn blocs_de_10_ms() {
        let (envoi, reception) = mpsc::channel();
        let mut blocs = Blocs::nouveaux(Box::new(move |bloc| envoi.send(bloc.to_vec()).unwrap()));
        // Des paquets de 441 trames, comme ceux d'une carte en 44,1 kHz.
        for paquet in 0..5 {
            blocs.ajouter((0..882).map(|n| (paquet * 882 + n) as f32));
        }
        let recus: Vec<Vec<f32>> = reception.try_iter().collect();
        assert_eq!(recus.len(), 4);
        assert!(recus.iter().all(|b| b.len() == VALEURS));
        assert!(recus.concat().iter().enumerate().all(|(n, v)| *v == n as f32));
    }

    #[test]
    fn capture_reelle() {
        if !machine_jetable("son du système") {
            return;
        }
        let mut capture = CaptureSon::default();
        for mode in [ModeSon::ToutSaufOndCord, ModeSon::Application { processus: 4 }] {
            let (envoi, reception) = mpsc::channel();
            match capture.demarrer(mode, Box::new(move |bloc| envoi.send(bloc.len()).unwrap())) {
                Ok(()) => thread::sleep(Duration::from_millis(300)),
                Err(e) => eprintln!("SAUTÉ, son du système en mode {mode:?} : {e}"),
            }
            capture.arreter();
            // Rien ne joue : zéro bloc est normal, un bloc d'une autre taille non.
            assert!(reception.iter().all(|taille| taille == VALEURS));
        }
    }
}
