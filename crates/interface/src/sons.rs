//! Les sons de l'application : arrivées, messages, micro, partage, sonnerie. En appel ils passent par
//! le mixage des voix, que l'anti-écho connaît ; sinon par la sortie choisie.

use std::time::Duration;

use audio::SonApplication;
use gpui_kit::{App, Context, Global, Task, WeakEntity};
use protocole::{ContenuEvenement, IdSalon, Presence, PresenceVocale};

use crate::{
    etat::Etat,
    preferences::{Preferences, preferences},
};

/// Titre et explication de chaque famille, dans l'ordre de [`Preferences::sons_familles`].
pub(crate) const FAMILLES: [(&str, &str); 6] = [
    ("Arrivées et départs", "Dans ton salon vocal"),
    ("Messages", "Quand un message te prévient"),
    ("Mentions", "Quand quelqu'un t'appelle"),
    ("Micro et casque", "Quand tu les coupes ou les rétablis"),
    ("Partages d'écran", "Quand quelqu'un commence à montrer son écran"),
    ("Appels", "La sonnerie d'un appel entrant"),
];

/// Un tour de sonnerie, silence compris.
const SONNERIE: Duration = Duration::from_millis(2600);
/// Le même son ne se répète pas plus vite : dix messages d'un coup n'en font qu'un.
const ECART: Duration = Duration::from_millis(400);

fn famille(son: SonApplication) -> usize {
    use SonApplication as S;
    match son {
        S::Arrivee | S::Depart => 0,
        S::Message => 1,
        S::Mention => 2,
        S::MicroCoupe | S::MicroRetabli | S::CasqueCoupe | S::CasqueRetabli => 3,
        S::Partage => 4,
        S::Appel => 5,
    }
}

/// Le volume de ce son, de 0 à 2, ou rien s'il doit se taire. « Ne pas déranger » arrête ce qui vient
/// des autres sans que j'y sois : messages, mentions et appels.
fn volume(son: SonApplication, p: &Preferences, ne_pas_deranger: bool) -> Option<f32> {
    let famille = famille(son);
    let derange = matches!(famille, 1 | 2 | 5);
    let voulu = p.sons && p.sons_familles[famille] && !(ne_pas_deranger && derange);
    voulu.then_some(p.volume_application / 100.).filter(|v| *v > 0.)
}

/// L'état de la vraie application. Absent sur les photos et dans les essais : rien ne sonne.
struct Oreille {
    etat: WeakEntity<Etat>,
    dernier: Option<(SonApplication, std::time::Instant)>,
}

impl Global for Oreille {}

/// À l'ouverture de l'application, une seule fois.
pub(crate) fn brancher(etat: WeakEntity<Etat>, cx: &mut App) {
    cx.set_global(Oreille { etat, dernier: None });
}

/// Joue ce son si les réglages et ma présence le permettent. S'appelle de partout, même pendant une
/// mise à jour de l'état.
pub(crate) fn jouer(son: SonApplication, cx: &mut App) {
    #[cfg(test)]
    essais::JOUES.with_borrow_mut(|joues| joues.push(son));
    let Some(oreille) = cx.try_global::<Oreille>() else { return };
    let etat = oreille.etat.clone();
    cx.defer(move |cx| {
        let _ = etat.update(cx, |etat, cx| etat.faire_sonner(son, cx));
    });
}

/// Sonne tant que cette valeur existe. La lâcher laisse finir le tour en cours, une seconde au plus.
#[allow(dead_code, reason = "les appels entrants s'en serviront")]
pub(crate) struct Sonnerie(Task<()>);

#[allow(dead_code, reason = "les appels entrants s'en serviront")]
pub(crate) fn sonner(cx: &mut App) -> Sonnerie {
    Sonnerie(cx.spawn(async move |cx| {
        loop {
            cx.update(|cx| jouer(SonApplication::Appel, cx));
            cx.background_executor().timer(SONNERIE).await;
        }
    }))
}

impl Etat {
    /// Ce qu'un événement du salon où je suis fait entendre, avant qu'il soit appliqué. Mes propres
    /// gestes sonnent au moment où je les fais.
    pub(crate) fn son_du_vocal(&self, contenu: &ContenuEvenement) -> Option<SonApplication> {
        let ici = |salon: IdSalon, qui| self.vocal == Some(salon) && qui != self.moi;
        let deja = |p: &PresenceVocale| {
            self.presents.iter().find(|q| q.id == p.utilisateur && q.salon == p.salon)
        };
        match contenu {
            ContenuEvenement::VocalRejoint { presence: p } if ici(p.salon, p.utilisateur) => {
                deja(p).is_none().then_some(SonApplication::Arrivee)
            }
            ContenuEvenement::VocalQuitte { salon, utilisateur } if ici(*salon, *utilisateur) => {
                Some(SonApplication::Depart)
            }
            ContenuEvenement::VocalChange { presence: p } if ici(p.salon, p.utilisateur) => {
                let commence = p.etat.partage && deja(p).is_some_and(|q| !q.partage);
                commence.then_some(SonApplication::Partage)
            }
            _ => None,
        }
    }

    fn faire_sonner(&mut self, son: SonApplication, cx: &mut Context<Self>) {
        let p = preferences(cx);
        let ne_pas_deranger =
            self.utilisateur(self.moi).map(|u| u.presence) == Some(Presence::NePasDeranger);
        let Some(volume) = volume(son, &p, ne_pas_deranger) else { return };
        let maintenant = std::time::Instant::now();
        let oreille = cx.global_mut::<Oreille>();
        if oreille.dernier.is_some_and(|(s, quand)| s == son && maintenant - quand < ECART) {
            return;
        }
        oreille.dernier = Some((son, maintenant));
        if let Some(moteur) = self.ligne.as_mut().and_then(|l| l.moteur.as_mut()) {
            return moteur.jouer_application(son, volume);
        }
        // Ouvrir la sortie prend quelques dizaines de millisecondes.
        cx.background_executor()
            .spawn(async move {
                if let Err(erreur) = audio::jouer_hors_appel(p.sortie, son.echantillons(), volume) {
                    eprintln!("son de l'application impossible : {erreur}");
                }
            })
            .detach();
    }
}

#[cfg(test)]
pub(crate) mod essais {
    use std::cell::RefCell;

    use super::*;

    thread_local! {
        /// Demandés depuis le début du test, avant tout réglage.
        pub static JOUES: RefCell<Vec<SonApplication>> = const { RefCell::new(Vec::new()) };
    }

    pub fn joues() -> Vec<SonApplication> {
        JOUES.take()
    }

    #[test]
    fn les_reglages_et_la_presence_font_taire() {
        use SonApplication as S;
        let mut p = Preferences { volume_application: 50., ..Default::default() };
        for son in S::TOUS {
            assert_eq!(volume(son, &p, false), Some(0.5));
        }
        let restent: Vec<_> =
            S::TOUS.into_iter().filter(|s| volume(*s, &p, true).is_none()).collect();
        assert_eq!(restent, [S::Message, S::Mention, S::Appel]);
        p.sons_familles[3] = false;
        assert_eq!(volume(S::CasqueCoupe, &p, false), None);
        assert_eq!(volume(S::Partage, &p, false), Some(0.5));
        p.volume_application = 0.;
        assert_eq!(volume(S::Partage, &p, false), None);
        (p.volume_application, p.sons) = (100., false);
        assert!(S::TOUS.into_iter().all(|s| volume(s, &p, false).is_none()));
    }
}
