//! Le contenu des salons et ce qu'on en fait, sans rien dessiner.

use std::{
    collections::HashMap,
    hash::{BuildHasher, Hasher, RandomState},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use client_reseau::{Client, Echec};
use gpui_kit::{
    App, AppContext as _, Context, Entity, EntityId, Global, Image, ImageSource, SharedString, Task,
};
use protocole::{
    Autocollant, EnvoiMessage, Gif, Horodatage, IdAutocollant, IdFichier, IdMessage, IdSalon,
    IdUtilisateur, PieceJointe, limites::PIECE_JOINTE_MAX_OCTETS,
};

use super::klipy::Klipy;
pub use crate::composants::Envoi;
use crate::{
    dates,
    etat::Etat,
    markdown::{Bloc, analyser},
    photos,
    preferences::modifier,
};

/// Identifiants des messages écrits ici, au-delà de ceux des exemples.
const PREMIER_ENVOI: i64 = 1000;
/// Messages demandés à la fois.
const PAGE: u32 = 50;
/// Une rangée du panneau.
pub(super) const GIFS_RECENTS: usize = 4;
/// Sans nouvelle frappe, on considère que la personne n'écrit plus.
const ECRITURE: Duration = Duration::from_secs(6);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Genre {
    /// GIF compris.
    Image,
    Video,
    Autocollant,
    Fichier,
}

#[derive(Clone)]
pub struct Piece {
    pub nom: SharedString,
    pub genre: Genre,
    pub source: Option<ImageSource>,
    /// Fichier choisi sur ce PC.
    pub chemin: Option<PathBuf>,
    /// Image collée : rien n'est sur le disque.
    pub image: Option<Arc<Image>>,
    /// Déjà sur le serveur.
    pub fichier: Option<IdFichier>,
    pub octets: u64,
    /// 0 si inconnues.
    pub largeur: u32,
    pub hauteur: u32,
    pub duree_ms: u32,
}

/// D'après l'extension, pour l'aperçu. Le serveur constatera le vrai type.
pub fn genre(nom: &str) -> Genre {
    let extension = nom.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => Genre::Image,
        "mp4" | "webm" | "mkv" | "mov" | "avi" => Genre::Video,
        _ => Genre::Fichier,
    }
}

impl Piece {
    /// Lit la taille du fichier. L'erreur dit ce qui s'est passé.
    pub fn depuis(chemin: PathBuf) -> Result<Self, SharedString> {
        let nom: String =
            chemin.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let donnees = std::fs::metadata(&chemin)
            .ok()
            .filter(std::fs::Metadata::is_file)
            .ok_or_else(|| format!("Impossible de lire « {nom} ». Choisis un autre fichier."))?;
        if donnees.len() > PIECE_JOINTE_MAX_OCTETS {
            return Err(format!("« {nom} » dépasse 25 Mo. Choisis un fichier plus petit.").into());
        }
        let genre = genre(&nom);
        Ok(Self {
            source: None,
            nom: nom.into(),
            genre,
            chemin: Some(chemin),
            image: None,
            fichier: None,
            octets: donnees.len(),
            largeur: 0,
            hauteur: 0,
            duree_ms: 0,
        })
    }

    pub(super) fn recue(piece: PieceJointe) -> Self {
        Self {
            nom: piece.nom.into(),
            // Une vidéo se télécharge : elle n'a pas encore de vignette.
            genre: match piece.type_mime.as_str() {
                "image/png" | "image/jpeg" | "image/gif" | "image/webp" => Genre::Image,
                _ => Genre::Fichier,
            },
            source: None,
            chemin: None,
            image: None,
            fichier: Some(piece.fichier),
            octets: piece.octets,
            largeur: piece.largeur.unwrap_or(0),
            hauteur: piece.hauteur.unwrap_or(0),
            duree_ms: piece.duree_ms.unwrap_or(0),
        }
    }

    pub(crate) fn autocollant(nom: &str, fichier: &IdFichier, (l, h): (u32, u32)) -> Self {
        Self {
            nom: SharedString::new(nom),
            genre: Genre::Autocollant,
            source: None,
            chemin: None,
            image: None,
            fichier: Some(fichier.clone()),
            octets: 0,
            largeur: l,
            hauteur: h,
            duree_ms: 0,
        }
    }
}

/// Ce que dit un message, en une ligne, pour une notification.
pub(crate) fn extrait(
    message: &protocole::Message,
    moi: IdUtilisateur,
    nom: impl Fn(IdUtilisateur) -> Option<String>,
) -> String {
    // Les espaces fines posent la mention dans un fil ; un bureau les montrerait en trop.
    Message::recu(message.clone(), moi).extrait(nom).replace('\u{2009}', "")
}

/// « 18 Ko », « 2,3 Mo ».
pub fn taille(octets: u64) -> String {
    match octets {
        0..1024 => format!("{octets} o"),
        1024..1_048_576 => format!("{} Ko", octets / 1024),
        _ => format!("{:.1} Mo", octets as f64 / 1_048_576.).replace('.', ","),
    }
}

/// Réduit à la largeur disponible, sans agrandir ni déformer.
pub fn ajuster(largeur: u32, hauteur: u32, place: f32) -> (u32, u32) {
    let (l, h) =
        if largeur == 0 || hauteur == 0 { (576., 324.) } else { (largeur as f32, hauteur as f32) };
    let echelle = (place.min(576.) / l).min(324. / h).min(1.);
    ((l * echelle).round() as u32, (h * echelle).round() as u32)
}

#[derive(Clone)]
pub struct Message {
    /// Celui du serveur ; négatif tant que le message n'est pas parti.
    pub id: i64,
    pub auteur: IdUtilisateur,
    jour: SharedString,
    pub heure: SharedString,
    /// 0 pour un exemple.
    envoye_le: Horodatage,
    /// Relie un message envoyé à la réponse du serveur.
    cle: String,
    pub texte: String,
    /// Analysé une fois, au premier affichage et après chaque modification.
    pub blocs: Option<Rc<[Bloc]>>,
    pub reponse_a: Option<i64>,
    pub pieces: Vec<Piece>,
    pub gif: Option<Gif>,
    /// Celui à envoyer ; reçu, il n'est plus que dans `pieces`.
    autocollant: Option<IdAutocollant>,
    /// Icône, nombre, la mienne.
    pub reactions: Vec<(SharedString, u32, bool)>,
    /// Qui a réagi, par symbole ; la mienne n'y est pas, voir `reactions`.
    pub qui: HashMap<SharedString, Vec<IdUtilisateur>>,
    pub envoi: Envoi,
    /// Pourquoi l'envoi a échoué.
    pub refus: Option<SharedString>,
    /// Échec faute de réponse du serveur : repart au retour du réseau.
    pub sans_reseau: bool,
    pub modifie: bool,
    /// 0 si inconnu.
    pub modifie_le: Horodatage,
    pub epingle: bool,
    /// Le serveur me compte parmi les personnes appelées.
    pub cite: bool,
}

impl Message {
    pub fn new(
        id: i64,
        auteur: IdUtilisateur,
        jour: impl Into<SharedString>,
        heure: impl Into<SharedString>,
        texte: &str,
    ) -> Self {
        Self {
            id,
            auteur,
            jour: jour.into(),
            heure: heure.into(),
            envoye_le: 0,
            cle: String::new(),
            texte: texte.into(),
            blocs: None,
            reponse_a: None,
            pieces: Vec::new(),
            gif: None,
            autocollant: None,
            reactions: Vec::new(),
            qui: HashMap::new(),
            modifie_le: 0,
            envoi: Envoi::Recu,
            refus: None,
            sans_reseau: false,
            modifie: false,
            epingle: false,
            cite: false,
        }
    }

    pub fn attend_le_reseau(&self) -> bool {
        self.envoi == Envoi::Echec && self.sans_reseau
    }

    pub fn recu(message: protocole::Message, moi: IdUtilisateur) -> Self {
        let mut m = Self::new(
            message.id.0,
            message.auteur,
            "",
            dates::heure(message.envoye_le),
            &message.texte,
        );
        m.envoye_le = message.envoye_le;
        m.cle = message.cle;
        m.reponse_a = message.reponse_a.map(|r| r.0);
        m.pieces = message.pieces_jointes.into_iter().map(Piece::recue).collect();
        if let Some(a) = message.autocollant {
            m.pieces.push(Piece::autocollant(&a.nom, &a.fichier, (a.largeur, a.hauteur)));
        }
        m.gif = message.gif;
        m.qui = message
            .reactions
            .iter()
            .map(|r| {
                let autres = r.par.iter().copied().filter(|q| *q != moi).collect();
                (r.symbole.clone().into(), autres)
            })
            .collect();
        m.reactions = message
            .reactions
            .into_iter()
            .map(|r| (r.symbole.into(), r.par.len() as u32, r.par.contains(&moi)))
            .collect();
        m.modifie = message.modifie_le.is_some();
        m.modifie_le = message.modifie_le.unwrap_or(0);
        m.epingle = message.epingle;
        m.cite = message.mentions.contains(&moi);
        m
    }

    /// « Aujourd'hui », « Hier », « lundi 3 mars ».
    pub fn jour(&self) -> SharedString {
        if self.envoye_le == 0 { self.jour.clone() } else { dates::jour(self.envoye_le).into() }
    }

    /// Envoi en millisecondes, 0 pour un exemple.
    pub fn envoye_le(&self) -> Horodatage {
        self.envoye_le
    }

    pub fn jour_exemple(mut self, jour: &'static str) -> Self {
        self.jour = jour.into();
        self
    }

    /// Minute d'envoi, pour regrouper les messages qui se suivent.
    fn minute(&self) -> Option<i64> {
        if self.envoye_le != 0 {
            return Some(self.envoye_le / 60_000);
        }
        let (h, m) = self.heure.split_once(':')?;
        Some(h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()?)
    }

    /// Vrai si ce message se colle au précédent : même personne, moins de 5 minutes, sans citation.
    pub fn suit(&self, avant: &Self) -> bool {
        self.auteur == avant.auteur
            && self.reponse_a.is_none()
            && avant.envoi == Envoi::Recu
            && self.jour() == avant.jour()
            && self
                .minute()
                .zip(avant.minute())
                .is_some_and(|(ici, la)| (0..5).contains(&(ici - la)))
    }

    /// Le texte complet, en une ligne, sans ce qui est caché.
    fn en_clair(&self, nom: impl Fn(IdUtilisateur) -> Option<String>) -> String {
        analyser(&self.texte, nom)
            .iter()
            .map(|bloc| match bloc {
                Bloc::Paragraphe(t) | Bloc::Citation(t) | Bloc::Element { texte: t, .. } => {
                    let mut ligne = t.contenu.clone();
                    for (plage, _) in t.marques.iter().rev().filter(|(_, m)| m.masque) {
                        ligne.replace_range(plage.clone(), "(texte masqué)");
                    }
                    ligne
                }
                Bloc::Code(code) => code.clone(),
            })
            .collect::<Vec<_>>()
            .join(" ")
            .replace('\n', " ")
    }

    /// Ajoute ou retire ma réaction.
    pub fn reagir(&mut self, icone: &str) {
        match self.reactions.iter().position(|r| r.0 == icone) {
            None => self.reactions.push((icone.to_string().into(), 1, true)),
            Some(i) => {
                let (_, nombre, mienne) = &mut self.reactions[i];
                *nombre = if *mienne { *nombre - 1 } else { *nombre + 1 };
                *mienne = !*mienne;
                if *nombre == 0 {
                    self.reactions.remove(i);
                }
            }
        }
    }

    /// Une ligne pour une citation, un résultat de recherche ou un message épinglé.
    pub fn extrait(&self, nom: impl Fn(IdUtilisateur) -> Option<String>) -> String {
        match (self.texte.is_empty(), self.pieces.first()) {
            // Sans les signes du Markdown, et les mentions avec leur pseudo.
            (false, _) => self.en_clair(nom),
            (true, Some(p)) if p.genre == Genre::Autocollant => format!("Autocollant {}", p.nom),
            (true, Some(p)) => p.nom.to_string(),
            (true, None) => match &self.gif {
                Some(gif) if !gif.description.is_empty() => format!("GIF, {}", gif.description),
                Some(_) => "GIF".into(),
                None => String::new(),
            },
        }
    }

    /// Recherche sans tenir compte de la casse, dans le texte et les noms de fichiers.
    pub fn contient(&self, mot: &str) -> bool {
        let mot = mot.to_lowercase();
        self.texte.to_lowercase().contains(&mot)
            || self.pieces.iter().any(|p| p.nom.to_lowercase().contains(&mot))
            || self.gif.iter().any(|g| g.description.to_lowercase().contains(&mot))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Charge {
    #[default]
    Pret,
    /// Rien de lu, ou à relire après une resynchronisation.
    Absent,
    EnCours,
    Echec,
}

/// Ce qui part avec le texte.
#[derive(Default)]
pub struct Joint {
    pub reponse_a: Option<i64>,
    pub pieces: Vec<Piece>,
    pub gif: Option<Gif>,
    pub autocollant: Option<Autocollant>,
}

/// Un salon : ses messages et ce que j'y préparais.
#[derive(Default)]
pub struct Fil {
    pub messages: Vec<Message>,
    pub charge: Charge,
    pub brouillon: String,
    /// Pièces pas encore envoyées.
    pub pieces: Vec<Piece>,
    /// Le serveur a des messages plus anciens.
    pub reste_avant: bool,
    pub(super) remonte: bool,
    /// Qui écrit ; la tâche oublie la personne après un silence.
    pub(super) ecrivent: Vec<(IdUtilisateur, Task<()>)>,
}

impl Fil {
    /// Où ranger ce message : par identifiant, avant ceux qui ne sont pas partis.
    fn place(&self, id: i64) -> usize {
        self.messages.iter().position(|m| m.id < 0 || m.id > id).unwrap_or(self.messages.len())
    }
}

/// Les messages épinglés d'un salon, une fois demandés.
pub struct Epingles {
    /// Rien tant qu'ils chargent ; sinon la liste, ou pourquoi elle manque.
    pub recus: Option<Result<Vec<Message>, SharedString>>,
    _demande: Task<()>,
}

/// Survit au changement de salon, qui recrée la vue.
pub struct Depot {
    pub fils: HashMap<IdSalon, Fil>,
    pub gifs: Vec<Piece>,
    pub autocollants: Vec<Piece>,
    suivant: i64,
    /// Absent : données d'exemple.
    pub(super) client: Option<Client>,
    pub(super) klipy: Klipy,
    /// Images reçues ; vide pendant le téléchargement ou après un échec.
    images: HashMap<IdFichier, Option<ImageSource>>,
    pub epingles: HashMap<IdSalon, Epingles>,
    /// Message à montrer à l'ouverture de son salon.
    pub cible: Option<(IdSalon, i64)>,
    /// Recherches récentes, la dernière d'abord. En mémoire seulement.
    pub recentes: Vec<String>,
}

struct Courant(EntityId, Entity<Depot>);

impl Global for Courant {}

impl Depot {
    /// Le dépôt de cet état commun. Sans serveur, créé avec les exemples la première fois.
    pub fn de(etat: &Entity<Etat>, cx: &mut App) -> Entity<Self> {
        if let Some(courant) = cx.try_global::<Courant>()
            && courant.0 == etat.entity_id()
        {
            return courant.1.clone();
        }
        let lu = etat.read(cx);
        let client = lu.client.clone();
        // Les essais du suivi n'ont ni client ni exemple.
        let exemple = client.is_none() && lu.moi != IdUtilisateur(0);
        let depot = cx.new(|_| Self {
            fils: if exemple { super::exemple::fils() } else { HashMap::new() },
            gifs: if exemple { super::exemple::gifs() } else { Vec::new() },
            autocollants: if exemple { super::exemple::autocollants() } else { Vec::new() },
            suivant: PREMIER_ENVOI,
            client,
            klipy: Klipy::default(),
            images: HashMap::new(),
            epingles: HashMap::new(),
            cible: None,
            recentes: if exemple {
                vec!["virage".into(), "raclette samedi".into()]
            } else {
                Vec::new()
            },
        });
        cx.set_global(Courant(etat.entity_id(), depot.clone()));
        depot
    }

    /// Changement de compte : plus rien de l'ancien.
    pub fn oublier(cx: &mut App) {
        if cx.has_global::<Courant>() {
            cx.remove_global::<Courant>();
        }
    }

    pub fn fil(&mut self, salon: IdSalon) -> &mut Fil {
        let charge = if self.client.is_some() { Charge::Absent } else { Charge::Pret };
        self.fils.entry(salon).or_insert_with(|| Fil { charge, ..Fil::default() })
    }

    pub fn message(&mut self, salon: IdSalon, id: i64) -> Option<&mut Message> {
        self.fil(salon).messages.iter_mut().find(|m| m.id == id)
    }

    /// Le dernier message du serveur dans ce salon.
    pub fn dernier(&self, salon: IdSalon) -> Option<IdMessage> {
        let fil = self.fils.get(&salon).filter(|f| f.charge == Charge::Pret)?;
        fil.messages.iter().rev().find(|m| m.id > 0).map(|m| IdMessage(m.id))
    }

    /// Le symbole qui vient de gagner une personne, si le message était déjà chargé.
    pub(crate) fn reaction_ajoutee(&self, message: &protocole::Message) -> Option<String> {
        let avant =
            self.fils.get(&message.salon)?.messages.iter().find(|m| m.id == message.id.0)?;
        let nombre = |s: &str| avant.reactions.iter().find(|r| r.0 == s).map_or(0, |r| r.1);
        message
            .reactions
            .iter()
            .find(|r| r.par.len() as u32 > nombre(&r.symbole))
            .map(|r| r.symbole.clone())
    }

    pub fn ecrit_quelque_part(&self, qui: IdUtilisateur) -> bool {
        self.fils.values().any(|f| f.ecrivent.iter().any(|(q, _)| *q == qui))
    }

    pub fn ecrivent(&self, salon: IdSalon) -> impl Iterator<Item = IdUtilisateur> {
        self.fils.get(&salon).into_iter().flat_map(|f| &f.ecrivent).map(|(qui, _)| *qui)
    }

    /// Ajoute mon message, en cours d'envoi.
    pub fn envoyer(
        &mut self,
        salon: IdSalon,
        moi: IdUtilisateur,
        texte: &str,
        Joint { reponse_a, mut pieces, gif, autocollant }: Joint,
        cx: &mut Context<Self>,
    ) -> i64 {
        self.suivant += 1;
        // Un GIF envoyé rejoint mes GIF récents.
        for piece in pieces.iter().filter(|p| p.nom.to_lowercase().ends_with(".gif")) {
            self.gifs.retain(|g| g.nom != piece.nom);
            self.gifs.insert(0, piece.clone());
        }
        if let Some(gif) = &gif {
            // Seulement l'adresse : les règles de KLIPY interdisent de garder l'image.
            modifier(cx, |p| {
                p.gifs_recents.retain(|g| g.adresse != gif.adresse);
                p.gifs_recents.insert(0, gif.clone());
                p.gifs_recents.truncate(GIFS_RECENTS);
            });
        }
        if let Some(a) = &autocollant {
            pieces.push(Piece::autocollant(&a.nom, &a.fichier, (a.largeur, a.hauteur)));
        }
        let reel = self.client.is_some();
        let id = if reel { -self.suivant } else { self.suivant };
        let mut message = Message::new(id, moi, "Aujourd'hui", "21:03", texte);
        if reel {
            message.envoye_le = dates::maintenant();
            message.heure = dates::heure(message.envoye_le).into();
            message.cle = cle();
        }
        (message.reponse_a, message.pieces, message.envoi) = (reponse_a, pieces, Envoi::EnCours);
        message.gif = gif;
        message.autocollant = autocollant.map(|a| a.id);
        self.fil(salon).messages.push(message);
        self.expedier(salon, id, moi, cx);
        cx.notify();
        id
    }

    pub fn analyser(message: &mut Message, nom: impl Fn(IdUtilisateur) -> Option<String>) {
        if message.blocs.is_none() {
            message.blocs = Some(analyser(&message.texte, nom).into());
        }
    }

    /// Envoie les pièces puis le message. Après un échec, un nouvel essai garde la même clé et ne
    /// renvoie que les pièces qui manquent.
    pub fn expedier(
        &mut self,
        salon: IdSalon,
        id: i64,
        moi: IdUtilisateur,
        cx: &mut Context<Self>,
    ) {
        self.envoi(salon, id, moi, cx).detach();
    }

    /// Le réseau revient : ce qui n'a pas pu partir repart, un à la fois pour garder l'ordre.
    pub fn reprendre(&mut self, moi: IdUtilisateur, cx: &mut Context<Self>) {
        let attendent = self.sans_reseau();
        if attendent.is_empty() {
            return;
        }
        cx.spawn(async move |depot, cx| {
            for (salon, id) in attendent {
                // Supprimé ou renvoyé à la main entre-temps.
                let envoi = depot.update(cx, |d, cx| {
                    let attend = d.message(salon, id).is_some_and(|m| m.attend_le_reseau());
                    attend.then(|| d.envoi(salon, id, moi, cx))
                });
                match envoi {
                    Ok(Some(envoi)) => envoi.await,
                    Ok(None) => {}
                    Err(_) => return,
                }
            }
        })
        .detach();
    }

    fn sans_reseau(&self) -> Vec<(IdSalon, i64)> {
        let de = |(salon, fil): (&IdSalon, &Fil)| {
            let attendent = fil.messages.iter().filter(|m| m.attend_le_reseau());
            attendent.map(|m| (*salon, m.id)).collect::<Vec<_>>()
        };
        self.fils.iter().flat_map(de).collect()
    }

    fn envoi(
        &mut self,
        salon: IdSalon,
        id: i64,
        moi: IdUtilisateur,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let Some(client) = self.client.clone() else { return Task::ready(()) };
        let Some(message) = self.message(salon, id) else { return Task::ready(()) };
        (message.envoi, message.refus, message.sans_reseau) = (Envoi::EnCours, None, false);
        let message = message.clone();
        cx.spawn(async move |depot, cx| {
            let reseau = |echec: Echec| {
                let sans_reponse = echec.code.is_none();
                (echec, sans_reponse)
            };
            let envoi = async {
                let mut pieces_jointes = Vec::with_capacity(message.pieces.len());
                let pieces = message.pieces.iter().enumerate();
                for (rang, piece) in pieces.filter(|(_, p)| p.genre != Genre::Autocollant) {
                    let fichier = match &piece.fichier {
                        Some(fichier) => fichier.clone(),
                        None => {
                            let lire = lire(piece);
                            let lu = cx.background_executor().spawn(lire).await;
                            // Un fichier illisible le restera au retour du réseau.
                            let octets = lu.map_err(|echec| (echec, false))?;
                            let recue =
                                client.envoyer_fichier(&piece.nom, octets).await.map_err(reseau)?;
                            let fichier = recue.fichier.clone();
                            let _ = depot.update(cx, |d, _| {
                                if let Some(m) = d.message(salon, id)
                                    && let Some(p) = m.pieces.get_mut(rang)
                                {
                                    p.fichier = Some(recue.fichier);
                                }
                            });
                            fichier
                        }
                    };
                    pieces_jointes.push(fichier);
                }
                let demande = EnvoiMessage {
                    cle: message.cle.clone(),
                    texte: message.texte.clone(),
                    reponse_a: message.reponse_a.map(IdMessage),
                    pieces_jointes,
                    gif: message.gif.clone(),
                    autocollant: message.autocollant,
                };
                client.envoyer_message(salon, demande).await.map_err(reseau)
            };
            let reponse: Result<_, (Echec, bool)> = envoi.await;
            let _ = depot.update(cx, |d, cx| match reponse {
                Ok(message) => d.recevoir(message, moi, cx),
                Err((echec, sans_reseau)) => {
                    if let Some(m) = d.message(salon, id) {
                        (m.envoi, m.refus) = (Envoi::Echec, Some(echec.message.into()));
                        m.sans_reseau = sans_reseau;
                        cx.notify();
                    }
                }
            });
        })
    }

    /// Un nouveau message, ou la réponse à un des miens.
    pub fn recevoir(
        &mut self,
        message: protocole::Message,
        moi: IdUtilisateur,
        cx: &mut Context<Self>,
    ) {
        // Un salon jamais ouvert lira sa page en s'ouvrant.
        let Some(fil) = self.fils.get_mut(&message.salon) else { return };
        fil.ecrivent.retain(|(qui, _)| *qui != message.auteur);
        let neuf = Message::recu(message, moi);
        let connu = fil
            .messages
            .iter()
            .position(|m| m.id == neuf.id || (m.id < 0 && m.auteur == moi && m.cle == neuf.cle));
        match connu {
            Some(rang) => {
                let ancien = fil.messages.remove(rang);
                fil.messages.retain(|m| m.id != neuf.id);
                Self::remplacer(fil, neuf, &ancien);
            }
            None => {
                let place = fil.place(neuf.id);
                fil.messages.insert(place, neuf);
            }
        }
        cx.notify();
    }

    fn remplacer(fil: &mut Fil, mut neuf: Message, ancien: &Message) {
        // Mon image reste celle de ce PC : pas de téléchargement ni de clignotement.
        for (n, a) in neuf.pieces.iter_mut().zip(&ancien.pieces) {
            (n.source, n.chemin, n.image) = (a.source.clone(), a.chemin.clone(), a.image.clone());
        }
        let place = fil.place(neuf.id);
        fil.messages.insert(place, neuf);
    }

    pub fn modifier(
        &mut self,
        message: protocole::Message,
        moi: IdUtilisateur,
        cx: &mut Context<Self>,
    ) {
        self.suivre_epingle(&message, moi, cx);
        let connu = |f: &Fil| f.messages.iter().any(|m| m.id == message.id.0);
        // Pas chargé : la page le rendra à jour.
        if self.fils.get(&message.salon).is_some_and(connu) {
            self.recevoir(message, moi, cx);
        }
    }

    pub fn lire_epingles(&mut self, salon: IdSalon, moi: IdUtilisateur, cx: &mut Context<Self>) {
        let Some(client) = &self.client else { return };
        let demande = client.epingles(salon);
        let _demande = cx.spawn(async move |depot, cx| {
            let page = demande.await;
            let recus = page
                .map(|p| p.messages.into_iter().map(|m| Message::recu(m, moi)).collect())
                .map_err(|echec| echec.message.into());
            let _ = depot.update(cx, |d, cx| {
                if let Some(epingles) = d.epingles.get_mut(&salon) {
                    epingles.recus = Some(recus);
                }
                cx.notify();
            });
        });
        self.epingles.insert(salon, Epingles { recus: None, _demande });
    }

    /// Même pour un message trop ancien pour être dans le fil.
    fn suivre_epingle(
        &mut self,
        message: &protocole::Message,
        moi: IdUtilisateur,
        cx: &mut Context<Self>,
    ) {
        let Some(epingles) = self.epingles.get_mut(&message.salon) else { return };
        match &mut epingles.recus {
            Some(Ok(liste)) => {
                liste.retain(|m| m.id != message.id.0);
                if message.epingle {
                    let place = liste.partition_point(|m| m.id < message.id.0);
                    liste.insert(place, Message::recu(message.clone(), moi));
                }
                cx.notify();
            }
            // La réponse en route date peut-être d'avant.
            None => self.lire_epingles(message.salon, moi, cx),
            Some(Err(_)) => {}
        }
    }

    pub fn retirer(&mut self, salon: IdSalon, id: i64, cx: &mut Context<Self>) {
        if let Some(Epingles { recus: Some(Ok(liste)), .. }) = self.epingles.get_mut(&salon) {
            liste.retain(|m| m.id != id);
            cx.notify();
        }
        if let Some(fil) = self.fils.get_mut(&salon) {
            fil.messages.retain(|m| m.id != id);
            cx.notify();
        }
    }

    pub fn oublier_blocs(&mut self) {
        for m in self.fils.values_mut().flat_map(|f| &mut f.messages) {
            m.blocs = None;
        }
    }

    /// Des messages ont pu manquer : chaque salon se relit quand on l'ouvre.
    pub fn tout_relire(&mut self, cx: &mut Context<Self>) {
        if self.client.is_some() {
            for fil in self.fils.values_mut() {
                (fil.charge, fil.remonte) = (Charge::Absent, false);
                fil.ecrivent.clear();
            }
            self.images.retain(|_, image| image.is_some());
            self.epingles.clear();
            cx.notify();
        }
    }

    pub fn ecrit(&mut self, salon: IdSalon, qui: IdUtilisateur, cx: &mut Context<Self>) {
        let oubli = cx.spawn(async move |depot, cx| {
            cx.background_executor().timer(ECRITURE).await;
            let _ = depot.update(cx, |d, cx| {
                d.fil(salon).ecrivent.retain(|(q, _)| *q != qui);
                cx.notify();
            });
        });
        let fil = self.fil(salon);
        fil.ecrivent.retain(|(q, _)| *q != qui);
        fil.ecrivent.push((qui, oubli));
        cx.notify();
    }

    /// Lit le salon s'il ne l'a jamais été, ou s'il faut le relire.
    pub fn preparer(&mut self, salon: IdSalon, moi: IdUtilisateur, cx: &mut Context<Self>) {
        if self.client.is_some() && self.fil(salon).charge == Charge::Absent {
            self.charger(salon, moi, cx);
        }
    }

    /// Date et début du dernier message, pour la liste des conversations.
    pub fn apercu(&self, salon: IdSalon, moi: IdUtilisateur) -> Option<(Horodatage, SharedString)> {
        let m = self.fils.get(&salon)?.messages.last()?;
        let texte = match (m.texte.lines().next(), m.pieces.first()) {
            (Some(ligne), _) if !ligne.is_empty() => ligne.to_string().into(),
            _ if m.gif.is_some() && m.auteur == moi => "Tu as envoyé un GIF".into(),
            _ if m.gif.is_some() => "GIF reçu".into(),
            (_, Some(p)) if p.genre == Genre::Autocollant => match m.auteur == moi {
                true => "Tu as envoyé un autocollant".into(),
                false => "Autocollant reçu".into(),
            },
            (_, Some(_)) if m.auteur == moi => "Tu as envoyé un fichier".into(),
            _ => "Fichier reçu".into(),
        };
        Some((m.envoye_le, texte))
    }

    /// Lit les derniers messages. Ceux déjà affichés restent jusqu'à la réponse.
    pub fn charger(&mut self, salon: IdSalon, moi: IdUtilisateur, cx: &mut Context<Self>) {
        let Some(client) = &self.client else { return };
        let demande = client.messages(salon, None, PAGE);
        self.fil(salon).charge = Charge::EnCours;
        cx.notify();
        cx.spawn(async move |depot, cx| {
            let page = demande.await;
            let _ = depot.update(cx, |d, cx| {
                let fil = d.fil(salon);
                match page {
                    Ok(page) => {
                        fil.reste_avant = page.reste_avant;
                        let fin = page.messages.last().map_or(0, |m| m.id.0);
                        // Gardés : ceux arrivés pendant la lecture, et les miens pas encore partis.
                        let suite = std::mem::take(&mut fil.messages).into_iter();
                        let suite = suite.filter(|m| m.id < 0 || m.id > fin);
                        let page = page.messages.into_iter().map(|m| Message::recu(m, moi));
                        fil.messages = page.chain(suite).collect();
                        fil.charge = Charge::Pret;
                    }
                    Err(_) if !fil.messages.is_empty() => fil.charge = Charge::Pret,
                    Err(_) => fil.charge = Charge::Echec,
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Lit la page d'avant, une seule fois à la fois.
    pub fn remonter(&mut self, salon: IdSalon, moi: IdUtilisateur, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else { return };
        let fil = self.fil(salon);
        let premier = fil.messages.iter().map(|m| m.id).find(|id| *id > 0);
        let Some(premier) = premier else { return };
        if !fil.reste_avant || fil.remonte || fil.charge != Charge::Pret {
            return;
        }
        fil.remonte = true;
        let demande = client.messages(salon, Some(IdMessage(premier)), PAGE);
        cx.spawn(async move |depot, cx| {
            let page = demande.await;
            let _ = depot.update(cx, |d, cx| {
                let fil = d.fil(salon);
                // Une relecture a tout remplacé entre-temps.
                if !std::mem::take(&mut fil.remonte) {
                    return;
                }
                // En cas d'échec, remonter encore réessaie.
                if let Ok(page) = page {
                    fil.reste_avant = page.reste_avant && !page.messages.is_empty();
                    let page = page.messages.into_iter().map(|m| Message::recu(m, moi));
                    let page: Vec<_> = page.filter(|m| m.id < premier).collect();
                    fil.messages.splice(..0, page);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// L'image d'un serveur, demandée au premier appel. Rien tant qu'elle n'est pas là.
    pub fn image(&mut self, id: &IdFichier, cx: &mut Context<Self>) -> Option<ImageSource> {
        if let Some(image) = self.images.get(id) {
            return image.clone();
        }
        let demande = self.client.as_ref()?.fichier(id);
        let decodage = self.klipy.decodage.clone();
        // Gardées toute la session : une par serveur, et 8 Mo au plus chacune.
        self.images.insert(id.clone(), None);
        let id = id.clone();
        cx.spawn(async move |depot, cx| {
            // En cas d'échec la place reste grise ; redemandée après une resynchronisation.
            let Ok(octets) = demande.await else { return };
            let tour = decodage.lock_owned().await;
            // Montrée en petit : GPUI la garderait entière.
            let lire = async move { (photos::serveur(&octets), tour) };
            let (Some(image), _) = cx.background_executor().spawn(lire).await else { return };
            let image = ImageSource::Render(image);
            let _ = depot.update(cx, |d, cx| {
                d.images.insert(id, Some(image));
                // Le rail et les réglages montrent aussi ces images.
                cx.refresh_windows();
            });
        })
        .detach();
        None
    }

    pub fn image_prete(id: &IdFichier, cx: &App) -> Option<ImageSource> {
        cx.try_global::<Courant>()?.1.read(cx).images.get(id)?.clone()
    }
}

/// 128 bits tirés au hasard par le système.
pub(crate) fn cle() -> String {
    let tirage = || RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", tirage(), tirage())
}

/// À exécuter hors du fil d'affichage.
pub(super) fn lire(piece: &Piece) -> impl Future<Output = Result<Vec<u8>, Echec>> + Send + use<> {
    let (nom, image, chemin) = (piece.nom.clone(), piece.image.clone(), piece.chemin.clone());
    async move {
        let lu = match (image, chemin) {
            (Some(image), _) => Some(image.bytes.clone()),
            (None, Some(chemin)) => std::fs::read(chemin).ok(),
            (None, None) => None,
        };
        lu.ok_or_else(|| Echec {
            code: None,
            message: format!("Impossible de lire « {nom} ». Choisis un autre fichier."),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn genres_tailles_et_cadres() {
        assert_eq!(genre("Photo.JPG"), Genre::Image);
        assert_eq!(genre("clip.mp4"), Genre::Video);
        assert_eq!(genre("sansextension"), Genre::Fichier);
        assert_eq!(taille(900), "900 o");
        assert_eq!(taille(18_432), "18 Ko");
        assert_eq!(taille(2_400_000), "2,3 Mo");
        assert_eq!(ajuster(1612, 907, 900.), (576, 324));
        assert_eq!(ajuster(1600, 900, 320.), (320, 180));
        assert_eq!(ajuster(160, 160, 900.), (160, 160));
        assert!(Piece::depuis("/n'existe/pas".into()).is_err());
    }

    #[test]
    fn reagir_deux_fois_ne_change_rien() {
        let mut m = Message::new(1, IdUtilisateur(1), "", "", "**Salut**\nÀ <@2>");
        m.reagir("fire");
        assert_eq!(m.reactions, [("fire".into(), 1, true)]);
        m.reagir("fire");
        assert!(m.reactions.is_empty());
        m.reactions = vec![("fire".into(), 4, false)];
        m.reagir("fire");
        assert_eq!(m.reactions, [("fire".into(), 5, true)]);
        assert_eq!(m.extrait(|_| Some("Nono".into())), "Salut À \u{2009}@Nono\u{2009}");
        assert!(m.contient("à <@") && !m.contient("bonsoir"));
        m.texte = "spoil : ||il meurt||".into();
        assert_eq!(m.extrait(|_| None), "spoil : (texte masqué)");
    }

    #[test]
    fn regroupement() {
        let m = |auteur, heure| {
            Message::new(1, IdUtilisateur(auteur), "Hier", String::from(heure), "a")
        };
        assert!(m(1, "20:45").suit(&m(1, "20:41")));
        assert!(!m(1, "20:46").suit(&m(1, "20:41")));
        assert!(!m(2, "20:42").suit(&m(1, "20:41")));
        let mut cite = m(1, "20:42");
        cite.reponse_a = Some(1);
        assert!(!cite.suit(&m(1, "20:41")));
    }
}
