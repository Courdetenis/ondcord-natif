use crate::{ImageVideo, Resultat};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GenreSource {
    Ecran,
    Fenetre { processus: Option<u32> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceEcran {
    /// Propre à chaque système, à rendre tel quel à [`CaptureEcran::demarrer`].
    pub id: String,
    pub nom: String,
    pub genre: GenreSource,
}

/// Qui montre la liste des écrans et des fenêtres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoixSource {
    /// L'application, avec [`CaptureEcran::lister`].
    Application,
    /// Le système, dans sa propre fenêtre. C'est imposé sous Wayland : une application n'y voit pas
    /// les autres fenêtres.
    Systeme,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReglagesCapture {
    /// `None` quand [`ChoixSource::Systeme`] : le système demande à la personne.
    pub source: Option<String>,
    pub largeur_max: u32,
    pub hauteur_max: u32,
    pub images_par_seconde: u32,
    pub curseur: bool,
    /// Rend des images en mémoire centrale, pour l'encodage logiciel. Sinon, elles restent dans la
    /// carte graphique.
    pub en_memoire: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Webcam {
    /// Stable d'un démarrage à l'autre.
    pub id: String,
    pub nom: String,
}

/// Toujours en mémoire centrale, 720p à 30 images par seconde au plus.
pub trait CaptureWebcam: Send {
    fn lister(&self) -> Resultat<Vec<Webcam>>;
    /// Peut attendre l'accord de la personne : ne pas appeler depuis le fil de l'interface.
    ///
    /// `None` : la première caméra. `recepteur` est appelé sur le fil de capture et ne doit pas bloquer.
    fn demarrer(&mut self, webcam: Option<String>, recepteur: RecepteurImages) -> Resultat<()>;
    /// Au retour, `recepteur` n'est plus appelé et le voyant de la caméra est éteint.
    fn arreter(&mut self);
}

#[derive(Debug)]
pub enum EvenementCapture {
    Image(ImageVideo),
    /// Fenêtre fermée, écran débranché ou partage arrêté depuis le système. Rien ne suit.
    Terminee,
}

pub type RecepteurImages = Box<dyn FnMut(EvenementCapture) + Send>;
pub type RecepteurSon = Box<dyn FnMut(&[f32]) + Send>;

pub trait CaptureEcran: Send {
    fn choix_source(&self) -> ChoixSource;
    /// Vide quand [`ChoixSource::Systeme`].
    fn lister(&self) -> Resultat<Vec<SourceEcran>>;
    fn apercu(&self, source: &str) -> Resultat<ImageVideo>;
    /// Peut attendre une réponse de la personne : ne pas appeler depuis le fil de l'interface.
    ///
    /// `recepteur` est appelé sur le fil de capture et ne doit pas bloquer.
    fn demarrer(
        &mut self,
        reglages: ReglagesCapture,
        recepteur: RecepteurImages,
    ) -> Resultat<SourceEcran>;
    /// Au retour, `recepteur` n'est plus appelé.
    fn arreter(&mut self);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeSon {
    ToutSaufOndCord,
    Application { processus: u32 },
}

/// Son du système en 48 kHz stéréo entrelacé, par blocs de 10 ms (960 valeurs).
pub trait CaptureSonSysteme: Send {
    /// `recepteur` est appelé sur un fil audio : ni verrou, ni allocation, ni journal.
    fn demarrer(&mut self, mode: ModeSon, recepteur: RecepteurSon) -> Resultat<()>;
    fn arreter(&mut self);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReglagesEncodage {
    pub largeur: u32,
    pub hauteur: u32,
    pub images_par_seconde: u32,
    pub debit_bits_s: u32,
}

/// Une image H.264 au format Annex B, sans B-frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageEncodee {
    pub donnees: Vec<u8>,
    pub horodatage_us: i64,
    /// Contient aussi SPS et PPS.
    pub cle: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfosEncodeur {
    /// Par exemple « NVENC » ou « Media Foundation, NVIDIA ».
    pub nom: String,
    /// Faux : à signaler à l'écran.
    pub materiel: bool,
}

pub trait Encodeur: Send {
    fn infos(&self) -> InfosEncodeur;
    /// À appeler avant la première image, et de nouveau quand la taille change.
    fn configurer(&mut self, reglages: ReglagesEncodage) -> Resultat<()>;
    /// `None` si l'encodeur n'a pas encore de résultat à rendre.
    fn encoder(&mut self, image: &ImageVideo) -> Resultat<Option<ImageEncodee>>;
    /// La prochaine image encodée sera une image clé.
    fn demander_image_cle(&mut self);
    fn changer_debit(&mut self, bits_s: u32) -> Resultat<()>;
}

/// Place d'une vidéo dans la fenêtre, en pixels physiques.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ZoneVideo {
    pub x: f32,
    pub y: f32,
    pub largeur: f32,
    pub hauteur: f32,
    pub rayon: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MesuresRendu {
    pub images_affichees: u64,
    pub images_perdues: u64,
}

/// Affiche une piste distante dans une zone de l'interface.
pub trait SurfaceVideo: Send {
    /// `None` : rien n'est visible, le décodage peut s'arrêter.
    fn placer(&mut self, zone: Option<ZoneVideo>);
    /// Remplace l'image en attente. Ne bloque pas.
    fn presenter(&mut self, image: ImageVideo);
    fn mesures(&self) -> MesuresRendu;
}
