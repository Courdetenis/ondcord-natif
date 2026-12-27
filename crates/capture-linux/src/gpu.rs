//! Contexte OpenGL sans fenêtre : import et export de DMA-BUF, mise à l'échelle, conversion en NV12.

use std::{
    ffi::{CStr, c_void},
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
    ptr::null,
    rc::Rc,
    sync::{Arc, OnceLock},
};

use anyhow::{Context, Result, anyhow, ensure};
use glow::HasContext;
use khronos_egl as egl;
use media_api::{DmaBuf, Nv12, PlanDmaBuf};

type Egl = egl::DynamicInstance<egl::EGL1_5>;

const PLATFORM_DEVICE: egl::Enum = 0x313F;
const DRM_RENDER_NODE_FILE: egl::Int = 0x3377;
const CONTEXT_PRIORITY_LEVEL: egl::Int = 0x3100;
const CONTEXT_PRIORITY_HIGH: egl::Int = 0x3101;
const LINUX_DMA_BUF: egl::Enum = 0x3270;
const LINUX_DRM_FOURCC: egl::Attrib = 0x3271;
/// Descripteur, décalage, pas, puis les deux moitiés du modificateur, pour chaque plan.
const PLANS: [[egl::Attrib; 5]; 4] = [
    [0x3272, 0x3273, 0x3274, 0x3443, 0x3444],
    [0x3275, 0x3276, 0x3277, 0x3445, 0x3446],
    [0x3278, 0x3279, 0x327A, 0x3447, 0x3448],
    [0x3440, 0x3441, 0x3442, 0x3449, 0x344A],
];
const GL_TEXTURE_2D_IMAGE: egl::Enum = 0x30B1;
/// `DRM_FORMAT_MOD_INVALID` : le pilote connaît la disposition du tampon, pas nous.
const MODIFICATEUR_IMPLICITE: u64 = 0x00ff_ffff_ffff_ffff;

/// Une texture et sa taille.
#[derive(Clone, Copy)]
pub struct Image {
    texture: glow::Texture,
    largeur: u32,
    hauteur: u32,
}

/// Texture qui lit directement la mémoire d'un DMA-BUF.
pub struct Import {
    gpu: Rc<Gpu>,
    image: Image,
    egl: egl::Image,
}

/// Une texture et de quoi dessiner dedans.
pub struct Toile {
    gpu: Rc<Gpu>,
    image: Image,
    cadre: glow::Framebuffer,
}

/// Courant sur le fil qui l'a créé, le seul à s'en servir.
pub struct Gpu {
    affichage: egl::Display,
    contexte: egl::Context,
    gl: glow::Context,
    copie: glow::Program,
    vers_nv12: glow::Program,
    cible: unsafe extern "system" fn(u32, *const c_void),
}

pub const SOMMETS: &str = "#version 330 core
void main() {
    vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}";

const COPIE: &str = "#version 330 core
uniform sampler2D source;
uniform vec4 cadre;
out vec4 couleur;
void main() { couleur = vec4(texture(source, gl_FragCoord.xy / cadre.zw).rgb, 1.0); }";

/// BT.709, plage limitée. `cadre` garde les proportions de la source, avec des bandes noires.
const NV12: &str = "#version 330 core
uniform sampler2D source;
uniform float hauteur;
uniform vec4 cadre;
out float valeur;
vec3 lire(vec2 p) {
    vec2 uv = (p - cadre.xy) / cadre.zw;
    if (any(lessThan(uv, vec2(0.0))) || any(greaterThan(uv, vec2(1.0)))) return vec3(0.0);
    return texture(source, uv).rgb;
}
void main() {
    vec2 p = gl_FragCoord.xy;
    if (p.y < hauteur) {
        valeur = 16.0 / 255.0 + dot(lire(p), vec3(0.18259, 0.61423, 0.06201));
    } else {
        float x = floor(p.x);
        bool v = mod(x, 2.0) > 0.5;
        vec3 c = lire(vec2(x - (v ? 1.0 : 0.0), 2.0 * floor(p.y - hauteur)) + 1.0);
        valeur = 128.0 / 255.0 + dot(c, v ? vec3(0.43922, -0.39894, -0.04027)
                                          : vec3(-0.10064, -0.33857, 0.43922));
    }
}";

/// Chargée au premier partage, jamais déchargée : les pilotes supportent mal d'être rechargés.
fn egl() -> Result<&'static Egl> {
    static EGL: OnceLock<Egl> = OnceLock::new();
    if let Some(egl) = EGL.get() {
        return Ok(egl);
    }
    // SAFETY: libEGL est la bibliothèque du système, sans effet au chargement.
    let egl = unsafe { Egl::load_required() }.map_err(|e| anyhow!("libEGL : {e}"))?;
    Ok(EGL.get_or_init(|| egl))
}

/// Fonction d'une extension EGL.
///
/// # Safety
/// `T` est un pointeur de fonction conforme à la spécification de l'extension.
unsafe fn extension<T: Copy>(nom: &str) -> Result<T> {
    let f = egl()?.get_proc_address(nom).with_context(|| format!("{nom} manque"))?;
    // SAFETY: les deux types sont des pointeurs de fonction, garanti par l'appelant.
    Ok(unsafe { std::mem::transmute_copy(&f) })
}

// SAFETY de ce bloc et des suivants, sauf mention contraire : le contexte est courant sur ce fil
// depuis `nouveau`, et chaque objet OpenGL passé vient de lui et vit encore.
impl Gpu {
    pub fn nouveau() -> Result<Self> {
        let egl = egl()?;
        // SAFETY: appels EGL et OpenGL conformes à leurs spécifications, contexte créé puis courant.
        unsafe {
            let affichage = ouvrir_carte(egl)?;
            egl.initialize(affichage)?;
            egl.bind_api(egl::OPENGL_API)?;

            // Un jeu occupe toute la carte : sans priorité, la conversion attend derrière lui.
            let sans_config = egl::Config::from_ptr(std::ptr::null_mut());
            let base = [egl::CONTEXT_MAJOR_VERSION, 4, egl::CONTEXT_MINOR_VERSION, 2];
            let prioritaire =
                [&base[..], &[CONTEXT_PRIORITY_LEVEL, CONTEXT_PRIORITY_HIGH, egl::NONE]];
            let simple = [&base[..], &[egl::NONE]];
            let contexte = egl
                .create_context(affichage, sans_config, None, &prioritaire.concat())
                .or_else(|_| egl.create_context(affichage, sans_config, None, &simple.concat()))
                .context("contexte OpenGL 4.2")?;
            egl.make_current(affichage, None, None, Some(contexte))?;

            let gl = glow::Context::from_loader_function(|n| {
                egl.get_proc_address(n).map_or(null(), |f| f as *const c_void)
            });
            let sommets = gl.create_vertex_array().map_err(|e| anyhow!(e))?;
            gl.bind_vertex_array(Some(sommets));
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            Ok(Self {
                cible: extension("glEGLImageTargetTexture2DOES")?,
                copie: programme(&gl, COPIE)?,
                vers_nv12: programme(&gl, NV12)?,
                affichage,
                contexte,
                gl,
            })
        }
    }

    /// Dispositions que la carte sait lire comme une texture ordinaire.
    pub fn modificateurs(&self, fourcc: u32) -> Result<Vec<u64>> {
        type Requete = unsafe extern "system" fn(
            *mut c_void,
            egl::Int,
            egl::Int,
            *mut u64,
            *mut egl::Boolean,
            *mut egl::Int,
        ) -> egl::Boolean;
        let (mut mods, mut externes, mut n) = ([0u64; 128], [0u32; 128], 0);
        // SAFETY: les tableaux ont la taille annoncée.
        let ok = unsafe {
            extension::<Requete>("eglQueryDmaBufModifiersEXT")?(
                self.affichage.as_ptr(),
                fourcc as egl::Int,
                128,
                mods.as_mut_ptr(),
                externes.as_mut_ptr(),
                &mut n,
            )
        };
        ensure!(ok == egl::TRUE, "eglQueryDmaBufModifiersEXT a échoué");
        Ok((0..n as usize).filter(|&i| externes[i] == 0).map(|i| mods[i]).collect())
    }

    /// `plans` : descripteur, décalage et pas. Les descripteurs restent à leur propriétaire.
    pub fn importer(
        self: &Rc<Self>,
        (largeur, hauteur): (u32, u32),
        fourcc: u32,
        modificateur: u64,
        plans: &[(RawFd, u32, u32)],
    ) -> Result<Import> {
        ensure!((1..=4).contains(&plans.len()), "DMA-BUF à {} plans", plans.len());
        let mut attributs: Vec<egl::Attrib> = vec![
            egl::WIDTH as _,
            largeur as _,
            egl::HEIGHT as _,
            hauteur as _,
            LINUX_DRM_FOURCC,
            fourcc as _,
        ];
        let utiles = if modificateur == MODIFICATEUR_IMPLICITE { 3 } else { 5 };
        for (cles, (fd, decalage, pas)) in PLANS.iter().zip(plans) {
            let valeurs = [
                *fd as egl::Attrib,
                *decalage as _,
                *pas as _,
                (modificateur & 0xffff_ffff) as _,
                (modificateur >> 32) as _,
            ];
            attributs.extend(cles.iter().zip(valeurs).take(utiles).flat_map(|(c, v)| [*c, v]));
        }
        attributs.push(egl::ATTRIB_NONE);
        // SAFETY: voir le bloc. EGL refuse lui-même des plans incohérents.
        unsafe {
            let image = egl()?
                .create_image(
                    self.affichage,
                    egl::Context::from_ptr(egl::NO_CONTEXT),
                    LINUX_DMA_BUF,
                    egl::ClientBuffer::from_ptr(std::ptr::null_mut()),
                    &attributs,
                )
                .with_context(|| {
                    format!(
                        "import d'un DMA-BUF {largeur}x{hauteur}, modificateur {modificateur:#x}"
                    )
                })?;
            let texture = self.gl.create_texture().map_err(|e| anyhow!(e))?;
            let import = Import {
                gpu: self.clone(),
                image: Image { texture, largeur, hauteur },
                egl: image,
            };
            self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            (self.cible)(glow::TEXTURE_2D, image.as_ptr());
            filtrer(&self.gl);
            self.verifier("glEGLImageTargetTexture2DOES")?;
            Ok(import)
        }
    }

    /// Texture RGBA créée par la carte et partagée en DMA-BUF.
    pub fn exporter(self: &Rc<Self>, largeur: u32, hauteur: u32) -> Result<(Toile, DmaBuf)> {
        type Requete = unsafe extern "system" fn(
            *mut c_void,
            *mut c_void,
            *mut egl::Int,
            *mut egl::Int,
            *mut u64,
        ) -> egl::Boolean;
        type Export = unsafe extern "system" fn(
            *mut c_void,
            *mut c_void,
            *mut egl::Int,
            *mut egl::Int,
            *mut egl::Int,
        ) -> egl::Boolean;
        let toile = Toile::rgba(self, largeur, hauteur)?;
        // SAFETY: voir le bloc. Les tableaux ont quatre cases, le maximum de plans d'un DMA-BUF.
        unsafe {
            let requete: Requete = extension("eglExportDMABUFImageQueryMESA")?;
            let export: Export = extension("eglExportDMABUFImageMESA")?;
            let texture = toile.image.texture.0.get() as usize as *mut c_void;
            let image = egl()?.create_image(
                self.affichage,
                self.contexte,
                GL_TEXTURE_2D_IMAGE,
                egl::ClientBuffer::from_ptr(texture),
                &[egl::ATTRIB_NONE],
            )?;
            let (mut fourcc, mut n, mut modificateur) = (0, 0, 0u64);
            let (mut fds, mut pas, mut decalages) = ([-1; 4], [0; 4], [0; 4]);
            let (d, i) = (self.affichage.as_ptr(), image.as_ptr());
            let fait = requete(d, i, &mut fourcc, &mut n, &mut modificateur) == egl::TRUE
                && (1..=4).contains(&n)
                && export(d, i, fds.as_mut_ptr(), pas.as_mut_ptr(), decalages.as_mut_ptr())
                    == egl::TRUE;
            egl()?.destroy_image(self.affichage, image)?;
            ensure!(fait && fds[0] >= 0, "la carte ne partage pas ses textures");
            let mut plans: Vec<PlanDmaBuf> = Vec::new();
            for p in 0..n as usize {
                // Un plan sans descripteur à lui est dans la même mémoire que le précédent.
                let fd = match (fds[p], plans.last()) {
                    (-1, Some(precedent)) => precedent.fd.clone(),
                    (fd, _) => Arc::new(OwnedFd::from_raw_fd(fd)),
                };
                plans.push(PlanDmaBuf { fd, decalage: decalages[p] as u32, pas: pas[p] as u32 });
            }
            Ok((toile, DmaBuf { fourcc: fourcc as u32, modificateur, plans }))
        }
    }

    /// Recopie des pixels de la mémoire centrale. `ligne` : pixels d'une ligne, marge comprise.
    /// `inverse` : bleu d'abord.
    pub fn televerser(&self, toile: &Toile, pixels: &[u8], ligne: u32, inverse: bool) {
        let Image { texture, largeur, hauteur } = toile.image;
        debug_assert!(pixels.len() >= ligne as usize * hauteur as usize * 4);
        // SAFETY: voir le bloc. `pixels` contient `hauteur` lignes de `ligne` pixels.
        unsafe {
            self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            self.gl.pixel_store_i32(glow::UNPACK_ROW_LENGTH, ligne as i32);
            self.gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                0,
                0,
                largeur as i32,
                hauteur as i32,
                if inverse { glow::BGRA } else { glow::RGBA },
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(pixels)),
            );
        }
    }

    /// Remplit `sortie` avec `source`, à l'échelle.
    pub fn copier(&self, source: Image, sortie: &Toile) {
        let (l, h) = sortie.taille();
        self.dessiner(self.copie, source, sortie, [0.0, 0.0, l as f32, h as f32], 0.0);
    }

    /// Dessine `source` dans une toile de [`Toile::nv12`], avec des bandes noires si les
    /// proportions diffèrent.
    pub fn convertir(&self, source: Image, sortie: &Toile) {
        let (l, h) = (sortie.image.largeur as f32, (sortie.image.hauteur * 2 / 3) as f32);
        let (sl, sh) = (source.largeur as f32, source.hauteur as f32);
        let echelle = (l / sl).min(h / sh);
        let (cl, ch) = ((sl * echelle).round(), (sh * echelle).round());
        let cadre = [((l - cl) / 2.0).floor(), ((h - ch) / 2.0).floor(), cl, ch];
        self.dessiner(self.vers_nv12, source, sortie, cadre, h);
    }

    fn dessiner(&self, p: glow::Program, source: Image, sortie: &Toile, c: [f32; 4], h: f32) {
        // SAFETY: voir le bloc.
        unsafe {
            let gl = &self.gl;
            sortie.viser();
            gl.use_program(Some(p));
            gl.bind_texture(glow::TEXTURE_2D, Some(source.texture));
            gl.uniform_1_f32(gl.get_uniform_location(p, "hauteur").as_ref(), h);
            gl.uniform_4_f32(gl.get_uniform_location(p, "cadre").as_ref(), c[0], c[1], c[2], c[3]);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    /// `source` en mémoire centrale. `taille` : paire.
    pub fn lire_nv12(self: &Rc<Self>, source: &Toile, (l, h): (u32, u32)) -> Result<Nv12> {
        let toile = Toile::nv12(self, l, h)?;
        self.convertir(source.image, &toile);
        let mut plans =
            [(0, h), (h, h / 2)].map(|(y, lignes)| (y, lignes, vec![0; (l * lignes) as usize]));
        for (y, lignes, octets) in &mut plans {
            // SAFETY: voir le bloc. Un octet par pixel, sans marge en fin de ligne.
            unsafe {
                self.gl.read_pixels(
                    0,
                    *y as i32,
                    l as i32,
                    *lignes as i32,
                    glow::RED,
                    glow::UNSIGNED_BYTE,
                    glow::PixelPackData::Slice(Some(octets)),
                );
            }
        }
        self.verifier("lecture de l'image")?;
        let [(_, _, y), (_, _, uv)] = plans;
        Ok(Nv12 { y, pas_y: l, uv, pas_uv: l })
    }

    /// Attend que la carte ait fini ce qui précède, sans occuper le processeur.
    pub fn attendre(&self) -> Result<()> {
        // SAFETY: voir le bloc.
        unsafe {
            let borne =
                self.gl.fence_sync(glow::SYNC_GPU_COMMANDS_COMPLETE, 0).map_err(|e| anyhow!(e))?;
            let etat =
                self.gl.client_wait_sync(borne, glow::SYNC_FLUSH_COMMANDS_BIT, 1_000_000_000);
            self.gl.delete_sync(borne);
            ensure!(
                etat == glow::ALREADY_SIGNALED || etat == glow::CONDITION_SATISFIED,
                "la carte graphique ne répond pas"
            );
        }
        self.verifier("dessin de l'image")
    }

    fn verifier(&self, etape: &str) -> Result<()> {
        // SAFETY: voir le bloc.
        let e = unsafe { self.gl.get_error() };
        ensure!(e == glow::NO_ERROR, "{etape} : erreur OpenGL {e:#x}");
        Ok(())
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        // Détruire le contexte rend tout ce qu'il a créé. L'affichage reste : EGL n'en a qu'un par
        // carte, partagé avec les autres contextes du processus.
        if let Ok(egl) = egl() {
            let _ = egl.make_current(self.affichage, None, None, None);
            let _ = egl.destroy_context(self.affichage, self.contexte);
        }
    }
}

impl Import {
    pub fn image(&self) -> Image {
        self.image
    }
}

impl Drop for Import {
    fn drop(&mut self) {
        // SAFETY: voir `impl Gpu`.
        unsafe { self.gpu.gl.delete_texture(self.image.texture) };
        if let Ok(egl) = egl() {
            let _ = egl.destroy_image(self.gpu.affichage, self.egl);
        }
    }
}

impl Toile {
    pub fn rgba(gpu: &Rc<Gpu>, largeur: u32, hauteur: u32) -> Result<Self> {
        Self::nouvelle(gpu, glow::RGBA8, largeur, hauteur)
    }

    /// Plan Y, puis plan UV entrelacé en dessous : la disposition qu'attend NVENC.
    pub fn nv12(gpu: &Rc<Gpu>, largeur: u32, hauteur: u32) -> Result<Self> {
        Self::nouvelle(gpu, glow::R8, largeur, hauteur * 3 / 2)
    }

    fn nouvelle(gpu: &Rc<Gpu>, format: u32, largeur: u32, hauteur: u32) -> Result<Self> {
        let gl = &gpu.gl;
        // SAFETY: voir `impl Gpu`.
        unsafe {
            let texture = gl.create_texture().map_err(|e| anyhow!(e))?;
            let cadre = gl.create_framebuffer().map_err(|e| anyhow!(e))?;
            let toile =
                Self { gpu: gpu.clone(), image: Image { texture, largeur, hauteur }, cadre };
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_storage_2d(glow::TEXTURE_2D, 1, format, largeur as i32, hauteur as i32);
            filtrer(gl);
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(cadre));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
            let etat = gl.check_framebuffer_status(glow::FRAMEBUFFER);
            ensure!(etat == glow::FRAMEBUFFER_COMPLETE, "texture de rendu refusée : {etat:#x}");
            Ok(toile)
        }
    }

    pub fn image(&self) -> Image {
        self.image
    }

    /// Numéro OpenGL de la texture, pour NVENC.
    pub fn numero(&self) -> u32 {
        self.image.texture.0.get()
    }

    pub fn taille(&self) -> (u32, u32) {
        (self.image.largeur, self.image.hauteur)
    }

    fn viser(&self) {
        // SAFETY: voir `impl Gpu`.
        unsafe {
            self.gpu.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.cadre));
            self.gpu.gl.viewport(0, 0, self.image.largeur as i32, self.image.hauteur as i32);
        }
    }
}

impl Drop for Toile {
    fn drop(&mut self) {
        // SAFETY: voir `impl Gpu`.
        unsafe {
            self.gpu.gl.delete_framebuffer(self.cadre);
            self.gpu.gl.delete_texture(self.image.texture);
        }
    }
}

/// # Safety
/// `gl` est courant sur ce fil, avec une texture liée.
unsafe fn filtrer(gl: &glow::Context) {
    for (cle, valeur) in [
        (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
        (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
        (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
        (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
    ] {
        // SAFETY: garanti par l'appelant.
        unsafe { gl.tex_parameter_i32(glow::TEXTURE_2D, cle, valeur as i32) };
    }
}

/// # Safety
/// `gl` est courant sur ce fil.
unsafe fn programme(gl: &glow::Context, fragment: &str) -> Result<glow::Program> {
    // SAFETY: garanti par l'appelant.
    unsafe {
        let p = gl.create_program().map_err(|e| anyhow!(e))?;
        for (genre, source) in [(glow::VERTEX_SHADER, SOMMETS), (glow::FRAGMENT_SHADER, fragment)] {
            let s = gl.create_shader(genre).map_err(|e| anyhow!(e))?;
            gl.shader_source(s, source);
            gl.compile_shader(s);
            ensure!(gl.get_shader_compile_status(s), "shader : {}", gl.get_shader_info_log(s));
            gl.attach_shader(p, s);
        }
        gl.link_program(p);
        ensure!(gl.get_program_link_status(p), "shader : {}", gl.get_program_info_log(p));
        Ok(p)
    }
}

/// shortcut: prend la première carte qui a un nœud de rendu. Sur une machine à deux cartes, l'image
/// passe alors par la mémoire centrale ; à remplacer par celle du compositeur si cela coûte trop.
///
/// # Safety
/// `egl` est chargée.
unsafe fn ouvrir_carte(egl: &Egl) -> Result<egl::Display> {
    type Cartes =
        unsafe extern "system" fn(egl::Int, *mut *mut c_void, *mut egl::Int) -> egl::Boolean;
    type Texte = unsafe extern "system" fn(*mut c_void, egl::Int) -> *const std::os::raw::c_char;
    let (mut liste, mut n) = ([std::ptr::null_mut(); 16], 0);
    // SAFETY: signatures de EGL_EXT_device_enumeration et EGL_EXT_device_query ; le tableau a la
    // taille annoncée, et chaque carte vient de lui.
    unsafe {
        let cartes: Cartes = extension("eglQueryDevicesEXT")?;
        let texte: Texte = extension("eglQueryDeviceStringEXT")?;
        ensure!(cartes(16, liste.as_mut_ptr(), &mut n) == egl::TRUE, "eglQueryDevicesEXT");
        for carte in &liste[..n as usize] {
            let noeud = texte(*carte, DRM_RENDER_NODE_FILE);
            if noeud.is_null() {
                let _ = egl.get_error(); // Rendu logiciel de Mesa : pas de nœud, une erreur à effacer.
                continue;
            }
            tracing::debug!("carte graphique : {}", CStr::from_ptr(noeud).to_string_lossy());
            return Ok(egl.get_platform_display(PLATFORM_DEVICE, *carte, &[egl::ATTRIB_NONE])?);
        }
    }
    Err(anyhow!("aucune carte graphique avec un nœud de rendu"))
}

/// Plans d'une image de `media-api`, pour [`Gpu::importer`].
pub fn plans(dmabuf: &DmaBuf) -> Vec<(RawFd, u32, u32)> {
    dmabuf.plans.iter().map(|p| (p.fd.as_raw_fd(), p.decalage, p.pas)).collect()
}

#[cfg(test)]
impl Gpu {
    pub fn remplir(&self, toile: &Toile, z: [u32; 4], c: [f32; 3]) {
        toile.viser();
        // SAFETY: voir `impl Gpu`.
        unsafe {
            self.gl.enable(glow::SCISSOR_TEST);
            self.gl.scissor(z[0] as i32, z[1] as i32, z[2] as i32, z[3] as i32);
            self.gl.clear_color(c[0], c[1], c[2], 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT);
            self.gl.disable(glow::SCISSOR_TEST);
        }
    }

    pub fn lire_rgba(&self, toile: &Toile, pixels: &mut [u8]) {
        toile.viser();
        let (l, h) = toile.taille();
        assert!(pixels.len() >= (l * h * 4) as usize);
        // SAFETY: voir `impl Gpu`. `pixels` contient toute l'image.
        unsafe {
            let sortie = glow::PixelPackData::Slice(Some(pixels));
            self.gl.read_pixels(0, 0, l as i32, h as i32, glow::RGBA, glow::UNSIGNED_BYTE, sortie);
        }
    }
}
