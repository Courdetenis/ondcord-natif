use std::{any::Any, fmt, sync::Arc};

/// Une image, si possible restée dans la mémoire de la carte graphique.
///
/// Cloner ne copie pas les pixels.
#[derive(Clone)]
pub struct ImageVideo {
    pub largeur: u32,
    pub hauteur: u32,
    /// Horloge monotone du système, en microsecondes, au moment de la capture.
    pub horodatage_us: i64,
    pub contenu: ContenuImage,
    /// Libérée avec la dernière copie de l'image : rend le tampon à la capture ou au décodeur.
    pub garde: Option<Arc<dyn Any + Send + Sync>>,
}

#[derive(Clone)]
pub enum ContenuImage {
    #[cfg(target_os = "linux")]
    DmaBuf(DmaBuf),
    #[cfg(windows)]
    D3d11(TextureD3d11),
    /// `CVPixelBuffer` NV12, que seule la crate `capture-macos` sait relire.
    #[cfg(target_os = "macos")]
    PixelBuffer(Arc<dyn Any + Send + Sync>),
    /// Mémoire centrale : tests, décodage ou encodage logiciel.
    Nv12(Arc<Nv12>),
}

impl fmt::Debug for ImageVideo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let genre = match self.contenu {
            #[cfg(target_os = "linux")]
            ContenuImage::DmaBuf(_) => "DmaBuf",
            #[cfg(windows)]
            ContenuImage::D3d11(_) => "D3d11",
            #[cfg(target_os = "macos")]
            ContenuImage::PixelBuffer(_) => "PixelBuffer",
            ContenuImage::Nv12(_) => "Nv12",
        };
        write!(
            f,
            "ImageVideo({genre}, {}x{}, {} µs)",
            self.largeur, self.hauteur, self.horodatage_us
        )
    }
}

#[cfg(target_os = "linux")]
#[derive(Clone)]
pub struct DmaBuf {
    /// Format DRM (`drm_fourcc.h`).
    pub fourcc: u32,
    pub modificateur: u64,
    pub plans: Vec<PlanDmaBuf>,
}

#[cfg(target_os = "linux")]
#[derive(Clone)]
pub struct PlanDmaBuf {
    pub fd: Arc<std::os::fd::OwnedFd>,
    pub decalage: u32,
    pub pas: u32,
}

/// Texture partagée par un descripteur NT, avec `IDXGIKeyedMutex` (clé 0).
#[cfg(windows)]
#[derive(Clone)]
pub struct TextureD3d11 {
    pub partage: Arc<std::os::windows::io::OwnedHandle>,
    /// `DXGI_FORMAT`.
    pub format: u32,
}

/// Plan Y, puis plan UV entrelacé à demi-résolution.
pub struct Nv12 {
    pub y: Vec<u8>,
    pub pas_y: u32,
    pub uv: Vec<u8>,
    pub pas_uv: u32,
}
