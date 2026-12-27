//! Ce que le bureau fait pour l'application : la touche pour parler et les raccourcis qui marchent
//! même derrière un jeu, et les notifications.

use std::{
    collections::HashSet,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering::SeqCst},
    },
};

use audio::SonApplication;
use futures::{StreamExt as _, channel::mpsc::unbounded};
use gpui_kit::{App, Context, Keystroke, Modifiers, OperatingSystem, SharedString, Task};
use media_api::{Clic, EtatTouche, Notification, Notifications, Raccourci, RaccourcisGlobaux};
use protocole::{
    Cible, EtatRelation, Horodatage, IdSalon, IdUtilisateur, Message, MessageClient,
    NiveauNotification, Presence, ReglageNotification,
};

use crate::{
    dates,
    ecrans::discussion,
    etat::{Ecran, Etat, Superposition},
    preferences::{Preferences, modifier, preferences},
};

#[cfg(all(target_os = "linux", not(test)))]
use capture_linux::{notifications, raccourcis};
#[cfg(all(windows, not(test)))]
use capture_windows::{notifications, raccourcis};
#[cfg(test)]
use essais::{notifications, raccourcis};

/// Identifiant et nom, dans l'ordre de la page « Raccourcis » et de [`Preferences::raccourcis`].
pub(crate) const ACTIONS: [(&str, &str); 5] = [
    ("micro", "Couper le micro"),
    ("son", "Couper le son"),
    ("parler", "Parler (appui maintenu)"),
    ("sons", "Jouer le premier son"),
    ("partage", "Partager l'écran"),
];
pub(crate) const PARLER: usize = 2;
pub(crate) const SONS: usize = 3;

const SYSTEME: OperatingSystem =
    if cfg!(windows) { OperatingSystem::Windows } else { OperatingSystem::Linux };

/// Chiffres du haut d'un clavier français, sans Maj.
const AZERTY: [&str; 9] = ["&", "é", "\"", "'", "(", "-", "è", "_", "ç"];

/// Ce que GPUI écrit sous Linux quand la touche ne donne aucun signe ASCII.
const NOMMES: [(&str, &str); 4] =
    [("eacute", "é"), ("egrave", "è"), ("ccedilla", "ç"), ("agrave", "à")];

/// Le signe d'une touche. GPUI nomme `ù` et `²` d'après leur place sur un clavier américain, `'` et
/// `` ` `` : seul le texte qu'elles écrivent les distingue.
pub(crate) fn signe(touche: &Keystroke) -> String {
    let ecrit = touche.key_char.as_deref().unwrap_or_default();
    let mut signes = ecrit.chars();
    match (signes.next(), signes.next()) {
        (Some(c), None) if !c.is_ascii() && !c.is_whitespace() => ecrit.to_lowercase(),
        _ => {
            let nomme = NOMMES.iter().find(|(nom, _)| *nom == touche.key);
            nomme.map_or(touche.key.as_str(), |(_, signe)| signe).to_owned()
        }
    }
}

/// Rang du son visé par un signe.
pub(crate) fn rang_du_son(touche: &str) -> Option<usize> {
    match touche.parse::<usize>() {
        Ok(n @ 1..=9) => Some(n - 1),
        _ => AZERTY.iter().position(|t| *t == touche),
    }
}

/// « Ctrl+Maj+M ».
pub(crate) fn combinaison(mods: Modifiers, touche: &str) -> SharedString {
    let touche = match touche {
        "space" => "Espace".to_string(),
        "enter" => "Entrée".to_string(),
        "tab" => "Tab".to_string(),
        "up" => "Haut".to_string(),
        "down" => "Bas".to_string(),
        "left" => "Gauche".to_string(),
        "right" => "Droite".to_string(),
        "caps_lock" => "Verr. maj".to_string(),
        autre => autre.to_uppercase(),
    };
    [
        (mods.control, "Ctrl"),
        (mods.alt, "Alt"),
        (mods.shift, "Maj"),
        (mods.platform, if cfg!(windows) { "Win" } else { "Super" }),
    ]
    .into_iter()
    .filter_map(|(actif, nom)| actif.then_some(nom))
    .chain([touche.as_str()])
    .collect::<Vec<_>>()
    .join("+")
    .into()
}

/// La même chose, depuis l'écriture gardée : `ctrl-shift-m`.
pub(crate) fn lisible(touches: &str) -> SharedString {
    match Keystroke::parse_with_os(touches, SYSTEME) {
        Ok(k) => combinaison(k.modifiers, &signe(&k)),
        Err(_) => touches.to_owned().into(),
    }
}

/// L'écriture à garder.
pub(crate) fn ecriture(touche: &Keystroke) -> String {
    Keystroke { key: signe(touche), ..touche.clone() }.unparse(SYSTEME)
}

/// « Alt+1 » donne aussi « Alt+2 » à « Alt+9 » aux sons suivants. Une autre touche ne sert qu'au
/// premier.
fn touches_des_sons(premiere: &str) -> Vec<String> {
    // « ² » et « é » tiennent sur plusieurs octets.
    let fin = premiere.char_indices().next_back().map_or(0, |(i, _)| i);
    let (avant, touche) = premiere.split_at(fin);
    let serie = avant.is_empty() || avant.ends_with('-');
    match touche {
        "1" if serie => (1..=9).map(|n| format!("{avant}{n}")).collect(),
        "&" if serie => AZERTY.iter().map(|t| format!("{avant}{t}")).collect(),
        _ => vec![premiere.to_owned()],
    }
}

/// Ce que le bureau doit écouter. La touche pour parler n'est prise que si elle sert.
fn voulus(p: &Preferences) -> Vec<Raccourci> {
    let mut voulus = Vec::new();
    for (rang, ((id, nom), touches)) in ACTIONS.iter().zip(&p.raccourcis).enumerate() {
        let Some(touches) = touches else { continue };
        if rang == SONS || rang == PARLER && !p.touche_parler {
            continue;
        }
        voulus.push(Raccourci {
            id: (*id).into(),
            description: (*nom).into(),
            touches: touches.clone(),
        });
    }
    let sons = p.raccourcis[SONS].iter().filter(|t| !t.is_empty());
    for (i, touches) in sons.flat_map(|t| touches_des_sons(t)).enumerate() {
        if !p.raccourcis.iter().flatten().any(|t| i > 0 && *t == touches) {
            voulus.push(Raccourci {
                id: format!("sons-{}", i + 1),
                description: format!("Jouer le son {}", i + 1),
                touches,
            });
        }
    }
    voulus
}

/// L'écoute des raccourcis par le bureau.
#[derive(Default)]
pub(crate) struct Touches {
    bureau: Arc<Mutex<Option<Box<dyn RaccourcisGlobaux>>>>,
    /// Numéro de la dernière demande : une ancienne, en retard, ne la remplace pas.
    tour: Arc<AtomicU64>,
    demandes: Vec<Raccourci>,
    ecoute: Option<Task<()>>,
    /// Pourquoi le bureau n'écoute pas. Les raccourcis marchent alors fenêtre devant, mais pas la
    /// touche pour parler : le micro reste fermé.
    pub refus: Option<SharedString>,
}

impl Etat {
    /// Demande au bureau les raccourcis choisis. Pas avant le premier appel : ils ne servent que là,
    /// et le bureau peut demander l'accord de la personne. Ils restent ensuite, pour ne pas le
    /// redemander à chaque appel.
    pub(crate) fn accorder_touches(&mut self, cx: &mut Context<Self>) {
        let deja = !self.touches.demandes.is_empty();
        if self.client.is_none() || self.ligne.is_none() && !deja {
            return;
        }
        let voulus = voulus(&preferences(cx));
        if voulus == self.touches.demandes {
            return;
        }
        self.demander_touches(voulus, cx);
    }

    /// Redemande les touches que le bureau n'écoute plus : refusées, ou son portail s'est arrêté.
    pub(crate) fn reessayer_touches(&mut self, cx: &mut Context<Self>) {
        if self.touches.refus.is_some() {
            self.demander_touches(voulus(&preferences(cx)), cx);
        }
    }

    fn demander_touches(&mut self, voulus: Vec<Raccourci>, cx: &mut Context<Self>) {
        // Tenue pendant le changement, elle ne donnerait jamais son relâchement.
        self.parler(false);
        self.touches.refus = None;
        // L'avis de l'ancienne touche ne vaut plus.
        self.avis.take_if(|avis| manque(avis).is_some());
        self.dire_micro_ferme(cx);
        cx.notify();
        self.touches.demandes.clone_from(&voulus);
        let (bureau, tour) = (self.touches.bureau.clone(), self.touches.tour.clone());
        let numero = tour.fetch_add(1, SeqCst) + 1;
        let (envoi, mut recues) = unbounded();
        let rien = voulus.is_empty();
        // Le bureau peut mettre plusieurs secondes à répondre.
        let demande = cx.background_executor().spawn(async move {
            let mut bureau = bureau.lock().unwrap_or_else(PoisonError::into_inner);
            if tour.load(SeqCst) != numero {
                return Ok(());
            }
            let recepteur = Box::new(move |id: &str, etat| {
                let _ = envoi.unbounded_send((id.to_owned(), etat));
            });
            bureau.get_or_insert_with(raccourcis).enregistrer(voulus, recepteur)
        });
        self.touches.ecoute = Some(cx.spawn(async move |etat, cx| {
            let raison = match demande.await {
                Ok(()) if rien => return,
                Ok(()) => {
                    while let Some((id, touche)) = recues.next().await {
                        let appuyee = touche == EtatTouche::Appuyee;
                        if etat.update(cx, |etat, cx| etat.touche(&id, appuyee, cx)).is_err() {
                            return;
                        }
                    }
                    // Le bureau n'écoute plus : refusés par la personne, ou retirés ensuite.
                    "les raccourcis ont été refusés ou retirés".to_owned()
                }
                Err(erreur) => erreur.to_string(),
            };
            let _ = etat.update(cx, |etat, cx| etat.sans_touches(raison, cx));
        }));
    }

    fn sans_touches(&mut self, raison: String, cx: &mut Context<Self>) {
        self.touches.refus = Some(raison.into());
        self.dire_micro_ferme(cx);
        cx.notify();
    }

    /// Prévient, à chaque appel, que rien ne peut ouvrir le micro. Le bandeau propose la voix.
    pub(crate) fn dire_micro_ferme(&mut self, cx: &App) {
        let p = preferences(cx);
        if !p.touche_parler || self.ligne.is_none() {
            return;
        }
        if p.raccourcis[PARLER].is_none() {
            self.avis = Some(MICRO_SANS_TOUCHE.into());
        } else if self.touches.refus.is_some() {
            self.avis = Some(MICRO_SANS_BUREAU.into());
        }
    }

    /// Le micro s'ouvre à la voix, parce que la personne vient de le demander.
    pub(crate) fn passer_a_la_voix(&mut self, cx: &mut Context<Self>) {
        modifier(cx, |p| p.touche_parler = false);
        self.avis = None;
        self.accorder_touches(cx);
        self.regler_son(cx);
    }

    /// Rend les touches au bureau, à la fin de la session.
    pub(crate) fn rendre_touches(&mut self, cx: &mut Context<Self>) {
        if !self.touches.demandes.is_empty() {
            let touches = std::mem::take(&mut self.touches);
            touches.tour.fetch_add(1, SeqCst);
            // La fermeture attend le fil du bureau.
            cx.background_executor().spawn(async move { drop(touches.bureau) }).detach();
        }
    }

    fn parler(&mut self, appuyee: bool) {
        if let Some(moteur) = self.ligne.as_mut().and_then(|l| l.moteur.as_mut()) {
            moteur.touche_parler(appuyee);
        }
    }

    fn touche(&mut self, id: &str, appuyee: bool, cx: &mut Context<Self>) {
        if id == "parler" {
            return self.parler(appuyee);
        }
        if !appuyee {
            return;
        }
        match id {
            "micro" => self.couper_micro(cx),
            "son" => self.couper_casque(cx),
            "partage" if self.ligne.is_none() => {}
            "partage" if self.appel.partage => self.arreter_partage(cx),
            "partage" => self.ouvrir(Superposition::LancerPartage, cx),
            _ => {
                let rang = id.strip_prefix("sons-").and_then(|n| n.parse::<usize>().ok());
                let son = rang.and_then(|n| self.sons_de(self.serveur_des_sons()).nth(n - 1));
                if let (Some(client), Some(son), true) = (&self.client, son, self.ligne.is_some()) {
                    client.signaler(MessageClient::JouerSon { son: son.id });
                }
            }
        }
    }

    /// Une touche reçue fenêtre devant, quand le bureau n'écoute pas pour nous. Une lettre seule
    /// reste au texte.
    pub(crate) fn touche_fenetre(&mut self, touche: &Keystroke, cx: &mut Context<Self>) {
        let mods = touche.modifiers;
        let texte = touche.key_char.is_some() && !(mods.control || mods.alt || mods.platform);
        if self.touches.refus.is_none() || texte {
            return;
        }
        // Le même chiffre s'écrit « 1 » ou « & » selon le clavier.
        let recu = signe(touche);
        let rang = rang_du_son(&recu);
        let meme = |voulue: &str| {
            Keystroke::parse_with_os(voulue, SYSTEME).is_ok_and(|v| {
                let voulu = signe(&v);
                v.modifiers == mods
                    && (voulu == recu || rang.is_some() && rang == rang_du_son(&voulu))
            })
        };
        let trouvee = self.touches.demandes.iter().find(|r| meme(&r.touches));
        if let Some(id) = trouvee.map(|r| r.id.clone()).filter(|id| id != "parler") {
            self.touche(&id, true, cx);
        }
    }
}

const MICRO_SANS_BUREAU: &str =
    "Ton bureau n'écoute pas ta touche pour parler : ton micro reste fermé.";
const MICRO_SANS_TOUCHE: &str = "Ta touche pour parler n'est pas choisie : ton micro reste fermé.";

/// Ce qui empêche d'ouvrir le micro.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Manque {
    Touche,
    Bureau,
}

/// Cet avis dit que le micro reste fermé : le bandeau propose alors d'y remédier.
pub(crate) fn manque(avis: &str) -> Option<Manque> {
    match avis {
        MICRO_SANS_TOUCHE => Some(Manque::Touche),
        MICRO_SANS_BUREAU => Some(Manque::Bureau),
        _ => None,
    }
}

/// Au-delà, le bureau coupe de toute façon.
const CORPS_MAX: usize = 200;

/// Les notifications affichées, pour les retirer une fois lues.
#[derive(Default)]
pub(crate) struct Bulles {
    bureau: Option<Box<dyn Notifications>>,
    montrees: HashSet<String>,
    clics: Option<Task<()>>,
}

fn cle_salon(salon: IdSalon) -> String {
    format!("salon-{}", salon.0)
}

fn cle_vocal(qui: IdUtilisateur) -> String {
    format!("vocal-{}", qui.0)
}

impl Etat {
    /// Le salon écrit affiché en ce moment.
    pub(crate) fn salon_montre(&self) -> Option<IdSalon> {
        match self.ecran {
            Ecran::Texte(salon) => Some(salon),
            Ecran::Prive(avec) => self.conversation(avec),
            _ => None,
        }
    }

    fn derangeable(&self) -> bool {
        self.client.is_some()
            && self.utilisateur(self.moi).map(|u| u.presence) != Some(Presence::NePasDeranger)
    }

    /// Les réglages du salon, puis de son serveur, s'il y en a.
    fn reglages_de(&self, salon: IdSalon) -> [Option<&ReglageNotification>; 2] {
        let regle = |cible| self.reglages.iter().find(|r| r.cible == cible);
        let serveur = self.salon(salon).map(|s| Cible::Serveur(s.serveur));
        [regle(Cible::Salon(salon)), serveur.and_then(regle)]
    }

    fn en_silence(&self, salon: IdSalon, maintenant: Horodatage) -> bool {
        let silences = self.reglages_de(salon).into_iter().flatten();
        silences.filter_map(|r| r.silence_jusqu_a).any(|fin| fin > maintenant)
    }

    /// Si ce message m'appelle, puis s'il compte même sans m'appeler. Le salon passe avant le
    /// serveur ; sans réglage, tout compte.
    fn attention(&self, message: &Message, maintenant: Horodatage) -> (bool, bool) {
        if self.en_silence(message.salon, maintenant) {
            return (false, false);
        }
        let reglages = self.reglages_de(message.salon);
        let niveau = reglages.iter().flatten().find_map(|r| r.niveau).unwrap_or_default();
        let texte = &message.texte;
        // Le serveur a déjà traduit « tous » en personnes : seul le texte dit qui est visé.
        let pour_tous = (texte.contains("<@tous>") || texte.contains("<@ici>"))
            && !texte.contains(&format!("<@{}>", self.moi.0));
        let ignorer = reglages.iter().flatten().any(|r| r.ignorer_tous);
        let appele = message.mentions.contains(&self.moi) && !(ignorer && pour_tous);
        match niveau {
            NiveauNotification::Tout => (appele, true),
            NiveauNotification::Mentions => (appele, false),
            NiveauNotification::Rien => (false, false),
        }
    }

    /// Un message que les réglages laissent passer, sauf dans le salon déjà sous mes yeux.
    pub(crate) fn notifier_message(&mut self, message: &Message, cx: &mut Context<Self>) {
        let (salon, auteur) = (message.salon, message.auteur);
        let sous_les_yeux = self.fenetre_active && self.salon_montre() == Some(salon);
        let bloque =
            self.relations.iter().any(|r| r.avec == auteur && r.etat == EtatRelation::Bloque);
        if !self.derangeable() || sous_les_yeux || bloque {
            return;
        }
        let (appele, compte) = self.attention(message, dates::maintenant());
        if !appele && !compte {
            return;
        }
        let son = if appele { SonApplication::Mention } else { SonApplication::Message };
        crate::sons::jouer(son, cx);
        let p = preferences(cx);
        if !(appele && p.notifier_mentions || compte && p.notifier_messages) {
            return;
        }
        let nom = self.nom(auteur);
        let titre = if self.conversations.iter().any(|c| c.salon == salon) {
            nom.to_string()
        } else {
            let Some(ici) = self.salon(salon) else { return };
            format!("{nom} dans #{}", ici.nom)
        };
        let extrait = discussion::extrait(message, self.moi, |id| Some(self.nom(id).to_string()));
        let mut corps: String = extrait.chars().take(CORPS_MAX).collect();
        if corps.len() < extrait.len() {
            corps.push('…');
        }
        self.notifier(cle_salon(salon), titre, corps, cx);
    }

    /// Un ami entre dans un salon vocal pendant que je fais autre chose.
    pub(crate) fn notifier_arrivee(
        &mut self,
        qui: IdUtilisateur,
        salon: IdSalon,
        cx: &mut Context<Self>,
    ) {
        let voulue = preferences(cx).notifier_arrivees && !self.fenetre_active;
        let silence = self.en_silence(salon, dates::maintenant());
        if !voulue || silence || !self.derangeable() || !self.amis.contains(&qui) {
            return;
        }
        let Some(ou) = self.salon(salon).map(|s| s.nom.clone()) else { return };
        let titre = format!("{} est en vocal", self.nom(qui));
        self.notifier(cle_vocal(qui), titre, format!("Dans {ou}"), cx);
    }

    fn notifier(&mut self, cle: String, titre: String, corps: String, cx: &mut Context<Self>) {
        let bureau = self.bulles.bureau.get_or_insert_with(|| {
            let (envoi, mut clics) = unbounded();
            let mut bureau = notifications();
            bureau.sur_clic(Box::new(move |clic| _ = envoi.unbounded_send(clic)));
            self.bulles.clics = Some(cx.spawn(async move |etat, cx| {
                while let Some(clic) = clics.next().await {
                    if etat.update(cx, |etat, cx| etat.suivre_clic(clic, cx)).is_err() {
                        return;
                    }
                }
            }));
            bureau
        });
        match bureau.afficher(Notification { cle: cle.clone(), titre, corps }) {
            Ok(()) => _ = self.bulles.montrees.insert(cle),
            // Rien à faire de plus : le message reste compté comme non lu.
            Err(erreur) => eprintln!("notification impossible : {erreur}"),
        }
    }

    /// Va là d'où vient la notification et ramène la fenêtre. Si le bureau refuse de la mettre devant,
    /// elle montre au moins le bon salon.
    fn suivre_clic(&mut self, clic: Clic, cx: &mut Context<Self>) {
        if let Some(ecran) = self.source(&clic.cle) {
            self.fermer(cx);
            self.aller(ecran, cx);
        }
        self.retirer_bulle(&clic.cle);
        let etat = cx.weak_entity();
        // Chaque fenêtre a besoin de l'état, occupé ici.
        cx.defer(move |cx| {
            for fenetre in cx.windows() {
                let _ = fenetre.update(cx, |_, window, cx| {
                    let etat = etat.upgrade();
                    let bureau = etat.as_ref().and_then(|e| e.read(cx).bulles.bureau.as_ref());
                    let devant = bureau
                        .zip(clic.jeton.as_deref())
                        .is_some_and(|(bureau, jeton)| bureau.mettre_devant(window, jeton));
                    if !devant {
                        window.activate_window();
                    }
                });
            }
        });
    }

    /// Rien si le salon a disparu, ou si l'ami est reparti.
    fn source(&self, cle: &str) -> Option<Ecran> {
        let (genre, id) = cle.split_once('-')?;
        let id = id.parse().ok()?;
        if genre == "vocal" {
            return self.presents.iter().find(|p| p.id.0 == id).map(|p| Ecran::Vocal(p.salon));
        }
        let prive = self.conversations.iter().find(|c| c.salon.0 == id);
        let salon = || self.salon(IdSalon(id)).map(|s| Ecran::Texte(s.id));
        prive.map(|c| Ecran::Prive(c.avec)).or_else(salon)
    }

    fn retirer_bulle(&mut self, cle: &str) {
        if self.bulles.montrees.remove(cle)
            && let Some(bureau) = &mut self.bulles.bureau
        {
            bureau.retirer(cle);
        }
    }

    pub(crate) fn message_lu(&mut self, salon: IdSalon) {
        self.retirer_bulle(&cle_salon(salon));
    }

    pub(crate) fn depart_vocal(&mut self, qui: IdUtilisateur) {
        self.retirer_bulle(&cle_vocal(qui));
    }

    /// À la fin de la session, un message affiché ne reste pas sur le bureau.
    pub(crate) fn retirer_bulles(&mut self) {
        for cle in std::mem::take(&mut self.bulles.montrees) {
            if let Some(bureau) = &mut self.bulles.bureau {
                bureau.retirer(&cle);
            }
        }
    }
}

/// Un bureau d'essai, propre à chaque test : tout y tourne sur un seul fil.
#[cfg(test)]
pub(crate) mod essais {
    use std::cell::RefCell;

    use media_api::{ErreurMedia, RecepteurClics, RecepteurTouches, Resultat};

    use super::*;

    #[derive(Default)]
    pub struct Bureau {
        pub refuse: bool,
        pub demandes: Vec<Vec<String>>,
        pub recepteur: Option<RecepteurTouches>,
        /// Clé, titre et corps.
        pub bulles: Vec<[String; 3]>,
        pub clics: Option<RecepteurClics>,
    }

    thread_local! {
        pub static BUREAU: RefCell<Bureau> = RefCell::default();
    }

    struct Faux;

    impl RaccourcisGlobaux for Faux {
        fn enregistrer(&mut self, voulus: Vec<Raccourci>, r: RecepteurTouches) -> Resultat<()> {
            BUREAU.with_borrow_mut(|b| {
                b.demandes.push(voulus.into_iter().map(|r| r.id).collect());
                if b.refuse {
                    return Err(ErreurMedia::NonPrisEnCharge("pas de portail".into()));
                }
                b.recepteur = Some(r);
                Ok(())
            })
        }
    }

    impl Notifications for Faux {
        fn sur_clic(&mut self, recepteur: RecepteurClics) {
            BUREAU.with_borrow_mut(|b| b.clics = Some(recepteur));
        }
        fn afficher(&mut self, n: Notification) -> Resultat<()> {
            self.retirer(&n.cle);
            BUREAU.with_borrow_mut(|b| b.bulles.push([n.cle, n.titre, n.corps]));
            Ok(())
        }
        fn retirer(&mut self, cle: &str) {
            BUREAU.with_borrow_mut(|b| b.bulles.retain(|n| n[0] != cle));
        }
    }

    // Dans le bac à sable, le vrai chemin mène à un faux bureau.
    pub fn notifications() -> Box<dyn Notifications> {
        #[cfg(target_os = "linux")]
        if crate::essai_reel::bac() {
            return capture_linux::notifications();
        }
        Box::new(Faux)
    }

    pub fn raccourcis() -> Box<dyn RaccourcisGlobaux> {
        #[cfg(target_os = "linux")]
        if crate::essai_reel::bac() {
            return capture_linux::raccourcis();
        }
        Box::new(Faux)
    }

    pub fn cliquer(cle: &str) {
        let clic = Clic { cle: cle.into(), jeton: None };
        BUREAU.with_borrow_mut(|b| b.clics.as_mut().unwrap()(clic));
    }

    pub fn toucher(id: &str, etat: EtatTouche) {
        BUREAU.with_borrow_mut(|b| b.recepteur.as_mut().unwrap()(id, etat));
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, TestAppContext};
    use media_api::{
        EtatTouche::{Appuyee, Relachee},
        OuvertureMicro,
    };

    use super::{
        essais::{BUREAU, toucher},
        *,
    };
    use crate::{
        exemple::LE_CANAPE,
        faux_serveur::{FauxServeur, personne, refuser},
        images::essais::Media,
    };

    #[test]
    fn les_touches_se_lisent_et_se_suivent() {
        assert_eq!(lisible("ctrl-shift-m").as_ref(), "Ctrl+Maj+M");
        assert_eq!(lisible("caps_lock").as_ref(), "Verr. maj");
        assert_eq!(lisible("alt--").as_ref(), "Alt+-");
        assert_eq!(rang_du_son("ç"), Some(8));
        assert_eq!(rang_du_son("0"), None);
        // Un clavier français, comme `keystroke_from_xkb` de GPUI le raconte.
        for (nom, ecrit, garde, rang) in [
            ("&", "&", "alt-&", Some(0)),
            ("eacute", "é", "alt-é", Some(1)),
            ("'", "'", "alt-'", Some(3)),
            ("-", "-", "alt--", Some(5)),
            ("egrave", "è", "alt-è", Some(6)),
            ("ccedilla", "ç", "alt-ç", Some(8)),
            ("agrave", "à", "alt-à", None),
            ("'", "ù", "alt-ù", None),
            ("`", "²", "alt-²", None),
        ] {
            let modifiers = Modifiers { alt: true, ..Default::default() };
            let touche = Keystroke { modifiers, key: nom.into(), key_char: Some(ecrit.into()) };
            assert_eq!(ecriture(&touche), garde);
            assert_eq!(rang_du_son(&signe(&touche)), rang, "{ecrit}");
            let relue = Keystroke::parse_with_os(garde, SYSTEME).unwrap();
            assert_eq!((signe(&relue).as_str(), relue.modifiers.alt), (ecrit, true));
        }
        assert_eq!(lisible("alt-eacute").as_ref(), "Alt+É");
        assert_eq!(touches_des_sons("alt-1")[8], "alt-9");
        assert_eq!(touches_des_sons("alt-&")[5], "alt--");
        for seule in ["f1", "²", "alt-é", "ctrl-œ", ""] {
            assert_eq!(touches_des_sons(seule), [seule]);
        }

        let mut p = Preferences::default();
        let ids = |p: &Preferences| voulus(p).into_iter().map(|r| r.id).collect::<Vec<_>>();
        assert!(!ids(&p).contains(&"parler".into()), "prise seulement si elle sert");
        p.touche_parler = true;
        p.raccourcis[4] = Some("alt-2".into());
        let ids = ids(&p);
        assert!(ids.contains(&"parler".into()) && ids.contains(&"partage".into()));
        assert!(!ids.contains(&"sons-2".into()), "la touche choisie passe devant");
    }

    #[gpui_kit::test]
    fn la_touche_ouvre_le_micro_puis_le_bureau_la_retire(cx: &mut TestAppContext) {
        let faux = FauxServeur::connecte(personne(1), |_, _| {
            refuser(protocole::CodeErreur::Introuvable, "Rien ici.")
        });
        cx.executor().allow_parking();
        let media = Media::default();
        let tenue = || media.0.lock().unwrap().touche;
        let etat = cx.new(|_| crate::exemple::etat());
        etat.update(cx, |e, cx| {
            modifier(cx, |p| p.touche_parler = true);
            e.client = Some(faux.client.clone());
            e.accorder_touches(cx);
            assert!(e.touches.demandes.is_empty(), "rien avant le premier appel");
            e.vocal = Some(LE_CANAPE);
            e.ligne_d_essai(media.clone(), cx);
            e.accorder_touches(cx);
        });
        cx.run_until_parked();
        toucher("parler", Appuyee);
        cx.run_until_parked();
        assert!(tenue());
        toucher("parler", Relachee);
        toucher("micro", Appuyee);
        toucher("micro", Relachee);
        cx.run_until_parked();
        assert!(!tenue());
        etat.read_with(cx, |e, _| assert!(e.appel.micro_coupe, "une bascule par appui"));

        // Changer la touche pendant qu'elle est tenue ne laisse pas le micro ouvert.
        toucher("parler", Appuyee);
        cx.run_until_parked();
        etat.update(cx, |e, cx| {
            modifier(cx, |p| p.raccourcis[PARLER] = Some("f9".into()));
            e.accorder_touches(cx);
        });
        assert!(!tenue());
        cx.run_until_parked();
        assert_eq!(BUREAU.with_borrow(|b| b.demandes.len()), 2);

        // Le bureau ferme l'écoute : le micro reste fermé, et la fenêtre reprend les autres touches.
        let ouverture = |cx: &App| preferences(cx).audio().ouverture;
        BUREAU.with_borrow_mut(|b| b.recepteur = None);
        cx.run_until_parked();
        etat.update(cx, |e, cx| {
            assert!(e.touches.refus.is_some());
            assert_eq!(manque(&e.avis.take().unwrap()), Some(Manque::Bureau));
            assert_eq!(ouverture(cx), OuvertureMicro::Touche);
            // Redit à l'appel suivant : parler dans le vide ne se remarque pas.
            e.dire_micro_ferme(cx);
            assert!(e.avis.is_some());
            e.touche_fenetre(&Keystroke::parse("ctrl-shift-m").unwrap(), cx);
            assert!(!e.appel.micro_coupe);
        });

        // « Réessayer », ou l'appel suivant : le bureau écoute de nouveau.
        etat.update(cx, |e, cx| {
            e.reessayer_touches(cx);
            assert!(e.touches.refus.is_none() && e.avis.is_none());
        });
        cx.run_until_parked();
        assert_eq!(BUREAU.with_borrow(|b| b.demandes.len()), 3);
        toucher("parler", Appuyee);
        cx.run_until_parked();
        assert!(tenue());
        toucher("parler", Relachee);
        cx.run_until_parked();

        // Un refus net au changement suivant se dit aussi.
        BUREAU.with_borrow_mut(|b| b.refuse = true);
        etat.update(cx, |e, cx| {
            modifier(cx, |p| p.raccourcis[PARLER] = Some("f10".into()));
            e.accorder_touches(cx);
            assert!(e.touches.refus.is_none(), "nouvel essai");
        });
        cx.run_until_parked();
        etat.read_with(cx, |e, _| {
            assert!(e.touches.refus.as_ref().unwrap().contains("pas de portail"));
        });
        // Effacer la touche ne l'ouvre pas non plus ; seul le bouton du bandeau le fait.
        etat.update(cx, |e, cx| {
            modifier(cx, |p| p.raccourcis[PARLER] = None);
            assert_eq!(ouverture(cx), OuvertureMicro::Touche);
            e.passer_a_la_voix(cx);
            assert_eq!(ouverture(cx), OuvertureMicro::Voix);
            assert!(e.avis.is_none());
        });
    }
}
