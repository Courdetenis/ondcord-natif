//! Le lien entre l'application et le serveur : le seul endroit qui applique ce qui arrive.

use std::{collections::HashSet, path::PathBuf};

use client_reseau::{Client, Liaison, Nouvelle, Reponse};
use gpui_kit::{App, Context, Entity, SharedString, Window};
use protocole::*;

use crate::{
    ecrans::discussion::Depot,
    etat::{Ecran, Etape, Etat, Present, Superposition},
    photos::Photo,
};

/// Attend la réponse sans bloquer l'interface, puis la rend à la vue si elle est toujours là.
/// L'appel est déjà parti : fermer la vue ne l'annule pas.
pub(crate) fn attendre<V: 'static, T: 'static>(
    demande: Reponse<T>,
    cx: &mut Context<V>,
    suite: impl FnOnce(&mut V, Result<T, SharedString>, &mut Context<V>) + 'static,
) {
    cx.spawn(async move |vue, cx| {
        let reponse = demande.await.map_err(|echec| echec.message.into());
        let _ = vue.update(cx, |vue, cx| {
            suite(vue, reponse, cx);
            cx.notify();
        });
    })
    .detach();
}

/// La même chose, avec la fenêtre : pour vider un champ une fois la demande acceptée.
pub(crate) fn attendre_dans<V: 'static, T: 'static>(
    demande: Reponse<T>,
    window: &mut Window,
    cx: &mut Context<V>,
    suite: impl FnOnce(&mut V, Result<T, SharedString>, &mut Window, &mut Context<V>) + 'static,
) {
    cx.spawn_in(window, async move |vue, cx| {
        let reponse = demande.await.map_err(|echec| echec.message.into());
        let _ = vue.update_in(cx, |vue, window, cx| {
            suite(vue, reponse, window, cx);
            cx.notify();
        });
    })
    .detach();
}

/// Pour une action sans place à côté d'elle pour une erreur : l'échec va dans le bandeau.
pub(crate) fn agir<T: 'static>(
    etat: &Entity<Etat>,
    demande: Reponse<T>,
    cx: &mut App,
    reussi: impl FnOnce(&mut Etat, T, &mut Context<Etat>) + 'static,
) {
    let etat = etat.clone();
    cx.spawn(async move |cx| {
        let reponse = demande.await;
        etat.update(cx, |etat, cx| {
            match reponse {
                Ok(valeur) => reussi(etat, valeur, cx),
                Err(echec) => etat.avis = Some(echec.message.into()),
            }
            cx.notify();
        });
    })
    .detach();
}

/// Dossiers de l'application : réglages, puis cache.
pub(crate) fn dossiers() -> (PathBuf, PathBuf) {
    let maison = || std::env::home_dir().unwrap_or_default();
    let (config, cache) = if cfg!(windows) {
        (("APPDATA", "AppData/Roaming"), ("LOCALAPPDATA", "AppData/Local"))
    } else if cfg!(target_os = "macos") {
        // Aucune variable : un nom vide n'est jamais défini.
        (("", "Library/Application Support"), ("", "Library/Caches"))
    } else {
        (("XDG_CONFIG_HOME", ".config"), ("XDG_CACHE_HOME", ".cache"))
    };
    let dossier = |(variable, defaut): (&str, &str)| {
        std::env::var_os(variable)
            .map(PathBuf::from)
            .filter(|d| d.is_absolute())
            .unwrap_or_else(|| maison().join(defaut))
            .join("ondcord")
    };
    (dossier(config), dossier(cache))
}

pub(crate) fn recevoir(etat: &Entity<Etat>, nouvelle: Nouvelle, cx: &mut App) {
    match nouvelle {
        Nouvelle::Etat(complet) => {
            Depot::de(etat, cx).update(cx, |depot, cx| depot.tout_relire(cx));
            etat.update(cx, |etat, cx| etat.remplir(*complet, cx));
            preparer_images(etat, cx);
        }
        Nouvelle::Evenement(contenu) => appliquer(etat, contenu, cx),
        Nouvelle::Ephemere(Ephemere::Ecrit { salon, utilisateur }) => {
            if utilisateur != etat.read(cx).moi {
                Depot::de(etat, cx).update(cx, |d, cx| d.ecrit(salon, utilisateur, cx));
            }
        }
        Nouvelle::Ephemere(Ephemere::SonJoue { salon, son, par }) => {
            etat.update(cx, |etat, cx| etat.son_joue(salon, son, par, cx));
        }
        Nouvelle::Ephemere(Ephemere::Geste { salon, par, geste }) => {
            etat.update(cx, |etat, cx| etat.geste_recu(salon, par, geste, cx));
        }
        Nouvelle::Ephemere(Ephemere::AppelEntrant { salon, par }) => {
            etat.update(cx, |etat, cx| etat.appel_entrant(salon, par, cx));
        }
        Nouvelle::Ephemere(Ephemere::AppelRefuse { salon, .. }) => {
            etat.update(cx, |etat, cx| etat.appel_refuse(salon, cx));
        }
        Nouvelle::Liaison(liaison) => {
            etat.update(cx, |etat, cx| {
                if etat.liaison != Some(liaison) {
                    etat.liaison = Some(liaison);
                    etat.essai = None;
                    cx.notify();
                }
            });
            if liaison == Liaison::EnLigne {
                let moi = etat.read(cx).moi;
                Depot::de(etat, cx).update(cx, |d, cx| d.reprendre(moi, cx));
                etat.update(cx, |etat, cx| etat.annoncer_jeu(cx));
            }
        }
        Nouvelle::ProchainEssai { essai, delai } => etat.update(cx, |etat, cx| {
            etat.essai = Some((essai, cx.background_executor().now() + delai));
            cx.notify();
        }),
        Nouvelle::VersionRefusee(qui) => etat.update(cx, |etat, cx| {
            etat.version_refusee = Some(qui.into());
            cx.notify();
        }),
        Nouvelle::SessionPerdue => etat.update(cx, |etat, cx| {
            etat.oublier(Some("Ta session a pris fin. Reconnecte-toi.".into()), cx);
        }),
    }
}

pub(crate) fn appliquer(etat: &Entity<Etat>, contenu: ContenuEvenement, cx: &mut App) {
    let depot = Depot::de(etat, cx);
    match contenu {
        ContenuEvenement::MessageCree { message } => {
            let moi = etat.read(cx).moi;
            let (salon, auteur) = (message.salon, message.auteur);
            let mentionne = etat.read(cx).mentionne(&message);
            if auteur != moi {
                etat.update(cx, |etat, cx| etat.notifier_message(&message, cx));
            }
            depot.update(cx, |d, cx| d.recevoir(message, moi, cx));
            if auteur != moi {
                etat.update(cx, |etat, cx| {
                    let non_lus = etat.non_lus(salon) + 1;
                    etat.definir_non_lus(salon, non_lus);
                    if mentionne {
                        etat.ajouter_mention(salon);
                    }
                    cx.notify();
                });
                marquer_lu(etat, cx);
            }
        }
        ContenuEvenement::MessageModifie { message } => {
            let moi = etat.read(cx).moi;
            let auteur = message.auteur;
            let ajoutee = depot.read(cx).reaction_ajoutee(&message);
            depot.update(cx, |d, cx| d.modifier(message, moi, cx));
            if let Some(symbole) = ajoutee {
                etat.update(cx, |etat, cx| etat.auteur_reagit(auteur, &symbole, cx));
            }
        }
        ContenuEvenement::MessageSupprime { salon, message } => {
            depot.update(cx, |d, cx| d.retirer(salon, message.0, cx));
        }
        ContenuEvenement::LectureChangee { lecture } => {
            etat.update(cx, |etat, cx| {
                etat.definir_non_lus(lecture.salon, lecture.non_lus);
                etat.definir_mentions(lecture.salon, lecture.mentions);
                cx.notify();
            });
            marquer_lu(etat, cx);
        }
        autre => {
            if let ContenuEvenement::UtilisateurChange { .. } = &autre {
                // Un pseudo a pu changer dans une mention déjà affichée.
                depot.update(cx, |d, _| d.oublier_blocs());
            }
            if let ContenuEvenement::SalonSupprime { salon, .. } = &autre {
                depot.update(cx, |d, _| _ = d.fils.remove(salon));
            }
            etat.update(cx, |etat, cx| {
                if let Some(son) = etat.son_du_vocal(&autre) {
                    crate::sons::jouer(son, cx);
                }
                if let ContenuEvenement::VocalRejoint { presence } = &autre {
                    etat.notifier_arrivee(presence.utilisateur, presence.salon, cx);
                }
                etat.suivre(autre);
                etat.verifier(cx);
                cx.notify();
            });
            preparer_images(etat, cx);
        }
    }
}

/// Demande les images envoyées des serveurs, une fois chacune.
fn preparer_images(etat: &Entity<Etat>, cx: &mut App) {
    let voulues: Vec<_> = etat
        .read(cx)
        .serveurs
        .iter()
        .filter_map(|s| match &s.image {
            ImageServeur::Envoyee(id) => Some(id.clone()),
            _ => None,
        })
        .collect();
    Depot::de(etat, cx).update(cx, |depot, cx| {
        for id in voulues {
            depot.image(&id, cx);
        }
    });
    preparer_photos(etat, cx);
}

/// Demande les photos de profil qui manquent et oublie celles que plus personne ne porte.
fn preparer_photos(etat: &Entity<Etat>, cx: &mut App) {
    let voulues: HashSet<_> =
        etat.read(cx).utilisateurs.iter().filter_map(|u| u.photo.clone()).collect();
    etat.update(cx, |etat, cx| {
        let perdues = etat.photos.extract_if(|id, _| !voulues.contains(id));
        for photo in perdues.filter_map(|(_, photo)| photo).collect::<Vec<_>>() {
            photo.liberer(cx);
        }
        let Some(client) = etat.client.clone() else { return };
        for id in voulues {
            if etat.photos.contains_key(&id) {
                continue;
            }
            etat.photos.insert(id.clone(), None);
            let demande = client.fichier(&id);
            cx.spawn(async move |etat, cx| {
                // En cas d'échec le bonhomme reste ; redemandée avec le prochain état complet.
                let Ok(octets) = demande.await else { return };
                let lire = async move { Photo::lire(&octets) };
                let photo = cx.background_executor().spawn(lire).await;
                let _ = etat.update(cx, |etat, cx| {
                    if let Some(place) = etat.photos.get_mut(&id) {
                        *place = photo;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    });
}

/// Le salon ouvert est lu jusqu'au dernier message, si la fenêtre est devant.
pub(crate) fn marquer_lu(etat: &Entity<Etat>, cx: &mut App) {
    let lu = etat.read(cx);
    let Some(salon) = lu.salon_montre().filter(|s| lu.fenetre_active && lu.non_lus(*s) > 0) else {
        return;
    };
    let client = lu.client.clone();
    let Some(dernier) = Depot::de(etat, cx).read(cx).dernier(salon) else { return };
    if let Some(client) = client {
        // Sans réponse, le compteur reviendra avec le prochain état : rien à montrer.
        drop(client.lire(salon, dernier));
    }
    etat.update(cx, |etat, cx| {
        etat.definir_non_lus(salon, 0);
        cx.notify();
    });
}

/// Remplace l'élément de même clé, ou l'ajoute.
fn poser<T, C: PartialEq>(liste: &mut Vec<T>, neuf: T, cle: impl Fn(&T) -> C) {
    let voulue = cle(&neuf);
    match liste.iter_mut().find(|x| cle(x) == voulue) {
        Some(ancien) => *ancien = neuf,
        None => liste.push(neuf),
    }
}

impl Etat {
    pub(crate) fn reel(client: Client) -> Self {
        let ecran = if client.session_gardee() { Ecran::Ouverture } else { Ecran::Connexion };
        Self { client: Some(client), ecran, ..Self::new(IdUtilisateur(0), IdServeur(0)) }
    }

    /// Vide tout et revient à l'écran de connexion.
    pub(crate) fn oublier(&mut self, avis: Option<SharedString>, cx: &mut Context<Self>) {
        self.rendre_touches(cx);
        self.retirer_bulles();
        let (client, fenetre_active) = (self.client.take(), self.fenetre_active);
        let fenetre_visible = self.fenetre_visible;
        let jeux = std::mem::take(&mut self.jeux).nouvelle_session();
        *self = Self {
            client,
            avis,
            fenetre_active,
            fenetre_visible,
            jeux,
            ..Self::new(IdUtilisateur(0), IdServeur(0))
        };
        Depot::oublier(cx);
        crate::ecrans::amis::oublier(cx);
        cx.notify();
    }

    pub(crate) fn deconnecter(&mut self, cx: &mut Context<Self>) {
        if let Some(client) = &self.client {
            // Efface la session même sans réseau.
            drop(client.deconnexion());
        }
        self.oublier(None, cx);
    }

    /// Remplace tout par l'état du serveur, sans quitter l'écran si ce qu'il montre existe encore.
    pub(crate) fn remplir(&mut self, complet: EtatComplet, cx: &mut Context<Self>) {
        self.photos.retain(|_, photo| photo.is_some());
        self.moi = complet.moi;
        self.utilisateurs = complet.utilisateurs;
        self.relations = complet.relations;
        self.serveurs = complet.serveurs;
        self.membres = complet.membres;
        self.salons = complet.salons;
        self.categories = complet.categories;
        self.reglages = complet.reglages;
        self.sons = complet.sons;
        self.autocollants = complet.autocollants;
        self.conversations = complet.conversations;
        self.non_lus = complet
            .lectures
            .iter()
            .filter(|l| l.non_lus > 0)
            .map(|l| (l.salon, l.non_lus))
            .collect();
        self.mentions = complet
            .lectures
            .iter()
            .filter(|l| l.mentions > 0)
            .map(|l| (l.salon, l.mentions))
            .collect();
        self.presents.clear();
        for presence in complet.vocaux {
            self.asseoir(presence);
        }
        self.ranger();
        if self.serveur(self.serveur).is_none() {
            self.serveur = self.serveurs.first().map_or(IdServeur(0), |s| s.id);
        }
        let arrivee = match self.ecran {
            Ecran::Connexion | Ecran::Ouverture => {
                Some(crate::ecrans::suite_inscription(cx).unwrap_or(self.accueil()))
            }
            // Le compte vient d'être créé : place au bonhomme.
            Ecran::Bienvenue(Etape::Compte | Etape::Courriel) => {
                Some(Ecran::Bienvenue(Etape::Couleur))
            }
            _ => None,
        };
        if let Some(ecran) = arrivee {
            if self.ecran != Ecran::Ouverture
                && self.client.as_ref().is_some_and(|c| !c.session_durable())
            {
                self.avis = Some(
                    "Le trousseau de ton système ne répond pas : tu devras te reconnecter à la \
                     prochaine ouverture."
                        .into(),
                );
            }
            // Une seule fois, en arrivant dans l'application : répondre efface la marque.
            let convertie = complet.bonhomme_converti
                && matches!(self.ecran, Ecran::Connexion | Ecran::Ouverture)
                && !matches!(ecran, Ecran::Bienvenue(_));
            self.aller(ecran, cx);
            if convertie {
                self.superposition = Some(Superposition::RefaireBonhomme);
            }
        }
        self.verifier(cx);
        cx.notify();
    }

    /// Un événement qui ne touche pas aux messages.
    fn suivre(&mut self, contenu: ContenuEvenement) {
        use ContenuEvenement as C;
        match contenu {
            C::ConversationOuverte { conversation } => self.ajouter_conversation(conversation),
            C::UtilisateurChange { utilisateur } => self.recevoir_utilisateur(utilisateur),
            C::RelationChangee { relation } => {
                poser(&mut self.relations, relation, |r| r.avec);
                self.ranger();
            }
            C::RelationSupprimee { avec } => {
                self.relations.retain(|r| r.avec != avec);
                self.ranger();
            }
            C::ServeurChange { serveur } => poser(&mut self.serveurs, serveur, |s| s.id),
            C::ServeurRetire { serveur } => self.retirer_serveur(serveur),
            C::MembreChange { membre } => {
                poser(&mut self.membres, membre, |m| (m.serveur, m.utilisateur));
            }
            C::MembreRetire { serveur, utilisateur } if utilisateur == self.moi => {
                self.retirer_serveur(serveur);
            }
            C::MembreRetire { serveur, utilisateur } => {
                self.membres.retain(|m| m.serveur != serveur || m.utilisateur != utilisateur);
                let ici: Vec<_> = self.salons_du(serveur);
                self.presents.retain(|p| p.id != utilisateur || !ici.contains(&p.salon));
            }
            C::SalonChange { salon } => self.ajouter_salon(salon),
            C::CategorieChange { categorie } => {
                self.categories.retain(|c| c.id != categorie.id);
                self.categories.push(categorie);
                self.categories.sort_by_key(|c| c.position);
            }
            C::CategorieSupprimee { categorie, .. } => {
                self.categories.retain(|c| c.id != categorie);
                for salon in self.salons.iter_mut().filter(|s| s.categorie == Some(categorie)) {
                    salon.categorie = None;
                }
            }
            C::ReglageChange { reglage } => {
                self.reglages.retain(|r| r.cible != reglage.cible);
                self.reglages.push(reglage);
            }
            C::SalonSupprime { salon, .. } => self.salons.retain(|s| s.id != salon),
            C::VocalRejoint { presence } | C::VocalChange { presence } => self.asseoir(presence),
            C::VocalQuitte { salon, utilisateur } => {
                self.presents.retain(|p| p.id != utilisateur || p.salon != salon);
                self.depart_vocal(utilisateur);
            }
            C::SonChange { son } => self.ajouter_son(son),
            C::SonSupprime { son, .. } => self.sons.retain(|s| s.id != son),
            C::AutocollantChange { autocollant } => {
                poser(&mut self.autocollants, autocollant, |a| a.id);
            }
            C::AutocollantSupprime { autocollant, .. } => {
                self.autocollants.retain(|a| a.id != autocollant);
            }
            // Traités par `appliquer`.
            C::MessageCree { .. }
            | C::MessageModifie { .. }
            | C::MessageSupprime { .. }
            | C::LectureChangee { .. } => {}
        }
    }

    pub(crate) fn recevoir_utilisateur(&mut self, mut utilisateur: Utilisateur) {
        // Un bonhomme choisi entre-temps et pas encore envoyé reste à l'écran.
        if utilisateur.id == self.moi
            && self.bonhomme_en_route.is_some()
            && let Some(moi) = self.utilisateur(self.moi)
        {
            utilisateur.bonhomme = moi.bonhomme;
        }
        poser(&mut self.utilisateurs, utilisateur, |u| u.id);
    }

    /// Entre dans un serveur créé ou rejoint, sans attendre son événement.
    pub(crate) fn arriver(&mut self, serveur: Serveur, cx: &mut Context<Self>) {
        let id = serveur.id;
        poser(&mut self.serveurs, serveur, |s| s.id);
        self.montrer_serveur(id, cx);
        self.fermer(cx);
    }

    pub(crate) fn ajouter_conversation(&mut self, conversation: ConversationPrivee) {
        poser(&mut self.conversations, conversation, |c| c.salon);
    }

    pub(crate) fn ajouter_salon(&mut self, salon: Salon) {
        poser(&mut self.salons, salon, |s| s.id);
        self.ranger();
    }

    pub(crate) fn ajouter_son(&mut self, son: Son) {
        poser(&mut self.sons, son, |s| s.id);
        self.ranger();
        self.preparer_sons();
    }

    fn salons_du(&self, serveur: IdServeur) -> Vec<IdSalon> {
        self.salons.iter().filter(|s| s.serveur == serveur).map(|s| s.id).collect()
    }

    fn retirer_serveur(&mut self, id: IdServeur) {
        self.serveurs.retain(|s| s.id != id);
        self.membres.retain(|m| m.serveur != id);
        self.salons.retain(|s| s.serveur != id);
        self.sons.retain(|s| s.serveur != id);
        self.autocollants.retain(|a| a.serveur != id);
    }

    /// Une personne n'est que dans un salon vocal à la fois.
    fn asseoir(&mut self, presence: PresenceVocale) {
        let PresenceVocale { salon, utilisateur, depuis, etat } = presence;
        let avant = self.presents.iter().find(|p| p.id == utilisateur && p.salon == salon);
        let present = Present {
            id: utilisateur,
            salon,
            niveau: avant.map_or(0., |p| p.niveau),
            micro_coupe: etat.micro_coupe,
            sourdine: etat.sourdine,
            enceintes: etat.sur_enceintes,
            partage: etat.partage,
            camera: etat.camera,
            depuis,
        };
        poser(&mut self.presents, present, |p| p.id);
    }

    /// Salons et sons dans l'ordre choisi ; amis tirés des relations.
    fn ranger(&mut self) {
        self.salons.sort_by_key(|s| (s.serveur, s.position, s.id));
        self.sons.sort_by_key(|s| (s.serveur, s.position, s.id));
        let amis = self.relations.iter().filter(|r| r.etat == EtatRelation::Ami);
        self.amis = amis.map(|r| r.avec).collect();
    }

    pub(crate) fn definir_non_lus(&mut self, salon: IdSalon, nombre: u32) {
        self.non_lus.retain(|(s, _)| *s != salon);
        if nombre > 0 {
            self.non_lus.push((salon, nombre));
        } else {
            self.definir_mentions(salon, 0);
            self.message_lu(salon);
        }
    }

    /// Le salon d'une conversation privée déjà ouverte.
    pub(crate) fn conversation(&self, avec: IdUtilisateur) -> Option<IdSalon> {
        self.conversations.iter().find(|c| c.avec == avec).map(|c| c.salon)
    }

    /// Quitte ce qui n'existe plus : salon supprimé, serveur perdu, appel coupé.
    fn verifier(&mut self, cx: &mut Context<Self>) {
        // Les conversations privées ont leur vocal.
        let prive = |id: IdSalon| self.conversations.iter().any(|c| c.salon == id);
        if self.vocal.is_some_and(|v| self.salon(v).is_none() && !prive(v)) {
            self.quitter_ligne();
            self.vocal = None;
        }
        let salons = &self.salons;
        let salon_la = |id: IdSalon| salons.iter().any(|s| s.id == id);
        let conversations = &self.conversations;
        self.presents
            .retain(|p| salon_la(p.salon) || conversations.iter().any(|c| c.salon == p.salon));
        self.non_lus.retain(|(s, _)| salon_la(*s) || conversations.iter().any(|c| c.salon == *s));
        let serveurs = &self.serveurs;
        let existe = |ecran: Ecran| match ecran {
            Ecran::Texte(s) | Ecran::Vocal(s) | Ecran::Partage(s, _) => salon_la(s),
            Ecran::ReglagesServeur(id) => serveurs.iter().any(|s| s.id == id),
            _ => true,
        };
        if self.precedent.is_some_and(|e| !existe(e)) {
            self.precedent = None;
        }
        let perdu = !existe(self.ecran);
        let serveur_perdu = self.serveur(self.serveur).is_none();
        if serveur_perdu {
            self.serveur = self.serveurs.first().map_or(IdServeur(0), |s| s.id);
        }
        // L'accueil laisse la place au premier salon texte qui arrive.
        if perdu || (self.ecran == Ecran::Accueil && self.accueil() != Ecran::Accueil) {
            let ouverte = self.superposition;
            let ecran = self.accueil();
            self.aller(ecran, cx);
            if !serveur_perdu {
                self.superposition = ouverte;
            }
        }
        if serveur_perdu
            && matches!(
                self.superposition,
                Some(
                    Superposition::CreerSalon
                        | Superposition::CreerSalonDans(..)
                        | Superposition::ModifierSalon(_)
                        | Superposition::ChoisirPiece(_)
                        | Superposition::NomCategorie(_)
                        | Superposition::Confirmer(_)
                        | Superposition::Inviter
                )
            )
        {
            self.superposition = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, TestAppContext};

    use super::*;

    const MOI: IdUtilisateur = IdUtilisateur(1);
    const ZOE: IdUtilisateur = IdUtilisateur(2);
    const S: IdServeur = IdServeur(1);
    const AUTRE: IdServeur = IdServeur(2);
    const GENERAL: IdSalon = IdSalon(10);
    const CLIPS: IdSalon = IdSalon(11);
    const VOCAL: IdSalon = IdSalon(12);

    fn personne(id: IdUtilisateur, pseudo: &str) -> Utilisateur {
        Utilisateur {
            id,
            pseudo: pseudo.into(),
            description: String::new(),
            bonhomme: Recette::default(),
            photo: None,
            presence: Presence::EnLigne,
            activite: None,
            activite_depuis: None,
            statut: None,
            vu_le: None,
        }
    }

    fn serveur(id: IdServeur, nom: &str) -> Serveur {
        Serveur { id, nom: nom.into(), image: ImageServeur::Canape, ambiance: Ambiance::Cassis }
    }

    fn salon(id: IdSalon, serveur: IdServeur, position: u32, genre: GenreSalon) -> Salon {
        Salon {
            id,
            serveur,
            nom: format!("s{}", id.0),
            genre,
            position,
            categorie: None,
            reserve_a: None,
            places: None,
        }
    }

    fn message(id: i64, salon: IdSalon, auteur: IdUtilisateur, texte: &str) -> Message {
        Message {
            id: IdMessage(id),
            salon,
            auteur,
            texte: texte.into(),
            mentions: Vec::new(),
            reponse_a: None,
            pieces_jointes: Vec::new(),
            gif: None,
            autocollant: None,
            reactions: Vec::new(),
            envoye_le: 1,
            modifie_le: None,
            epingle: false,
            cle: format!("c{id}"),
        }
    }

    fn presence(utilisateur: IdUtilisateur, salon: IdSalon) -> PresenceVocale {
        PresenceVocale { salon, utilisateur, depuis: 1, etat: EtatVocal::default() }
    }

    fn vide() -> EtatComplet {
        EtatComplet {
            bonhomme_converti: false,
            dernier_evenement: 1,
            moi: MOI,
            utilisateurs: vec![personne(MOI, "Moi")],
            relations: Vec::new(),
            serveurs: Vec::new(),
            membres: Vec::new(),
            categories: Vec::new(),
            reglages: Vec::new(),
            salons: Vec::new(),
            conversations: Vec::new(),
            lectures: Vec::new(),
            sons: Vec::new(),
            autocollants: Vec::new(),
            vocaux: Vec::new(),
        }
    }

    fn complet() -> EtatComplet {
        let vocal = GenreSalon::Vocal { decor: Decor::Salon };
        let membre =
            |serveur, utilisateur, role| Membre { serveur, utilisateur, role, arrive_le: 0 };
        EtatComplet {
            utilisateurs: vec![personne(MOI, "Moi"), personne(ZOE, "Zoé")],
            relations: vec![Relation { avec: ZOE, etat: EtatRelation::Ami, depuis: 1 }],
            serveurs: vec![serveur(S, "Un"), serveur(AUTRE, "Deux")],
            membres: vec![
                membre(S, MOI, Role::Proprietaire),
                membre(S, ZOE, Role::Membre),
                membre(AUTRE, MOI, Role::Membre),
            ],
            salons: vec![
                salon(CLIPS, S, 1, GenreSalon::Texte),
                salon(GENERAL, S, 0, GenreSalon::Texte),
                salon(VOCAL, S, 2, vocal),
                salon(IdSalon(20), AUTRE, 0, GenreSalon::Texte),
            ],
            lectures: vec![Lecture { salon: CLIPS, dernier_lu: None, non_lus: 3, mentions: 0 }],
            vocaux: vec![presence(ZOE, VOCAL)],
            ..vide()
        }
    }

    fn rempli(complet: EtatComplet, cx: &mut TestAppContext) -> Entity<Etat> {
        cx.update(|cx| {
            let etat = cx.new(|_| Etat::new(IdUtilisateur(0), IdServeur(0)));
            etat.update(cx, |e, _| e.fenetre_active = true);
            recevoir(&etat, Nouvelle::Etat(Box::new(complet)), cx);
            etat
        })
    }

    fn suivre(etat: &Entity<Etat>, contenu: ContenuEvenement, cx: &mut TestAppContext) {
        cx.update(|cx| recevoir(etat, Nouvelle::Evenement(contenu), cx));
    }

    #[gpui_kit::test]
    fn l_etat_complet_remplit_l_application(cx: &mut TestAppContext) {
        let etat = rempli(complet(), cx);
        etat.read_with(cx, |e, _| {
            assert_eq!(e.ecran, Ecran::Texte(GENERAL), "premier salon dans l'ordre");
            assert_eq!((e.amis.as_slice(), e.non_lus(CLIPS)), (&[ZOE][..], 3));
            assert_eq!(e.presents_dans(VOCAL).count(), 1);
            assert_eq!(e.role(S, MOI), Some(Role::Proprietaire));
        });
        // Un nouvel état ne change pas d'écran.
        etat.update(cx, |e, cx| e.aller(Ecran::Amis, cx));
        cx.update(|cx| recevoir(&etat, Nouvelle::Etat(Box::new(complet())), cx));
        assert_eq!(etat.read_with(cx, |e, _| e.ecran), Ecran::Amis);
    }

    #[gpui_kit::test]
    fn un_bonhomme_converti_se_propose_une_fois(cx: &mut TestAppContext) {
        let converti = || EtatComplet { bonhomme_converti: true, ..complet() };
        let etat = rempli(converti(), cx);
        let refaire = Some(Superposition::RefaireBonhomme);
        assert_eq!(etat.read_with(cx, |e, _| e.superposition), refaire);
        // Fermé, un nouvel état après une coupure ne le repropose pas.
        etat.update(cx, |e, cx| e.fermer(cx));
        cx.update(|cx| recevoir(&etat, Nouvelle::Etat(Box::new(converti())), cx));
        assert_eq!(etat.read_with(cx, |e, _| e.superposition), None);
        let normal = rempli(complet(), cx);
        assert_eq!(normal.read_with(cx, |e, _| e.superposition), None);
    }

    #[gpui_kit::test]
    fn compte_neuf_puis_premier_serveur(cx: &mut TestAppContext) {
        let etat = rempli(vide(), cx);
        assert_eq!(etat.read_with(cx, |e, _| e.ecran), Ecran::Accueil);
        suivre(&etat, ContenuEvenement::ServeurChange { serveur: serveur(S, "Un") }, cx);
        assert_eq!(etat.read_with(cx, |e, _| (e.ecran, e.serveur)), (Ecran::Accueil, S));
        let general = salon(GENERAL, S, 0, GenreSalon::Texte);
        suivre(&etat, ContenuEvenement::SalonChange { salon: general }, cx);
        assert_eq!(etat.read_with(cx, |e, _| e.ecran), Ecran::Texte(GENERAL));
    }

    #[gpui_kit::test]
    fn salon_supprime_pendant_qu_on_le_regarde(cx: &mut TestAppContext) {
        let etat = rempli(complet(), cx);
        etat.update(cx, |e, cx| e.aller(Ecran::Texte(CLIPS), cx));
        suivre(&etat, ContenuEvenement::SalonSupprime { serveur: S, salon: CLIPS }, cx);
        etat.read_with(cx, |e, _| {
            assert_eq!(e.ecran, Ecran::Texte(GENERAL));
            assert!(e.salon(CLIPS).is_none() && e.non_lus(CLIPS) == 0);
        });
        suivre(&etat, ContenuEvenement::SalonSupprime { serveur: S, salon: GENERAL }, cx);
        assert_eq!(etat.read_with(cx, |e, _| e.ecran), Ecran::Accueil);
    }

    #[gpui_kit::test]
    fn vocal_supprime_pendant_l_appel(cx: &mut TestAppContext) {
        let etat = rempli(complet(), cx);
        etat.update(cx, |e, cx| {
            e.vocal = Some(VOCAL);
            e.aller(Ecran::Vocal(VOCAL), cx);
        });
        suivre(&etat, ContenuEvenement::SalonSupprime { serveur: S, salon: VOCAL }, cx);
        etat.read_with(cx, |e, _| {
            assert_eq!((e.ecran, e.vocal), (Ecran::Texte(GENERAL), None));
            assert!(e.presents.is_empty());
        });
    }

    #[gpui_kit::test]
    fn serveur_supprime_ou_exclusion(cx: &mut TestAppContext) {
        for evenement in [
            ContenuEvenement::ServeurRetire { serveur: S },
            ContenuEvenement::MembreRetire { serveur: S, utilisateur: MOI },
        ] {
            let etat = rempli(complet(), cx);
            etat.update(cx, |e, cx| {
                e.aller(Ecran::ReglagesServeur(S), cx);
                e.ouvrir(Superposition::Inviter, cx);
            });
            suivre(&etat, evenement, cx);
            etat.read_with(cx, |e, _| {
                assert_eq!((e.ecran, e.serveur), (Ecran::Texte(IdSalon(20)), AUTRE));
                assert_eq!((e.superposition, e.precedent), (None, None));
                assert!(e.salons_du(S).is_empty() && e.role(S, ZOE).is_none());
            });
        }
    }

    #[gpui_kit::test]
    fn membres_roles_et_presences(cx: &mut TestAppContext) {
        let etat = rempli(complet(), cx);
        let membre =
            Membre { serveur: S, utilisateur: ZOE, role: Role::Administrateur, arrive_le: 0 };
        suivre(&etat, ContenuEvenement::MembreChange { membre }, cx);
        assert_eq!(etat.read_with(cx, |e, _| e.role(S, ZOE)), Some(Role::Administrateur));

        let mut presence = presence(ZOE, VOCAL);
        presence.etat.micro_coupe = true;
        suivre(&etat, ContenuEvenement::VocalChange { presence }, cx);
        etat.read_with(cx, |e, _| {
            assert_eq!(e.presents.len(), 1);
            assert!(e.presents[0].micro_coupe);
        });
        suivre(&etat, ContenuEvenement::MembreRetire { serveur: S, utilisateur: ZOE }, cx);
        etat.read_with(cx, |e, _| {
            assert!(e.role(S, ZOE).is_none() && e.presents.is_empty());
            assert_eq!(e.ecran, Ecran::Texte(GENERAL));
        });
    }

    #[gpui_kit::test]
    fn vocal_rejoint_et_quitte(cx: &mut TestAppContext) {
        let etat = rempli(complet(), cx);
        suivre(&etat, ContenuEvenement::VocalRejoint { presence: presence(MOI, VOCAL) }, cx);
        assert_eq!(etat.read_with(cx, |e, _| e.presents_dans(VOCAL).count()), 2);
        suivre(&etat, ContenuEvenement::VocalQuitte { salon: VOCAL, utilisateur: ZOE }, cx);
        assert_eq!(etat.read_with(cx, |e, _| e.presents_dans(VOCAL).count()), 1);
    }

    #[gpui_kit::test]
    fn relations_utilisateurs_et_conversations(cx: &mut TestAppContext) {
        let etat = rempli(complet(), cx);
        suivre(&etat, ContenuEvenement::RelationSupprimee { avec: ZOE }, cx);
        assert!(etat.read_with(cx, |e, _| e.amis.is_empty() && e.relations.is_empty()));
        let relation = Relation { avec: ZOE, etat: EtatRelation::DemandeRecue, depuis: 1 };
        suivre(&etat, ContenuEvenement::RelationChangee { relation }, cx);
        assert!(etat.read_with(cx, |e, _| e.amis.is_empty() && e.relations.len() == 1));
        let utilisateur = personne(ZOE, "Zoé2");
        suivre(&etat, ContenuEvenement::UtilisateurChange { utilisateur }, cx);
        assert_eq!(
            etat.read_with(cx, |e, _| (e.nom(ZOE), e.utilisateurs.len())),
            ("Zoé2".into(), 2)
        );
        let conversation = ConversationPrivee { salon: IdSalon(30), avec: ZOE };
        suivre(&etat, ContenuEvenement::ConversationOuverte { conversation }, cx);
        assert_eq!(etat.read_with(cx, |e, _| e.conversation(ZOE)), Some(IdSalon(30)));
    }

    #[gpui_kit::test]
    fn salons_renommes_et_ordonnes(cx: &mut TestAppContext) {
        let etat = rempli(complet(), cx);
        for (id, position) in [(GENERAL, 1), (CLIPS, 0)] {
            let salon = salon(id, S, position, GenreSalon::Texte);
            suivre(&etat, ContenuEvenement::SalonChange { salon }, cx);
        }
        let ordre =
            etat.read_with(cx, |e, _| e.salons_de(S, false).map(|s| s.id).collect::<Vec<_>>());
        assert_eq!(ordre, [CLIPS, GENERAL]);
    }

    #[gpui_kit::test]
    fn messages_recus_modifies_supprimes(cx: &mut TestAppContext) {
        let etat = rempli(complet(), cx);
        let depot = cx.update(|cx| Depot::de(&etat, cx));
        depot.update(cx, |d, _| {
            d.fil(GENERAL);
            d.fil(CLIPS);
        });
        let cree = |id, salon, texte| ContenuEvenement::MessageCree {
            message: message(id, salon, ZOE, texte),
        };
        suivre(&etat, cree(2, GENERAL, "deux"), cx);
        suivre(&etat, cree(1, GENERAL, "un"), cx);
        suivre(&etat, cree(2, GENERAL, "deux"), cx);
        suivre(&etat, cree(3, CLIPS, "ailleurs"), cx);
        let textes = |cx: &mut TestAppContext| {
            depot.read_with(cx, |d, _| {
                d.fils[&GENERAL].messages.iter().map(|m| m.texte.clone()).collect::<Vec<_>>()
            })
        };
        assert_eq!(textes(cx), ["un", "deux"], "dans l'ordre, sans doublon");
        etat.read_with(cx, |e, _| {
            assert_eq!((e.non_lus(GENERAL), e.non_lus(CLIPS)), (0, 4), "le salon ouvert est lu");
        });
        let mut change = message(2, GENERAL, ZOE, "DEUX");
        change.reactions = vec![Reaction { symbole: "fire".into(), par: vec![MOI, ZOE] }];
        let gestes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let recus = gestes.clone();
        let _suivi = cx.update(|cx| {
            cx.subscribe(&etat, move |_, ev: &crate::appel::GesteRecu, _| {
                recus.borrow_mut().push((ev.par, ev.geste));
            })
        });
        let modifie = ContenuEvenement::MessageModifie { message: change };
        // Hors vocal, rien ; dans mon salon, l'auteur réagit une fois, et pas à l'écho.
        suivre(&etat, modifie.clone(), cx);
        assert!(gestes.borrow().is_empty());
        let mut plus = message(2, GENERAL, ZOE, "DEUX");
        plus.reactions = vec![
            Reaction { symbole: "fire".into(), par: vec![MOI, ZOE] },
            Reaction { symbole: "heart".into(), par: vec![MOI] },
        ];
        etat.update(cx, |e, _| {
            e.vocal = Some(CLIPS);
            e.presents = vec![crate::etat::Present {
                id: ZOE,
                salon: CLIPS,
                niveau: 0.,
                micro_coupe: false,
                sourdine: false,
                enceintes: false,
                partage: false,
                camera: false,
                depuis: 0,
            }];
        });
        for _ in 0..2 {
            suivre(&etat, ContenuEvenement::MessageModifie { message: plus.clone() }, cx);
        }
        assert_eq!(*gestes.borrow(), [(ZOE, protocole::Geste::Coeur)]);
        suivre(&etat, modifie, cx);
        etat.update(cx, |e, _| {
            e.vocal = None;
            e.presents.clear();
        });
        depot.read_with(cx, |d, _| {
            assert_eq!(d.fils[&GENERAL].messages[1].reactions, [("fire".into(), 2, true)]);
        });
        let retire = ContenuEvenement::MessageSupprime { salon: GENERAL, message: IdMessage(1) };
        suivre(&etat, retire, cx);
        assert_eq!(textes(cx), ["DEUX"]);
        let lecture = Lecture { salon: CLIPS, dernier_lu: None, non_lus: 0, mentions: 0 };
        suivre(&etat, ContenuEvenement::LectureChangee { lecture }, cx);
        assert_eq!(etat.read_with(cx, |e, _| e.non_lus(CLIPS)), 0);
    }

    #[gpui_kit::test]
    fn notifie_seulement_ce_que_je_ne_vois_pas(cx: &mut TestAppContext) {
        use crate::{
            bureau::essais::{BUREAU, cliquer},
            preferences::modifier,
        };
        let etat = rempli(complet(), cx);
        let faux = crate::faux_serveur::FauxServeur::connecte(personne(MOI, "Moi"), |_, _| {
            crate::faux_serveur::refuser(protocole::CodeErreur::Introuvable, "Rien ici.")
        });
        cx.executor().allow_parking();
        let prive = IdSalon(30);
        etat.update(cx, |e, _| {
            e.client = Some(faux.client.clone());
            e.ajouter_conversation(ConversationPrivee { salon: prive, avec: ZOE });
        });
        let recu = |id, salon, texte: &str, mentions: &[IdUtilisateur], cx: &mut TestAppContext| {
            let message = Message { mentions: mentions.into(), ..message(id, salon, ZOE, texte) };
            suivre(&etat, ContenuEvenement::MessageCree { message }, cx);
        };
        let bulles = || BUREAU.with_borrow(|b| b.bulles.clone());
        let active = |oui, cx: &mut TestAppContext| {
            etat.update(cx, |e, _| e.fenetre_active = oui);
        };
        active(true, cx);
        recu(1, GENERAL, "coucou <@1>", &[MOI], cx);
        let serveur = etat.read_with(cx, |e, _| e.salon(CLIPS).unwrap().serveur);
        let mentions = ReglageNotification {
            cible: Cible::Serveur(serveur),
            niveau: Some(NiveauNotification::Mentions),
            silence_jusqu_a: None,
            ignorer_tous: false,
        };
        etat.update(cx, |e, _| e.reglages.push(mentions));
        recu(2, CLIPS, "sans mention", &[], cx);
        assert!(bulles().is_empty(), "sous les yeux, ou sans mention");
        recu(3, CLIPS, "viens **vite** <@1>", &[MOI], cx);
        assert_eq!(bulles(), [["salon-11", "Zoé dans #s11", "viens vite @Moi"]]);
        recu(4, prive, "un", &[], cx);
        recu(5, prive, &"é".repeat(300), &[], cx);
        assert_eq!(bulles().len(), 2, "la suivante remplace la précédente");
        assert_eq!(bulles()[1][1], "Zoé");
        assert_eq!(bulles()[1][2].chars().count(), 201);

        // Lu ici ou sur un autre appareil, elle disparaît.
        let lecture = Lecture { salon: prive, dernier_lu: None, non_lus: 0, mentions: 0 };
        suivre(&etat, ContenuEvenement::LectureChangee { lecture }, cx);
        assert_eq!(bulles().len(), 1);

        // Fenêtre derrière : même le salon ouvert prévient. Les réglages et le statut font taire.
        active(false, cx);
        recu(6, GENERAL, "<@1>", &[MOI], cx);
        assert_eq!(bulles().len(), 2);
        cx.update(|cx| modifier(cx, |p| p.notifier_messages = false));
        recu(7, prive, "chut", &[], cx);
        cx.update(|cx| modifier(cx, |p| (p.notifier_messages, p.notifier_arrivees) = (true, true)));
        etat.update(cx, |e, _| {
            let moi = e.utilisateurs.iter_mut().find(|u| u.id == MOI).unwrap();
            moi.presence = protocole::Presence::NePasDeranger;
        });
        recu(8, prive, "chut", &[], cx);
        assert_eq!(bulles().len(), 2);
        etat.update(cx, |e, _| {
            let moi = e.utilisateurs.iter_mut().find(|u| u.id == MOI).unwrap();
            moi.presence = protocole::Presence::EnLigne;
        });
        suivre(&etat, ContenuEvenement::VocalRejoint { presence: presence(ZOE, VOCAL) }, cx);
        assert_eq!(bulles()[2][1], "Zoé est en vocal");

        // Un clic mène au salon, à la conversation ou au vocal, et ferme ce qui les cacherait.
        etat.update(cx, |e, cx| e.ouvrir(Superposition::CreerSalon, cx));
        for (cle, ecran) in [
            ("salon-11", Ecran::Texte(CLIPS)),
            ("salon-30", Ecran::Prive(ZOE)),
            ("vocal-2", Ecran::Vocal(VOCAL)),
            ("salon-99", Ecran::Vocal(VOCAL)),
        ] {
            cliquer(cle);
            cx.run_until_parked();
            let ici = etat.read_with(cx, |e, _| (e.ecran, e.superposition));
            assert_eq!(ici, (ecran, None), "{cle}");
        }
        assert_eq!(bulles().len(), 1, "suivies, elles disparaissent");
        etat.update(cx, |e, cx| e.oublier(None, cx));
        assert!(bulles().is_empty());
    }

    #[gpui_kit::test]
    fn les_reglages_du_salon_passent_avant_ceux_du_serveur(cx: &mut TestAppContext) {
        use crate::{bureau::essais::BUREAU, sons::essais::joues};
        use NiveauNotification::{Mentions, Rien, Tout};
        use audio::SonApplication::{Mention, Message as Simple};
        let etat = rempli(complet(), cx);
        let faux = crate::faux_serveur::FauxServeur::connecte(personne(MOI, "Moi"), |_, _| {
            crate::faux_serveur::refuser(protocole::CodeErreur::Introuvable, "Rien ici.")
        });
        cx.executor().allow_parking();
        etat.update(cx, |e, _| e.client = Some(faux.client.clone()));
        let serveur = etat.read_with(cx, |e, _| e.salon(CLIPS).unwrap().serveur);
        let regle = |cible, niveau, silence_jusqu_a, ignorer_tous| ReglageNotification {
            cible,
            niveau,
            silence_jusqu_a,
            ignorer_tous,
        };
        let (ici, salon) = (Cible::Serveur(serveur), Cible::Salon(CLIPS));
        let mut id = 0;
        // Pour chaque jeu de réglages : un message simple, un qui m'appelle, un « tous ».
        for (reglages, attendus) in [
            // Sans réglage : les mentions seulement.
            (vec![], [None, Some(Mention), Some(Mention)]),
            (vec![regle(ici, Some(Mentions), None, false)], [None, Some(Mention), Some(Mention)]),
            (vec![regle(ici, Some(Mentions), None, true)], [None, Some(Mention), None]),
            (vec![regle(ici, Some(Tout), None, true)], [Some(Simple), Some(Mention), None]),
            (vec![regle(ici, Some(Rien), None, false)], [None; 3]),
            (
                vec![regle(ici, Some(Rien), None, false), regle(salon, Some(Tout), None, false)],
                [Some(Simple), Some(Mention), Some(Mention)],
            ),
            // Sans avis propre, le salon suit son serveur.
            (
                vec![regle(ici, Some(Mentions), None, false), regle(salon, None, None, false)],
                [None, Some(Mention), Some(Mention)],
            ),
            (vec![regle(ici, None, Some(i64::MAX), false)], [None; 3]),
            (vec![regle(salon, Some(Tout), Some(i64::MAX), false)], [None; 3]),
            // Un silence passé ne compte plus.
            (
                vec![regle(salon, Some(Tout), Some(1), false)],
                [Some(Simple), Some(Mention), Some(Mention)],
            ),
        ] {
            etat.update(cx, |e, _| e.reglages = reglages.clone());
            for (texte, vise, attendu) in [
                ("salut", false, attendus[0]),
                ("salut <@1>", true, attendus[1]),
                ("salut <@tous>", true, attendus[2]),
            ] {
                id += 1;
                joues();
                BUREAU.with_borrow_mut(|b| b.bulles.clear());
                let mentions = if vise { vec![MOI] } else { vec![] };
                let message = Message { mentions, ..message(id, CLIPS, ZOE, texte) };
                suivre(&etat, ContenuEvenement::MessageCree { message }, cx);
                assert_eq!(joues(), Vec::from_iter(attendu), "{texte} : {reglages:?}");
            }
        }
    }

    #[gpui_kit::test]
    fn mon_salon_vocal_s_entend(cx: &mut TestAppContext) {
        use crate::sons::essais::joues;
        use audio::SonApplication::{Arrivee, Depart, Partage};
        let etat = rempli(complet(), cx);
        etat.update(cx, |e, _| e.presents.clear());
        let rejoint = |qui| ContenuEvenement::VocalRejoint { presence: presence(qui, VOCAL) };
        let quitte = |qui| ContenuEvenement::VocalQuitte { salon: VOCAL, utilisateur: qui };
        let partage = || {
            let mut presence = presence(ZOE, VOCAL);
            presence.etat.partage = true;
            ContenuEvenement::VocalChange { presence }
        };
        joues();
        suivre(&etat, rejoint(ZOE), cx);
        suivre(&etat, quitte(ZOE), cx);
        assert!(joues().is_empty(), "je n'y suis pas");
        etat.update(cx, |e, _| e.vocal = Some(VOCAL));
        for contenu in [rejoint(MOI), rejoint(ZOE), partage(), partage(), quitte(ZOE), quitte(MOI)]
        {
            suivre(&etat, contenu, cx);
        }
        assert_eq!(joues(), [Arrivee, Partage, Depart]);
    }

    #[gpui_kit::test]
    fn ecriture_signalee_puis_oubliee(cx: &mut TestAppContext) {
        let etat = rempli(complet(), cx);
        let depot = cx.update(|cx| Depot::de(&etat, cx));
        for utilisateur in [ZOE, MOI] {
            let ecrit = Ephemere::Ecrit { salon: GENERAL, utilisateur };
            cx.update(|cx| recevoir(&etat, Nouvelle::Ephemere(ecrit), cx));
        }
        let combien =
            |cx: &mut TestAppContext| depot.read_with(cx, |d, _| d.ecrivent(GENERAL).count());
        assert_eq!(combien(cx), 1, "jamais soi-même");
        cx.executor().advance_clock(std::time::Duration::from_secs(10));
        cx.run_until_parked();
        assert_eq!(combien(cx), 0);
    }

    #[gpui_kit::test]
    fn session_perdue(cx: &mut TestAppContext) {
        let etat = rempli(complet(), cx);
        cx.update(|cx| recevoir(&etat, Nouvelle::SessionPerdue, cx));
        etat.read_with(cx, |e, _| {
            assert_eq!(e.ecran, Ecran::Connexion);
            assert!(e.serveurs.is_empty() && e.utilisateurs.is_empty() && e.avis.is_some());
        });
    }
}
