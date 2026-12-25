//! Contexte OpenGL sans fenêtre : import des DMA-BUF, conversion en NV12, mire synthétique.

use std::{
    ffi::{CStr, c_void},
    os::fd::{FromRawFd, OwnedFd, RawFd},
    ptr::null,
};

use anyhow::{Context, Result, anyhow, ensure};
use glow::HasContext;
use khronos_egl as egl;

type Egl = egl::DynamicInstance<egl::EGL1_5>;

const PLATFORM_DEVICE: egl::Enum = 0x313F;
const DRM_RENDER_NODE_FILE: egl::Int = 0x3377;
const CONTEXT_PRIORITY_LEVEL: egl::Int = 0x3100;
const CONTEXT_PRIORITY_HIGH: egl::Int = 0x3101;
const LINUX_DMA_BUF: egl::Enum = 0x3270;
const LINUX_DRM_FOURCC: egl::Attrib = 0x3271;
const DMA_BUF_PLANE0: [egl::Attrib; 5] = [0x3272, 0x3273, 0x3274, 0x3443, 0x3444];
const GL_TEXTURE_2D_IMAGE: egl::Enum = 0x30B1;
/// `DRM_FORMAT_MOD_INVALID` : le pilote connaît la disposition du tampon, pas nous.
pub const MODIFICATEUR_IMPLICITE: u64 = 0x00ff_ffff_ffff_ffff;

/// Un tampon à un seul plan : BGRx, BGRA, RGBx ou RGBA. Le descripteur reste à son propriétaire.
#[derive(Debug, Clone, Copy)]
pub struct Tampon {
    pub fd: RawFd,
    pub largeur: u32,
    pub hauteur: u32,
    pub fourcc: u32,
    pub modificateur: u64,
    pub decalage: u32,
    pub pas: u32,
}

/// Texture qui lit directement la mémoire d'un DMA-BUF.
pub struct Import {
    pub texture: glow::Texture,
    pub largeur: u32,
    pub hauteur: u32,
    image: egl::Image,
}

pub struct Gpu {
    egl: Egl,
    affichage: egl::Display,
    contexte: egl::Context,
    pub gl: glow::Context,
    vers_nv12: glow::Program,
    mire: glow::Program,
    cible: unsafe extern "system" fn(u32, *const c_void),
    pub nom: String,
    pub priorite_haute: bool,
}

const SOMMETS: &str = "#version 330 core
void main() {
    vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}";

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

/// Image mouvante et détaillée. Le numéro de l'image est écrit en binaire en haut à gauche, 16 cases
/// blanches ou noires de 1/32 de largeur : de quoi vérifier l'ordre et l'intégrité après décodage.
const MIRE: &str = "#version 330 core
uniform vec2 taille;
uniform int numero;
out vec4 couleur;
float hasard(vec2 p) { return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
void main() {
    vec2 uv = gl_FragCoord.xy / taille;
    float t = float(numero) / 60.0;
    vec2 g = uv * vec2(24.0, 14.0) + vec2(t * 3.0, sin(t) * 2.0);
    vec3 c = 0.5 + 0.5 * cos(vec3(0.0, 2.1, 4.2) + hasard(floor(g)) * 6.3 + t);
    c *= 0.6 + 0.4 * hasard(floor(g * 16.0));
    vec2 d = (uv - vec2(0.5 + 0.35 * cos(t * 2.0), 0.5 + 0.3 * sin(t * 2.6))) * vec2(16.0 / 9.0, 1.0);
    if (length(d) < 0.1) c = vec3(1.0, 0.2, 0.1);
    if (uv.y < 1.0 / 18.0 && uv.x < 0.5)
        c = vec3(float((numero >> int(uv.x * 32.0)) & 1));
    couleur = vec4(c, 1.0);
}";

impl Gpu {
    pub fn nouveau() -> Result<Self> {
        unsafe {
            let egl = Egl::load_required().map_err(|e| anyhow!("libEGL : {e}"))?;
            let (affichage, nom) = ouvrir_carte(&egl)?;
            egl.initialize(affichage)?;
            egl.bind_api(egl::OPENGL_API)?;

            // Un jeu occupe toute la carte : sans priorité, la conversion attend derrière lui.
            let sans_config: egl::Config = std::mem::transmute(null::<c_void>());
            let base = [egl::CONTEXT_MAJOR_VERSION, 4, egl::CONTEXT_MINOR_VERSION, 5];
            let prioritaire: Vec<egl::Int> = base
                .into_iter()
                .chain([CONTEXT_PRIORITY_LEVEL, CONTEXT_PRIORITY_HIGH, egl::NONE])
                .collect();
            let simple: Vec<egl::Int> = base.into_iter().chain([egl::NONE]).collect();
            let contexte = egl
                .create_context(affichage, sans_config, None, &prioritaire)
                .or_else(|_| egl.create_context(affichage, sans_config, None, &simple))
                .context("contexte OpenGL 4.5")?;
            egl.make_current(affichage, None, None, Some(contexte))?;
            let priorite = egl.query_context(affichage, contexte, CONTEXT_PRIORITY_LEVEL);

            let gl = glow::Context::from_loader_function(|n| {
                egl.get_proc_address(n).map_or(null(), |f| f as *const c_void)
            });
            let cible = egl
                .get_proc_address("glEGLImageTargetTexture2DOES")
                .context("GL_OES_EGL_image manque")?;
            let vers_nv12 = programme(&gl, NV12)?;
            let mire = programme(&gl, MIRE)?;
            let sommets = gl.create_vertex_array().map_err(|e| anyhow!(e))?;
            gl.bind_vertex_array(Some(sommets));
            Ok(Self {
                nom: format!("{} ({nom})", gl.get_parameter_string(glow::RENDERER)),
                priorite_haute: priorite == Ok(CONTEXT_PRIORITY_HIGH),
                cible: std::mem::transmute::<
                    extern "system" fn(),
                    unsafe extern "system" fn(u32, *const c_void),
                >(cible),
                egl,
                affichage,
                contexte,
                gl,
                vers_nv12,
                mire,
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
        unsafe {
            let f: Requete = std::mem::transmute(
                self.egl
                    .get_proc_address("eglQueryDmaBufModifiersEXT")
                    .context("EGL_EXT_image_dma_buf_import_modifiers manque")?,
            );
            let (mut mods, mut externes, mut n) = ([0u64; 128], [0u32; 128], 0);
            let ok = f(
                self.affichage.as_ptr(),
                fourcc as egl::Int,
                128,
                mods.as_mut_ptr(),
                externes.as_mut_ptr(),
                &mut n,
            );
            ensure!(ok == egl::TRUE, "eglQueryDmaBufModifiersEXT a échoué");
            Ok((0..n as usize).filter(|&i| externes[i] == 0).map(|i| mods[i]).collect())
        }
    }

    pub fn importer(&self, t: &Tampon) -> Result<Import> {
        let mut attributs: Vec<egl::Attrib> = vec![
            egl::WIDTH as _,
            t.largeur as _,
            egl::HEIGHT as _,
            t.hauteur as _,
            LINUX_DRM_FOURCC,
            t.fourcc as _,
        ];
        let plan = [
            t.fd as egl::Attrib,
            t.decalage as _,
            t.pas as _,
            (t.modificateur & 0xffff_ffff) as _,
            (t.modificateur >> 32) as _,
        ];
        let utiles = if t.modificateur == MODIFICATEUR_IMPLICITE { 3 } else { 5 };
        for (cle, valeur) in DMA_BUF_PLANE0.into_iter().zip(plan).take(utiles) {
            attributs.extend([cle, valeur]);
        }
        attributs.push(egl::ATTRIB_NONE);
        unsafe {
            let sans_contexte = egl::Context::from_ptr(egl::NO_CONTEXT);
            let sans_tampon = egl::ClientBuffer::from_ptr(std::ptr::null_mut());
            let image = self
                .egl
                .create_image(self.affichage, sans_contexte, LINUX_DMA_BUF, sans_tampon, &attributs)
                .with_context(|| format!("import du DMA-BUF {t:?}"))?;
            let texture = self.gl.create_texture().map_err(|e| anyhow!(e))?;
            self.gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            (self.cible)(glow::TEXTURE_2D, image.as_ptr());
            filtrer(&self.gl);
            self.verifier("glEGLImageTargetTexture2DOES")?;
            Ok(Import { texture, largeur: t.largeur, hauteur: t.hauteur, image })
        }
    }

    pub fn liberer(&self, i: Import) {
        unsafe {
            self.gl.delete_texture(i.texture);
            let _ = self.egl.destroy_image(self.affichage, i.image);
        }
    }

    /// Texture RGBA créée par la carte, exportée en DMA-BUF. Le descripteur appartient à l'appelant.
    pub fn exporter(&self, largeur: u32, hauteur: u32) -> Result<(Toile, OwnedFd, Tampon)> {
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
        unsafe {
            let toile = Toile::nouvelle(&self.gl, glow::RGBA8, largeur, hauteur)?;
            let tampon = egl::ClientBuffer::from_ptr(toile.texture.0.get() as usize as *mut c_void);
            let image = self.egl.create_image(
                self.affichage,
                self.contexte,
                GL_TEXTURE_2D_IMAGE,
                tampon,
                &[egl::ATTRIB_NONE],
            )?;
            let f = |n| self.egl.get_proc_address(n).with_context(|| format!("{n} manque"));
            let requete: Requete = std::mem::transmute(f("eglExportDMABUFImageQueryMESA")?);
            let export: Export = std::mem::transmute(f("eglExportDMABUFImageMESA")?);
            let (mut fourcc, mut plans, mut modificateur) = (0, 0, 0u64);
            let (d, i) = (self.affichage.as_ptr(), image.as_ptr());
            ensure!(
                requete(d, i, &mut fourcc, &mut plans, &mut modificateur) == egl::TRUE
                    && plans == 1,
                "export DMA-BUF : {plans} plans"
            );
            let (mut fd, mut pas, mut decalage) = (-1, 0, 0);
            ensure!(
                export(d, i, &mut fd, &mut pas, &mut decalage) == egl::TRUE && fd >= 0,
                "export DMA-BUF refusé"
            );
            self.egl.destroy_image(self.affichage, image)?;
            let t = Tampon {
                fd,
                largeur,
                hauteur,
                fourcc: fourcc as u32,
                modificateur,
                decalage: decalage as u32,
                pas: pas as u32,
            };
            Ok((toile, OwnedFd::from_raw_fd(fd), t))
        }
    }

    pub fn dessiner_mire(&self, toile: &Toile, numero: u32) {
        unsafe {
            toile.viser(&self.gl);
            self.gl.use_program(Some(self.mire));
            let lieu = |n| self.gl.get_uniform_location(self.mire, n);
            self.gl.uniform_2_f32(
                lieu("taille").as_ref(),
                toile.largeur as f32,
                toile.hauteur as f32,
            );
            self.gl.uniform_1_i32(lieu("numero").as_ref(), numero as i32);
            self.gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    /// Dessine `source` dans `sortie`, une texture GL_R8 de une fois et demie la hauteur utile.
    pub fn convertir(&self, source: &Import, sortie: &Toile) {
        let (l, h) = (sortie.largeur as f32, sortie.hauteur as f32 / 1.5);
        let (sl, sh) = (source.largeur as f32, source.hauteur as f32);
        let echelle = (l / sl).min(h / sh);
        let (cl, ch) = ((sl * echelle).round(), (sh * echelle).round());
        unsafe {
            let gl = &self.gl;
            sortie.viser(gl);
            gl.use_program(Some(self.vers_nv12));
            gl.bind_texture(glow::TEXTURE_2D, Some(source.texture));
            let lieu = |n| gl.get_uniform_location(self.vers_nv12, n);
            gl.uniform_1_f32(lieu("hauteur").as_ref(), h);
            let (x, y) = (((l - cl) / 2.0).floor(), ((h - ch) / 2.0).floor());
            gl.uniform_4_f32(lieu("cadre").as_ref(), x, y, cl, ch);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    pub fn verifier(&self, etape: &str) -> Result<()> {
        let e = unsafe { self.gl.get_error() };
        ensure!(e == glow::NO_ERROR, "{etape} : erreur OpenGL {e:#x}");
        Ok(())
    }
}

/// Une texture et de quoi dessiner dedans.
pub struct Toile {
    pub texture: glow::Texture,
    cadre: glow::Framebuffer,
    pub largeur: u32,
    pub hauteur: u32,
}

impl Toile {
    pub fn nouvelle(gl: &glow::Context, format: u32, largeur: u32, hauteur: u32) -> Result<Self> {
        unsafe {
            let texture = gl.create_texture().map_err(|e| anyhow!(e))?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_storage_2d(glow::TEXTURE_2D, 1, format, largeur as i32, hauteur as i32);
            filtrer(gl);
            let cadre = gl.create_framebuffer().map_err(|e| anyhow!(e))?;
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
            Ok(Self { texture, cadre, largeur, hauteur })
        }
    }

    fn viser(&self, gl: &glow::Context) {
        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.cadre));
            gl.viewport(0, 0, self.largeur as i32, self.hauteur as i32);
        }
    }
}

unsafe fn filtrer(gl: &glow::Context) {
    for (cle, valeur) in [
        (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
        (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
        (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
        (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
    ] {
        unsafe { gl.tex_parameter_i32(glow::TEXTURE_2D, cle, valeur as i32) };
    }
}

fn programme(gl: &glow::Context, fragment: &str) -> Result<glow::Program> {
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

/// shortcut: prend la première carte qui a un nœud de rendu, à remplacer par celle du compositeur
/// quand une machine à deux cartes se présente.
unsafe fn ouvrir_carte(egl: &Egl) -> Result<(egl::Display, String)> {
    type Cartes =
        unsafe extern "system" fn(egl::Int, *mut *mut c_void, *mut egl::Int) -> egl::Boolean;
    type Texte = unsafe extern "system" fn(*mut c_void, egl::Int) -> *const std::os::raw::c_char;
    unsafe {
        let f = |n| egl.get_proc_address(n).with_context(|| format!("{n} manque"));
        let cartes: Cartes = std::mem::transmute(f("eglQueryDevicesEXT")?);
        let texte: Texte = std::mem::transmute(f("eglQueryDeviceStringEXT")?);
        let (mut liste, mut n) = ([std::ptr::null_mut(); 16], 0);
        ensure!(cartes(16, liste.as_mut_ptr(), &mut n) == egl::TRUE, "eglQueryDevicesEXT");
        for carte in &liste[..n as usize] {
            let noeud = texte(*carte, DRM_RENDER_NODE_FILE);
            if noeud.is_null() {
                // Rendu logiciel de Mesa : pas de nœud, et une erreur EGL à effacer.
                let _ = egl.get_error();
                continue;
            }
            let affichage =
                egl.get_platform_display(PLATFORM_DEVICE, *carte, &[egl::ATTRIB_NONE])?;
            return Ok((affichage, CStr::from_ptr(noeud).to_string_lossy().into_owned()));
        }
        Err(anyhow!("aucune carte graphique avec un nœud de rendu"))
    }
}
