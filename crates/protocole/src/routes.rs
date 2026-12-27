//! Table des routes HTTP. Le serveur l'implémente, `client-reseau` l'appelle.
//!
//! Tout est sous [`PREFIXE`], en JSON, avec `Authorization: Bearer <jeton>` sauf mention « public ».
//! Une réponse en échec contient toujours une [`Erreur`](crate::Erreur). Une action sans réponse
//! rend le statut 204. L'effet d'une action revient aussi par le WebSocket.
//!
//! | Méthode et chemin | Corps | Réponse |
//! |---|---|---|
//! | `GET /sante` (hors préfixe, public) | | `200` |
//! | `POST /webhooks/livekit` (hors préfixe, signé) | | `200` |
//! | `GET /ws` | | WebSocket, [`MessageClient`](crate::MessageClient) et [`MessageServeur`](crate::MessageServeur) |
//! | `GET /invitations/{code}` (public) | | [`ApercuInvitation`](crate::ApercuInvitation) |
//! | `GET /pseudos/{pseudo}?invitation={code}` (public ; code facultatif si le serveur envoie du courriel) | | [`DisponibilitePseudo`](crate::DisponibilitePseudo) |
//! | `GET /inscription/options` (public) | | [`OptionsInscription`](crate::OptionsInscription) |
//! | `POST /inscription` (public) | [`Inscription`](crate::Inscription) | [`ReponseInscription`](crate::ReponseInscription) |
//! | `POST /inscription/confirmation` (public) | [`ConfirmationCourriel`](crate::ConfirmationCourriel) | [`Session`](crate::Session) |
//! | `POST /inscription/renvoi` (public) | [`RenvoiCourriel`](crate::RenvoiCourriel) | |
//! | `POST /connexion` (public) | [`Connexion`](crate::Connexion) | [`Session`](crate::Session) |
//! | `DELETE /session` | | |
//! | `GET /etat` | | [`EtatComplet`](crate::EtatComplet) |
//! | `PATCH /moi` | [`ModificationProfil`](crate::ModificationProfil) | [`Utilisateur`](crate::Utilisateur) |
//! | `PUT /moi/mot-de-passe` | [`ChangementMotDePasse`](crate::ChangementMotDePasse) | |
//! | `PUT /moi/photo`, `DELETE /moi/photo` | octets de l'image | [`Utilisateur`](crate::Utilisateur) |
//! | `GET /utilisateurs/{id}` | | [`Profil`](crate::Profil) |
//! | `PUT /utilisateurs/{id}/note` | [`ModificationNote`](crate::ModificationNote) | |
//! | `POST /amis` | [`DemandeAmi`](crate::DemandeAmi) | [`Relation`](crate::Relation) |
//! | `PUT /amis/{id}` (accepter), `DELETE /amis/{id}` (refuser, retirer) | | |
//! | `PUT /blocages/{id}`, `DELETE /blocages/{id}` | | |
//! | `PUT /conversations/{utilisateur}` | | [`ConversationPrivee`](crate::ConversationPrivee) |
//! | `POST /serveurs` | [`CreationServeur`](crate::CreationServeur) | [`Serveur`](crate::Serveur) |
//! | `PATCH /serveurs/{id}`, `DELETE /serveurs/{id}` | [`ModificationServeur`](crate::ModificationServeur) | |
//! | `POST /serveurs/{id}/invitations` | [`CreationInvitation`](crate::CreationInvitation) | [`Invitation`](crate::Invitation) |
//! | `GET /serveurs/{id}/invitations`, `DELETE /invitations/{code}` | | `Vec<Invitation>` |
//! | `POST /invitations/{code}` (rejoindre) | | [`Serveur`](crate::Serveur) |
//! | `PATCH /serveurs/{id}/membres/{utilisateur}` | [`ChangementRole`](crate::ChangementRole) | |
//! | `DELETE /serveurs/{id}/membres/{utilisateur}` (exclure, quitter) | | |
//! | `PUT /serveurs/{id}/proprietaire` | [`NouveauProprietaire`](crate::NouveauProprietaire) | |
//! | `GET /serveurs/{id}/bannis` | | `Vec<Utilisateur>` |
//! | `PUT /serveurs/{id}/bannis/{utilisateur}`, `DELETE` idem | | |
//! | `PUT /reglages` | [`ReglageNotification`](crate::ReglageNotification) | |
//! | `POST /serveurs/{id}/categories` | [`NomCategorie`](crate::NomCategorie) | [`Categorie`](crate::Categorie) |
//! | `PATCH /categories/{id}`, `DELETE /categories/{id}` | [`NomCategorie`](crate::NomCategorie) | |
//! | `POST /serveurs/{id}/salons` | [`CreationSalon`](crate::CreationSalon) | [`Salon`](crate::Salon) |
//! | `PUT /serveurs/{id}/salons/ordre` | [`OrdreSalons`](crate::OrdreSalons) | |
//! | `PATCH /salons/{id}`, `DELETE /salons/{id}` | [`ModificationSalon`](crate::ModificationSalon) | |
//! | `GET /salons/{id}/messages?avant={message}&limite={n}` | | [`PageMessages`](crate::PageMessages) |
//! | `GET /salons/{id}/epingles` | | [`PageMessages`](crate::PageMessages) |
//! | `POST /salons/{id}/messages` | [`EnvoiMessage`](crate::EnvoiMessage) | [`Message`](crate::Message) |
//! | `PATCH /messages/{id}`, `DELETE /messages/{id}` | [`ModificationMessage`](crate::ModificationMessage) | |
//! | `PUT /messages/{id}/reactions/{symbole}`, `DELETE` idem | | |
//! | `PUT` ou `DELETE /messages/{id}/epingle` | | |
//! | `PUT /salons/{id}/lecture/{message}` | | |
//! | `GET /recherche?…` ([`Recherche`](crate::Recherche) en paramètres) | | [`PageMessages`](crate::PageMessages) |
//! | `POST /fichiers?nom={nom}` | octets du fichier | [`PieceJointe`](crate::PieceJointe) |
//! | `GET /fichiers/{empreinte}` | | octets du fichier |
//! | `GET /gifs/cle` (l'application interroge ensuite KLIPY elle-même) | | [`CleGifs`](crate::CleGifs) |
//! | `POST /salons/{id}/vocal` (dans une conversation privée : appelle l'autre personne) | | [`AccesVocal`](crate::AccesVocal) |
//! | `POST /serveurs/{id}/sons` | `multipart` : `infos` ([`AjoutSon`](crate::AjoutSon)), `fichier` | [`Son`](crate::Son) |
//! | `DELETE /sons/{id}` | | |
//! | `POST /serveurs/{id}/autocollants?nom={nom}` | octets de l'image | [`Autocollant`](crate::Autocollant) |
//! | `DELETE /autocollants/{id}` | | |

pub const PREFIXE: &str = "/api/v1";
