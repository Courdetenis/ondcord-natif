//! La qualité de la connexion au salon vocal (maquette 32), au-dessus du bas de la colonne.

use std::time::Duration;

use gpui_kit::{
    App, Bounds, ClipboardItem, Context, Entity, FocusHandle, Hsla, KeyDownEvent, MouseButton,
    PathBuilder, Pixels, Render, Task, Window, canvas, div, point, prelude::*, px,
};
use video::{GenreVideo, MesuresVideo};

use super::exemple;
use crate::{
    composants::{menu::ombre, *},
    etat::Etat,
    jetons::{self, e},
    theme::couleurs,
};

/// Points de la courbe : un par seconde.
const SECONDES: usize = 60;

pub struct Connexion {
    etat: Entity<Etat>,
    /// Vide tant que rien ne mesure : la courbe ne s'invente pas.
    latences: Vec<f32>,
    focus: FocusHandle,
    _releve: Task<()>,
}

impl Connexion {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let reel = etat.read(cx).client.is_some();
        let releve = cx.spawn(async move |vue, cx| {
            // En exemple, rien ne bouge : aucune minuterie.
            if !reel {
                return;
            }
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if vue.update(cx, |v: &mut Self, cx| v.relever(cx)).is_err() {
                    return;
                }
            }
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let latences = if reel { Vec::new() } else { exemple::latences() };
        let mut vue = Self { etat, latences, focus, _releve: releve };
        vue.relever(cx);
        vue
    }

    fn relever(&mut self, cx: &mut Context<Self>) {
        let mesure = self.etat.read(cx).flux().and_then(|f| latence(&f.mesures()));
        if let Some(ms) = mesure {
            self.latences.push(ms);
            let trop = self.latences.len().saturating_sub(SECONDES);
            self.latences.drain(..trop);
        }
        cx.notify();
    }

    /// Ce que le panneau montre, ligne par ligne, et le titre.
    fn releve(&self, cx: &App) -> Releve {
        let etat = self.etat.read(cx);
        if etat.client.is_none() {
            return exemple::releve();
        }
        let mesures = etat.flux().map(|f| f.mesures());
        let latence = mesures.as_ref().and_then(latence);
        let pertes = mesures.as_ref().and_then(pertes);
        let mut lignes = Vec::new();
        if let Some(p) = pertes {
            lignes.push(("Paquets perdus".into(), pour_cent(p)));
        }
        // Le débit demandé par `audio` pour la voix.
        lignes.push(("Voix".into(), "Opus, 64 kb/s".into()));
        let recu = mesures.iter().flat_map(|m| &m.receptions);
        for r in recu.filter(|r| r.genre == GenreVideo::Partage && r.hauteur > 0) {
            let qui = etat.nom(protocole::IdUtilisateur(r.utilisateur));
            let detail = image(r.hauteur, r.decodees_s, r.debit_bits_s);
            lignes.push((format!("Partage de {qui}"), detail));
        }
        if let Some(p) = mesures.as_ref().and_then(|m| m.partage.as_ref()) {
            let detail = image(p.hauteur, p.envoyees_s, p.debit_bits_s);
            lignes.push(("Ton partage".into(), detail));
        }
        Releve { latence, pertes, lignes }
    }
}

pub(super) struct Releve {
    pub latence: Option<f32>,
    /// De 0 à 1.
    pub pertes: Option<f32>,
    pub lignes: Vec<(String, String)>,
}

/// L'aller et retour n'est connu que quand j'envoie une image.
fn latence(m: &MesuresVideo) -> Option<f32> {
    let envoi = m.partage.as_ref().or(m.webcam.as_ref())?;
    Some(envoi.aller_retour_ms).filter(|&ms| ms > 0.)
}

/// La pire des pertes connues, à l'envoi comme à la réception.
fn pertes(m: &MesuresVideo) -> Option<f32> {
    let envois = [&m.partage, &m.webcam].into_iter().flatten().map(|e| e.pertes);
    envois.chain(m.receptions.iter().map(|r| r.pertes)).reduce(f32::max)
}

fn pour_cent(part: f32) -> String {
    format!("{:.1} %", part * 100.).replace('.', ",")
}

fn image(hauteur: u32, images_s: f32, bits_s: u64) -> String {
    let debit = bits_s as f32 / 1_000_000.;
    format!("{hauteur}p à {images_s:.0}, {debit:.0} Mb/s")
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Qualite {
    Inconnue,
    Excellente,
    Moyenne,
    Mauvaise,
}

fn juger(latence: Option<f32>, pertes: Option<f32>) -> Qualite {
    let (ms, part) = match (latence, pertes) {
        (None, None) => return Qualite::Inconnue,
        (ms, part) => (ms.unwrap_or(0.), part.unwrap_or(0.)),
    };
    if ms > 200. || part > 0.08 {
        Qualite::Mauvaise
    } else if ms > 80. || part > 0.02 {
        Qualite::Moyenne
    } else {
        Qualite::Excellente
    }
}

/// La courbe des dernières secondes, l'échelle allant de zéro au plus haut pic.
fn courbe(valeurs: Vec<f32>, trait_: Hsla, filet: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |boite: Bounds<Pixels>, _, window, _| {
            let haut = valeurs.iter().copied().fold(1., f32::max);
            let pas = boite.size.width / valeurs.len().saturating_sub(1).max(1) as f32;
            let y = |v: f32| boite.bottom() - boite.size.height * (v / haut);
            for part in [0.5, 1.] {
                let mut ligne = PathBuilder::stroke(px(1.));
                ligne.move_to(point(boite.left(), y(haut * part)));
                ligne.line_to(point(boite.right(), y(haut * part)));
                if let Ok(ligne) = ligne.build() {
                    window.paint_path(ligne, filet);
                }
            }
            let mut chemin = PathBuilder::stroke(px(2.));
            for (i, &v) in valeurs.iter().enumerate() {
                let p = point(boite.left() + pas * i as f32, y(v));
                if i == 0 { chemin.move_to(p) } else { chemin.line_to(p) }
            }
            if let Ok(chemin) = chemin.build() {
                window.paint_path(chemin, trait_);
            }
        },
    )
    .w_full()
    .h(e(22.))
}

impl Render for Connexion {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let etat = self.etat.read(cx);
        // Raccroché : plus rien à montrer.
        let Some(salon) = etat.vocal.and_then(|id| etat.salon(id)) else {
            return div();
        };
        let ou = format!("{}, {}", salon.nom, exemple::DUREE);
        let releve = self.releve(cx);
        let (titre, couleur) = match juger(releve.latence, releve.pertes) {
            Qualite::Inconnue => ("Connexion au salon", c.secondaire),
            Qualite::Excellente => ("Connexion excellente", c.succes),
            Qualite::Moyenne => ("Connexion moyenne", c.anneau),
            Qualite::Mauvaise => ("Connexion mauvaise", c.erreur),
        };
        let rapport: Vec<String> = std::iter::once(format!("{titre} ({ou})"))
            .chain(releve.latence.map(|ms| format!("Latence : {ms:.0} ms")))
            .chain(releve.lignes.iter().map(|(nom, v)| format!("{nom} : {v}")))
            .collect();
        let latence = releve.latence.map(|ms| {
            div()
                .flex()
                .flex_col()
                .gap(e(3.))
                .p(e(2.5))
                .rounded(jetons::RAYON_IMAGE)
                .bg(c.b1)
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .child(div().text_color(c.secondaire).child(if self.latences.len() > 1 {
                            "Latence, 60 dernières secondes"
                        } else {
                            "Latence"
                        }))
                        .child(format!("{ms:.0} ms")),
                )
                .when(self.latences.len() > 1, |d| {
                    d.child(courbe(self.latences.clone(), c.accent, c.filet))
                })
        });
        let panneau = div()
            .id("connexion")
            .occlude()
            .absolute()
            .left(e(20.))
            .bottom(e(32.))
            .w(e(90.))
            .flex()
            .flex_col()
            .gap(e(3.))
            .p(e(4.))
            .rounded(jetons::RAYON_MODALE)
            .bg(c.fond_menu())
            .shadow(ombre(&c))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_start()
                    .child(div().flex_1().child(div().titre(jetons::TITRE_18).child(titre)).child(
                        div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.discret).child(ou),
                    ))
                    .child(icone_pleine("wifi-high", couleur).size(e(6.))),
            )
            .children(latence)
            .children(releve.lignes.into_iter().map(|(nom, valeur)| {
                div()
                    .flex()
                    .justify_between()
                    .child(div().text_color(c.secondaire).child(nom))
                    .child(valeur)
            }))
            .child(Bouton::new("copier-rapport", "Copier le rapport").icone("copy").on_click(
                cx.listener(move |_, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(rapport.join("\n")));
                }),
            ));
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|v, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    v.etat.update(cx, |e, cx| e.fermer(cx));
                }
            }))
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| v.etat.update(cx, |e, cx| e.fermer(cx))),
            )
            .child(panneau)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_connexion_se_juge_sur_ce_qui_est_mesure() {
        assert_eq!(juger(None, None), Qualite::Inconnue);
        assert_eq!(juger(Some(18.), Some(0.)), Qualite::Excellente);
        assert_eq!(juger(None, Some(0.05)), Qualite::Moyenne);
        assert_eq!(juger(Some(350.), None), Qualite::Mauvaise);
        assert_eq!(pour_cent(0.012), "1,2 %");
    }
}
