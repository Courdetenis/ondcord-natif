//! Ce que l'application consomme et ce que la vidéo donne vraiment.

use std::time::Duration;

use gpui_kit::{AnyElement, Context, FontWeight, SharedString, Task, div, prelude::*};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use video::{GenreVideo, MesuresEnvoi, MesuresReception, MesuresVideo};

use super::{Reglages, communs::*, exemple, pages::page};
use crate::{jetons::e, theme::couleurs};

#[derive(Default, PartialEq)]
pub(super) struct Releve {
    /// Part de tout le processeur, en pour cent, puis octets de mémoire.
    application: Option<(f32, u64)>,
    video: MesuresVideo,
}

/// Lit une fois par seconde, fenêtre devant seulement.
pub(super) fn relever(cx: &mut Context<Reglages>) -> Task<()> {
    cx.spawn(async move |vue, cx| {
        let mut systeme = System::new();
        loop {
            let lecture = cx.background_executor().spawn(async move {
                let application = consommation(&mut systeme);
                (systeme, application)
            });
            let (rendu, application) = lecture.await;
            systeme = rendu;
            let suite = vue.update(cx, |vue, cx| {
                let etat = vue.etat.read(cx);
                let video = etat.flux().map(|f| f.mesures()).unwrap_or_default();
                let releve = Releve { application, video };
                if etat.fenetre_visible && vue.releve != releve {
                    vue.releve = releve;
                    cx.notify();
                }
            });
            if suite.is_err() {
                return;
            }
            cx.background_executor().timer(Duration::from_secs(1)).await;
        }
    })
}

fn consommation(systeme: &mut System) -> Option<(f32, u64)> {
    let moi = sysinfo::get_current_pid().ok()?;
    let quoi = ProcessRefreshKind::new().with_cpu().with_memory();
    systeme.refresh_processes_specifics(ProcessesToUpdate::Some(&[moi]), quoi);
    let processus = systeme.process(moi)?;
    let coeurs = std::thread::available_parallelism().map_or(1, usize::from);
    Some((processus.cpu_usage() / coeurs as f32, processus.memory()))
}

type Ligne = (SharedString, SharedString);

fn debit(bits_s: u64) -> String {
    format!("{:.1} Mb/s", bits_s as f64 / 1e6).replace('.', ",")
}

fn envoi(quoi: &str, m: &MesuresEnvoi) -> [Ligne; 2] {
    let image = format!("{}p à {:.0}, {}", m.hauteur, m.envoyees_s, debit(m.debit_bits_s));
    let encodeur = format!(
        "{}{}, {:.1} ms par image",
        m.encodeur.nom,
        if m.encodeur.materiel { "" } else { " (processeur)" },
        m.encodage_ms
    );
    [
        (quoi.to_owned().into(), image.into()),
        ("Encodeur actif".into(), encodeur.replace('.', ",").into()),
    ]
}

fn reception(nom: SharedString, m: &MesuresReception) -> Ligne {
    let quoi = match m.genre {
        GenreVideo::Partage => format!("Partage de {nom}"),
        GenreVideo::Webcam => format!("Webcam de {nom}"),
    };
    let mut valeur = format!("{}p à {:.0}, {}", m.hauteur, m.decodees_s, debit(m.debit_bits_s));
    if let Some(latence) = m.latence_ms {
        valeur += &format!(", {latence:.0} ms de retard");
    }
    (quoi.into(), valeur.into())
}

impl Reglages {
    fn mesures(&self, cx: &Context<Self>) -> Vec<Ligne> {
        if !self.reel {
            return exemple::MESURES.map(|(nom, valeur)| (nom.into(), valeur.into())).into();
        }
        let mut lignes = Vec::new();
        if let Some((processeur, memoire)) = self.releve.application {
            lignes.push(("Processeur".into(), format!("{processeur:.0} %").into()));
            lignes.push(("Mémoire".into(), format!("{} Mo", memoire / 1_048_576).into()));
        }
        let video = &self.releve.video;
        // La webcam ne passe par le réseau que si elle filme : une seule latence suffit.
        if let Some(m) = video.partage.as_ref().or(video.webcam.as_ref()) {
            lignes.push(("Latence".into(), format!("{:.0} ms", m.aller_retour_ms).into()));
        }
        for (quoi, mesures) in [("Ton partage", &video.partage), ("Ta webcam", &video.webcam)] {
            lignes.extend(mesures.iter().flat_map(|m| envoi(quoi, m)));
        }
        let etat = self.etat.read(cx);
        lignes.extend(
            video
                .receptions
                .iter()
                .map(|m| reception(etat.nom(protocole::IdUtilisateur(m.utilisateur)), m)),
        );
        lignes
    }

    pub(super) fn performances(&self, cx: &Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let video = &self.releve.video;
        let calme =
            video.partage.is_none() && video.webcam.is_none() && video.receptions.is_empty();
        page("Performances")
            .children(self.mesures(cx).into_iter().map(|(nom, valeur)| {
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .h(e(11.))
                    .border_b_1()
                    .border_color(c.filet)
                    .child(nom)
                    .child(div().text_color(c.secondaire).child(valeur))
            }))
            .when(!self.reel || calme, |d| {
                d.child(
                    explication(
                        match self.reel {
                            true => "Partage ou regarde un écran pour voir les mesures de la vidéo",
                            false => "Valeurs d'exemple tant que la vidéo n'est pas branchée",
                        },
                        cx,
                    )
                    .mt(e(3.)),
                )
            })
            .child(
                ligne(
                    "Codec",
                    "Le même pour tout le monde, lisible partout",
                    div().font_weight(FontWeight::SEMIBOLD).child("H.264"),
                    cx,
                )
                .mt(e(4.)),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ce_processus_se_mesure() {
        let mut systeme = System::new();
        let (processeur, memoire) = consommation(&mut systeme).unwrap();
        assert!((0. ..=100.).contains(&processeur) && memoire > 1_048_576);
        assert_eq!(debit(7_640_000), "7,6 Mb/s");
    }
}
