//! Encodeur H.264 VAAPI, pour les cartes AMD et Intel. La carte lit la texture de la capture, la
//! convertit en NV12 avec son processeur vidéo, puis l'encode : aucun pixel ne passe par le
//! processeur.
//!
//! Compilé seulement : aucune carte de ce genre n'est disponible pour l'essayer. En cas d'échec,
//! `video` passe à l'encodage logiciel.

use std::{
    collections::HashMap,
    ffi::{CStr, c_void},
    fs::File,
    mem::zeroed,
    os::fd::{AsRawFd, OwnedFd},
    ptr::null_mut,
    sync::Arc,
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use media_api::{
    ContenuImage, DmaBuf, Encodeur, ErreurMedia, ImageEncodee, ImageVideo, InfosEncodeur,
    ReglagesEncodage, Resultat,
};

use crate::{erreur, h264, va_sys::*};

/// Référence, image reconstruite, et entrée en NV12.
const SURFACES: usize = 3;
const ENTREE: usize = 2;

pub struct Vaapi {
    va: Va,
    affichage: VADisplay,
    entree: VAEntrypoint,
    debits: u32,
    /// En-têtes que le pilote nous laisse écrire.
    entetes: u32,
    nom: String,
    flux: Option<Flux>,
    imports: HashMap<*const OwnedFd, (DmaBuf, VASurfaceID)>,
    // Fermés en dernier.
    _affichages: libloading::Library,
    _carte: File,
}

// SAFETY: libva accepte les appels de n'importe quel fil, un à la fois, ce que garantit `&mut self`.
unsafe impl Send for Vaapi {}

/// Ce qui dépend de la taille.
struct Flux {
    reglages: ReglagesEncodage,
    encodage: (VAConfigID, VAContextID),
    conversion: (VAConfigID, VAContextID),
    surfaces: [VASurfaceID; SURFACES],
    sortie: VABufferID,
    /// Images depuis la dernière image clé.
    rang: u32,
    /// Images clés depuis le début.
    cles: u16,
    cle: bool,
    debit_change: bool,
}

impl Vaapi {
    pub fn nouveau() -> Result<Self> {
        let mut echecs = Vec::new();
        for n in 128..136 {
            let chemin = format!("/dev/dri/renderD{n}");
            let Ok(carte) = File::options().read(true).write(true).open(&chemin) else { continue };
            match Self::ouvrir(carte) {
                Ok(e) => return Ok(e),
                Err(e) => echecs.push(format!("{chemin} : {e:#}")),
            }
        }
        ensure!(!echecs.is_empty(), "aucune carte graphique");
        bail!(echecs.join(", "))
    }

    fn ouvrir(carte: File) -> Result<Self> {
        // SAFETY: signatures des en-têtes de libva. La carte et les bibliothèques vivent autant que
        // l'affichage, et chaque tableau a la taille annoncée.
        unsafe {
            let va = Va::new("libva.so.2").context("libva absente")?;
            let affichages =
                libloading::Library::new("libva-drm.so.2").context("libva-drm absente")?;
            let affichage = {
                let f: libloading::Symbol<unsafe extern "C" fn(i32) -> VADisplay> =
                    affichages.get(b"vaGetDisplayDRM\0")?;
                f(carte.as_raw_fd())
            };
            ensure!(!affichage.is_null(), "vaGetDisplayDRM");
            let mut e = Self {
                va,
                affichage,
                entree: 0,
                debits: 0,
                entetes: 0,
                nom: "VAAPI".into(),
                flux: None,
                imports: HashMap::new(),
                _affichages: affichages,
                _carte: carte,
            };
            let (mut majeure, mut mineure) = (0, 0);
            e.verifier("vaInitialize", e.va.vaInitialize(affichage, &mut majeure, &mut mineure))?;

            e.entree = [VAEntrypointEncSlice, VAEntrypointEncSliceLP]
                .into_iter()
                .find(|p| e.entrees(VAProfileH264High).contains(p))
                .context("la carte n'encode pas en H.264")?;
            ensure!(
                e.entrees(VAProfileNone).contains(&VAEntrypointVideoProc),
                "la carte ne convertit pas les images"
            );
            let mut a = [VAConfigAttribRateControl, VAConfigAttribEncPackedHeaders]
                .map(|type_| VAConfigAttrib { type_, value: 0 });
            let lus = e.va.vaGetConfigAttributes(
                affichage,
                VAProfileH264High,
                e.entree,
                a.as_mut_ptr(),
                2,
            );
            e.verifier("vaGetConfigAttributes", lus)?;
            let connu = |v: u32| if v == VA_ATTRIB_NOT_SUPPORTED { 0 } else { v };
            e.debits = connu(a[0].value);
            e.entetes =
                connu(a[1].value) & (VA_ENC_PACKED_HEADER_SEQUENCE | VA_ENC_PACKED_HEADER_SLICE);
            let pilote = e.va.vaQueryVendorString(affichage);
            if !pilote.is_null() {
                e.nom = format!("VAAPI, {}", CStr::from_ptr(pilote).to_string_lossy());
            }
            Ok(e)
        }
    }

    fn entrees(&self, profil: VAProfile) -> Vec<VAEntrypoint> {
        // SAFETY: la liste a la taille maximale annoncée par le pilote.
        unsafe {
            let max = self.va.vaMaxNumEntrypoints(self.affichage).max(0);
            let (mut liste, mut n) = (vec![0; max as usize], 0);
            let etat = self.va.vaQueryConfigEntrypoints(
                self.affichage,
                profil,
                liste.as_mut_ptr(),
                &mut n,
            );
            liste.truncate(if etat == 0 { n.max(0) as usize } else { 0 });
            liste
        }
    }

    fn verifier(&self, nom: &str, etat: VAStatus) -> Result<()> {
        if etat == VA_STATUS_SUCCESS as VAStatus {
            return Ok(());
        }
        // SAFETY: libva rend un texte statique.
        let texte = unsafe { CStr::from_ptr(self.va.vaErrorStr(etat)) }.to_string_lossy();
        Err(anyhow!("{nom} : {texte}"))
    }

    fn preparer(&mut self, r: ReglagesEncodage) -> Result<()> {
        ensure!((r.largeur | r.hauteur).is_multiple_of(2), "taille impaire");
        self.fermer();
        let (l, h) = (r.largeur.next_multiple_of(16), r.hauteur.next_multiple_of(16));
        let mode = [VA_RC_CBR, VA_RC_VBR]
            .into_iter()
            .find(|m| self.debits & m != 0)
            .context("la carte ne sait pas tenir un débit")?;
        let mut choix = vec![
            VAConfigAttrib { type_: VAConfigAttribRTFormat, value: VA_RT_FORMAT_YUV420 },
            VAConfigAttrib { type_: VAConfigAttribRateControl, value: mode },
        ];
        if self.entetes != 0 {
            choix.push(VAConfigAttrib {
                type_: VAConfigAttribEncPackedHeaders,
                value: self.entetes,
            });
        }
        let mut flux = Flux {
            reglages: r,
            encodage: (VA_INVALID_ID, VA_INVALID_ID),
            conversion: (VA_INVALID_ID, VA_INVALID_ID),
            surfaces: [VA_INVALID_SURFACE; SURFACES],
            sortie: VA_INVALID_ID,
            rang: 0,
            cles: 0,
            cle: true,
            debit_change: false,
        };
        // SAFETY: attributs, surfaces et identifiants locaux, vivants pendant chaque appel.
        let resultat = unsafe {
            (|| {
                let mut format: VASurfaceAttrib = zeroed();
                format.type_ = VASurfaceAttribPixelFormat;
                format.flags = VA_SURFACE_ATTRIB_SETTABLE;
                format.value.type_ = VAGenericValueTypeInteger;
                format.value.value.i = VA_FOURCC_NV12 as i32;
                self.verifier(
                    "vaCreateSurfaces",
                    self.va.vaCreateSurfaces(
                        self.affichage,
                        VA_RT_FORMAT_YUV420,
                        l,
                        h,
                        flux.surfaces.as_mut_ptr(),
                        SURFACES as u32,
                        &mut format,
                        1,
                    ),
                )?;
                self.contexte(
                    VAProfileH264High,
                    self.entree,
                    &mut choix,
                    (l, h),
                    &mut flux.surfaces,
                    &mut flux.encodage,
                )?;
                self.contexte(
                    VAProfileNone,
                    VAEntrypointVideoProc,
                    &mut choix[..1],
                    (l, h),
                    &mut flux.surfaces[ENTREE..],
                    &mut flux.conversion,
                )?;
                // Une image non compressée : aucune image codée ne la dépasse.
                self.verifier(
                    "vaCreateBuffer",
                    self.va.vaCreateBuffer(
                        self.affichage,
                        flux.encodage.1,
                        VAEncCodedBufferType,
                        l * h * 3 / 2,
                        1,
                        null_mut(),
                        &mut flux.sortie,
                    ),
                )
            })()
        };
        // Gardé même en cas d'échec : `fermer` rend ce qui a été créé.
        self.flux = Some(flux);
        resultat.inspect_err(|_| self.fermer())
    }

    /// # Safety
    /// `surfaces` vient de cet affichage.
    unsafe fn contexte(
        &self,
        profil: VAProfile,
        entree: VAEntrypoint,
        choix: &mut [VAConfigAttrib],
        (l, h): (u32, u32),
        surfaces: &mut [VASurfaceID],
        (config, contexte): &mut (VAConfigID, VAContextID),
    ) -> Result<()> {
        // SAFETY: garanti par l'appelant, tableaux de la taille annoncée.
        unsafe {
            let (a, n) = (choix.as_mut_ptr(), choix.len() as i32);
            let etat = self.va.vaCreateConfig(self.affichage, profil, entree, a, n, config);
            self.verifier("vaCreateConfig", etat)?;
            let (s, n) = (surfaces.as_mut_ptr(), surfaces.len() as i32);
            let etat = self.va.vaCreateContext(
                self.affichage,
                *config,
                l as i32,
                h as i32,
                VA_PROGRESSIVE as i32,
                s,
                n,
                contexte,
            );
            self.verifier("vaCreateContext", etat)
        }
    }

    fn fermer(&mut self) {
        let Some(mut f) = self.flux.take() else { return };
        // SAFETY: chaque identifiant est rendu une fois ; libva refuse ceux qui n'ont pas été créés.
        unsafe {
            self.va.vaDestroyBuffer(self.affichage, f.sortie);
            for (config, contexte) in [f.encodage, f.conversion] {
                self.va.vaDestroyContext(self.affichage, contexte);
                self.va.vaDestroyConfig(self.affichage, config);
            }
            self.va.vaDestroySurfaces(self.affichage, f.surfaces.as_mut_ptr(), SURFACES as i32);
        }
    }

    /// La texture de la capture, vue par libva.
    fn importer(&mut self, source: &DmaBuf, (l, h): (u32, u32)) -> Result<VASurfaceID> {
        let cle = Arc::as_ptr(&source.plans.first().context("image sans plan")?.fd);
        if let Some((_, surface)) = self.imports.get(&cle) {
            return Ok(*surface);
        }
        // Textures que la capture a lâchées : nous sommes les derniers à les tenir.
        let (va, affichage) = (&self.va, self.affichage);
        self.imports.retain(|_, (d, surface)| {
            let gardee = Arc::strong_count(&d.plans[0].fd) > 1;
            if !gardee {
                // SAFETY: surface créée ici, et rendue une seule fois.
                unsafe { va.vaDestroySurfaces(affichage, surface, 1) };
            }
            gardee
        });
        ensure!(source.plans.len() <= 4, "trop de plans");
        // Même disposition que DRM, mais nommée dans l'ordre de la mémoire.
        let fourcc = match &source.fourcc.to_le_bytes() {
            b"AB24" => VA_FOURCC_RGBA,
            b"XB24" => VA_FOURCC_RGBX,
            b"AR24" => VA_FOURCC_BGRA,
            b"XR24" => VA_FOURCC_BGRX,
            autre => bail!("format {autre:?} inattendu"),
        };
        // SAFETY: structures à zéro sauf leurs champs utiles. libva duplique les descripteurs.
        unsafe {
            let mut d: VADRMPRIMESurfaceDescriptor = zeroed();
            (d.fourcc, d.width, d.height) = (fourcc, l, h);
            d.num_objects = source.plans.len() as u32;
            d.num_layers = 1;
            d.layers[0].drm_format = source.fourcc;
            d.layers[0].num_planes = source.plans.len() as u32;
            for (i, plan) in source.plans.iter().enumerate() {
                d.objects[i].fd = plan.fd.as_raw_fd();
                d.objects[i].drm_format_modifier = source.modificateur;
                d.objects[i].size = File::from(plan.fd.try_clone()?).metadata()?.len() as u32;
                d.layers[0].object_index[i] = i as u32;
                d.layers[0].offset[i] = plan.decalage;
                d.layers[0].pitch[i] = plan.pas;
            }
            let mut a: [VASurfaceAttrib; 2] = zeroed();
            a[0].type_ = VASurfaceAttribMemoryType;
            a[0].value.type_ = VAGenericValueTypeInteger;
            a[0].value.value.i = VA_SURFACE_ATTRIB_MEM_TYPE_DRM_PRIME_2 as i32;
            a[1].type_ = VASurfaceAttribExternalBufferDescriptor;
            a[1].value.type_ = VAGenericValueTypePointer;
            a[1].value.value.p = (&raw mut d).cast();
            a.iter_mut().for_each(|a| a.flags = VA_SURFACE_ATTRIB_SETTABLE);
            let mut surface = VA_INVALID_SURFACE;
            let format = VA_RT_FORMAT_RGB32;
            let etat = self.va.vaCreateSurfaces(
                affichage,
                format,
                l,
                h,
                &mut surface,
                1,
                a.as_mut_ptr(),
                2,
            );
            self.verifier("import de l'image", etat)?;
            self.imports.insert(cle, (source.clone(), surface));
            Ok(surface)
        }
    }

    /// Envoie des paramètres au pilote, qui les copie, et lance le travail sur `cible`.
    ///
    /// # Safety
    /// Chaque tampon a le type que son genre annonce.
    unsafe fn travailler(
        &self,
        contexte: VAContextID,
        cible: VASurfaceID,
        tampons: &[(VABufferType, &[u8])],
    ) -> Result<()> {
        let mut ids = Vec::with_capacity(tampons.len());
        // SAFETY: garanti par l'appelant ; `vaCreateBuffer` copie les octets.
        unsafe {
            let resultat = (|| {
                for (genre, octets) in tampons {
                    let (mut id, donnees) = (VA_INVALID_ID, octets.as_ptr().cast_mut().cast());
                    let taille = octets.len() as u32;
                    let etat = self.va.vaCreateBuffer(
                        self.affichage,
                        contexte,
                        *genre,
                        taille,
                        1,
                        donnees,
                        &mut id,
                    );
                    self.verifier("vaCreateBuffer", etat)?;
                    ids.push(id);
                }
                self.verifier(
                    "vaBeginPicture",
                    self.va.vaBeginPicture(self.affichage, contexte, cible),
                )?;
                let rendu = self.va.vaRenderPicture(
                    self.affichage,
                    contexte,
                    ids.as_mut_ptr(),
                    ids.len() as i32,
                );
                // Toujours finir ce qui est commencé, même après un refus.
                let fin = self.va.vaEndPicture(self.affichage, contexte);
                self.verifier("vaRenderPicture", rendu)?;
                self.verifier("vaEndPicture", fin)
            })();
            for id in ids {
                self.va.vaDestroyBuffer(self.affichage, id);
            }
            resultat
        }
    }

    fn image(&mut self, image: &ImageVideo) -> Result<ImageEncodee> {
        let ContenuImage::DmaBuf(source) = &image.contenu else {
            bail!(ErreurMedia::NonPrisEnCharge("image en mémoire centrale".into()));
        };
        let taille = (image.largeur, image.hauteur);
        let source = self.importer(source, taille)?;
        let f = self.flux.as_ref().context("encodeur non configuré")?;
        self.convertir(f, source, taille)?;
        let cle = f.cle || f.rang >= h264::RANG_MAX;
        let donnees = self.coder(f, cle)?;
        if let Some(f) = &mut self.flux {
            f.rang = if cle { 1 } else { f.rang + 1 };
            f.cles = f.cles.wrapping_add(cle.into());
            (f.cle, f.debit_change) = (false, false);
        }
        Ok(ImageEncodee { donnees, horodatage_us: image.horodatage_us, cle })
    }

    /// RVB vers NV12 en BT.709, à l'échelle, avec des bandes noires si les proportions diffèrent.
    fn convertir(&self, f: &Flux, source: VASurfaceID, (sl, sh): (u32, u32)) -> Result<()> {
        let (l, h) = (f64::from(f.reglages.largeur), f64::from(f.reglages.hauteur));
        let echelle = (l / f64::from(sl)).min(h / f64::from(sh));
        let (cl, ch) = ((f64::from(sl) * echelle).round(), (f64::from(sh) * echelle).round());
        let zone = VARectangle {
            x: ((l - cl) / 2.0) as i16,
            y: ((h - ch) / 2.0) as i16,
            width: cl as u16,
            height: ch as u16,
        };
        // SAFETY: `p` ne pointe que vers `zone`, vivante jusqu'à la fin de l'appel.
        unsafe {
            let mut p: VAProcPipelineParameterBuffer = zeroed();
            p.surface = source;
            p.output_region = &zone;
            p.output_background_color = 0xff00_0000;
            p.surface_color_standard = VAProcColorStandardBT709;
            p.output_color_standard = VAProcColorStandardBT709;
            p.input_color_properties.color_range = VA_SOURCE_RANGE_FULL as u8;
            p.output_color_properties.color_range = VA_SOURCE_RANGE_REDUCED as u8;
            let tampon = [(VAProcPipelineParameterBufferType, octets(&p))];
            self.travailler(f.conversion.1, f.surfaces[ENTREE], &tampon)
        }
    }

    fn coder(&self, f: &Flux, cle: bool) -> Result<Vec<u8>> {
        let r = f.reglages;
        let ips = r.images_par_seconde.max(1);
        let macroblocs = (r.largeur.div_ceil(16), r.hauteur.div_ceil(16));
        let rang = if cle { 0 } else { f.rang };
        let id_cle = f.cles % 2;
        // Les deux premières surfaces servent tour à tour d'image reconstruite et de référence.
        let (reconstruite, reference) =
            (f.surfaces[rang as usize % 2], f.surfaces[(rang as usize + 1) % 2]);
        let entetes = h264::parametres(r.largeur, r.hauteur, ips);
        let (tranche, bits_tranche) = h264::tranche(cle, rang, id_cle);

        // SAFETY: structures à zéro sauf leurs champs utiles, dont tous les octets sont initialisés.
        let resultat = unsafe {
            let photo = |surface, numero: u32| {
                let mut p: VAPictureH264 = zeroed();
                (p.picture_id, p.frame_idx) = (surface, numero % h264::NUMEROS);
                (p.TopFieldOrderCnt, p.BottomFieldOrderCnt) =
                    (numero as i32 * 2, numero as i32 * 2);
                p
            };
            let mut aucune: VAPictureH264 = zeroed();
            (aucune.picture_id, aucune.flags) = (VA_INVALID_SURFACE, VA_PICTURE_H264_INVALID);
            let mut avant = aucune;
            if !cle {
                avant = photo(reference, rang - 1);
                avant.flags = VA_PICTURE_H264_SHORT_TERM_REFERENCE;
            }

            let mut s: VAEncSequenceParameterBufferH264 = zeroed();
            s.level_idc = h264::niveau(macroblocs, ips);
            // Les images clés ne viennent que sur demande : une période longue pour le débit.
            (s.intra_period, s.intra_idr_period, s.ip_period) = (10_000, 10_000, 1);
            s.bits_per_second = r.debit_bits_s;
            s.max_num_ref_frames = 1;
            s.picture_width_in_mbs = macroblocs.0 as u16;
            s.picture_height_in_mbs = macroblocs.1 as u16;
            s.seq_fields.bits.set_chroma_format_idc(1);
            s.seq_fields.bits.set_frame_mbs_only_flag(1);
            s.seq_fields.bits.set_direct_8x8_inference_flag(1);
            s.seq_fields.bits.set_log2_max_frame_num_minus4(h264::BITS_NUMERO - 4);
            s.seq_fields.bits.set_pic_order_cnt_type(2);
            let (droite, bas) = (macroblocs.0 * 16 - r.largeur, macroblocs.1 * 16 - r.hauteur);
            s.frame_cropping_flag = (droite + bas > 0).into();
            (s.frame_crop_right_offset, s.frame_crop_bottom_offset) = (droite / 2, bas / 2);
            s.vui_parameters_present_flag = 1;
            s.vui_fields.bits.set_timing_info_present_flag(1);
            s.vui_fields.bits.set_bitstream_restriction_flag(1);
            (s.num_units_in_tick, s.time_scale) = (1, ips * 2);

            let mut p: VAEncPictureParameterBufferH264 = zeroed();
            p.CurrPic = photo(reconstruite, rang);
            p.ReferenceFrames = [aucune; 16];
            p.ReferenceFrames[0] = avant;
            p.coded_buf = f.sortie;
            p.frame_num = (rang % h264::NUMEROS) as u16;
            p.pic_init_qp = h264::QP;
            p.pic_fields.bits.set_idr_pic_flag(cle.into());
            p.pic_fields.bits.set_reference_pic_flag(1);
            p.pic_fields.bits.set_entropy_coding_mode_flag(1);
            p.pic_fields.bits.set_transform_8x8_mode_flag(1);
            p.pic_fields.bits.set_deblocking_filter_control_present_flag(1);

            let mut t: VAEncSliceParameterBufferH264 = zeroed();
            t.num_macroblocks = macroblocs.0 * macroblocs.1;
            t.macroblock_info = VA_INVALID_ID;
            t.slice_type = if cle { 2 } else { 0 };
            t.idr_pic_id = id_cle;
            (t.RefPicList0, t.RefPicList1) = ([aucune; 32], [aucune; 32]);
            t.RefPicList0[0] = avant;

            // Une réserve d'un dixième de seconde, comme avec NVENC.
            let reserve = (r.debit_bits_s / 10).max(r.debit_bits_s / ips);
            let mut debit: VAEncMiscParameterRateControl = zeroed();
            (debit.bits_per_second, debit.target_percentage) = (r.debit_bits_s, 100);
            debit.window_size = 100;
            debit.rc_flags.bits.set_disable_frame_skip(1);
            let mut hrd: VAEncMiscParameterHRD = zeroed();
            (hrd.buffer_size, hrd.initial_buffer_fullness) = (reserve, reserve / 4 * 3);
            let mut cadence: VAEncMiscParameterFrameRate = zeroed();
            cadence.framerate = ips;
            let divers = [
                divers(VAEncMiscParameterTypeRateControl, octets(&debit)),
                divers(VAEncMiscParameterTypeHRD, octets(&hrd)),
                divers(VAEncMiscParameterTypeFrameRate, octets(&cadence)),
            ];
            let entete = |genre, bits: usize| {
                let mut e: VAEncPackedHeaderParameterBuffer = zeroed();
                (e.type_, e.bit_length, e.has_emulation_bytes) = (genre, bits as u32, 1);
                e
            };
            let entete_sequence = entete(VA_ENC_PACKED_HEADER_SEQUENCE, entetes.len() * 8);
            let entete_tranche = entete(VA_ENC_PACKED_HEADER_SLICE, bits_tranche);

            let mut tampons = Vec::new();
            if cle {
                tampons.push((VAEncSequenceParameterBufferType, octets(&s)));
            }
            if cle || f.debit_change {
                tampons.extend(divers.iter().map(|d| (VAEncMiscParameterBufferType, d.as_slice())));
            }
            tampons.push((VAEncPictureParameterBufferType, octets(&p)));
            if cle && self.entetes & VA_ENC_PACKED_HEADER_SEQUENCE != 0 {
                tampons.push((VAEncPackedHeaderParameterBufferType, octets(&entete_sequence)));
                tampons.push((VAEncPackedHeaderDataBufferType, &entetes));
            }
            if self.entetes & VA_ENC_PACKED_HEADER_SLICE != 0 {
                tampons.push((VAEncPackedHeaderParameterBufferType, octets(&entete_tranche)));
                tampons.push((VAEncPackedHeaderDataBufferType, &tranche));
            }
            tampons.push((VAEncSliceParameterBufferType, octets(&t)));
            self.travailler(f.encodage.1, f.surfaces[ENTREE], &tampons)?;
            self.lire(f)?
        };
        // Un pilote qui n'écrit pas les en-têtes rendrait une image clé illisible seule.
        if cle && !h264::contient_sps(&resultat) {
            return Ok([entetes, resultat].concat());
        }
        Ok(resultat)
    }

    /// Attend la fin de l'encodage et recopie le résultat.
    fn lire(&self, f: &Flux) -> Result<Vec<u8>> {
        // SAFETY: le tampon projeté contient une liste chaînée de segments, valide jusqu'à
        // `vaUnmapBuffer`.
        unsafe {
            let etat = self.va.vaSyncSurface(self.affichage, f.surfaces[ENTREE]);
            self.verifier("vaSyncSurface", etat)?;
            let mut suite: *mut c_void = null_mut();
            let etat = self.va.vaMapBuffer(self.affichage, f.sortie, &mut suite);
            self.verifier("vaMapBuffer", etat)?;
            let mut donnees = Vec::new();
            while let Some(segment) = suite.cast::<VACodedBufferSegment>().as_ref() {
                if !segment.buf.is_null() {
                    let octets =
                        std::slice::from_raw_parts(segment.buf.cast(), segment.size as usize);
                    donnees.extend_from_slice(octets);
                }
                suite = segment.next;
            }
            self.verifier("vaUnmapBuffer", self.va.vaUnmapBuffer(self.affichage, f.sortie))?;
            ensure!(!donnees.is_empty(), "image codée vide");
            Ok(donnees)
        }
    }
}

impl Encodeur for Vaapi {
    fn infos(&self) -> InfosEncodeur {
        InfosEncodeur { nom: self.nom.clone(), materiel: true }
    }

    fn configurer(&mut self, reglages: ReglagesEncodage) -> Resultat<()> {
        self.preparer(reglages).map_err(erreur)
    }

    fn encoder(&mut self, image: &ImageVideo) -> Resultat<Option<ImageEncodee>> {
        self.image(image).map(Some).map_err(erreur)
    }

    fn demander_image_cle(&mut self) {
        if let Some(f) = &mut self.flux {
            f.cle = true;
        }
    }

    fn changer_debit(&mut self, bits_s: u32) -> Resultat<()> {
        if let Some(f) = &mut self.flux {
            f.reglages.debit_bits_s = bits_s;
            f.debit_change = true;
        }
        Ok(())
    }
}

impl Drop for Vaapi {
    fn drop(&mut self) {
        self.fermer();
        // SAFETY: surfaces créées ici ; plus rien n'utilise l'affichage ensuite.
        unsafe {
            for (_, surface) in self.imports.values_mut() {
                self.va.vaDestroySurfaces(self.affichage, surface, 1);
            }
            self.va.vaTerminate(self.affichage);
        }
    }
}

/// Un paramètre annexe : son genre, puis ses octets.
fn divers(genre: VAEncMiscParameterType, donnees: &[u8]) -> Vec<u8> {
    [&genre.to_ne_bytes(), donnees].concat()
}

/// # Safety
/// Tous les octets de `v` sont initialisés, marges comprises : `v` vient de `zeroed`.
unsafe fn octets<T>(v: &T) -> &[u8] {
    // SAFETY: garanti par l'appelant.
    unsafe { std::slice::from_raw_parts((&raw const *v).cast(), size_of::<T>()) }
}
