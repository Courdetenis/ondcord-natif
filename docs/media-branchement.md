# Brancher le partage, la webcam, les sons, les GIF et le reste

Suite de [branchement.md](branchement.md). Demandé par Alexis le 27 décembre 2026 : partage d'écran, webcam, soundboard, touche pour parler, notifications, photo de profil, recherche de GIF. Linux et Windows ensemble.

Les traits sont dans `crates/media-api`, les routes dans `crates/protocole`. Ils ne changent qu'avec l'accord du chef de projet.

| Agent | Dossiers |
|---|---|
| capture-linux | `crates/capture-linux` |
| capture-windows | `crates/capture-windows` |
| video | `crates/video`, `crates/rendu-video` |
| audio | `crates/audio` |
| serveur | `crates/serveur`, `deploiement/` |
| interface | `crates/interface`, `crates/ondcord` |

## `capture-linux` et `capture-windows`

Mêmes noms des deux côtés. Rien ne s'ouvre avant l'appel d'une méthode.

```rust
pub fn capture_ecran() -> Box<dyn CaptureEcran>;
pub fn capture_son() -> Box<dyn CaptureSonSysteme>;
/// Matériel seulement : NVENC puis VAAPI sous Linux, Media Foundation sous Windows.
pub fn encodeur() -> Resultat<Box<dyn Encodeur>>;
pub fn webcam() -> Box<dyn CaptureWebcam>;
pub fn raccourcis() -> Box<dyn RaccourcisGlobaux>;
pub fn notifications() -> Box<dyn Notifications>;
```

Identifiant de l'application pour les portails, les notifications et la fenêtre : `fr.ondcord.OndCord`. Sous Linux, `raccourcis()` et `notifications()` posent si besoin `fr.ondcord.OndCord.desktop` et l'icône dans `~/.local/share`, sans écraser un fichier modifié. Sous Windows, l'identifiant (AUMID) et le raccourci du menu Démarrer sont posés de la même façon.

## `audio`

```rust
impl Appel {
    /// Présent une fois connecté. `video` y publie et s'y abonne, avec `Room::subscribe`.
    pub fn salon(&self) -> Option<Arc<livekit::Room>>;
    /// Écoute ou non le son du partage de cette personne, au volume de `Canal::Partages`.
    pub fn ecouter_partage(&self, utilisateur: i64, actif: bool);
}
/// Fichier Opus du serveur vers 48 kHz stéréo entrelacée, pour `MoteurAudio::jouer_son_stereo`.
pub fn lire_opus(octets: &[u8]) -> Resultat<Arc<[f32]>>;
/// Fichier choisi par la personne, pour l'aperçu et la découpe : MP3, WAV, OGG, FLAC.
pub fn lire_fichier(octets: &[u8]) -> Resultat<Arc<[f32]>>;
/// Essai du micro et de la sortie sans appel. Le lâcher rend les appareils.
pub struct EssaiMicro;
impl EssaiMicro {
    pub fn demarrer(reglages: ReglagesAudio) -> Resultat<EssaiMicro>;
    pub fn niveaux(&self) -> NiveauxMicro;
    /// Rejoue les cinq dernières secondes captées.
    pub fn reecouter(&self);
}
/// Joue un son dans la sortie choisie, hors appel.
pub fn jouer_hors_appel(sortie: Option<String>, echantillons: Arc<[f32]>, volume: f32) -> Resultat<()>;
```

## `video`

```rust
pub enum GenreVideo { Partage, Webcam }

/// La vidéo d'un appel. La lâcher arrête tout, éteint la caméra et retire les pistes.
pub struct Videos;

pub struct DemandePartage {
    pub source: Option<String>,
    pub hauteur: u32,            // 720, 1080 ou 1440
    pub images_par_seconde: u32, // 30 ou 60
    pub debit_bits_s: u32,
    pub son: Option<ModeSon>,
    pub curseur: bool,
}

pub enum SignalVideo {
    Publiee { utilisateur: i64, genre: GenreVideo },
    Retiree { utilisateur: i64, genre: GenreVideo },
    PartageDemarre { source: SourceEcran, encodeur: InfosEncodeur },
    /// `None` : arrêt demandé ou choix annulé. Sinon la raison en français.
    PartageArrete(Option<String>),
    /// Le partage continue sans son.
    PartageSansSon(String),
    WebcamDemarree,
    WebcamArretee(Option<String>),
}

impl Videos {
    pub fn new(salon: Arc<livekit::Room>) -> (Videos, UnboundedReceiver<SignalVideo>);
    pub fn partager(&self, demande: DemandePartage);
    pub fn arreter_partage(&self);
    /// `Some(None)` : la première caméra. `None` : l'éteint.
    pub fn webcam(&self, camera: Option<Option<String>>);
    /// Abonnement et décodage seulement tant que c'est vrai.
    pub fn regarder(&self, utilisateur: i64, genre: GenreVideo, visible: bool);
    /// `reveil` est appelé, depuis n'importe quel fil, quand une image neuve attend. Une seule fois
    /// jusqu'à la lecture suivante.
    pub fn sur_image(&self, reveil: Box<dyn Fn() + Send + Sync>);
    /// Dernière image non lue. Son propre utilisateur rend l'aperçu local.
    pub fn image(&self, utilisateur: i64, genre: GenreVideo) -> Option<ImageVideo>;
    pub fn mesures(&self) -> MesuresVideo;
}
pub fn choix_source() -> ChoixSource;
pub fn sources() -> Resultat<Vec<SourceEcran>>;
pub fn apercu(source: &str) -> Resultat<ImageVideo>;
pub fn webcams() -> Resultat<Vec<Webcam>>;
/// Aperçu de la caméra hors appel. Le lâcher l'éteint.
pub struct EssaiWebcam;
```

Encodeur matériel absent ou en échec : encodage logiciel du SDK, signalé par `InfosEncodeur::materiel`.

Ce que `video` attend des captures :

- `encodeur()` est créé et utilisé sur un seul fil. `encoder` met l'image à la taille de `configurer`, paire et parfois plus petite que l'image.
- Jusqu'à trois images sont gardées à la fois. La dernière est réencodée cinq fois par seconde quand l'écran est immobile.
- `video` ajoute les deux délimiteurs H.264 de fin d'image ; l'encodeur ne les met pas.
- L'`id` rendu par `demarrer` est accepté par un nouveau `demarrer` sur le même objet, sans redemander à la personne : c'est le repli vers l'encodage logiciel.
- Pendant la capture, `apercu(id)` rend la dernière image, petite, en mémoire, sans fenêtre du système.

Le salon est ouvert sans abonnement automatique : `audio` s'abonne aux micros et au son des partages, `video` à ses vidéos.

## `rendu-video`

```rust
/// Affiche une suite d'images dans GPUI, sans correctif de GPUI : image recopiée, l'ancienne
/// rendue à chaque trame. 2,75 % de CPU en 1080p60 au banc de la phase 1, sous le budget de 8 %.
pub struct Ecran;
impl Ecran {
    pub fn presenter(&mut self, image: ImageVideo, window: &mut Window, cx: &mut App);
    pub fn element(&self, rayon: Pixels) -> impl IntoElement;
    pub fn vider(&mut self, window: &mut Window, cx: &mut App);
}
```

Le correctif de GPUI reste dans son banc : l'essai sur Windows 11 n'est pas fait.

## GIF

Le service est KLIPY. Tenor est fermé depuis juin 2026. Les règles de KLIPY (https://docs.klipy.com/integration-requirements) imposent que les demandes partent de l'application et interdisent de relayer, copier ou garder ses GIF. Donc :

- le serveur garde la clé (`KLIPY_CLE` du `.env`, facultative) et la donne aux personnes connectées par `GET /gifs/cle`, sinon `pas_disponible` ;
- `client-reseau` interroge KLIPY et charge les images, en mémoire seulement ;
- un message porte `gif: Option<Gif>` avec les adresses de KLIPY. Le serveur n'accepte que `https://static*.klipy.com`, sinon un membre ferait charger n'importe quelle adresse aux autres ;
- aucun pseudo ni identifiant n'est envoyé, mais KLIPY voit l'adresse IP ;
- le champ affiche « Rechercher sur KLIPY », mention exigée.

## Sons

Le serveur contrôle et convertit : MP3, WAV, OGG ou FLAC, découpe demandée, 10 s au plus, −14 LUFS, plafond −1 dBTP, Ogg Opus. `MessageClient::JouerSon` vérifie que la personne est dans un salon vocal de ce serveur, limite à un son par seconde, puis diffuse `Ephemere::SonJoue` aux présents, auteur compris.

## Règles communes aux agents

- `git merge main` d'abord. Ne modifier que ses dossiers. Les prototypes de la phase 1 contiennent déjà capture, encodage, son et rendu : les reprendre, pas les refaire.
- **Rien sur la machine d'Alexis** : aucune capture de son écran, de son micro ou de sa caméra, aucun son, aucune fenêtre, aucune notification, aucun fichier dans son dossier personnel, aucun `.env` lu, aucun portail contourné. Mires, PipeWire et D-Bus privés, KWin virtuel, dossiers HOME et XDG jetables, conteneurs `ondcord-test-…` créés et nettoyés par l'agent.
- `export RUSTC_WRAPPER=/usr/bin/env`, compilation seulement par `./outils/compiler.sh`, `CARGO_TARGET_DIR` propre à la copie de travail, jamais de `cargo update`. `/tmp` est en mémoire vive : gros fichiers dans `target/`.
- Le quota peut couper un agent à tout moment, il sera relancé : un commit dès que ça compile, toutes les dix minutes au moins. Messages courts en français, terminés par `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`. Pas de push.
- Le plus petit code complet. Compte rendu de 25 lignes au plus, avec « testé ici », « compilé seulement », « à tester par Alexis », les mesures et les risques.
