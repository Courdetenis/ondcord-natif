//! L'appel en cours : entrer dans un salon vocal, en sortir, le régler et suivre les niveaux.

use std::time::Duration;

use audio::{Appel, Signal};
use futures::StreamExt as _;
use gpui_kit::{Context, EventEmitter, SharedString, Task};
use media_api::{Canal, MoteurAudio, NiveauxMicro, Peripherique, Peripheriques};
use protocole::{EtatVocal, IdSalon, MessageClient};

use crate::{
    dates,
    etat::{Etat, Present},
    preferences::preferences,
};

/// 30 lectures des niveaux par seconde au plus.
const LECTURE: Duration = Duration::from_millis(34);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Entree,
    Dedans,
    Reconnexion,
}

/// Lâcher la ligne raccroche.
pub(crate) struct Ligne {
    pub phase: Phase,
    /// Dernière lecture du micro, pour le test des réglages.
    pub micro: NiveauxMicro,
    moteur: Option<Box<dyn MoteurAudio>>,
    _suivi: Task<()>,
    lecture: Option<Task<()>>,
}

/// Les niveaux viennent d'être lus, même s'ils n'ont pas bougé.
pub(crate) struct Mesure;

impl EventEmitter<Mesure> for Etat {}

/// Cherche les micros et les sorties hors du fil d'affichage.
pub(crate) fn lister<V: 'static>(
    cx: &mut Context<V>,
    suite: impl FnOnce(&mut V, Peripheriques, &mut Context<V>) + 'static,
) {
    let recherche = cx.background_executor().spawn(async { audio::peripheriques() });
    cx.spawn(async move |vue, cx| {
        let trouves = recherche.await.unwrap_or_else(|erreur| {
            eprintln!("périphériques audio illisibles : {erreur}");
            Peripheriques::default()
        });
        let _ = vue.update(cx, |vue, cx| {
            suite(vue, trouves, cx);
            cx.notify();
        });
    })
    .detach();
}

/// Noms à proposer et rang du choix gardé. Celui du système d'abord : c'est aussi lui qui sert
/// quand l'appareil gardé est débranché.
pub(crate) fn options(
    appareils: &[Peripherique],
    garde: Option<&str>,
) -> (Vec<SharedString>, Option<usize>) {
    if appareils.is_empty() {
        return (Vec::new(), None);
    }
    let rang = appareils.iter().position(|a| Some(a.id.as_str()) == garde).map_or(0, |i| i + 1);
    let noms = appareils.iter().map(|a| a.nom.clone().into());
    (std::iter::once("Celui du système".into()).chain(noms).collect(), Some(rang))
}

/// L'inverse : ce qu'il faut garder pour ce rang.
pub(crate) fn garde(appareils: &[Peripherique], rang: usize) -> Option<String> {
    rang.checked_sub(1).and_then(|i| appareils.get(i)).map(|a| a.id.clone())
}

/// Seize paliers : un bruit de fond ou un tremblement ne redessine rien.
fn palier(niveau: f32) -> f32 {
    if niveau < 0.05 { 0. } else { (niveau.min(1.) * 16.).ceil() / 16. }
}

impl Etat {
    pub(crate) fn phase(&self) -> Option<Phase> {
        self.ligne.as_ref().map(|l| l.phase)
    }

    /// Entre dans ce salon. Sans réponse du serveur ou du vocal, la ligne se coupe avec la raison.
    pub(crate) fn appeler(&mut self, salon: IdSalon, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else { return };
        // Raccroche d'abord : deux appels se disputeraient le micro.
        self.quitter_ligne();
        self.vocal = Some(salon);
        let acces = client.acces_vocal(salon);
        let suivi = cx.spawn(async move |etat, cx| {
            let acces = match acces.await {
                Ok(acces) => acces,
                Err(echec) => {
                    let _ = etat.update(cx, |etat, cx| etat.couper(echec.message, cx));
                    return;
                }
            };
            let signaux = etat.update(cx, |etat, cx| {
                let (appel, signaux) = Appel::rejoindre(acces, preferences(cx).audio());
                etat.brancher(Box::new(appel), cx);
                signaux
            });
            let Ok(mut signaux) = signaux else { return };
            while let Some(signal) = signaux.next().await {
                if etat.update(cx, |etat, cx| etat.signal(signal, cx)).is_err() {
                    return;
                }
            }
        });
        self.ligne = Some(Ligne {
            phase: Phase::Entree,
            micro: NiveauxMicro::default(),
            moteur: None,
            _suivi: suivi,
            lecture: None,
        });
        self.annoncer(cx);
        cx.notify();
    }

    fn brancher(&mut self, moteur: Box<dyn MoteurAudio>, cx: &mut Context<Self>) {
        if let Some(ligne) = &mut self.ligne {
            ligne.moteur = Some(moteur);
        }
        self.regler_volumes(cx);
        self.accorder_micro();
        self.accorder_lecture(cx);
    }

    fn signal(&mut self, signal: Signal, cx: &mut Context<Self>) {
        let (Some(ligne), Some(salon)) = (&mut self.ligne, self.vocal) else { return };
        match signal {
            Signal::Connecte => {
                ligne.phase = Phase::Dedans;
                // Sans attendre que LiveKit prévienne le serveur, qui préviendra tout le monde.
                let moi = self.moi;
                if !self.presents.iter().any(|p| p.id == moi && p.salon == salon) {
                    self.presents.retain(|p| p.id != moi);
                    self.presents.push(Present {
                        id: moi,
                        salon,
                        niveau: 0.,
                        micro_coupe: self.appel.micro_coupe,
                        enceintes: preferences(cx).enceintes,
                        partage: false,
                        camera: false,
                        depuis: dates::maintenant(),
                    });
                }
            }
            Signal::Reconnexion => ligne.phase = Phase::Reconnexion,
            Signal::Coupe(raison) => self.couper(raison, cx),
            Signal::SansMicro(raison) => self.avis = Some(raison.into()),
        }
        cx.notify();
    }

    /// L'appel s'est arrêté tout seul : le salon reste affiché, avec « Se reconnecter ».
    fn couper(&mut self, raison: String, cx: &mut Context<Self>) {
        self.quitter_ligne();
        self.avis = Some(raison.into());
        cx.notify();
    }

    /// Rend le micro et la sortie, et quitte ma place.
    pub(crate) fn quitter_ligne(&mut self) {
        let moi = self.moi;
        self.presents.retain(|p| p.id != moi);
        if self.ligne.take().is_some() {
            for p in &mut self.presents {
                p.niveau = 0.;
            }
        }
    }

    /// Dit au serveur mon micro et mon écoute ; il les garde aussi hors d'un salon.
    pub(crate) fn annoncer(&self, cx: &Context<Self>) {
        if let Some(client) = &self.client {
            let etat = EtatVocal {
                micro_coupe: self.appel.micro_coupe,
                sourdine: self.appel.casque_coupe,
                sur_enceintes: preferences(cx).enceintes,
                partage: false,
                camera: false,
            };
            client.signaler(MessageClient::EtatVocal { etat });
        }
    }

    /// Micro et écoute, comme les boutons les montrent.
    pub(crate) fn accorder_micro(&mut self) {
        let appel = self.appel;
        if let Some(moteur) = self.ligne.as_mut().and_then(|l| l.moteur.as_mut()) {
            moteur.couper_micro(appel.micro_coupe);
            moteur.sourdine(appel.casque_coupe);
        }
    }

    /// Reprend les réglages gardés : appareils, traitement du micro, profil d'écoute et volumes.
    pub(crate) fn regler_son(&mut self, cx: &mut Context<Self>) {
        let reglages = preferences(cx).audio();
        if let Some(moteur) = self.ligne.as_mut().and_then(|l| l.moteur.as_mut())
            && let Err(erreur) = moteur.regler(reglages)
        {
            self.avis = Some(erreur.to_string().into());
        }
        self.regler_volumes(cx);
        cx.notify();
    }

    pub(crate) fn regler_volumes(&mut self, cx: &mut Context<Self>) {
        let p = preferences(cx);
        let Some(moteur) = self.ligne.as_mut().and_then(|l| l.moteur.as_mut()) else { return };
        for (canal, volume) in
            [Canal::Voix, Canal::Soundboard, Canal::Partages].into_iter().zip(p.volumes)
        {
            moteur.volume(canal, volume / 100.);
        }
        for qui in p.personnes.keys().chain(&p.muets) {
            moteur.volume(Canal::Personne(*qui), p.volume_de(*qui));
        }
    }

    /// Les niveaux ne se lisent que pendant un appel et fenêtre devant.
    pub(crate) fn accorder_lecture(&mut self, cx: &mut Context<Self>) {
        let devant = self.fenetre_active;
        let Some(ligne) = &mut self.ligne else { return };
        let voulue = devant && ligne.moteur.is_some();
        if voulue == ligne.lecture.is_some() {
            return;
        }
        if voulue {
            ligne.lecture = Some(cx.spawn(async move |etat, cx| {
                loop {
                    cx.background_executor().timer(LECTURE).await;
                    if etat.update(cx, |etat, cx| etat.lire_niveaux(cx)).is_err() {
                        return;
                    }
                }
            }));
        } else {
            (ligne.lecture, ligne.micro) = (None, NiveauxMicro::default());
            for p in &mut self.presents {
                p.niveau = 0.;
            }
            cx.notify();
        }
    }

    fn lire_niveaux(&mut self, cx: &mut Context<Self>) {
        let (moi, vocal) = (self.moi, self.vocal);
        let Some(ligne) = &mut self.ligne else { return };
        let Some(moteur) = &ligne.moteur else { return };
        ligne.micro = moteur.niveaux_micro();
        let mut change = false;
        for p in self.presents.iter_mut().filter(|p| Some(p.salon) == vocal) {
            let niveau = palier(match p.id == moi {
                true if ligne.micro.parle => ligne.micro.envoye,
                true => 0.,
                false => moteur.niveau_personne(p.id.0),
            });
            change |= p.niveau != niveau;
            p.niveau = niveau;
        }
        cx.emit(Mesure);
        if change {
            cx.notify();
        }
    }

    #[cfg(test)]
    pub(crate) fn ligne_d_essai(
        &mut self,
        moteur: impl MoteurAudio + 'static,
        cx: &mut Context<Self>,
    ) {
        self.ligne = Some(Ligne {
            phase: Phase::Entree,
            micro: NiveauxMicro::default(),
            moteur: None,
            _suivi: Task::ready(()),
            lecture: None,
        });
        self.brancher(Box::new(moteur), cx);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use gpui_kit::{AppContext as _, TestAppContext};
    use media_api::{Peripheriques, ReglagesAudio, Resultat};
    use protocole::{IdServeur, IdUtilisateur};

    use super::*;
    use crate::etat::Ecran;

    const MOI: IdUtilisateur = IdUtilisateur(1);
    const ZOE: IdUtilisateur = IdUtilisateur(2);
    const SALON: IdSalon = IdSalon(5);

    #[derive(Default)]
    struct Releve {
        voix_de_zoe: f32,
        coupe: bool,
        sourdine: bool,
        volumes: Vec<(Canal, f32)>,
        lectures: usize,
        raccroche: bool,
    }

    struct Essai(Arc<Mutex<Releve>>);

    impl Drop for Essai {
        fn drop(&mut self) {
            self.0.lock().unwrap().raccroche = true;
        }
    }

    impl MoteurAudio for Essai {
        fn peripheriques(&self) -> Resultat<Peripheriques> {
            Ok(Peripheriques::default())
        }
        fn regler(&mut self, _: ReglagesAudio) -> Resultat<()> {
            Ok(())
        }
        fn couper_micro(&mut self, coupe: bool) {
            self.0.lock().unwrap().coupe = coupe;
        }
        fn sourdine(&mut self, active: bool) {
            self.0.lock().unwrap().sourdine = active;
        }
        fn touche_parler(&mut self, _: bool) {}
        fn volume(&mut self, canal: Canal, volume: f32) {
            self.0.lock().unwrap().volumes.push((canal, volume));
        }
        fn niveaux_micro(&self) -> NiveauxMicro {
            self.0.lock().unwrap().lectures += 1;
            NiveauxMicro { capte: 0.8, envoye: 0.8, parle: false }
        }
        fn niveau_personne(&self, _: i64) -> f32 {
            self.0.lock().unwrap().voix_de_zoe
        }
        fn jouer_son(&mut self, _: Arc<[f32]>) {}
    }

    #[test]
    fn l_appareil_garde_se_retrouve() {
        let un =
            |id: &str| Peripherique { id: id.into(), nom: id.to_uppercase(), par_defaut: false };
        let appareils = [un("a"), un("b")];
        assert_eq!(options(&appareils, Some("b")).1, Some(2));
        assert_eq!(options(&appareils, Some("débranché")).1, Some(0));
        assert_eq!(options(&[], None), (Vec::new(), None));
        assert_eq!((garde(&appareils, 0), garde(&appareils, 2)), (None, Some("b".into())));
    }

    #[gpui_kit::test]
    fn un_appel_du_premier_signal_au_raccrochage(cx: &mut TestAppContext) {
        let releve = Arc::new(Mutex::new(Releve::default()));
        let etat = cx.new(|cx| {
            let mut etat = Etat::new(MOI, IdServeur(1));
            (etat.vocal, etat.ecran) = (Some(SALON), Ecran::Vocal(SALON));
            etat.presents.push(Present {
                id: ZOE,
                salon: SALON,
                niveau: 0.,
                micro_coupe: false,
                enceintes: false,
                partage: false,
                camera: false,
                depuis: 0,
            });
            crate::preferences::modifier(cx, |p| _ = p.muets.insert(ZOE.0));
            etat.appel.micro_coupe = true;
            etat.ligne_d_essai(Essai(releve.clone()), cx);
            etat
        });
        let lu = |f: &dyn Fn(&Releve) -> bool| f(&releve.lock().unwrap());
        assert!(lu(&|r| r.coupe && r.volumes.contains(&(Canal::Personne(ZOE.0), 0.))));
        etat.update(cx, |e, cx| e.signal(Signal::Connecte, cx));
        assert_eq!(
            etat.read_with(cx, |e, _| (e.phase(), e.presents.len())),
            (Some(Phase::Dedans), 2)
        );
        // Le micro qui revient n'est pas une nouvelle arrivée.
        etat.update(cx, |e, cx| {
            e.signal(Signal::SansMicro("Aucun micro.".into()), cx);
            e.signal(Signal::Connecte, cx);
            assert_eq!((e.presents.len(), e.avis.is_some()), (2, true));
        });

        // Fenêtre derrière : aucune lecture.
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert!(lu(&|r| r.lectures == 0));
        releve.lock().unwrap().voix_de_zoe = 0.3;
        etat.update(cx, |e, cx| {
            e.fenetre_active = true;
            e.accorder_lecture(cx);
        });
        let compte = Arc::new(Mutex::new(0));
        let vu = compte.clone();
        let _suivi = cx.update(|cx| cx.observe(&etat, move |_, _| *vu.lock().unwrap() += 1));
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        assert!(lu(&|r| r.lectures > 0 && r.lectures <= 30), "30 lectures par seconde au plus");
        assert_eq!(*compte.lock().unwrap(), 1, "un niveau stable ne redessine rien");
        etat.read_with(cx, |e, _| {
            let niveau = |id| e.presents.iter().find(|p| p.id == id).map(|p| p.niveau);
            assert_eq!((niveau(ZOE), niveau(MOI)), (Some(0.3125), Some(0.)));
        });
        // Repassée derrière : les anneaux s'éteignent.
        etat.update(cx, |e, cx| {
            e.fenetre_active = false;
            e.accorder_lecture(cx);
            assert!(e.presents.iter().all(|p| p.niveau == 0.));
            e.couper_casque(cx);
        });
        assert!(lu(&|r| r.sourdine));

        etat.update(cx, |e, cx| e.signal(Signal::Coupe("Le salon a fermé.".into()), cx));
        etat.read_with(cx, |e, _| {
            assert_eq!((e.vocal, e.phase(), e.presents.len()), (Some(SALON), None, 1));
            assert_eq!(e.avis.as_deref(), Some("Le salon a fermé."));
        });
        assert!(lu(&|r| r.raccroche));
    }
}
