//! La fenêtre « Ajouter un son » (maquette 03).

use std::{path::PathBuf, time::Duration};

use gpui_kit::{
    AnyElement, App, Context, DragMoveEvent, Empty, Entity, ExternalPaths, FocusHandle, FontWeight,
    KeyDownEvent, PathPromptOptions, Role, SharedString, Subscription, Task, Window,
    base::{
        Button,
        input::{InputEvent, InputState},
    },
    div,
    prelude::*,
    px,
};
use protocole::limites::{SON_DUREE_MAX_MS, SON_VOLUME_LUFS, SONS_PAR_SERVEUR};

use super::{Banque, COULEURS, ICONES, NOM_MAX, banque, exemple};
use crate::{
    composants::*,
    etat::Etat,
    jetons::{self, e},
    theme::{CouleurPad, couleurs},
};

/// Largeur de la courbe du fichier : la fenêtre moins ses marges.
const COURBE: f32 = 592.;
const DUREE_MAX: f32 = SON_DUREE_MAX_MS as f32 / 1000.;
const DUREE_MIN: f32 = 0.2;
const POIDS_MAX: u64 = 25 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Poignee {
    Debut,
    Fin,
}

/// Déplace une poignée en gardant la découpe dans le fichier et sous 10 secondes :
/// l'autre poignée suit si l'écart devient trop grand.
fn deplacer((debut, fin): (f32, f32), qui: Poignee, vers: f32, duree: f32) -> (f32, f32) {
    match qui {
        Poignee::Debut => {
            let debut = vers.clamp(0., (fin - DUREE_MIN).max(0.));
            (debut, fin.min(debut + DUREE_MAX))
        }
        Poignee::Fin => {
            let fin = vers.clamp((debut + DUREE_MIN).min(duree), duree);
            (debut.max(fin - DUREE_MAX), fin)
        }
    }
}

pub(super) fn nom_valide(nom: &str) -> bool {
    !nom.is_empty() && nom.chars().count() <= NOM_MAX
}

/// Le nom du fichier sans extension, avec des espaces et une majuscule.
fn nom_propose(fichier: &str) -> String {
    let base = fichier.rsplit_once('.').map_or(fichier, |(base, _)| base);
    let mut lettres = base.replace(['-', '_'], " ").chars().take(NOM_MAX).collect::<String>();
    if let Some(premiere) = lettres.chars().next() {
        lettres.replace_range(..premiere.len_utf8(), &premiere.to_uppercase().to_string());
    }
    lettres.trim().to_string()
}

/// Premier contrôle par le nom ; le serveur vérifie le vrai type.
fn refus(fichier: &str, poids: u64) -> Option<&'static str> {
    let extension = fichier.rsplit_once('.').map(|(_, x)| x.to_ascii_lowercase());
    if !matches!(extension.as_deref(), Some("mp3" | "wav" | "ogg" | "flac")) {
        Some("Ce format n'est pas accepté. Choisis un fichier MP3, WAV, OGG ou FLAC.")
    } else if poids > POIDS_MAX {
        Some("Ce fichier est trop long : 25 Mo au plus. Raccourcis-le, puis réessaie.")
    } else {
        None
    }
}

fn secondes(s: f32) -> String {
    format!("{s:.1}").replace('.', ",")
}

/// Grille d'icônes et pastilles de couleur.
pub(super) fn choix_apparence(
    icone_choisie: &'static str,
    couleur: CouleurPad,
    choisir_icone: impl Fn(usize, &mut App) + Clone + 'static,
    choisir_couleur: impl Fn(usize, &mut App) + Clone + 'static,
    cx: &App,
) -> AnyElement {
    let c = couleurs(cx);
    let halo = c.focus();
    let icones = ICONES.iter().enumerate().map(|(i, (nom, lu))| {
        let choisie = *nom == icone_choisie;
        let f = choisir_icone.clone();
        let halo = halo.clone();
        Button::new(("icone", i))
            .accessibility_label(*lu)
            .selected(choisie)
            .flex()
            .items_center()
            .justify_center()
            .size(jetons::CONTROLE)
            .rounded(jetons::RAYON_LIGNE)
            .cursor_pointer()
            .when(choisie, |b| b.bg(c.b4))
            .hover(|s| s.bg(c.b3))
            .focus_visible(|s| s.shadow(halo))
            .tooltip(infobulle(*lu))
            .child(icone_pleine(nom, if choisie { c.texte } else { c.secondaire }))
            .on_click(move |_, _, cx| f(i, cx))
    });
    let pastilles = COULEURS.iter().enumerate().map(|(i, (teinte, lu))| {
        let choisie = *teinte == couleur;
        let f = choisir_couleur.clone();
        let halo = c.halo(c.b2, c.texte);
        Button::new(("couleur", i))
            .accessibility_label(*lu)
            .selected(choisie)
            .size(e(8.))
            .rounded_full()
            .bg(teinte.couleur())
            .cursor_pointer()
            .relative()
            .when(choisie, |b| b.child(cerne(e(4.), px(2.), px(2.), teinte.couleur())))
            .focus_visible(|s| s.shadow(halo))
            .tooltip(infobulle(*lu))
            .on_click(move |_, _, cx| f(i, cx))
    });
    div()
        .flex()
        .flex_col()
        .gap(e(3.))
        .child(div().flex().flex_wrap().children(icones))
        .child(div().flex().gap(e(3.)).px(e(1.)).children(pastilles))
        .into_any_element()
}

struct Fichier {
    nom: SharedString,
    duree: f32,
    decoupe: (f32, f32),
}

pub struct AjoutSon {
    etat: Entity<Etat>,
    banque: Entity<Banque>,
    modale: Entity<EtatModale>,
    nom: Entity<InputState>,
    fichier: Option<Fichier>,
    erreur: Option<&'static str>,
    /// Mesure du volume en cours.
    mesure: Option<Task<()>>,
    /// Écoute en cours.
    ecoute: Option<Task<()>>,
    icone: &'static str,
    couleur: CouleurPad,
    apparence_ouverte: bool,
    poignees: [FocusHandle; 2],
    zone: FocusHandle,
    _abonnements: Vec<Subscription>,
}

impl AjoutSon {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let banque = banque(etat.entity_id(), cx);
        let modale = cx.new(|cx| EtatModale::new(cx));
        let nom = cx.new(|cx| InputState::new(window, cx).placeholder("Nom du son"));
        modale.update(cx, |m, cx| m.ouvrir(window, cx));
        let _abonnements = vec![
            cx.observe(&modale, |v, modale, cx| {
                if !modale.read(cx).est_ouverte() {
                    v.etat.update(cx, |e, cx| e.fermer(cx));
                }
                cx.notify();
            }),
            cx.observe(&banque, |_, _, cx| cx.notify()),
            cx.subscribe_in(&nom, window, |v, _, ev, window, cx| match ev {
                InputEvent::PressEnter { .. } => v.ajouter(window, cx),
                _ => cx.notify(),
            }),
        ];
        let depot = banque.update(cx, |b, _| b.depot.take());
        let mut vue = Self {
            etat,
            banque,
            modale,
            nom,
            fichier: None,
            erreur: None,
            mesure: None,
            ecoute: None,
            icone: ICONES[0].0,
            couleur: CouleurPad::Ciel,
            apparence_ouverte: false,
            poignees: [cx.focus_handle().tab_stop(true), cx.focus_handle().tab_stop(true)],
            zone: cx.focus_handle().tab_stop(true),
            _abonnements,
        };
        if let Some(fichier) = depot {
            vue.charger(&fichier, 0, window, cx);
        }
        vue
    }

    /// shortcut: courbe, durée et volume viennent de l'exemple, sans décoder le fichier ;
    /// à remplacer quand `media-api` saura l'analyser.
    fn charger(&mut self, fichier: &str, poids: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.erreur = refus(fichier, poids);
        (self.fichier, self.mesure, self.ecoute) = (None, None, None);
        if self.erreur.is_none() {
            self.fichier = Some(Fichier {
                nom: fichier.to_string().into(),
                duree: exemple::DUREE,
                decoupe: (exemple::DEBUT, exemple::FIN),
            });
            let propose = nom_propose(fichier);
            self.nom.update(cx, |n, cx| {
                n.set_value(propose, window, cx);
                n.focus(window, cx);
            });
        }
        cx.notify();
    }

    fn deposer(&mut self, chemins: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let Some(chemin) = chemins.first() else { return };
        let fichier = chemin.file_name().map_or_default(|n| n.to_string_lossy().into_owned());
        match std::fs::metadata(chemin) {
            Ok(infos) => {
                self.charger(&fichier, infos.len(), window, cx);
                if self.fichier.is_some() {
                    self.mesure = Some(cx.spawn(async move |vue, cx| {
                        cx.background_executor().timer(Duration::from_millis(600)).await;
                        let _ = vue.update(cx, |v, cx| {
                            v.mesure = None;
                            cx.notify();
                        });
                    }));
                }
            }
            Err(_) => {
                self.erreur = Some("Ce fichier est illisible. Choisis-en un autre.");
                cx.notify();
            }
        }
    }

    fn parcourir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let choix = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |vue, cx| {
            if let Ok(Ok(Some(chemins))) = choix.await {
                let _ = vue.update_in(cx, |v, window, cx| v.deposer(&chemins, window, cx));
            }
        })
        .detach();
    }

    fn regler(&mut self, qui: Poignee, vers: f32, cx: &mut Context<Self>) {
        if let Some(f) = &mut self.fichier {
            f.decoupe = deplacer(f.decoupe, qui, vers, f.duree);
            self.ecoute = None;
            cx.notify();
        }
    }

    fn ecouter(&mut self, cx: &mut Context<Self>) {
        if self.ecoute.take().is_none()
            && let Some(f) = &self.fichier
        {
            let duree = Duration::from_secs_f32(f.decoupe.1 - f.decoupe.0);
            self.ecoute = Some(cx.spawn(async move |vue, cx| {
                cx.background_executor().timer(duree).await;
                let _ = vue.update(cx, |v, cx| {
                    v.ecoute = None;
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }

    fn pret(&self, cx: &App) -> bool {
        self.fichier.is_some()
            && self.mesure.is_none()
            && !self.banque.read(cx).pleine()
            && nom_valide(self.nom.read(cx).value().trim())
    }

    fn ajouter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.pret(cx) {
            return;
        }
        let nom = self.nom.read(cx).value().trim().to_string();
        let (icone, couleur) = (self.icone, self.couleur);
        self.banque.update(cx, |b, cx| {
            b.ajouter(nom, icone, couleur);
            cx.notify();
        });
        self.modale.update(cx, |m, cx| m.fermer(window, cx));
    }

    fn zone_depot(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let halo = c.focus();
        div()
            .id("depot")
            .role(Role::Button)
            .aria_label("Choisir un fichier son")
            .track_focus(&self.zone)
            .focus_visible(|s| s.shadow(halo))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(e(2.))
            .h(e(46.))
            .mt(e(4.))
            .rounded(jetons::RAYON_SEGMENT)
            .border_2()
            .border_dashed()
            .border_color(if self.erreur.is_some() { c.danger } else { c.b4 })
            .bg(c.b0)
            .cursor_pointer()
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.border_color(c.accent))
            .on_drop(cx.listener(|v, chemins: &ExternalPaths, window, cx| {
                v.deposer(chemins.paths(), window, cx);
            }))
            .on_click(cx.listener(|v, _, window, cx| v.parcourir(window, cx)))
            .child(icone("upload-simple", c.discret).size(e(7.)))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Dépose un son ici"))
            .child(
                div()
                    .taille(jetons::TEXTE_SECONDAIRE)
                    .text_color(c.secondaire)
                    .child("ou clique pour choisir. MP3, WAV, OGG ou FLAC."),
            )
            .into_any_element()
    }

    fn poignee(&self, qui: Poignee, x: f32, valeur: f32, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let (rang, nom) = match qui {
            Poignee::Debut => (0, "Début de la découpe"),
            Poignee::Fin => (1, "Fin de la découpe"),
        };
        let halo = c.halo(c.b0, c.texte);
        div()
            .id(nom)
            .role(Role::Slider)
            .aria_label(format!("{nom}, {} secondes", secondes(valeur)))
            .track_focus(&self.poignees[rang])
            .focus_visible(|s| s.shadow(halo))
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(x))
            .w(e(2.5))
            .rounded(e(1.))
            .bg(c.anneau)
            .flex()
            .items_center()
            .justify_center()
            .cursor_col_resize()
            .child(div().w(e(0.5)).h(e(5.)).rounded(px(1.)).bg(c.sur_pad))
            .on_drag(qui, |_, _, _, cx| cx.new(|_| Empty))
            .on_key_down(cx.listener(move |v, ev: &KeyDownEvent, _, cx| {
                let pas = match ev.keystroke.key.as_str() {
                    "left" => -0.1,
                    "right" => 0.1,
                    _ => return,
                };
                v.regler(qui, valeur + pas, cx);
                cx.stop_propagation();
            }))
            .into_any_element()
    }

    fn courbe(&self, f: &Fichier, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let (debut, fin) = f.decoupe;
        let (gauche, droite) = (debut / f.duree * COURBE, fin / f.duree * COURBE);
        let barres = (0..)
            .zip(exemple::COURBE)
            .map(|(i, n)| {
                // Centre de la barre : 11 points de marge, une tous les 5.
                let x = 12.5 + 5. * i as f32;
                let dedans = x >= gauche && x <= droite - 5.;
                Barre {
                    niveau: f32::from(n) / 100.,
                    couleur: if dedans { c.texte } else { c.texte.opacity(0.22) },
                }
            })
            .collect();
        div()
            .id("courbe")
            .relative()
            .h(e(28.))
            .px(px(11.))
            .py(e(4.))
            .rounded(jetons::RAYON_SEGMENT)
            .bg(c.b0)
            .on_drag_move(cx.listener(|v, ev: &DragMoveEvent<Poignee>, _, cx| {
                let part = (ev.event.position.x - ev.bounds.left()) / ev.bounds.size.width;
                if let Some(duree) = v.fichier.as_ref().map(|f| f.duree) {
                    v.regler(*ev.drag(cx), part * duree, cx);
                }
            }))
            .child(CourbeAudio::new(barres, e(20.)))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(px(gauche))
                    .w(px(droite - gauche))
                    .border_2()
                    .border_color(c.anneau)
                    .rounded(jetons::RAYON_LIGNE),
            )
            .child(self.poignee(Poignee::Debut, gauche, debut, cx))
            .child(self.poignee(Poignee::Fin, droite - 8., fin, cx))
    }

    fn volumes(&self, cx: &App) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let colonne = |titre: &'static str, lufs: f32, echelle: f32, couleur| {
            let barres =
                exemple::ORIGINE.map(|n| Barre { niveau: f32::from(n) / 100. * echelle, couleur });
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .mb(e(2.))
                        .child(div().taille(jetons::TEXTE).text_color(c.secondaire).child(titre))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("−{} LUFS", lufs.abs())),
                        ),
                )
                .child(CourbeAudio::new(barres.to_vec(), e(11.)))
        };
        div()
            .flex()
            .items_center()
            .mt(e(6.))
            .child(colonne("Fichier d'origine", -5., 1., CouleurPad::Saumon.couleur()))
            .child(
                div()
                    .flex()
                    .justify_center()
                    .w(e(10.))
                    .pt(e(7.))
                    .child(icone("arrow-right", c.discret)),
            )
            .child(colonne("Dans OndCord", SON_VOLUME_LUFS, exemple::BAISSE, c.succes))
    }

    fn corps(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let Some(f) = &self.fichier else { return self.zone_depot(cx) };
        let ligne = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(e(3.))
            .mt(e(4.))
            .mb(e(2.5))
            .child(
                div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(f.nom.clone()),
            )
            .child(div().flex_none().text_color(c.secondaire).child(format!(
                "{} s sur {} s",
                secondes(f.decoupe.1 - f.decoupe.0),
                secondes(f.duree)
            )));
        let petit = || div().taille(jetons::TEXTE_SECONDAIRE).text_color(c.secondaire);
        let courbe = self.courbe(f, cx);
        let volumes = if self.mesure.is_some() {
            div()
                .flex()
                .items_center()
                .justify_center()
                .h(e(25.))
                .mt(e(6.))
                .child(petit().child("Mesure du volume…"))
                .into_any_element()
        } else {
            div()
                .child(self.volumes(cx))
                .child(
                    petit()
                        .mt(e(2.5))
                        .child("Trop fort, baissé de 9 dB pour rester au niveau des autres sons"),
                )
                .into_any_element()
        };
        let halo = c.focus();
        let ouverte = self.apparence_ouverte;
        let nom = div()
            .flex()
            .gap(e(3.))
            .mt(e(6.))
            .child(
                Button::new("apparence")
                    .accessibility_label("Choisir l'icône et la couleur")
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .w(e(12.))
                    .h(jetons::CHAMP)
                    .rounded(jetons::RAYON_SEGMENT)
                    .bg(c.b3)
                    .cursor_pointer()
                    .when(ouverte, |b| b.bg(c.b4))
                    .focus_visible(|s| s.shadow(halo))
                    .tooltip(infobulle("Choisir l'icône et la couleur"))
                    .child(icone(self.icone, c.texte).size(e(5.)))
                    .on_click({
                        let vue = cx.entity();
                        move |_, _, cx| {
                            vue.update(cx, |v, cx| {
                                v.apparence_ouverte = !v.apparence_ouverte;
                                cx.notify();
                            });
                        }
                    }),
            )
            .child(div().flex_1().min_w_0().child(Champ::new(&self.nom)));
        let apparence = ouverte.then(|| {
            let (v, w) = (cx.entity(), cx.entity());
            div().mt(e(3.)).child(choix_apparence(
                self.icone,
                self.couleur,
                move |i, cx| {
                    v.update(cx, |v, cx| {
                        v.icone = ICONES[i].0;
                        cx.notify();
                    });
                },
                move |i, cx| {
                    w.update(cx, |v, cx| {
                        v.couleur = COULEURS[i].0;
                        cx.notify();
                    });
                },
                cx,
            ))
        });
        div()
            .child(ligne)
            .child(courbe)
            .child(volumes)
            .child(nom)
            .children(apparence)
            .into_any_element()
    }
}

impl Render for AjoutSon {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = couleurs(cx);
        let erreur = if self.banque.read(cx).pleine() {
            Some(format!(
                "La soundboard est pleine ({SONS_PAR_SERVEUR} sons). Supprime un son d'abord."
            ))
        } else {
            self.erreur.map(Into::into)
        };
        let vue = cx.entity();
        let etat_modale = self.modale.clone();
        let fermer = move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| {
            etat_modale.update(cx, |m, cx| m.fermer(window, cx));
        };
        let corps = self.corps(cx);
        let actions = div()
            .flex()
            .gap(e(2.))
            .mt(e(6.))
            .when(self.fichier.is_some(), |d| {
                let vue = vue.clone();
                let bouton = if self.ecoute.is_some() {
                    Bouton::new("ecouter", "Arrêter").icone("stop")
                } else {
                    Bouton::new("ecouter", "Écouter").icone("play")
                };
                d.child(
                    bouton.grand().on_click(move |_, _, cx| vue.update(cx, |v, cx| v.ecouter(cx))),
                )
            })
            .child(div().flex_1())
            .child(Bouton::new("annuler", "Annuler").grand().on_click(fermer.clone()))
            .child(
                Bouton::new("ajouter", "Ajouter")
                    .principal()
                    .grand()
                    .desactive(!self.pret(cx))
                    .on_click(move |_, window, cx| vue.update(cx, |v, cx| v.ajouter(window, cx))),
            );
        let contenu = div()
            .id("ajout-son")
            .flex()
            .flex_col()
            .p(e(6.))
            // Fenêtre basse, choix d'icône ouvert : ça défile.
            .max_h(window.viewport_size().height - e(16.))
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .h(e(7.))
                    .child(div().titre(jetons::TITRE_20).child("Ajouter un son"))
                    .child(
                        div()
                            .mr(-e(2.))
                            .child(BoutonIcone::new("fermer", "x", "Fermer").on_click(fermer)),
                    ),
            )
            .child(corps)
            .when_some(erreur, |d, texte| {
                d.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(e(2.))
                        .mt(e(3.))
                        .text_color(c.danger)
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .child(icone("warning-circle", c.danger))
                        .child(texte),
                )
            })
            .child(actions);
        modale(&self.modale, "Ajouter un son", px(640.), contenu, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_decoupe_reste_sous_dix_secondes() {
        assert_eq!(deplacer((2., 5.), Poignee::Fin, 25., 30.), (15., 25.));
        assert_eq!(deplacer((15., 25.), Poignee::Debut, 1., 30.), (1., 11.));
        assert_eq!(deplacer((2., 5.), Poignee::Debut, 9., 30.), (5. - DUREE_MIN, 5.));
        assert_eq!(deplacer((2., 5.), Poignee::Fin, 99., 8.), (2., 8.));
    }

    #[test]
    fn controle_du_fichier() {
        assert_eq!(refus("a.MP3", 10), None);
        assert!(refus("a.pdf", 10).is_some());
        assert!(refus("a.wav", POIDS_MAX + 1).is_some());
        assert_eq!(nom_propose("trompette-triste.mp3"), "Trompette triste");
        assert_eq!(nom_propose("éclair.wav"), "Éclair");
    }
}
