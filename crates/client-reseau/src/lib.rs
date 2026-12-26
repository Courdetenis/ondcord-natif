//! API HTTP, WebSocket, cache local et reprise après coupure.
//!
//! Tout se passe sur un seul fil, avec son propre exécuteur Tokio. Un appel part tout de suite, même
//! si le futur rendu n'est pas encore attendu ou s'il est abandonné.
//!
//! Sans réseau, seuls `messages` (les plus récents) et `fichier` répondent, depuis le cache.

use futures::{channel::mpsc::UnboundedReceiver, future::BoxFuture};
use protocole::*;
use std::{fmt, path::PathBuf, sync::Arc};

/// S'attend depuis n'importe quel exécuteur, donc depuis GPUI.
pub type Reponse<T> = BoxFuture<'static, Result<T, Echec>>;

#[derive(Debug, Clone)]
pub enum Nouvelle {
    /// Au démarrage, à la connexion et après une resynchronisation : remplace tout, y compris les
    /// messages déjà chargés, à redemander avec `messages`.
    Etat(Box<EtatComplet>),
    /// Déjà dédoublonnée, dans l'ordre.
    Evenement(ContenuEvenement),
    Ephemere(Ephemere),
    Liaison(Liaison),
    /// Jeton refusé ou révoqué : retour à l'écran de connexion.
    SessionPerdue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Liaison {
    EnLigne,
    Reconnexion,
    VersionIncompatible,
}

/// `code` vient du serveur ; absent, le serveur n'a pas pu répondre. `message` est en français,
/// prêt à afficher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Echec {
    pub code: Option<CodeErreur>,
    pub message: String,
}

impl fmt::Display for Echec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Echec {}

/// Se copie sans coût.
#[derive(Clone)]
pub struct Client;

fn a_venir<T: Send + 'static>() -> Reponse<T> {
    Box::pin(async { Err(Echec { code: None, message: "Pas encore disponible.".into() }) })
}

impl Client {
    /// `dossier` : cache local. Reprend la session gardée, s'il y en a une.
    pub fn demarrer(dossier: PathBuf) -> Result<(Self, UnboundedReceiver<Nouvelle>), Echec> {
        let _ = dossier;
        let (envoi, reception) = futures::channel::mpsc::unbounded();
        // Garde le canal ouvert : une fin de flux voudrait dire que le client est arrêté.
        std::mem::forget(envoi);
        Ok((Self, reception))
    }

    pub fn session_gardee(&self) -> bool {
        false
    }

    /// Faux : le trousseau du système ne répond pas, il faudra se reconnecter à la prochaine
    /// ouverture. À montrer après une connexion réussie.
    pub fn session_durable(&self) -> bool {
        true
    }

    /// « ondcord.exemple.fr » ou une adresse complète. HTTPS obligatoire, sauf vers la machine elle-même.
    pub fn connexion(&self, adresse: &str, demande: Connexion) -> Reponse<()> {
        let _ = (adresse, demande);
        a_venir()
    }

    pub fn inscription(&self, adresse: &str, demande: Inscription) -> Reponse<()> {
        let _ = (adresse, demande);
        a_venir()
    }

    /// Efface la session et le cache de cet ordinateur, même sans réseau.
    pub fn deconnexion(&self) -> Reponse<()> {
        a_venir()
    }

    pub fn apercu_invitation(&self, adresse: &str, code: &str) -> Reponse<ApercuInvitation> {
        let _ = (adresse, code);
        a_venir()
    }

    pub fn pseudo_libre(
        &self,
        adresse: &str,
        pseudo: &str,
        code: &str,
    ) -> Reponse<DisponibilitePseudo> {
        let _ = (adresse, pseudo, code);
        a_venir()
    }

    pub fn creer_serveur(&self, demande: CreationServeur) -> Reponse<Serveur> {
        let _ = demande;
        a_venir()
    }

    pub fn modifier_serveur(&self, id: IdServeur, demande: ModificationServeur) -> Reponse<()> {
        let _ = (id, demande);
        a_venir()
    }

    pub fn supprimer_serveur(&self, id: IdServeur) -> Reponse<()> {
        let _ = id;
        a_venir()
    }

    pub fn creer_salon(&self, serveur: IdServeur, demande: CreationSalon) -> Reponse<Salon> {
        let _ = (serveur, demande);
        a_venir()
    }

    pub fn modifier_salon(&self, id: IdSalon, demande: ModificationSalon) -> Reponse<()> {
        let _ = (id, demande);
        a_venir()
    }

    pub fn supprimer_salon(&self, id: IdSalon) -> Reponse<()> {
        let _ = id;
        a_venir()
    }

    /// Tous les salons du serveur, dans le nouvel ordre.
    pub fn ordonner_salons(&self, serveur: IdServeur, salons: Vec<IdSalon>) -> Reponse<()> {
        let _ = (serveur, salons);
        a_venir()
    }

    pub fn creer_invitation(
        &self,
        serveur: IdServeur,
        demande: CreationInvitation,
    ) -> Reponse<Invitation> {
        let _ = (serveur, demande);
        a_venir()
    }

    pub fn invitations(&self, serveur: IdServeur) -> Reponse<Vec<Invitation>> {
        let _ = serveur;
        a_venir()
    }

    pub fn supprimer_invitation(&self, code: &str) -> Reponse<()> {
        let _ = code;
        a_venir()
    }

    pub fn rejoindre(&self, code: &str) -> Reponse<Serveur> {
        let _ = code;
        a_venir()
    }

    pub fn changer_role(
        &self,
        serveur: IdServeur,
        utilisateur: IdUtilisateur,
        role: Role,
    ) -> Reponse<()> {
        let _ = (serveur, utilisateur, role);
        a_venir()
    }

    /// Exclure quelqu'un, ou quitter le serveur avec son propre identifiant.
    pub fn retirer_membre(&self, serveur: IdServeur, utilisateur: IdUtilisateur) -> Reponse<()> {
        let _ = (serveur, utilisateur);
        a_venir()
    }

    /// Les plus récents si `avant` est absent.
    pub fn messages(
        &self,
        salon: IdSalon,
        avant: Option<IdMessage>,
        limite: u32,
    ) -> Reponse<PageMessages> {
        let _ = (salon, avant, limite);
        a_venir()
    }

    /// Réessaie seul après une coupure. En cas d'échec, renvoyer la même `cle` ne crée pas de doublon.
    pub fn envoyer_message(&self, salon: IdSalon, envoi: EnvoiMessage) -> Reponse<Message> {
        let _ = (salon, envoi);
        a_venir()
    }

    pub fn modifier_message(&self, id: IdMessage, texte: &str) -> Reponse<()> {
        let _ = (id, texte);
        a_venir()
    }

    pub fn supprimer_message(&self, id: IdMessage) -> Reponse<()> {
        let _ = id;
        a_venir()
    }

    /// Ajoute la réaction, ou la retire si `active` est faux.
    pub fn reagir(&self, message: IdMessage, symbole: &str, active: bool) -> Reponse<()> {
        let _ = (message, symbole, active);
        a_venir()
    }

    /// Tout est lu jusqu'à ce message compris.
    pub fn lire(&self, salon: IdSalon, message: IdMessage) -> Reponse<()> {
        let _ = (salon, message);
        a_venir()
    }

    pub fn rechercher(
        &self,
        texte: &str,
        serveur: Option<IdServeur>,
        salon: Option<IdSalon>,
        avant: Option<IdMessage>,
    ) -> Reponse<PageMessages> {
        let _ = (texte, serveur, salon, avant);
        a_venir()
    }

    pub fn envoyer_fichier(&self, nom: &str, octets: Vec<u8>) -> Reponse<PieceJointe> {
        let _ = (nom, octets);
        a_venir()
    }

    /// Gardé sur disque après le premier appel.
    pub fn fichier(&self, id: &IdFichier) -> Reponse<Arc<[u8]>> {
        let _ = id;
        a_venir()
    }

    pub fn demander_ami(&self, pseudo: &str) -> Reponse<Relation> {
        let _ = pseudo;
        a_venir()
    }

    pub fn accepter_ami(&self, id: IdUtilisateur) -> Reponse<()> {
        let _ = id;
        a_venir()
    }

    /// Refuser une demande, annuler la sienne ou retirer un ami.
    pub fn retirer_ami(&self, id: IdUtilisateur) -> Reponse<()> {
        let _ = id;
        a_venir()
    }

    pub fn bloquer(&self, id: IdUtilisateur, bloque: bool) -> Reponse<()> {
        let _ = (id, bloque);
        a_venir()
    }

    /// Ouvre la conversation privée, ou rend celle qui existe.
    pub fn conversation(&self, avec: IdUtilisateur) -> Reponse<ConversationPrivee> {
        let _ = avec;
        a_venir()
    }

    pub fn profil(&self, id: IdUtilisateur) -> Reponse<Profil> {
        let _ = id;
        a_venir()
    }

    pub fn modifier_profil(&self, demande: ModificationProfil) -> Reponse<Utilisateur> {
        let _ = demande;
        a_venir()
    }

    pub fn changer_mot_de_passe(&self, demande: ChangementMotDePasse) -> Reponse<()> {
        let _ = demande;
        a_venir()
    }

    pub fn acces_vocal(&self, salon: IdSalon) -> Reponse<AccesVocal> {
        let _ = salon;
        a_venir()
    }

    pub fn ajouter_son(
        &self,
        serveur: IdServeur,
        infos: AjoutSon,
        octets: Vec<u8>,
    ) -> Reponse<Son> {
        let _ = (serveur, infos, octets);
        a_venir()
    }

    pub fn supprimer_son(&self, id: IdSon) -> Reponse<()> {
        let _ = id;
        a_venir()
    }

    /// Par le WebSocket, sans réponse. Hors ligne, seuls le dernier état vocal et la dernière
    /// activité partent à la reconnexion.
    pub fn signaler(&self, message: MessageClient) {
        let _ = message;
    }
}
