//! L'essai du micro et de la sortie hors d'un appel, à l'arrivée et dans les réglages.

use std::sync::Arc;

use gpui_kit::{Context, EventEmitter, SharedString, Task};
use media_api::{ErreurMedia, NiveauxMicro, ReglagesAudio};

use crate::appel::LECTURE;

#[cfg(not(test))]
mod systeme {
    pub use audio::{EssaiMicro, jouer_hors_appel};
}

/// Aucun essai n'ouvre le micro ni la sortie de la personne qui le lance.
#[cfg(test)]
pub(crate) mod systeme {
    use std::{cell::Cell, sync::Arc};

    use media_api::{ErreurMedia, NiveauxMicro, ReglagesAudio, Resultat};

    thread_local! {
        pub static OUVERTS: Cell<usize> = const { Cell::new(0) };
        pub static REECOUTES: Cell<usize> = const { Cell::new(0) };
    }

    pub struct EssaiMicro;

    impl EssaiMicro {
        pub fn demarrer(reglages: ReglagesAudio) -> Resultat<Self> {
            if reglages.micro.as_deref() == Some("absent") {
                return Err(ErreurMedia::Introuvable);
            }
            OUVERTS.set(OUVERTS.get() + 1);
            Ok(Self)
        }
        pub fn niveaux(&self) -> NiveauxMicro {
            NiveauxMicro { capte: 0.6, envoye: 0.4, parle: true }
        }
        pub fn reecouter(&self) {
            REECOUTES.set(REECOUTES.get() + 1);
        }
    }

    impl Drop for EssaiMicro {
        fn drop(&mut self) {
            OUVERTS.set(OUVERTS.get() - 1);
        }
    }

    pub fn jouer_hors_appel(_: Option<String>, _: Arc<[f32]>, _: f32) -> Resultat<()> {
        Ok(())
    }
}

/// Le micro est ouvert tant que cette valeur vit.
pub(crate) struct EssaiMicro {
    appareil: Option<systeme::EssaiMicro>,
    _lecture: Task<()>,
}

pub(crate) enum SignalEssai {
    /// Trente fois par seconde, dès que le micro est ouvert.
    Niveaux(NiveauxMicro),
    /// L'essai est fini, avec quoi faire.
    Echec(SharedString),
}

impl EventEmitter<SignalEssai> for EssaiMicro {}

impl EssaiMicro {
    pub fn new(reglages: ReglagesAudio, cx: &mut Context<Self>) -> Self {
        let ouverture =
            cx.background_executor().spawn(async { systeme::EssaiMicro::demarrer(reglages) });
        let _lecture = cx.spawn(async move |vue, cx| {
            let ouvert = ouverture.await;
            let ouvert = vue.update(cx, |vue: &mut Self, cx| match ouvert {
                Ok(appareil) => {
                    vue.appareil = Some(appareil);
                    true
                }
                Err(erreur) => {
                    cx.emit(SignalEssai::Echec(conseil(&erreur)));
                    false
                }
            });
            if !ouvert.unwrap_or(false) {
                return;
            }
            loop {
                cx.background_executor().timer(LECTURE).await;
                let suite = vue.update(cx, |vue, cx| {
                    let niveaux = vue.appareil.as_ref().map(|a| a.niveaux());
                    cx.emit(SignalEssai::Niveaux(niveaux.unwrap_or_default()));
                });
                if suite.is_err() {
                    return;
                }
            }
        });
        Self { appareil: None, _lecture }
    }

    /// Rejoue les cinq dernières secondes, comme les autres les entendraient.
    pub fn reecouter(&self) {
        if let Some(appareil) = &self.appareil {
            appareil.reecouter();
        }
    }
}

fn conseil(erreur: &ErreurMedia) -> SharedString {
    match erreur {
        ErreurMedia::Introuvable => "Aucun micro détecté. Branche-en un, puis réessaie.".into(),
        ErreurMedia::Refuse => {
            "Ton système bloque le micro. Autorise OndCord dans ses réglages de \
                                confidentialité, puis réessaie."
                .into()
        }
        autre => format!("Le micro ne s'ouvre pas : {autre}").into(),
    }
}

/// Deux notes douces dans la sortie choisie.
pub(crate) fn jouer_repere(sortie: Option<String>) -> Result<(), SharedString> {
    systeme::jouer_hors_appel(sortie, repere(), 1.).map_err(|e| e.to_string().into())
}

/// 48 kHz, une demi-seconde par note, sans clic au début ni à la fin.
fn repere() -> Arc<[f32]> {
    const NOTE: usize = 24_000;
    let echantillon = |i: usize| {
        let (frequence, place) = (if i < NOTE { 523.25 } else { 659.25 }, i % NOTE);
        let enveloppe = (place as f32 / NOTE as f32 * std::f32::consts::PI).sin();
        let phase = std::f32::consts::TAU * frequence * (place as f32 / 48_000.);
        0.2 * enveloppe * phase.sin()
    };
    (0..2 * NOTE).map(echantillon).collect()
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, TestAppContext, base::Root};

    use super::{
        systeme::{OUVERTS, REECOUTES},
        *,
    };
    use crate::{
        application::Application,
        etat::{Ecran, Etape, PageReglages},
        faux_serveur::{FauxServeur, personne, refuser},
        preferences::modifier,
    };

    #[test]
    fn le_repere_commence_et_finit_en_silence() {
        let son = repere();
        assert_eq!(son.len(), 48_000);
        assert!(son[0].abs() < 1e-3 && son[47_999].abs() < 1e-3);
        assert!(son.iter().all(|x| x.abs() <= 0.2));
    }

    /// Le micro ne reste jamais ouvert : ni après l'essai, ni en quittant la page.
    #[gpui_kit::test]
    fn le_micro_se_referme_toujours(cx: &mut TestAppContext) {
        let faux = FauxServeur::connecte(personne(1), |_, _| {
            refuser(protocole::CodeErreur::Introuvable, "Rien ici.")
        });
        cx.executor().allow_parking();
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let mut etat = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let vue = cx.new(Application::exemple);
            etat = Some(vue.read(cx).etat.clone());
            Root::new(vue, window, cx)
        });
        cx.simulate_resize(gpui_kit::size(gpui_kit::px(1440.), gpui_kit::px(900.)));
        let etat = etat.unwrap();
        let aller = |ecran, cx: &mut gpui_kit::VisualTestContext| {
            etat.update(cx, |e, cx| {
                e.client = Some(faux.client.clone());
                (e.fenetre_active, e.fenetre_visible) = (true, true);
                e.aller(ecran, cx);
            });
            cx.run_until_parked();
        };
        let toucher = |id: &'static str, cx: &mut gpui_kit::VisualTestContext| {
            let place = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} absent"));
            cx.simulate_click(place.center(), Default::default());
            cx.run_until_parked();
        };
        let attendre = |ms, cx: &mut gpui_kit::VisualTestContext| {
            for _ in 0..ms / 50 {
                cx.executor().advance_clock(std::time::Duration::from_millis(50));
                cx.run_until_parked();
            }
        };

        aller(Ecran::Reglages(PageReglages::VoixEtSon), cx);
        assert_eq!(OUVERTS.get(), 0, "seulement à la demande");
        toucher("essai-micro", cx);
        assert_eq!(OUVERTS.get(), 1);
        aller(Ecran::Reglages(PageReglages::Webcam), cx);
        assert_eq!(OUVERTS.get(), 0, "quitter la page le referme");

        aller(Ecran::Bienvenue(Etape::Micro), cx);
        assert_eq!(OUVERTS.get(), 0);
        toucher("essai-micro", cx);
        attendre(3000, cx);
        assert_eq!((OUVERTS.get(), REECOUTES.get()), (1, 0));
        attendre(3000, cx);
        assert_eq!((OUVERTS.get(), REECOUTES.get()), (1, 1), "réécoute dès la fin de la prise");
        attendre(5000, cx);
        assert_eq!(OUVERTS.get(), 0);
        cx.update(|_, cx| modifier(cx, |p| p.micro = Some("absent".into())));
        toucher("essai-micro", cx);
        attendre(200, cx);
        assert_eq!(OUVERTS.get(), 0);
    }
}
