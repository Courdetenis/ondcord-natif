//! API HTTP, WebSocket, cache local et reprise après coupure.
//!
//! Tout se passe sur un seul fil, avec son propre exécuteur Tokio. Un appel part tout de suite, même
//! si le futur rendu n'est pas encore attendu ou s'il est abandonné.
//!
//! Sans réseau, seuls `messages` (les plus récents) et `fichier` répondent, depuis le cache.

mod cache;
#[cfg(test)]
mod essais;
mod gifs;
mod http;
mod session;
mod trousseau;

pub use trousseau::{Trousseau, TrousseauSysteme};

use futures::{
    channel::mpsc::{UnboundedReceiver, unbounded},
    future::{BoxFuture, ready},
};
use gifs::Klipy;
use http::{Appel, refus};
use protocole::{limites::PIECE_JOINTE_MAX_OCTETS, *};
use reqwest::Method;
use serde::de::DeserializeOwned;
use session::{Delais, Interieur};
use std::{fmt, path::PathBuf, sync::Arc, time::Duration};
use tokio::{
    runtime::{Builder, Handle},
    sync::oneshot,
};

/// S'attend depuis n'importe quel exécuteur, donc depuis GPUI.
pub type Reponse<T> = BoxFuture<'static, Result<T, Echec>>;

#[derive(Debug, Clone)]
#[expect(clippy::large_enum_variant, reason = "un à la fois, jamais gardé en nombre")]
pub enum Nouvelle {
    /// Au démarrage, à la connexion et après une resynchronisation : remplace tout, y compris les
    /// messages déjà chargés, à redemander avec `messages`.
    Etat(Box<EtatComplet>),
    /// Déjà dédoublonnée, dans l'ordre.
    Evenement(ContenuEvenement),
    Ephemere(Ephemere),
    Liaison(Liaison),
    /// Avec `Liaison::Reconnexion` : le numéro de l'essai qui vient, compté depuis la coupure, et
    /// l'attente avant lui.
    ProchainEssai {
        essai: u32,
        delai: Duration,
    },
    /// Avec `Liaison::VersionIncompatible` : qui doit se mettre à jour, en français, prêt à
    /// afficher.
    VersionRefusee(String),
    /// Jeton refusé ou révoqué : retour à l'écran de connexion.
    SessionPerdue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Liaison {
    EnLigne,
    Reconnexion,
    /// L'application et le serveur n'ont pas la même version : proposer [`PAGE_TELECHARGEMENT`]. La
    /// session et le cache restent, et la liaison se retente seule de temps en temps.
    VersionIncompatible,
}

pub use protocole::PAGE_TELECHARGEMENT;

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

/// Se copie sans coût. Le dernier exemplaire lâché arrête le fil réseau et ferme les nouvelles.
#[derive(Clone)]
pub struct Client {
    interieur: Arc<Interieur>,
    fil: Arc<Fil>,
}

struct Fil {
    tokio: Handle,
    /// Lâché, il arrête l'exécuteur.
    _arret: oneshot::Sender<()>,
}

impl Client {
    /// `dossier` : cache local. Reprend la session gardée, s'il y en a une.
    pub fn demarrer(dossier: PathBuf) -> Result<(Self, UnboundedReceiver<Nouvelle>), Echec> {
        Self::demarrer_avec(dossier, Arc::new(TrousseauSysteme))
    }

    /// Avec un autre trousseau, pour les essais.
    pub fn demarrer_avec(
        dossier: PathBuf,
        trousseau: Arc<dyn Trousseau>,
    ) -> Result<(Self, UnboundedReceiver<Nouvelle>), Echec> {
        Self::demarrer_regle(dossier, trousseau, Delais::default(), Klipy::default())
    }

    fn demarrer_regle(
        dossier: PathBuf,
        trousseau: Arc<dyn Trousseau>,
        delais: Delais,
        klipy: Klipy,
    ) -> Result<(Self, UnboundedReceiver<Nouvelle>), Echec> {
        let panne = |e: std::io::Error| Echec {
            code: None,
            message: format!("OndCord ne peut pas démarrer ses connexions : {e}."),
        };
        let executeur = Builder::new_current_thread().enable_all().build().map_err(panne)?;
        let tokio = executeur.handle().clone();
        let (nouvelles, reception) = unbounded();
        let interieur = Arc::new(Interieur::new(dossier, trousseau, delais, klipy, nouvelles));
        let gardee = interieur.reprendre();
        let (_arret, arret) = oneshot::channel::<()>();
        std::thread::Builder::new()
            .name("reseau".into())
            .spawn({
                let interieur = interieur.clone();
                move || {
                    executeur.block_on(async move {
                        if let Some((session, signaux)) = gardee {
                            interieur.clone().suivre_en_fond(session, signaux);
                        }
                        tokio::spawn(interieur.menage());
                        let _ = arret.await;
                    });
                    // Un trousseau qui attend un mot de passe ne retient pas la fermeture.
                    executeur.shutdown_background();
                }
            })
            .map_err(panne)?;
        Ok((Self { interieur, fil: Arc::new(Fil { tokio, _arret }) }, reception))
    }

    fn lancer<T: Send + 'static>(
        &self,
        travail: impl Future<Output = Result<T, Echec>> + Send + 'static,
    ) -> Reponse<T> {
        let tache = self.fil.tokio.spawn(travail);
        Box::pin(async {
            tache.await.unwrap_or_else(|_| {
                Err(Echec {
                    code: None, message: "L'action a été interrompue. Réessaie.".into()
                })
            })
        })
    }

    fn appeler<T: DeserializeOwned + Send + 'static>(&self, appel: Appel) -> Reponse<T> {
        self.lancer(self.interieur.clone().appeler(appel))
    }

    /// Vrai aussi pendant une session ouverte.
    pub fn session_gardee(&self) -> bool {
        self.interieur.session_gardee()
    }

    /// Faux : le trousseau du système ne répond pas, il faudra se reconnecter à la prochaine
    /// ouverture. À montrer après une connexion réussie.
    pub fn session_durable(&self) -> bool {
        self.interieur.session_durable()
    }

    /// « ondcord.exemple.fr » ou une adresse complète. HTTPS obligatoire, sauf vers la machine elle-même.
    pub fn connexion(&self, adresse: &str, demande: Connexion) -> Reponse<()> {
        self.lancer(self.interieur.clone().ouvrir_session(
            adresse.into(),
            Appel::new(Method::POST, &[&"connexion"]).json(&demande),
        ))
    }

    pub fn options_inscription(&self, adresse: &str) -> Reponse<OptionsInscription> {
        let appel = Appel::new(Method::GET, &[&"inscription", &"options"]);
        self.lancer(self.interieur.clone().appeler_public(adresse.into(), appel))
    }

    /// `None` : le compte est créé et la session ouverte. Sinon, un code est parti par courriel ;
    /// finir avec [`Self::confirmer_inscription`].
    pub fn inscription(
        &self,
        adresse: &str,
        demande: Inscription,
    ) -> Reponse<Option<ConfirmationAttendue>> {
        self.lancer(
            self.interieur.clone().inscrire(
                adresse.into(),
                Appel::new(Method::POST, &[&"inscription"]).json(&demande),
            ),
        )
    }

    pub fn confirmer_inscription(
        &self,
        adresse: &str,
        demande: ConfirmationCourriel,
    ) -> Reponse<()> {
        self.lancer(self.interieur.clone().ouvrir_session(
            adresse.into(),
            Appel::new(Method::POST, &[&"inscription", &"confirmation"]).json(&demande),
        ))
    }

    pub fn renvoyer_courriel(&self, adresse: &str, jeton: Secret) -> Reponse<()> {
        let appel =
            Appel::new(Method::POST, &[&"inscription", &"renvoi"]).json(&RenvoiCourriel { jeton });
        self.lancer(self.interieur.clone().appeler_public(adresse.into(), appel))
    }

    /// Efface la session et le cache de cet ordinateur, même sans réseau.
    pub fn deconnexion(&self) -> Reponse<()> {
        self.lancer(self.interieur.clone().deconnecter())
    }

    pub fn apercu_invitation(&self, adresse: &str, code: &str) -> Reponse<ApercuInvitation> {
        let appel = Appel::new(Method::GET, &[&"invitations", &code]);
        self.lancer(self.interieur.clone().appeler_public(adresse.into(), appel))
    }

    /// `code` : obligatoire si le serveur n'envoie pas de courriel.
    pub fn pseudo_libre(
        &self,
        adresse: &str,
        pseudo: &str,
        code: Option<&str>,
    ) -> Reponse<DisponibilitePseudo> {
        let appel = Appel::new(Method::GET, &[&"pseudos", &pseudo]).parametre("invitation", code);
        self.lancer(self.interieur.clone().appeler_public(adresse.into(), appel))
    }

    pub fn creer_serveur(&self, demande: CreationServeur) -> Reponse<Serveur> {
        self.appeler(Appel::new(Method::POST, &[&"serveurs"]).json(&demande))
    }

    pub fn modifier_serveur(&self, id: IdServeur, demande: ModificationServeur) -> Reponse<()> {
        self.appeler(Appel::new(Method::PATCH, &[&"serveurs", &id.0]).json(&demande))
    }

    pub fn supprimer_serveur(&self, id: IdServeur) -> Reponse<()> {
        self.appeler(Appel::new(Method::DELETE, &[&"serveurs", &id.0]))
    }

    pub fn creer_salon(&self, serveur: IdServeur, demande: CreationSalon) -> Reponse<Salon> {
        self.appeler(Appel::new(Method::POST, &[&"serveurs", &serveur.0, &"salons"]).json(&demande))
    }

    pub fn modifier_salon(&self, id: IdSalon, demande: ModificationSalon) -> Reponse<()> {
        self.appeler(Appel::new(Method::PATCH, &[&"salons", &id.0]).json(&demande))
    }

    pub fn supprimer_salon(&self, id: IdSalon) -> Reponse<()> {
        self.appeler(Appel::new(Method::DELETE, &[&"salons", &id.0]))
    }

    pub fn creer_categorie(&self, serveur: IdServeur, nom: String) -> Reponse<Categorie> {
        self.appeler(
            Appel::new(Method::POST, &[&"serveurs", &serveur.0, &"categories"])
                .json(&NomCategorie { nom }),
        )
    }

    pub fn renommer_categorie(&self, id: IdCategorie, nom: String) -> Reponse<()> {
        self.appeler(Appel::new(Method::PATCH, &[&"categories", &id.0]).json(&NomCategorie { nom }))
    }

    /// Ses salons remontent au-dessus des catégories.
    pub fn supprimer_categorie(&self, id: IdCategorie) -> Reponse<()> {
        self.appeler(Appel::new(Method::DELETE, &[&"categories", &id.0]))
    }

    pub fn regler_notifications(&self, reglage: ReglageNotification) -> Reponse<()> {
        self.appeler(Appel::new(Method::PUT, &[&"reglages"]).json(&reglage))
    }

    pub fn donner_propriete(&self, serveur: IdServeur, utilisateur: IdUtilisateur) -> Reponse<()> {
        self.appeler(
            Appel::new(Method::PUT, &[&"serveurs", &serveur.0, &"proprietaire"])
                .json(&NouveauProprietaire { utilisateur }),
        )
    }

    pub fn bannis(&self, serveur: IdServeur) -> Reponse<Vec<Utilisateur>> {
        self.appeler(Appel::new(Method::GET, &[&"serveurs", &serveur.0, &"bannis"]))
    }

    /// Bannir exclut aussi. `banni` faux : la personne peut revenir avec un code.
    pub fn bannir(
        &self,
        serveur: IdServeur,
        utilisateur: IdUtilisateur,
        banni: bool,
    ) -> Reponse<()> {
        let methode = if banni { Method::PUT } else { Method::DELETE };
        self.appeler(Appel::new(methode, &[&"serveurs", &serveur.0, &"bannis", &utilisateur.0]))
    }

    pub fn noter(&self, id: IdUtilisateur, note: String) -> Reponse<()> {
        self.appeler(
            Appel::new(Method::PUT, &[&"utilisateurs", &id.0, &"note"])
                .json(&ModificationNote { note }),
        )
    }

    /// Toutes les catégories et tous les salons du serveur, dans le nouvel ordre.
    pub fn ordonner_salons(&self, serveur: IdServeur, groupes: Vec<GroupeSalons>) -> Reponse<()> {
        self.appeler(
            Appel::new(Method::PUT, &[&"serveurs", &serveur.0, &"salons", &"ordre"])
                .json(&OrdreSalons { groupes }),
        )
    }

    pub fn creer_invitation(
        &self,
        serveur: IdServeur,
        demande: CreationInvitation,
    ) -> Reponse<Invitation> {
        self.appeler(
            Appel::new(Method::POST, &[&"serveurs", &serveur.0, &"invitations"]).json(&demande),
        )
    }

    pub fn invitations(&self, serveur: IdServeur) -> Reponse<Vec<Invitation>> {
        self.appeler(Appel::new(Method::GET, &[&"serveurs", &serveur.0, &"invitations"]))
    }

    pub fn supprimer_invitation(&self, code: &str) -> Reponse<()> {
        self.appeler(Appel::new(Method::DELETE, &[&"invitations", &code]))
    }

    pub fn rejoindre(&self, code: &str) -> Reponse<Serveur> {
        self.appeler(Appel::new(Method::POST, &[&"invitations", &code]))
    }

    pub fn changer_role(
        &self,
        serveur: IdServeur,
        utilisateur: IdUtilisateur,
        role: Role,
    ) -> Reponse<()> {
        self.appeler(
            Appel::new(Method::PATCH, &[&"serveurs", &serveur.0, &"membres", &utilisateur.0])
                .json(&ChangementRole { role }),
        )
    }

    /// Exclure quelqu'un, ou quitter le serveur avec son propre identifiant.
    pub fn retirer_membre(&self, serveur: IdServeur, utilisateur: IdUtilisateur) -> Reponse<()> {
        self.appeler(Appel::new(
            Method::DELETE,
            &[&"serveurs", &serveur.0, &"membres", &utilisateur.0],
        ))
    }

    /// Les plus récents si `avant` est absent.
    pub fn messages(
        &self,
        salon: IdSalon,
        avant: Option<IdMessage>,
        limite: u32,
    ) -> Reponse<PageMessages> {
        self.lancer(self.interieur.clone().messages(salon, avant, limite))
    }

    /// Réessaie seul après une coupure. En cas d'échec, renvoyer la même `cle` ne crée pas de doublon.
    pub fn envoyer_message(&self, salon: IdSalon, envoi: EnvoiMessage) -> Reponse<Message> {
        self.lancer(self.interieur.clone().envoyer_message(salon, envoi))
    }

    pub fn modifier_message(&self, id: IdMessage, texte: &str) -> Reponse<()> {
        self.appeler(
            Appel::new(Method::PATCH, &[&"messages", &id.0])
                .json(&ModificationMessage { texte: texte.into() }),
        )
    }

    pub fn supprimer_message(&self, id: IdMessage) -> Reponse<()> {
        self.appeler(Appel::new(Method::DELETE, &[&"messages", &id.0]))
    }

    /// Ajoute la réaction, ou la retire si `active` est faux.
    pub fn reagir(&self, message: IdMessage, symbole: &str, active: bool) -> Reponse<()> {
        let methode = if active { Method::PUT } else { Method::DELETE };
        self.appeler(Appel::new(methode, &[&"messages", &message.0, &"reactions", &symbole]))
    }

    /// Épingle le message, ou le retire des épinglés si `epingle` est faux.
    pub fn epingler(&self, message: IdMessage, epingle: bool) -> Reponse<()> {
        let methode = if epingle { Method::PUT } else { Method::DELETE };
        self.appeler(Appel::new(methode, &[&"messages", &message.0, &"epingle"]))
    }

    pub fn epingles(&self, salon: IdSalon) -> Reponse<PageMessages> {
        self.appeler(Appel::new(Method::GET, &[&"salons", &salon.0, &"epingles"]))
    }

    /// Tout est lu jusqu'à ce message compris.
    pub fn lire(&self, salon: IdSalon, message: IdMessage) -> Reponse<()> {
        self.appeler(Appel::new(Method::PUT, &[&"salons", &salon.0, &"lecture", &message.0]))
    }

    pub fn rechercher(&self, r: Recherche) -> Reponse<PageMessages> {
        let contient = r.contient.map(|genre| match genre {
            GenreContenu::Image => "image",
            GenreContenu::Video => "video",
            GenreContenu::Lien => "lien",
            GenreContenu::Fichier => "fichier",
        });
        self.appeler(
            Appel::new(Method::GET, &[&"recherche"])
                .parametre("texte", Some(r.texte))
                .parametre("serveur", r.serveur.map(|s| s.0))
                .parametre("salon", r.salon.map(|s| s.0))
                .parametre("avant", r.avant.map(|m| m.0))
                .parametre("auteur", r.auteur.map(|u| u.0))
                .parametre("mentionne", r.mentionne.map(|u| u.0))
                .parametre("contient", contient)
                .parametre("depuis", r.depuis)
                .parametre("jusqu_a", r.jusqu_a)
                .parametre("epingle", r.epingle),
        )
    }

    pub fn envoyer_fichier(&self, nom: &str, octets: Vec<u8>) -> Reponse<PieceJointe> {
        if octets.len() as u64 > PIECE_JOINTE_MAX_OCTETS {
            let trop_gros =
                refus(CodeErreur::TropGros, "Ce fichier est trop gros : 25 Mo au plus.");
            return Box::pin(ready(Err(trop_gros)));
        }
        self.appeler(
            Appel::new(Method::POST, &[&"fichiers"]).parametre("nom", Some(nom)).octets(octets),
        )
    }

    /// Gardé sur disque après le premier appel.
    pub fn fichier(&self, id: &IdFichier) -> Reponse<Arc<[u8]>> {
        self.lancer(self.interieur.clone().fichier(id.clone()))
    }

    pub fn demander_ami(&self, pseudo: &str) -> Reponse<Relation> {
        self.appeler(
            Appel::new(Method::POST, &[&"amis"]).json(&DemandeAmi { pseudo: pseudo.into() }),
        )
    }

    pub fn accepter_ami(&self, id: IdUtilisateur) -> Reponse<()> {
        self.appeler(Appel::new(Method::PUT, &[&"amis", &id.0]))
    }

    /// Refuser une demande, annuler la sienne ou retirer un ami.
    pub fn retirer_ami(&self, id: IdUtilisateur) -> Reponse<()> {
        self.appeler(Appel::new(Method::DELETE, &[&"amis", &id.0]))
    }

    pub fn bloquer(&self, id: IdUtilisateur, bloque: bool) -> Reponse<()> {
        let methode = if bloque { Method::PUT } else { Method::DELETE };
        self.appeler(Appel::new(methode, &[&"blocages", &id.0]))
    }

    /// Ouvre la conversation privée, ou rend celle qui existe.
    pub fn conversation(&self, avec: IdUtilisateur) -> Reponse<ConversationPrivee> {
        self.appeler(Appel::new(Method::PUT, &[&"conversations", &avec.0]))
    }

    pub fn profil(&self, id: IdUtilisateur) -> Reponse<Profil> {
        self.appeler(Appel::new(Method::GET, &[&"utilisateurs", &id.0]))
    }

    /// Sans texte : les tendances. `page` commence à 1. KLIPY répond directement à l'application ;
    /// une recherche déjà faite pendant la session ne lui est pas redemandée.
    pub fn gifs(&self, texte: &str, page: u32) -> Reponse<PageGifs> {
        self.lancer(self.interieur.clone().gifs(texte.to_owned(), page))
    }

    /// `Gif::adresse` ou `Gif::apercu`, chargé depuis KLIPY. Rien n'est gardé, ni ici ni sur le disque.
    pub fn image_gif(&self, adresse: &str) -> Reponse<Arc<[u8]>> {
        self.lancer(self.interieur.clone().image_gif(adresse.to_owned()))
    }

    /// `None` : revient au bonhomme.
    pub fn photo(&self, image: Option<Vec<u8>>) -> Reponse<Utilisateur> {
        let chemin: &[&dyn std::fmt::Display] = &[&"moi", &"photo"];
        self.appeler(match image {
            Some(octets) => Appel::new(Method::PUT, chemin).octets(octets),
            None => Appel::new(Method::DELETE, chemin),
        })
    }

    pub fn modifier_profil(&self, demande: ModificationProfil) -> Reponse<Utilisateur> {
        self.appeler(Appel::new(Method::PATCH, &[&"moi"]).json(&demande))
    }

    pub fn changer_mot_de_passe(&self, demande: ChangementMotDePasse) -> Reponse<()> {
        self.appeler(Appel::new(Method::PUT, &[&"moi", &"mot-de-passe"]).json(&demande))
    }

    pub fn acces_vocal(&self, salon: IdSalon) -> Reponse<AccesVocal> {
        self.appeler(Appel::new(Method::POST, &[&"salons", &salon.0, &"vocal"]))
    }

    pub fn ajouter_son(
        &self,
        serveur: IdServeur,
        infos: AjoutSon,
        octets: Vec<u8>,
    ) -> Reponse<Son> {
        self.appeler(
            Appel::new(Method::POST, &[&"serveurs", &serveur.0, &"sons"]).son(&infos, octets),
        )
    }

    pub fn supprimer_son(&self, id: IdSon) -> Reponse<()> {
        self.appeler(Appel::new(Method::DELETE, &[&"sons", &id.0]))
    }

    pub fn ajouter_autocollant(
        &self,
        serveur: IdServeur,
        nom: &str,
        image: Vec<u8>,
    ) -> Reponse<Autocollant> {
        self.appeler(
            Appel::new(Method::POST, &[&"serveurs", &serveur.0, &"autocollants"])
                .parametre("nom", Some(nom))
                .octets(image),
        )
    }

    pub fn supprimer_autocollant(&self, id: IdAutocollant) -> Reponse<()> {
        self.appeler(Appel::new(Method::DELETE, &[&"autocollants", &id.0]))
    }

    /// Par le WebSocket, sans réponse. Hors ligne, seuls le dernier état vocal et la dernière
    /// activité partent à la reconnexion.
    pub fn signaler(&self, message: MessageClient) {
        self.interieur.signaler(message);
    }

    /// Retente la liaison tout de suite, sans attendre le prochain essai.
    pub fn relier(&self) {
        self.interieur.relier();
    }
}
