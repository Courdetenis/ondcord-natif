# Brancher l'application au serveur

But : Alexis se connecte à son NAS, crée un serveur OndCord avec des salons écrits et vocaux, invite ses amis, écrit et parle.

Les routes et les événements sont dans `crates/protocole` (`routes.rs`, `evenement.rs`). Ce contrat ne change pas sans le chef de projet.

## Qui fait quoi

| Agent | Dossiers | Livre |
|---|---|---|
| serveur | `crates/serveur`, `deploiement/`, `outils/paquet-nas.sh`, job serveur de la CI | le vrai serveur, à la place du prototype |
| client-reseau | `crates/client-reseau` | la crate décrite plus bas |
| audio | `crates/audio` | la crate décrite plus bas |
| interface | `crates/interface`, `crates/ondcord` | l'application branchée |

`Cargo.lock` change dans chaque branche : le chef de projet le recompose à la fusion. Jamais de `cargo update`.

## Première personne

Pas de compte créé depuis l'application sans invitation. `installer.sh` demande un pseudo et un mot de passe, et crée le premier compte (`ondcord-serveur admin creer <pseudo>`, mot de passe lu sur l'entrée standard, jamais en argument). Alexis se connecte avec, crée son serveur, puis invite les autres par un code.

## `client-reseau`

Un seul fil, avec son propre exécuteur Tokio. Les futurs rendus ne dépendent d'aucun exécuteur : GPUI les attend directement.

```rust
/// Se copie sans coût.
#[derive(Clone)]
pub struct Client;

pub enum Nouvelle {
    /// Au démarrage, à la connexion et après une resynchronisation : remplace tout.
    Etat(Box<EtatComplet>),
    /// Déjà dédoublonnée, dans l'ordre.
    Evenement(ContenuEvenement),
    Ephemere(Ephemere),
    Liaison(Liaison),
    /// Jeton refusé ou révoqué : retour à l'écran de connexion.
    SessionPerdue,
}

pub enum Liaison { EnLigne, Reconnexion, VersionIncompatible }

/// `code` vient du serveur ; `message` est en français, prêt à afficher.
pub struct Echec { pub code: Option<CodeErreur>, pub message: String }

impl Client {
    /// `dossier` : cache local. Reprend la session gardée, s'il y en a une.
    pub fn demarrer(dossier: PathBuf) -> Result<(Client, futures::channel::mpsc::UnboundedReceiver<Nouvelle>), Echec>;
    pub fn session_gardee(&self) -> bool;
    /// « ondcord.exemple.fr » ou une adresse complète. HTTPS obligatoire, sauf vers la machine elle-même.
    pub fn connexion(&self, adresse: &str, demande: Connexion) -> impl Future<Output = Result<(), Echec>> + Send + 'static;
    pub fn inscription(&self, adresse: &str, demande: Inscription) -> …;
    pub fn deconnexion(&self) -> …;
    /// Une méthode par ligne de la table des routes, nommée comme elle :
    /// `creer_serveur`, `modifier_serveur`, `supprimer_serveur`, `creer_salon`, `modifier_salon`,
    /// `supprimer_salon`, `ordonner_salons`, `creer_invitation`, `invitations`, `supprimer_invitation`,
    /// `apercu_invitation(adresse, code)`, `pseudo_libre(adresse, pseudo, code)`, `rejoindre(code)`,
    /// `changer_role`, `retirer_membre`, `messages(salon, avant, limite)`, `envoyer_message`,
    /// `modifier_message`, `supprimer_message`, `reagir(message, symbole, bool)`, `lire(salon, message)`,
    /// `rechercher`, `envoyer_fichier(nom, octets)`, `fichier(id) -> Arc<[u8]>` (gardé sur disque),
    /// `demander_ami`, `accepter_ami`, `retirer_ami`, `bloquer(id, bool)`, `conversation`, `profil`,
    /// `modifier_profil`, `changer_mot_de_passe`, `acces_vocal(salon) -> AccesVocal`, `ajouter_son`, `supprimer_son`.
    /// Par le WebSocket, sans réponse :
    pub fn signaler(&self, message: MessageClient);
}
```

Le jeton de session va dans le trousseau du système (Secret Service, gestionnaire d'identifiants de Windows). Trousseau absent : la session dure jusqu'à la fermeture, et on le dit.

## `audio`

```rust
/// Un appel en cours. Le lâcher raccroche et rend les appareils.
pub struct Appel;

pub enum Signal {
    Connecte,
    Reconnexion,
    /// Avec la raison en français.
    Coupe(String),
    /// Aucun micro ou micro refusé : on reste dans le salon en écoute.
    SansMicro(String),
}

impl Appel {
    /// Rend la main tout de suite ; la suite arrive par les signaux.
    pub fn rejoindre(acces: AccesVocal, reglages: ReglagesAudio) -> (Appel, futures::channel::mpsc::UnboundedReceiver<Signal>);
}
impl MoteurAudio for Appel {}   // contrat de media-api, identité LiveKit = identifiant de l'utilisateur
pub fn peripheriques() -> Resultat<Peripheriques>;
```

`niveau_personne` et `niveaux_micro` se lisent 30 fois par seconde au plus, pendant un appel seulement.

## `interface`

- Les données d'exemple restent pour les photos (`examples/ecrans.rs`) et les tests ; l'application lancée ne les montre jamais.
- Rien de faux à l'écran : ce qui n'est pas encore branché (partage, webcam, soundboard…) est désactivé, avec « Pas encore disponible ».
- Toute action peut échouer : la saisie est gardée, le message du serveur s'affiche.

## Hors de cette étape

Partage d'écran, webcam, conversion et diffusion des sons de la soundboard, GIF en ligne, envoi d'une photo de profil.
