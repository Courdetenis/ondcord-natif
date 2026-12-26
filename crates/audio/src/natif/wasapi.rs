//! WASAPI en mode partagé, un fil « Pro Audio » par flux, réveillé par la carte son.

use super::{Produit, Recoit, Role};
use crate::chaine::{CADENCE, maintenant};
use anyhow::{Context, Result, anyhow};
use media_api::{Peripherique, Peripheriques};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::Duration;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize, STGM_READ,
};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW, CreateEventW,
    WaitForSingleObject,
};
use windows::core::{HSTRING, w};

/// COM initialisé sur le fil courant, le temps que vit cette valeur.
struct Com;

impl Com {
    fn new() -> Result<Self> {
        // SAFETY: équilibré par `CoUninitialize` sur le même fil, dans `Drop`.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().context("COM")?;
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: suit un `CoInitializeEx` réussi sur ce fil.
        unsafe { CoUninitialize() }
    }
}

fn enumerateur() -> Result<IMMDeviceEnumerator> {
    // SAFETY: COM est initialisé par l'appelant.
    Ok(unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }?)
}

fn identifiant(appareil: &IMMDevice) -> Result<String> {
    // SAFETY: la chaîne rendue par `GetId` nous appartient, on la libère après la copie.
    unsafe {
        let brut = appareil.GetId()?;
        let texte = brut.to_string();
        CoTaskMemFree(Some(brut.0 as _));
        Ok(texte?)
    }
}

pub fn lister() -> Result<Peripheriques> {
    let _com = Com::new()?;
    let enumerateur = enumerateur()?;
    let liste = |sens: EDataFlow| -> Result<Vec<Peripherique>> {
        // SAFETY: appels COM sur des objets vivants.
        unsafe {
            let defaut = enumerateur.GetDefaultAudioEndpoint(sens, eConsole).ok();
            let defaut = defaut.map(|a| identifiant(&a)).transpose()?;
            let trouves = enumerateur.EnumAudioEndpoints(sens, DEVICE_STATE_ACTIVE)?;
            (0..trouves.GetCount()?)
                .map(|rang| {
                    let appareil = trouves.Item(rang)?;
                    let id = identifiant(&appareil)?;
                    let nom = appareil
                        .OpenPropertyStore(STGM_READ)?
                        .GetValue(&PKEY_Device_FriendlyName)?
                        .to_string();
                    Ok(Peripherique { par_defaut: defaut.as_ref() == Some(&id), id, nom })
                })
                .collect()
        }
    };
    Ok(Peripheriques { micros: liste(eCapture)?, sorties: liste(eRender)? })
}

/// Vrai si les réglages de confidentialité de Windows bloquent le micro.
pub fn refus(erreur: &anyhow::Error) -> bool {
    erreur.downcast_ref::<windows::core::Error>().is_some_and(|e| e.code() == E_ACCESSDENIED)
}

/// L'appareil voulu s'il est branché, sinon celui par défaut. `None` : aucun.
pub fn resoudre(sortie: bool, voulue: &Option<String>) -> Option<String> {
    let _com = Com::new().ok()?;
    let enumerateur = enumerateur().ok()?;
    // SAFETY: appels COM sur des objets vivants.
    let appareil = unsafe {
        voulue
            .as_ref()
            .and_then(|id| enumerateur.GetDevice(&HSTRING::from(id.as_str())).ok())
            .filter(|a| a.GetState().is_ok_and(|etat| etat == DEVICE_STATE_ACTIVE))
            .or_else(|| {
                // eConsole : le rôle « communications » ferait baisser le son des autres programmes.
                let sens = if sortie { eRender } else { eCapture };
                enumerateur.GetDefaultAudioEndpoint(sens, eConsole).ok()
            })?
    };
    identifiant(&appareil).ok()
}

/// Un flux ouvert. Il s'arrête quand cette valeur disparaît.
pub struct Flux {
    arret: Arc<AtomicBool>,
    fil: Option<JoinHandle<()>>,
}

impl Drop for Flux {
    fn drop(&mut self) {
        self.arret.store(true, Relaxed);
        if let Some(fil) = self.fil.take() {
            let _ = fil.join();
        }
    }
}

impl Flux {
    /// Faux si l'appareil a disparu.
    pub fn vivant(&self) -> bool {
        self.fil.as_ref().is_some_and(|fil| !fil.is_finished())
    }
}

/// `cible` : ce que rend [`resoudre`].
pub fn ouvrir(role: Role, cible: Option<String>) -> Result<Flux> {
    let cible = cible.context("aucun appareil")?;
    let arret: Arc<AtomicBool> = Arc::default();
    let (pret, reponse) = mpsc::channel();
    let fil = std::thread::Builder::new().name(format!("ondcord-{}", role.nom())).spawn({
        let arret = arret.clone();
        move || {
            // Après l'ouverture, une erreur termine le fil : `vivant` devient faux.
            if let Err(erreur) = tourner(&cible, role, &arret, &pret) {
                let _ = pret.send(Err(erreur));
            }
        }
    })?;
    let flux = Flux { arret, fil: Some(fil) };
    reponse.recv().context("le flux WASAPI ne démarre pas")??;
    Ok(flux)
}

/// Événement Windows fermé avec cette valeur.
struct Reveil(HANDLE);

impl Drop for Reveil {
    fn drop(&mut self) {
        // SAFETY: poignée créée par `CreateEventW`, fermée une seule fois.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn tourner(
    id: &str,
    role: Role,
    arret: &AtomicBool,
    pret: &mpsc::Sender<Result<()>>,
) -> Result<()> {
    let _com = Com::new()?;
    let canaux = role.canaux();
    let enumerateur = enumerateur()?;
    let bloc = canaux * 4;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
        nChannels: canaux,
        nSamplesPerSec: CADENCE as u32,
        nAvgBytesPerSec: CADENCE as u32 * bloc as u32,
        nBlockAlign: bloc,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let mut options = AUDCLNT_STREAMFLAGS_EVENTCALLBACK
        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    if matches!(role, Role::Reference(_)) {
        options |= AUDCLNT_STREAMFLAGS_LOOPBACK;
    }
    // SAFETY: appels COM sur des objets vivants ; `format` et `options` vivent pendant l'appel.
    let (client, reveil, taille) = unsafe {
        let appareil = enumerateur.GetDevice(&HSTRING::from(id))?;
        let client: IAudioClient2 = appareil.Activate(CLSCTX_ALL, None)?;
        if matches!(role, Role::Micro(_)) {
            // Micro brut, sans les effets du pilote. Certains pilotes refusent : tant pis.
            let _ = client.SetClientProperties(&AudioClientProperties {
                cbSize: size_of::<AudioClientProperties>() as u32,
                bIsOffload: false.into(),
                eCategory: AudioCategory_Other,
                Options: AUDCLNT_STREAMOPTIONS_RAW,
            });
        }
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, options, 0, 0, &format, None)?;
        let reveil = Reveil(CreateEventW(None, false, false, None)?);
        client.SetEventHandle(reveil.0)?;
        let taille = client.GetBufferSize()?;
        (client, reveil, taille)
    };
    let mut tache = 0;
    // SAFETY: chaîne constante, `tache` vit pendant l'appel.
    let priorite = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut tache) };
    let boucle =
        Boucle { client: &client, reveil: &reveil, taille, canaux: canaux as usize, arret };
    let resultat = match role {
        Role::Sortie(produire) => boucle.jouer(produire, pret),
        Role::Micro(recevoir) | Role::Reference(recevoir) => boucle.capter(recevoir, pret),
    };
    // SAFETY: le client est encore ouvert ; la priorité a été prise par ce fil.
    unsafe {
        let _ = client.Stop();
        if let Ok(priorite) = priorite {
            let _ = AvRevertMmThreadCharacteristics(priorite);
        }
    }
    resultat
}

struct Boucle<'a> {
    client: &'a IAudioClient2,
    reveil: &'a Reveil,
    taille: u32,
    canaux: usize,
    arret: &'a AtomicBool,
}

impl Boucle<'_> {
    fn attendre(&self) -> bool {
        // 10 ms au plus : l'arrêt et une boucle devenue muette n'attendent pas la carte son.
        // SAFETY: la poignée vit autant que `self`.
        unsafe { WaitForSingleObject(self.reveil.0, 10) };
        !self.arret.load(Relaxed)
    }

    fn capter(&self, mut recevoir: Recoit, pret: &mpsc::Sender<Result<()>>) -> Result<()> {
        let silence = vec![0f32; self.taille as usize * self.canaux];
        // SAFETY: `GetBuffer` rend `trames` trames au format demandé, valides jusqu'à
        // `ReleaseBuffer`.
        unsafe {
            let capture: IAudioCaptureClient = self.client.GetService()?;
            self.client.Start()?;
            pret.send(Ok(())).map_err(|_| anyhow!("ouverture abandonnée"))?;
            while self.attendre() {
                while capture.GetNextPacketSize()? > 0 {
                    let (mut donnees, mut trames, mut etat) = (std::ptr::null_mut(), 0, 0);
                    capture.GetBuffer(&mut donnees, &mut trames, &mut etat, None, None)?;
                    let n = trames as usize * self.canaux;
                    if etat & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || donnees.is_null() {
                        recevoir(&silence[..n.min(silence.len())], maintenant());
                    } else {
                        recevoir(std::slice::from_raw_parts(donnees.cast(), n), maintenant());
                    }
                    capture.ReleaseBuffer(trames)?;
                }
            }
        }
        Ok(())
    }

    fn jouer(&self, mut produire: Produit, pret: &mpsc::Sender<Result<()>>) -> Result<()> {
        // SAFETY: `GetBuffer` rend `trames` trames au format demandé, à nous jusqu'à
        // `ReleaseBuffer`.
        unsafe {
            let rendu: IAudioRenderClient = self.client.GetService()?;
            rendu.GetBuffer(self.taille)?;
            rendu.ReleaseBuffer(self.taille, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
            self.client.Start()?;
            pret.send(Ok(())).map_err(|_| anyhow!("ouverture abandonnée"))?;
            while self.attendre() {
                let trames = self.taille - self.client.GetCurrentPadding()?;
                if trames == 0 {
                    continue;
                }
                let donnees = rendu.GetBuffer(trames)?;
                let n = trames as usize * self.canaux;
                produire(std::slice::from_raw_parts_mut(donnees.cast(), n), maintenant());
                rendu.ReleaseBuffer(trames, 0)?;
            }
        }
        Ok(())
    }
}

pub fn prioriser() {
    let mut tache = 0;
    // SAFETY: chaîne constante ; Windows rend la priorité à la fin du fil.
    let _ = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut tache) };
}
