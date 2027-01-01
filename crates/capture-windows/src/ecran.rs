//! Écrans et fenêtres : liste, aperçu et capture par Windows Graphics Capture.

use crate::{
    calcul::{Cadence, TailleStable, taille_sortie},
    conversion::{Convertisseur, Memoire},
    gpu::{Gpu, Partagee},
    systeme::{erreur, horloge, preparer_com, texte},
};
use anyhow::{Context, Result, bail};
use media_api::{
    CaptureEcran, ChoixSource, ContenuImage, ErreurMedia, EvenementCapture, GenreSource,
    ImageVideo, RecepteurImages, ReglagesCapture, Resultat, SourceEcran, TextureD3d11,
};
use std::{
    ffi::c_void,
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureAccess,
            GraphicsCaptureAccessKind, GraphicsCaptureItem, GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        Graphics::{
            Direct3D11::ID3D11Texture2D,
            Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
            Dxgi::IDXGIDevice,
            Gdi::{
                EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
            },
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, FindWindowExW, GWL_EXSTYLE, GetClassNameW, GetWindowLongW, GetWindowTextW,
            GetWindowThreadProcessId, IsWindow, IsWindowVisible, MONITORINFOF_PRIMARY,
            WS_EX_TOOLWINDOW,
        },
    },
    core::{BOOL, IInspectable, Interface, factory, w},
};

const TAILLE_APERCU: (u32, u32) = (640, 360);

/// Entre deux vérifications que la source existe encore.
const PRESENCE: Duration = Duration::from_millis(500);

#[derive(Clone, Copy)]
enum Cible {
    Ecran(HMONITOR),
    /// Avec le processus qui l'a créée : Windows réutilise les numéros de fenêtre.
    Fenetre(HWND, u32),
}

// SAFETY: ce sont des numéros. Les fonctions qui les reçoivent acceptent n'importe quel fil et
// refusent un numéro périmé.
unsafe impl Send for Cible {}

/// Écrans, le principal en premier, puis fenêtres, celle du dessus en premier.
fn sources() -> Result<Vec<(Cible, SourceEcran)>> {
    unsafe extern "system" fn ajouter_ecran(
        ecran: HMONITOR,
        _: HDC,
        _: *mut RECT,
        liste: LPARAM,
    ) -> BOOL {
        // SAFETY: `liste` pointe le vecteur local de l'appelant, vivant pendant l'énumération, qui
        // n'appelle cette fonction que sur le même fil.
        unsafe { (*(liste.0 as *mut Vec<HMONITOR>)).push(ecran) };
        true.into()
    }
    unsafe extern "system" fn ajouter_fenetre(fenetre: HWND, liste: LPARAM) -> BOOL {
        // SAFETY: comme `ajouter_ecran`.
        unsafe { (*(liste.0 as *mut Vec<HWND>)).push(fenetre) };
        true.into()
    }
    let (mut ecrans, mut fenetres) = (Vec::<HMONITOR>::new(), Vec::<HWND>::new());
    // SAFETY: voir les deux fonctions.
    unsafe {
        let _ =
            EnumDisplayMonitors(None, None, Some(ajouter_ecran), LPARAM(&raw mut ecrans as isize));
        EnumWindows(Some(ajouter_fenetre), LPARAM(&raw mut fenetres as isize))
            .context("EnumWindows")?;
    }
    let mut ecrans: Vec<_> =
        ecrans.into_iter().filter_map(|e| Some((e, decrire_ecran(e)?))).collect();
    ecrans.sort_by_key(|(_, (_, principal))| !principal);
    let seul = ecrans.len() == 1;
    let ecrans = ecrans.into_iter().enumerate().map(|(n, (ecran, (appareil, _)))| {
        let nom = if seul { "Écran entier".into() } else { format!("Écran {}", n + 1) };
        let source =
            SourceEcran { id: format!("ecran:{appareil}"), nom, genre: GenreSource::Ecran };
        (Cible::Ecran(ecran), source)
    });
    Ok(ecrans.chain(fenetres.into_iter().filter_map(decrire_fenetre)).collect())
}

/// Les processus qui montrent une fenêtre.
pub fn processus_des_fenetres() -> Result<Vec<u32>> {
    let sources = sources()?.into_iter();
    Ok(sources
        .filter_map(|(_, s)| match s.genre {
            GenreSource::Fenetre { processus } => processus,
            GenreSource::Ecran => None,
        })
        .collect())
}

fn trouver(id: &str) -> Result<(Cible, SourceEcran)> {
    Ok(sources()?.into_iter().find(|(_, s)| s.id == id).ok_or(ErreurMedia::Introuvable)?)
}

/// Nom d'appareil, comme `\\.\DISPLAY1`, et vrai pour l'écran principal. `None` : débranché.
fn decrire_ecran(ecran: HMONITOR) -> Option<(String, bool)> {
    let mut infos = MONITORINFOEXW::default();
    infos.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: la taille annoncée est celle de MONITORINFOEXW, qui commence par MONITORINFO.
    unsafe { GetMonitorInfoW(ecran, (&raw mut infos).cast::<MONITORINFO>()) }.ok().ok()?;
    let principal = infos.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
    Some((texte(&infos.szDevice), principal))
}

/// `None` pour ce que la personne ne reconnaîtrait pas : fenêtres cachées, bureau, OndCord.
fn decrire_fenetre(fenetre: HWND) -> Option<(Cible, SourceEcran)> {
    let (mut cachee, mut titre, mut classe) = (0u32, [0u16; 256], [0u16; 64]);
    let createur = processus(fenetre);
    // `GetWindowTextW` attendrait le fil d'interface d'OndCord, qui attend peut-être cette liste.
    if createur == 0 || createur == std::process::id() {
        return None;
    }
    // SAFETY: une fenêtre fermée entre-temps rend une erreur, jamais un accès invalide. Les sorties
    // sont locales et leur taille est passée.
    unsafe {
        if !IsWindowVisible(fenetre).as_bool()
            || GetWindowLongW(fenetre, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0
        {
            return None;
        }
        // Applications du Store en veille : visibles pour Windows, pas à l'écran.
        let _ = DwmGetWindowAttribute(
            fenetre,
            DWMWA_CLOAKED,
            (&raw mut cachee).cast::<c_void>(),
            size_of::<u32>() as u32,
        );
        GetWindowTextW(fenetre, &mut titre);
        GetClassNameW(fenetre, &mut classe);
    }
    let (nom, classe) = (texte(&titre), texte(&classe));
    if cachee != 0 || nom.is_empty() || classe == "Progman" {
        return None;
    }
    // Application du Store : le cadre appartient à Windows, le son vient de la fenêtre intérieure.
    let interieure = (classe == "ApplicationFrameWindow")
        .then(|| {
            // SAFETY: les noms sont constants, une fenêtre fermée rend une erreur.
            unsafe {
                FindWindowExW(Some(fenetre), None, w!("Windows.UI.Core.CoreWindow"), None).ok()
            }
        })
        .flatten()
        .map(processus);
    let genre = GenreSource::Fenetre { processus: interieure.or(Some(createur)) };
    let id = format!("fenetre:{:x}", fenetre.0 as usize);
    Some((Cible::Fenetre(fenetre, createur), SourceEcran { id, nom, genre }))
}

/// Zéro si la fenêtre n'existe plus.
fn processus(fenetre: HWND) -> u32 {
    let mut processus = 0;
    // SAFETY: la sortie est locale.
    unsafe { GetWindowThreadProcessId(fenetre, Some(&mut processus)) };
    processus
}

impl Cible {
    fn presente(self) -> bool {
        match self {
            Self::Ecran(ecran) => decrire_ecran(ecran).is_some(),
            // SAFETY: une poignée périmée rend faux.
            Self::Fenetre(fenetre, createur) => unsafe {
                IsWindow(Some(fenetre)).as_bool() && processus(fenetre) == createur
            },
        }
    }

    fn element(self) -> Result<GraphicsCaptureItem> {
        if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
            bail!(ErreurMedia::NonPrisEnCharge("capture d'écran absente de ce Windows".into()));
        }
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
            .context("IGraphicsCaptureItemInterop")?;
        // SAFETY: une poignée périmée rend une erreur.
        unsafe {
            match self {
                Self::Ecran(ecran) => interop.CreateForMonitor(ecran).context("CreateForMonitor"),
                Self::Fenetre(fenetre, _) => {
                    interop.CreateForWindow(fenetre).context("CreateForWindow")
                }
            }
        }
    }
}

/// Image prêtée par Windows, dans la mémoire de la carte graphique.
struct Captee {
    /// Déclarée avant `_pret` : la texture est lâchée avant que l'image soit rendue.
    texture: ID3D11Texture2D,
    contenu: (u32, u32),
    /// Moment de la capture, sur [`horloge`].
    instant: i64,
    _pret: Pret,
}

struct Pret(Direct3D11CaptureFrame);

impl Drop for Pret {
    fn drop(&mut self) {
        // Rend le tampon tout de suite, sans attendre la dernière référence COM.
        let _ = self.0.Close();
    }
}

impl Captee {
    fn lire(image: Direct3D11CaptureFrame) -> windows::core::Result<(Self, SizeInt32)> {
        let pret = Pret(image.clone());
        let taille = image.ContentSize()?;
        let acces: IDirect3DDxgiInterfaceAccess = image.Surface()?.cast()?;
        // SAFETY: la surface vient de l'image, tenue par `pret`.
        let texture = unsafe { acces.GetInterface()? };
        let captee = Self {
            texture,
            // Pendant un redimensionnement, le contenu peut dépasser la texture : la conversion le
            // borne.
            contenu: (taille.Width.max(1) as u32, taille.Height.max(1) as u32),
            instant: image.SystemRelativeTime()?.Duration,
            _pret: pret,
        };
        Ok((captee, taille))
    }
}

enum Message {
    Image(Captee),
    /// Petite copie de la dernière image.
    Apercu(Sender<Result<ImageVideo>>),
    Arret,
}

/// La dernière image, celle qui attend son tour, et de quoi capter la suivante. À court de
/// tampons, Windows perdrait l'image finale d'un mouvement.
const TAMPONS: i32 = 4;
const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

/// Session de Windows Graphics Capture. La lâcher l'arrête.
struct Flux {
    reserve: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    jeton: i64,
}

impl Flux {
    fn ouvrir(
        gpu: &Gpu,
        cible: Cible,
        images_par_seconde: u32,
        curseur: bool,
        envoi: Sender<Message>,
    ) -> Result<Self> {
        let element = cible.element()?;
        let appareil = appareil_winrt(gpu).context("CreateDirect3D11DeviceFromDXGIDevice")?;
        // Une fenêtre réduite n'a pas de taille ; la bonne arrive avec sa première image.
        let taille = element.Size().context("GraphicsCaptureItem::Size")?;
        let taille = SizeInt32 { Width: taille.Width.max(1), Height: taille.Height.max(1) };
        // Sans fil d'interface ici : les images arrivent sur un fil de Windows.
        let reserve =
            Direct3D11CaptureFramePool::CreateFreeThreaded(&appareil, FORMAT, TAMPONS, taille)
                .context("Direct3D11CaptureFramePool::CreateFreeThreaded")?;
        let session = reserve.CreateCaptureSession(&element).context("CreateCaptureSession")?;
        demander_sans_cadre();
        if let Err(e) = session.SetIsBorderRequired(false) {
            tracing::info!("cadre jaune autour de la capture : {e}");
        }
        session.SetIsCursorCaptureEnabled(curseur).context("SetIsCursorCaptureEnabled")?;
        // Deux fois la cadence voulue : au-dessus, Windows copierait des images pour rien. Au-dessous,
        // un écran à 144 Hz donnerait 48 images par seconde. Refusé avant Windows 11 24H2.
        let intervalle = TimeSpan { Duration: 5_000_000 / i64::from(images_par_seconde.max(1)) };
        let _ = session.SetMinUpdateInterval(intervalle);

        let (gpu, derniere_taille) = (gpu.clone(), Mutex::new(taille));
        let jeton = reserve
            .FrameArrived(&TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(
                move |reserve, _| {
                    let Some(reserve) = reserve.as_ref() else { return Ok(()) };
                    let Ok(image) = reserve.TryGetNextFrame() else { return Ok(()) };
                    let (image, taille) = Captee::lire(image)?;
                    // Échoue seulement quand la capture s'arrête.
                    let _ = envoi.send(Message::Image(image));
                    let mut derniere =
                        derniere_taille.lock().unwrap_or_else(PoisonError::into_inner);
                    if taille != *derniere && taille.Width > 0 && taille.Height > 0 {
                        *derniere = taille;
                        reserve.Recreate(&appareil_winrt(&gpu)?, FORMAT, TAMPONS, taille)?;
                    }
                    Ok(())
                },
            ))
            .context("FrameArrived")?;
        let flux = Self { reserve, session, jeton };
        flux.session.StartCapture().context("StartCapture")?;
        Ok(flux)
    }
}

impl Drop for Flux {
    fn drop(&mut self) {
        let _ = self.reserve.RemoveFrameArrived(self.jeton);
        let _ = self.session.Close();
        let _ = self.reserve.Close();
    }
}

fn appareil_winrt(gpu: &Gpu) -> windows::core::Result<IDirect3DDevice> {
    let dxgi: IDXGIDevice = gpu.appareil.cast()?;
    // SAFETY: l'appareil DXGI est valide.
    unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }?.cast()
}

/// Une fois par programme. Un refus laisse le cadre jaune, sans empêcher la capture.
fn demander_sans_cadre() {
    static DEMANDE: OnceLock<()> = OnceLock::new();
    DEMANDE.get_or_init(|| {
        let (envoi, reponse) = mpsc::channel();
        // Sur un fil à part : Windows peut poser la question à l'écran.
        thread::spawn(move || {
            let acces =
                GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)
                    .and_then(|demande| demande.join());
            let _ = envoi.send(acces.map(|a| a.0));
        });
        let reponse = reponse.recv_timeout(Duration::from_secs(3));
        tracing::debug!("capture sans cadre jaune, réponse de Windows : {reponse:?}");
    });
}

/// Ce que devient une image captée.
enum Atelier {
    Carte { gpu: Gpu, convertisseur: Convertisseur, textures: Vec<Tour> },
    Memoire(Memoire),
}

/// Texture de la réserve, avec le témoin que garde chaque copie de son image.
struct Tour {
    partagee: Partagee,
    taille: (u32, u32),
    prise: Arc<()>,
}

/// Les trois que `video` garde au plus, celle qu'on dessine, et deux pour absorber les retards.
const TEXTURES: usize = 6;

impl Atelier {
    fn nouveau(gpu: &Gpu, en_memoire: bool) -> Result<Self> {
        Ok(if en_memoire {
            Self::Memoire(Memoire::nouvelle(gpu)?)
        } else {
            let convertisseur = Convertisseur::nouveau(gpu)?;
            Self::Carte { gpu: gpu.clone(), convertisseur, textures: vec![] }
        })
    }

    /// `None` : toutes les textures sont encore prises.
    fn traiter(&mut self, image: &Captee, taille: (u32, u32)) -> Result<Option<ImageVideo>> {
        let (contenu, garde) = match self {
            Self::Memoire(memoire) => {
                let nv12 = memoire.convertir(&image.texture, image.contenu, taille)?;
                (ContenuImage::Nv12(Arc::new(nv12)), None)
            }
            Self::Carte { gpu, convertisseur, textures } => {
                textures.retain(|t| t.taille == taille);
                let libre = textures.iter().position(|t| Arc::strong_count(&t.prise) == 1);
                let place = match libre {
                    Some(place) => place,
                    None if textures.len() < TEXTURES => {
                        let partagee = Partagee::nouvelle(gpu, taille)?;
                        textures.push(Tour { partagee, taille, prise: Arc::new(()) });
                        textures.len() - 1
                    }
                    None => return Ok(None),
                };
                let tour = &textures[place];
                let cible = &tour.partagee.texture;
                let dessin = tour.partagee.verrouiller(|| {
                    convertisseur.convertir(&image.texture, image.contenu, (cible, 0), taille)
                });
                let Some(dessin) = dessin else { return Ok(None) };
                dessin?;
                let texture = TextureD3d11 {
                    partage: tour.partagee.partage.clone(),
                    format: Partagee::FORMAT.0 as u32,
                };
                (ContenuImage::D3d11(texture), Some(tour.prise.clone() as _))
            }
        };
        Ok(Some(ImageVideo {
            largeur: taille.0,
            hauteur: taille.1,
            horodatage_us: image.instant / 10,
            contenu,
            garde,
        }))
    }
}

struct EnCours {
    source: String,
    envoi: Sender<Message>,
    fil: Option<JoinHandle<()>>,
}

impl Drop for EnCours {
    fn drop(&mut self) {
        let _ = self.envoi.send(Message::Arret);
        if let Some(fil) = self.fil.take() {
            let _ = fil.join();
        }
    }
}

#[derive(Default)]
pub struct Capture(Option<EnCours>);

impl CaptureEcran for Capture {
    fn choix_source(&self) -> ChoixSource {
        ChoixSource::Application
    }

    fn lister(&self) -> Resultat<Vec<SourceEcran>> {
        Ok(sources().map_err(erreur)?.into_iter().map(|(_, source)| source).collect())
    }

    fn apercu(&self, source: &str) -> Resultat<ImageVideo> {
        // Pendant sa capture, une source rend sa dernière image, sans ouvrir une seconde session.
        if let Some(en_cours) = self.0.as_ref().filter(|c| c.source == source) {
            let (envoi, reponse) = mpsc::channel();
            let _ = en_cours.envoi.send(Message::Apercu(envoi));
            if let Ok(image) = reponse.recv_timeout(Duration::from_secs(1)) {
                return image.map_err(erreur);
            }
        }
        apercu(source).map_err(erreur)
    }

    fn demarrer(
        &mut self,
        reglages: ReglagesCapture,
        recepteur: RecepteurImages,
    ) -> Resultat<SourceEcran> {
        self.arreter();
        let (en_cours, source) = demarrer(&reglages, recepteur).map_err(erreur)?;
        self.0 = Some(en_cours);
        Ok(source)
    }

    fn arreter(&mut self) {
        self.0 = None;
    }
}

fn apercu(source: &str) -> Result<ImageVideo> {
    preparer_com();
    let (cible, _) = trouver(source)?;
    let gpu = Gpu::de_partage()?;
    let (envoi, reception) = mpsc::channel();
    let _flux = Flux::ouvrir(&gpu, cible, 60, false, envoi)?;
    // Windows envoie une première image même si rien ne bouge.
    let Ok(Message::Image(image)) = reception.recv_timeout(Duration::from_secs(1)) else {
        bail!("pas d'aperçu, la fenêtre est sans doute réduite");
    };
    reduire(&mut Memoire::nouvelle(&gpu)?, &image)
}

fn reduire(memoire: &mut Memoire, image: &Captee) -> Result<ImageVideo> {
    let taille = taille_sortie(image.contenu, TAILLE_APERCU);
    let nv12 = memoire.convertir(&image.texture, image.contenu, taille)?;
    Ok(ImageVideo {
        largeur: taille.0,
        hauteur: taille.1,
        horodatage_us: image.instant / 10,
        contenu: ContenuImage::Nv12(Arc::new(nv12)),
        garde: None,
    })
}

fn demarrer(
    reglages: &ReglagesCapture,
    mut recepteur: RecepteurImages,
) -> Result<(EnCours, SourceEcran)> {
    preparer_com();
    let (cible, source) = trouver(reglages.source.as_deref().ok_or(ErreurMedia::Introuvable)?)?;
    let gpu = Gpu::de_partage()?;
    let mut atelier = Atelier::nouveau(&gpu, reglages.en_memoire)?;
    let (envoi, reception) = mpsc::channel();
    let flux =
        Flux::ouvrir(&gpu, cible, reglages.images_par_seconde, reglages.curseur, envoi.clone())?;
    let max = (reglages.largeur_max.max(256), reglages.hauteur_max.max(144));
    let cadence = Cadence::new(reglages.images_par_seconde);
    let fil = thread::Builder::new()
        .name("capture".into())
        .spawn(move || {
            let _flux = flux;
            let mut tailles = TailleStable::default();
            let fin = tourner(&reception, cadence, cible, &gpu, |image| {
                let taille = tailles.suivre(taille_sortie(image.contenu, max), horloge());
                let Some(image) = atelier.traiter(image, taille)? else { return Ok(false) };
                recepteur(EvenementCapture::Image(image));
                Ok(true)
            });
            match fin {
                Ok(Fin::Arret) => return,
                Ok(Fin::SourcePartie) => {}
                Err(e) => tracing::warn!("capture arrêtée : {e:#}"),
            }
            recepteur(EvenementCapture::Terminee);
        })
        .context("fil de capture")?;
    Ok((EnCours { source: source.id.clone(), envoi, fil: Some(fil) }, source))
}

enum Fin {
    Arret,
    SourcePartie,
}

/// `emettre` rend faux si l'image n'a pas pu partir : elle est retentée, sauf si une autre arrive.
fn tourner(
    reception: &Receiver<Message>,
    mut cadence: Cadence,
    cible: Cible,
    gpu: &Gpu,
    mut emettre: impl FnMut(&Captee) -> Result<bool>,
) -> Result<Fin> {
    let (mut attente, mut derniere): (Option<Captee>, Option<Captee>) = (None, None);
    let mut apercus = None;
    let mut verification = Instant::now();
    loop {
        let delai = match attente {
            Some(_) => Duration::from_nanos((cadence.echeance() - horloge()).max(0) as u64 * 100),
            None => PRESENCE,
        };
        let mut message = match reception.recv_timeout(delai.min(PRESENCE)) {
            Ok(m) => Some(m),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return Ok(Fin::Arret),
        };
        // Seule la dernière image compte.
        while let Some(m) = message {
            match m {
                Message::Image(image) => attente = Some(image),
                Message::Apercu(reponse) => {
                    // Sans image encore, la réponse est lâchée : l'appelant ouvre sa propre session.
                    if let Some(image) = attente.as_ref().or(derniere.as_ref()) {
                        let memoire = match apercus {
                            Some(ref mut memoire) => memoire,
                            None => apercus.insert(Memoire::nouvelle(gpu)?),
                        };
                        let _ = reponse.send(reduire(memoire, image));
                    }
                }
                Message::Arret => return Ok(Fin::Arret),
            }
            message = reception.try_recv().ok();
        }
        if horloge() >= cadence.echeance()
            && let Some(image) = attente.take()
        {
            cadence.emise(horloge());
            let place = if emettre(&image)? { &mut derniere } else { &mut attente };
            *place = Some(image);
        }
        // L'événement `Closed` de Windows demande un fil d'interface : la question est posée ici.
        if verification.elapsed() >= PRESENCE {
            verification = Instant::now();
            if !cible.presente() {
                return Ok(Fin::SourcePartie);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::systeme::machine_jetable;

    #[test]
    fn source_inconnue() {
        let mut capture = Capture::default();
        assert_eq!(capture.apercu("fenetre:0").unwrap_err(), ErreurMedia::Introuvable);
        let reglages = ReglagesCapture {
            source: None,
            largeur_max: 640,
            hauteur_max: 360,
            images_par_seconde: 30,
            curseur: true,
            en_memoire: true,
        };
        let e = capture.demarrer(reglages, Box::new(|_| ())).unwrap_err();
        assert_eq!(e, ErreurMedia::Introuvable);
        capture.arreter();
    }

    #[test]
    fn numero_perime() {
        assert!(!Cible::Fenetre(HWND(0x7fff_fff0 as *mut _), 4).presente());
        assert!(!Cible::Ecran(HMONITOR(0x7fff_fff0 as *mut _)).presente());
    }

    #[test]
    fn capture_reelle() {
        if !machine_jetable("capture de l'écran") {
            return;
        }
        let mut capture = Capture::default();
        let sources = capture.lister().unwrap();
        let Some(ecran) = sources.iter().find(|s| s.genre == GenreSource::Ecran) else {
            eprintln!("SAUTÉ, capture de l'écran : aucun écran");
            return;
        };
        let apercu = match capture.apercu(&ecran.id) {
            Ok(image) => image,
            Err(e) => return eprintln!("SAUTÉ, capture de l'écran : {e}"),
        };
        assert!(apercu.largeur <= TAILLE_APERCU.0 && apercu.hauteur <= TAILLE_APERCU.1);
        let ContenuImage::Nv12(nv12) = &apercu.contenu else { panic!("{apercu:?}") };
        assert_eq!(nv12.y.len(), (apercu.largeur * apercu.hauteur) as usize);
        assert_eq!(nv12.uv.len() * 2, nv12.y.len());

        for en_memoire in [true, false] {
            let (envoi, reception) = mpsc::channel();
            let reglages = ReglagesCapture {
                source: Some(ecran.id.clone()),
                largeur_max: 1280,
                hauteur_max: 720,
                images_par_seconde: 30,
                curseur: true,
                en_memoire,
            };
            let source = match capture.demarrer(reglages, Box::new(move |e| drop(envoi.send(e)))) {
                Ok(source) => source,
                Err(e) => return eprintln!("SAUTÉ, en mémoire {en_memoire} : {e}"),
            };
            assert_eq!(&source, ecran);
            match reception.recv_timeout(Duration::from_secs(5)) {
                Ok(EvenementCapture::Image(image)) => {
                    let memoire = matches!(image.contenu, ContenuImage::Nv12(_));
                    assert_eq!((memoire, image.garde.is_none()), (en_memoire, en_memoire));
                    let apercu = capture.apercu(&ecran.id).unwrap();
                    assert!(matches!(apercu.contenu, ContenuImage::Nv12(_)), "{apercu:?}");
                }
                autre => eprintln!("SAUTÉ, en mémoire {en_memoire} : {autre:?}"),
            }
            capture.arreter();
            while reception.try_recv().is_ok() {}
            assert_eq!(reception.try_recv().unwrap_err(), mpsc::TryRecvError::Disconnected);
        }
    }
}
