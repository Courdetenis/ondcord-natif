//! Core Audio : une file par flux, sur son propre fil temps réel. Elle convertit elle-même la cadence
//! de l'appareil.

use super::{Produit, Recoit, Role};
use crate::chaine::{CADENCE, maintenant};
use anyhow::{Context, Result, bail};
use media_api::{Peripherique, Peripheriques};
use objc2_audio_toolbox::*;
use objc2_core_audio::*;
use objc2_core_audio_types::{
    AudioStreamBasicDescription, AudioStreamPacketDescription, AudioTimeStamp,
    kAudioFormatFlagIsFloat, kAudioFormatFlagIsPacked, kAudioFormatLinearPCM,
};
use objc2_core_foundation::{CFRetained, CFString};
use std::ffi::c_void;
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering::Relaxed};

/// 10 ms par tampon : un joué, un prêt, un en cours de remplissage.
const TRAMES: usize = CADENCE / 100;
const TAMPONS: usize = 3;
/// Sans rappel depuis tout ce temps, l'appareil a disparu.
const SILENCE_NS: i64 = 2_000_000_000;

#[derive(Debug, thiserror::Error)]
#[error("micro refusé par macOS")]
struct Refus;

fn verifier(etat: i32, quoi: &'static str) -> Result<()> {
    if etat != 0 {
        bail!("{quoi} : erreur Core Audio {etat}");
    }
    Ok(())
}

fn adresse(selecteur: u32, portee: u32) -> AudioObjectPropertyAddress {
    AudioObjectPropertyAddress {
        mSelector: selecteur,
        mScope: portee,
        mElement: kAudioObjectPropertyElementMain,
    }
}

/// Taille en octets d'une propriété. Zéro si l'objet ne l'a pas.
fn taille(objet: AudioObjectID, mut ou: AudioObjectPropertyAddress) -> u32 {
    let mut octets = 0;
    // SAFETY: les deux pointeurs désignent des variables locales.
    let etat = unsafe {
        AudioObjectGetPropertyDataSize(
            objet,
            NonNull::from(&mut ou),
            0,
            ptr::null(),
            NonNull::from(&mut octets),
        )
    };
    if etat == 0 { octets } else { 0 }
}

/// Remplit `vers` et rend le nombre d'octets écrits.
///
/// # Safety
/// La propriété doit rendre des valeurs du type `T`.
unsafe fn lire<T>(objet: AudioObjectID, selecteur: u32, vers: &mut [T]) -> Option<usize> {
    let mut ou = adresse(selecteur, kAudioObjectPropertyScopeGlobal);
    let mut octets = size_of_val(vers) as u32;
    // SAFETY: Core Audio n'écrit pas plus que `octets`, la taille de `vers`.
    let etat = unsafe {
        AudioObjectGetPropertyData(
            objet,
            NonNull::from(&mut ou),
            0,
            ptr::null(),
            NonNull::from(&mut octets),
            NonNull::from(vers).cast(),
        )
    };
    (etat == 0).then_some(octets as usize)
}

fn texte(objet: AudioObjectID, selecteur: u32) -> Option<String> {
    let mut chaine = [ptr::null_mut::<CFString>()];
    // SAFETY: réservé aux propriétés CFString, dont Core Audio nous donne la propriété.
    unsafe {
        lire(objet, selecteur, &mut chaine)?;
        Some(CFRetained::from_raw(NonNull::new(chaine[0])?).to_string())
    }
}

fn systeme() -> AudioObjectID {
    kAudioObjectSystemObject as AudioObjectID
}

fn par_defaut(sortie: bool) -> Option<AudioObjectID> {
    let selecteur = if sortie {
        kAudioHardwarePropertyDefaultOutputDevice
    } else {
        kAudioHardwarePropertyDefaultInputDevice
    };
    let mut appareil = [0];
    // SAFETY: cette propriété est un AudioObjectID.
    unsafe { lire(systeme(), selecteur, &mut appareil) }?;
    (appareil[0] != 0).then_some(appareil[0])
}

/// Appareils branchés qui ont au moins une voie dans ce sens.
fn appareils(sortie: bool) -> Vec<AudioObjectID> {
    let ou = adresse(kAudioHardwarePropertyDevices, kAudioObjectPropertyScopeGlobal);
    let mut trouves = vec![0; taille(systeme(), ou) as usize / size_of::<AudioObjectID>()];
    // SAFETY: cette propriété est une liste d'AudioObjectID.
    let lus = unsafe { lire(systeme(), kAudioHardwarePropertyDevices, &mut trouves) };
    trouves.truncate(lus.unwrap_or(0) / size_of::<AudioObjectID>());
    let portee =
        if sortie { kAudioObjectPropertyScopeOutput } else { kAudioObjectPropertyScopeInput };
    trouves.retain(|&a| taille(a, adresse(kAudioDevicePropertyStreams, portee)) > 0);
    trouves
}

pub fn lister() -> Result<Peripheriques> {
    let liste = |sortie| {
        let defaut = par_defaut(sortie);
        let decrire = |a| {
            Some(Peripherique {
                id: texte(a, kAudioDevicePropertyDeviceUID)?,
                nom: texte(a, kAudioObjectPropertyName)?,
                par_defaut: defaut == Some(a),
            })
        };
        appareils(sortie).into_iter().filter_map(decrire).collect()
    };
    Ok(Peripheriques { micros: liste(false), sorties: liste(true) })
}

/// Vrai si macOS n'a pas, ou pas encore, donné l'accès au micro.
pub fn refus(erreur: &anyhow::Error) -> bool {
    erreur.is::<Refus>()
}

/// L'appareil voulu s'il est branché, sinon celui par défaut. `None` : aucun.
pub fn resoudre(sortie: bool, voulue: &Option<String>) -> Option<String> {
    let uid = |a| texte(a, kAudioDevicePropertyDeviceUID);
    voulue
        .as_ref()
        .filter(|v| appareils(sortie).into_iter().any(|a| uid(a).as_ref() == Some(v)))
        .cloned()
        .or_else(|| uid(par_defaut(sortie)?))
}

enum Travail {
    Capter(Recoit),
    Jouer(Produit),
}

/// Ce que reçoit chaque rappel. Son adresse ne change pas tant que la file existe.
struct Rappel {
    travail: Travail,
    arret: AtomicBool,
    dernier: AtomicI64,
}

/// Un flux ouvert. Il s'arrête quand cette valeur disparaît.
pub struct Flux(Genre);

enum Genre {
    File { file: AudioQueueRef, rappel: *mut Rappel },
    Systeme(capture_macos::Reference),
}

// SAFETY: une file s'arrête depuis n'importe quel fil, et `Rappel` ne se partage que par ses atomiques.
unsafe impl Send for Flux {}

impl Drop for Flux {
    fn drop(&mut self) {
        let Genre::File { file, rappel } = self.0 else { return };
        // SAFETY: file et rappel créés ensemble par `ouvrir`. L'arrêt et la libération immédiats
        // attendent le rappel en cours : ensuite, plus personne ne lit `rappel`.
        unsafe {
            (*rappel).arret.store(true, Relaxed);
            AudioQueueStop(file, true);
            AudioQueueDispose(file, true);
            drop(Box::from_raw(rappel));
        }
    }
}

impl Flux {
    /// Faux si l'appareil a disparu.
    pub fn vivant(&self) -> bool {
        match &self.0 {
            Genre::File { rappel, .. } => {
                // SAFETY: `rappel` vit autant que `self`, et le fil audio partage aussi ce champ.
                let dernier = unsafe { &(**rappel).dernier };
                maintenant() - dernier.load(Relaxed) < SILENCE_NS
            }
            Genre::Systeme(reference) => reference.vivante(),
        }
    }
}

unsafe extern "C-unwind" fn capter(
    rappel: *mut c_void,
    file: AudioQueueRef,
    tampon: AudioQueueBufferRef,
    _: NonNull<AudioTimeStamp>,
    _: u32,
    _: *const AudioStreamPacketDescription,
) {
    // SAFETY: `rappel` vit autant que la file, qui n'appelle que d'un fil à la fois. Le tampon est à
    // nous jusqu'à `AudioQueueEnqueueBuffer`, et contient des f32 alignés.
    unsafe {
        let rappel = rappel.cast::<Rappel>();
        // Champ par champ : `Flux` lit les atomiques depuis un autre fil.
        let (travail, arret, dernier) =
            (&mut (*rappel).travail, &(*rappel).arret, &(*rappel).dernier);
        if arret.load(Relaxed) {
            return;
        }
        let instant = maintenant();
        dernier.store(instant, Relaxed);
        let t = &*tampon;
        let n = t.mAudioDataByteSize as usize / 4;
        if let Travail::Capter(recevoir) = travail {
            recevoir(std::slice::from_raw_parts(t.mAudioData.as_ptr().cast(), n), instant);
        }
        AudioQueueEnqueueBuffer(file, tampon, 0, ptr::null());
    }
}

unsafe extern "C-unwind" fn jouer(
    rappel: *mut c_void,
    file: AudioQueueRef,
    tampon: AudioQueueBufferRef,
) {
    // SAFETY: comme `capter`.
    unsafe {
        let rappel = rappel.cast::<Rappel>();
        // Champ par champ : `Flux` lit les atomiques depuis un autre fil.
        let (travail, arret, dernier) =
            (&mut (*rappel).travail, &(*rappel).arret, &(*rappel).dernier);
        if arret.load(Relaxed) {
            return;
        }
        let instant = maintenant();
        dernier.store(instant, Relaxed);
        let t = &mut *tampon;
        let n = t.mAudioDataBytesCapacity as usize / 4;
        if let Travail::Jouer(produire) = travail {
            produire(std::slice::from_raw_parts_mut(t.mAudioData.as_ptr().cast(), n), instant);
        }
        t.mAudioDataByteSize = t.mAudioDataBytesCapacity;
        AudioQueueEnqueueBuffer(file, tampon, 0, ptr::null());
    }
}

/// `cible` : ce que rend [`resoudre`].
pub fn ouvrir(role: Role, cible: Option<String>) -> Result<Flux> {
    let cible = cible.context("aucun appareil")?;
    let canaux = role.canaux() as usize;
    let travail = match role {
        // macOS n'écoute pas une sortie précise : la référence est tout ce que joue le Mac.
        Role::Reference(mut recevoir) => {
            let recepteur = Box::new(move |bloc: &[f32]| recevoir(bloc, maintenant()));
            return Ok(Flux(Genre::Systeme(capture_macos::Reference::ouvrir(recepteur)?)));
        }
        // Sans accord, macOS ne rend que du silence, sans erreur.
        Role::Micro(_) if !capture_macos::micro_autorise() => return Err(Refus.into()),
        Role::Micro(recevoir) => Travail::Capter(recevoir),
        Role::Sortie(produire) => Travail::Jouer(produire),
    };
    let entree = matches!(travail, Travail::Capter(_));
    let trame = canaux as u32 * 4;
    let mut format = AudioStreamBasicDescription {
        mSampleRate: f64::from(CADENCE as u32),
        mFormatID: kAudioFormatLinearPCM,
        mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked,
        mBytesPerPacket: trame,
        mFramesPerPacket: 1,
        mBytesPerFrame: trame,
        mChannelsPerFrame: canaux as u32,
        mBitsPerChannel: 32,
        mReserved: 0,
    };
    let rappel = Box::into_raw(Box::new(Rappel {
        travail,
        arret: AtomicBool::new(false),
        dernier: AtomicI64::new(maintenant()),
    }));
    let mut file: AudioQueueRef = ptr::null_mut();
    let (vers, forme) = (NonNull::from(&mut file), NonNull::from(&mut format));
    // SAFETY: les pointeurs désignent des variables locales, sauf `rappel`, libéré après la file.
    let etat = unsafe {
        if entree {
            AudioQueueNewInput(forme, Some(capter), rappel.cast(), None, None, 0, vers)
        } else {
            AudioQueueNewOutput(forme, Some(jouer), rappel.cast(), None, None, 0, vers)
        }
    };
    if etat != 0 {
        // SAFETY: aucune file n'a reçu ce rappel.
        drop(unsafe { Box::from_raw(rappel) });
        bail!("ouverture : erreur Core Audio {etat}");
    }
    // À partir d'ici, une erreur referme tout.
    let flux = Flux(Genre::File { file, rappel });
    let uid = CFString::from_str(&cible);
    let mut uid = CFRetained::as_ptr(&uid).as_ptr();
    let octets = (TRAMES * canaux * 4) as u32;
    // SAFETY: la propriété attend l'adresse d'une CFString, vivante pendant l'appel. Chaque tampon
    // vient de cette file, et compte `octets` octets.
    unsafe {
        verifier(
            AudioQueueSetProperty(
                file,
                kAudioQueueProperty_CurrentDevice,
                NonNull::from(&mut uid).cast(),
                size_of_val(&uid) as u32,
            ),
            "choix de l'appareil",
        )?;
        for _ in 0..TAMPONS {
            let mut tampon: AudioQueueBufferRef = ptr::null_mut();
            verifier(AudioQueueAllocateBuffer(file, octets, NonNull::from(&mut tampon)), "tampon")?;
            if !entree {
                // Un silence pour commencer : la suite se demande au rythme de la carte son.
                let t = &mut *tampon;
                ptr::write_bytes(t.mAudioData.as_ptr().cast::<u8>(), 0, octets as usize);
                t.mAudioDataByteSize = octets;
            }
            verifier(AudioQueueEnqueueBuffer(file, tampon, 0, ptr::null()), "mise en file")?;
        }
        verifier(AudioQueueStart(file, ptr::null()), "démarrage")?;
    }
    Ok(flux)
}

/// Le fil qui traite la voix passe devant le reste, comme ceux de Core Audio.
pub fn prioriser() {
    // SAFETY: sans précondition ; ne touche que le fil courant.
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0)
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_liste_se_lit() {
        let trouves = lister().unwrap();
        eprintln!("{trouves:?}");
        for (sortie, liste) in [(false, &trouves.micros), (true, &trouves.sorties)] {
            for appareil in liste {
                let voulu = Some(appareil.id.clone());
                assert_eq!(resoudre(sortie, &voulu), voulu);
            }
            let defaut = liste.iter().find(|a| a.par_defaut).map(|a| a.id.clone());
            assert_eq!(resoudre(sortie, &Some("débranché".into())), defaut);
        }
    }
}
