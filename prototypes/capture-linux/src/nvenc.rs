//! Encodeur H.264 NVENC, alimenté par une texture OpenGL. CUDA n'intervient pas.

use std::{ffi::CStr, mem::zeroed, os::raw::c_void, ptr::null_mut};

use anyhow::{Context, Result, bail, ensure};

use crate::nvenc_sys::*;

const fn version(numero: u32) -> u32 {
    12 | (numero << 16) | (0x7 << 28)
}
const HAUT: u32 = 1 << 31;

const CODEC_H264: GUID = GUID {
    Data1: 0x6bc82762,
    Data2: 0x4e63,
    Data3: 0x4ca4,
    Data4: [0xaa, 0x85, 0x1e, 0x50, 0xf3, 0x21, 0xf6, 0xbf],
};
const PROFIL_HIGH: GUID = GUID {
    Data1: 0xe7cbc309,
    Data2: 0x4f7a,
    Data3: 0x4b89,
    Data4: [0xaf, 0x2a, 0xd5, 0x37, 0xc9, 0x2b, 0xe3, 0x10],
};
const PRESET_P4: GUID = GUID {
    Data1: 0x90a7b826,
    Data2: 0xdf06,
    Data3: 0x4862,
    Data4: [0xb9, 0xd2, 0xcd, 0x6d, 0x73, 0xa0, 0x86, 0x81],
};

/// `NV_ENCODE_API_FUNCTION_LIST` : des pointeurs, dans l'ordre de l'en-tête.
#[repr(C)]
struct Fonctions {
    version: u32,
    reserve: u32,
    f: [*const c_void; 318],
}

mod rang {
    pub const INITIALIZE_ENCODER: usize = 11;
    pub const CREATE_BITSTREAM_BUFFER: usize = 14;
    pub const DESTROY_BITSTREAM_BUFFER: usize = 15;
    pub const ENCODE_PICTURE: usize = 16;
    pub const LOCK_BITSTREAM: usize = 17;
    pub const UNLOCK_BITSTREAM: usize = 18;
    pub const MAP_INPUT_RESOURCE: usize = 25;
    pub const UNMAP_INPUT_RESOURCE: usize = 26;
    pub const DESTROY_ENCODER: usize = 27;
    pub const OPEN_ENCODE_SESSION_EX: usize = 29;
    pub const REGISTER_RESOURCE: usize = 30;
    pub const UNREGISTER_RESOURCE: usize = 31;
    pub const RECONFIGURE_ENCODER: usize = 32;
    pub const GET_LAST_ERROR_STRING: usize = 37;
    pub const GET_ENCODE_PRESET_CONFIG_EX: usize = 39;
}

pub struct Encodeur {
    fonctions: Fonctions,
    session: *mut c_void,
    ressource: *mut c_void,
    sortie: *mut c_void,
    init: Box<NV_ENC_INITIALIZE_PARAMS>,
    config: Box<NV_ENC_CONFIG>,
    images: u32,
    // Déchargée en dernier : les pointeurs ci-dessus en viennent.
    _bibliotheque: libloading::Library,
}

pub struct Reglages {
    pub largeur: u32,
    pub hauteur: u32,
    pub ips: u32,
    pub debit: u32,
}

/// Une session par argument supplémentaire : tous les appels de NVENC prennent la session d'abord.
macro_rules! appel {
    ($self:ident, $rang:ident $(, $arg:expr => $type:ty)*) => {{
        let f: unsafe extern "C" fn(*mut c_void $(, $type)*) -> u32 =
            std::mem::transmute($self.fonctions.f[rang::$rang]);
        let code = f($self.session $(, $arg)*);
        $self.verifier(stringify!($rang), code)
    }};
}

impl Encodeur {
    /// Le contexte OpenGL courant doit rester celui de ce fil pendant toute la vie de l'encodeur.
    /// `texture` : GL_R8, `largeur` × `hauteur * 3 / 2`, plan Y puis plan UV.
    pub fn nouveau(texture: u32, cible: u32, r: &Reglages) -> Result<Self> {
        unsafe {
            let bibliotheque = libloading::Library::new("libnvidia-encode.so.1")
                .context("NVENC absent : pas de pilote NVIDIA")?;
            let mut fonctions: Fonctions = zeroed();
            fonctions.version = version(2);
            {
                let creer: libloading::Symbol<unsafe extern "C" fn(*mut Fonctions) -> u32> =
                    bibliotheque.get(b"NvEncodeAPICreateInstance\0")?;
                let code = creer(&mut fonctions);
                ensure!(
                    code == 0,
                    "NvEncodeAPICreateInstance : erreur {code}, pilote trop ancien ?"
                );
            }

            let mut e = Self {
                fonctions,
                session: null_mut(),
                ressource: null_mut(),
                sortie: null_mut(),
                init: Box::new(zeroed()),
                config: Box::new(zeroed()),
                images: 0,
                _bibliotheque: bibliotheque,
            };

            let mut ouverture: NV_ENC_OPEN_ENCODE_SESSION_EX_PARAMS = zeroed();
            ouverture.version = version(1);
            ouverture.apiVersion = 12;
            ouverture.deviceType = NV_ENC_DEVICE_TYPE_OPENGL;
            let ouvrir: unsafe extern "C" fn(
                *mut NV_ENC_OPEN_ENCODE_SESSION_EX_PARAMS,
                *mut *mut c_void,
            ) -> u32 = std::mem::transmute(e.fonctions.f[rang::OPEN_ENCODE_SESSION_EX]);
            let code = ouvrir(&mut ouverture, &mut e.session);
            ensure!(code == 0, "ouverture de la session NVENC : erreur {code}");

            e.configurer(r)?;

            let mut tampon: NV_ENC_CREATE_BITSTREAM_BUFFER = zeroed();
            tampon.version = version(1);
            appel!(e, CREATE_BITSTREAM_BUFFER, &mut tampon => *mut NV_ENC_CREATE_BITSTREAM_BUFFER)?;
            e.sortie = tampon.bitstreamBuffer.cast();

            let mut gl = NV_ENC_INPUT_RESOURCE_OPENGL_TEX { texture, target: cible };
            let mut res: NV_ENC_REGISTER_RESOURCE = zeroed();
            res.version = version(4);
            res.resourceType = NV_ENC_INPUT_RESOURCE_TYPE_OPENGL_TEX;
            res.width = r.largeur;
            res.height = r.hauteur;
            res.pitch = r.largeur;
            res.resourceToRegister = (&raw mut gl).cast();
            res.bufferFormat = NV_ENC_BUFFER_FORMAT_NV12;
            res.bufferUsage = NV_ENC_INPUT_IMAGE;
            appel!(e, REGISTER_RESOURCE, &mut res => *mut NV_ENC_REGISTER_RESOURCE)?;
            e.ressource = res.registeredResource;
            Ok(e)
        }
    }

    unsafe fn configurer(&mut self, r: &Reglages) -> Result<()> {
        unsafe {
            let mut preset: Box<NV_ENC_PRESET_CONFIG> = Box::new(zeroed());
            preset.version = version(4) | HAUT;
            preset.presetCfg.version = version(8) | HAUT;
            appel!(self, GET_ENCODE_PRESET_CONFIG_EX,
                CODEC_H264 => GUID,
                PRESET_P4 => GUID,
                NV_ENC_TUNING_INFO_ULTRA_LOW_LATENCY => NV_ENC_TUNING_INFO,
                &mut *preset => *mut NV_ENC_PRESET_CONFIG
            )?;

            *self.config = preset.presetCfg;
            let c = &mut *self.config;
            c.profileGUID = PROFIL_HIGH;
            c.gopLength = u32::MAX; // Images clés seulement sur demande.
            c.frameIntervalP = 1; // Pas de B-frame.
            c.rcParams.rateControlMode = NV_ENC_PARAMS_RC_CBR;
            c.rcParams.multiPass = NV_ENC_MULTI_PASS_DISABLED;
            c.rcParams.set_zeroReorderDelay(1);
            regler_debit(c, r.debit, r.ips);

            let h = c.encodeCodecConfig.h264Config.as_mut();
            h.idrPeriod = u32::MAX;
            h.set_repeatSPSPPS(1); // SPS et PPS devant chaque image clé.
            h.entropyCodingMode = NV_ENC_H264_ENTROPY_CODING_MODE_CABAC;
            h.sliceMode = 3;
            h.sliceModeData = 1;
            let vui = &mut h.h264VUIParameters;
            vui.videoSignalTypePresentFlag = 1;
            vui.videoFormat = NV_ENC_VUI_VIDEO_FORMAT_UNSPECIFIED;
            vui.colourDescriptionPresentFlag = 1;
            vui.colourPrimaries = NV_ENC_VUI_COLOR_PRIMARIES_BT709;
            vui.transferCharacteristics = NV_ENC_VUI_TRANSFER_CHARACTERISTIC_BT709;
            vui.colourMatrix = NV_ENC_VUI_MATRIX_COEFFS_BT709;
            // Sans cette mention, un décodeur peut retenir des images avant d'en rendre une.
            vui.bitstreamRestrictionFlag = 1;

            let i = &mut *self.init;
            i.version = version(5) | HAUT;
            i.encodeGUID = CODEC_H264;
            i.presetGUID = PRESET_P4;
            i.tuningInfo = NV_ENC_TUNING_INFO_ULTRA_LOW_LATENCY;
            (i.encodeWidth, i.encodeHeight) = (r.largeur, r.hauteur);
            (i.darWidth, i.darHeight) = (r.largeur, r.hauteur);
            (i.frameRateNum, i.frameRateDen) = (r.ips, 1);
            i.enablePTD = 1;
            i.encodeConfig = &mut *self.config;
            appel!(self, INITIALIZE_ENCODER, &mut *self.init => *mut NV_ENC_INITIALIZE_PARAMS)
        }
    }

    /// Encode la texture. Bloque jusqu'au résultat : au retour, elle peut être redessinée.
    pub fn encoder<R>(&mut self, cle: bool, lire: impl FnOnce(&[u8], bool) -> R) -> Result<R> {
        unsafe {
            let mut entree: NV_ENC_MAP_INPUT_RESOURCE = zeroed();
            entree.version = version(4);
            entree.registeredResource = self.ressource;
            appel!(self, MAP_INPUT_RESOURCE, &mut entree => *mut NV_ENC_MAP_INPUT_RESOURCE)?;

            let mut image: NV_ENC_PIC_PARAMS = zeroed();
            image.version = version(6) | HAUT;
            image.inputWidth = self.init.encodeWidth;
            image.inputHeight = self.init.encodeHeight;
            image.inputPitch = self.init.encodeWidth;
            image.inputBuffer = entree.mappedResource;
            image.bufferFmt = entree.mappedBufferFmt;
            image.outputBitstream = self.sortie.cast();
            image.pictureStruct = NV_ENC_PIC_STRUCT_FRAME;
            image.frameIdx = self.images;
            image.inputTimeStamp = u64::from(self.images);
            if cle {
                image.encodePicFlags = NV_ENC_PIC_FLAG_FORCEIDR | NV_ENC_PIC_FLAG_OUTPUT_SPSPPS;
            }
            self.images = self.images.wrapping_add(1);
            let encode = appel!(self, ENCODE_PICTURE, &mut image => *mut NV_ENC_PIC_PARAMS);

            let resultat = encode.and_then(|()| {
                let mut flux: NV_ENC_LOCK_BITSTREAM = zeroed();
                flux.version = version(2);
                flux.outputBitstream = self.sortie;
                appel!(self, LOCK_BITSTREAM, &mut flux => *mut NV_ENC_LOCK_BITSTREAM)?;
                let octets = std::slice::from_raw_parts(
                    flux.bitstreamBufferPtr.cast::<u8>(),
                    flux.bitstreamSizeInBytes as usize,
                );
                let r = lire(octets, flux.pictureType == NV_ENC_PIC_TYPE_IDR);
                appel!(self, UNLOCK_BITSTREAM, self.sortie => *mut c_void)?;
                Ok(r)
            });
            appel!(self, UNMAP_INPUT_RESOURCE, entree.mappedResource => *mut c_void)?;
            resultat
        }
    }

    pub fn changer_debit(&mut self, debit: u32) -> Result<()> {
        unsafe {
            regler_debit(&mut self.config, debit, self.init.frameRateNum);
            let mut p: Box<NV_ENC_RECONFIGURE_PARAMS> = Box::new(zeroed());
            p.version = version(1) | HAUT;
            p.reInitEncodeParams = *self.init;
            appel!(self, RECONFIGURE_ENCODER, &mut *p => *mut NV_ENC_RECONFIGURE_PARAMS)
        }
    }

    unsafe fn verifier(&self, nom: &str, code: u32) -> Result<()> {
        if code == 0 {
            return Ok(());
        }
        let detail = unsafe {
            let f: unsafe extern "C" fn(*mut c_void) -> *const std::os::raw::c_char =
                std::mem::transmute(self.fonctions.f[rang::GET_LAST_ERROR_STRING]);
            let texte = f(self.session);
            if texte.is_null() { "".into() } else { CStr::from_ptr(texte).to_string_lossy() }
        };
        bail!("NVENC {nom} : erreur {code} {detail}")
    }
}

/// Réserve d'un dixième de seconde : une image clé reste nette sans gonfler la latence.
fn regler_debit(c: &mut NV_ENC_CONFIG, debit: u32, ips: u32) {
    c.rcParams.averageBitRate = debit;
    c.rcParams.maxBitRate = debit;
    c.rcParams.vbvBufferSize = (debit / 10).max(debit / ips);
    c.rcParams.vbvInitialDelay = c.rcParams.vbvBufferSize;
}

impl Drop for Encodeur {
    fn drop(&mut self) {
        unsafe {
            if !self.ressource.is_null() {
                let _ = appel!(self, UNREGISTER_RESOURCE, self.ressource => *mut c_void);
            }
            if !self.sortie.is_null() {
                let _ = appel!(self, DESTROY_BITSTREAM_BUFFER, self.sortie => *mut c_void);
            }
            if !self.session.is_null() {
                let _ = appel!(self, DESTROY_ENCODER);
            }
        }
    }
}
