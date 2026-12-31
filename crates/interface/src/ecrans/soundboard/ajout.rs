//! La fenêtre « Ajouter un son » (maquette 03).

use std::{
    fs::File,
    io::Read as _,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, DragMoveEvent, Empty, Entity, ExternalPaths,
    FocusHandle, FontWeight, KeyDownEvent, PathPromptOptions, Pixels, Point, Role, SharedString,
    Subscription, Task, Window,
    base::{
        Button,
        input::{InputEvent, InputState},
        slider::SliderState,
    },
    div,
    prelude::*,
    px,
};
use protocole::{
    Geste,
    limites::{SON_DUREE_MAX_MS, SON_VOLUME_MAX, SONS_PAR_SERVEUR},
};

use super::{
    Banque, COULEURS, ICONES, NOM_MAX, Son, accorder, banque, couleur_envoyee, exemple,
    mesure::{self, Volume},
};
use crate::{
    appel::Phase,
    branchement::attendre_dans,
    composants::{
        menu::{self, Entree},
        *,
    },
    etat::Etat,
    jetons::{self, e},
    preferences::preferences,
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
        Some(FORMATS)
    } else if poids > POIDS_MAX {
        Some(TROP_LOURD)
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

/// Barres de la courbe du fichier, et de celles du volume.
const BARRES: usize = 114;
const BARRES_VOLUME: usize = 55;
/// Une poignée qui bouge ne relance la mesure qu'une fois arrêtée.
const REPOS: Duration = Duration::from_millis(150);
const FORMATS: &str = "Ce format n'est pas accepté. Choisis un fichier MP3, WAV, OGG ou FLAC.";
const TROP_LOURD: &str = "Ce fichier est trop long : 25 Mo au plus. Raccourcis-le, puis réessaie.";
const ILLISIBLE: &str = "Ce fichier est illisible. Choisis-en un autre.";

/// Le fichier lu, avec un serveur.
#[derive(Clone)]
struct Lu {
    echantillons: Arc<[f32]>,
    octets: Arc<Vec<u8>>,
}

struct Fichier {
    nom: SharedString,
    duree: f32,
    decoupe: (f32, f32),
    /// Sommets du fichier entier, de 0 à 1.
    courbe: Vec<f32>,
    /// Absent pendant la première mesure.
    volume: Option<Volume>,
    /// Absent en exemple.
    lu: Option<Lu>,
}

fn lire(chemin: &Path) -> Result<(Lu, Vec<f32>), SharedString> {
    // Un tube ou un fichier qui grossit annonce moins que ce qu'il donne.
    let mut octets = Vec::new();
    let lecture = File::open(chemin).and_then(|f| f.take(POIDS_MAX + 1).read_to_end(&mut octets));
    if lecture.map_err(|_| ILLISIBLE)? as u64 > POIDS_MAX {
        return Err(TROP_LOURD.into());
    }
    let echantillons = audio::lire_fichier(&octets).map_err(|e| e.to_string())?;
    if (echantillons.len() as f32) < DUREE_MIN * mesure::FREQUENCE {
        return Err("Ce son est trop court. Choisis-en un autre.".into());
    }
    let courbe = mesure::sommets(&echantillons, BARRES);
    Ok((Lu { echantillons, octets: Arc::new(octets) }, courbe))
}

pub struct AjoutSon {
    etat: Entity<Etat>,
    banque: Entity<Banque>,
    modale: Entity<EtatModale>,
    nom: Entity<InputState>,
    fichier: Option<Fichier>,
    erreur: Option<SharedString>,
    /// Lecture du fichier en cours.
    lecture: Option<Task<()>>,
    envoi: bool,
    /// Mesure du volume en cours.
    mesure: Option<Task<()>>,
    /// Écoute en cours.
    ecoute: Option<Task<()>>,
    /// Volume choisi pour ce son, de 0 à 150 %.
    volume: Entity<SliderState>,
    icone: &'static str,
    couleur: CouleurPad,
    /// Choisie à la main ; sinon elle suit la durée du passage. `Some(None)` : aucune.
    reaction: Option<Option<Geste>>,
    apparence_ouverte: bool,
    poignees: [FocusHandle; 2],
    zone: FocusHandle,
    _abonnements: Vec<Subscription>,
}

/// Les réactions proposées (`docs/01-produit.md`), « aucune » en dernier.
const REACTIONS: [Option<Geste>; 9] = [
    Some(Geste::Danse),
    Some(Geste::Sursaut),
    Some(Geste::Rire),
    Some(Geste::Applaudir),
    Some(Geste::Gg),
    Some(Geste::Facepalm),
    Some(Geste::Coeur),
    Some(Geste::Saut),
    None,
];

fn nom_reaction(reaction: Option<Geste>) -> &'static str {
    reaction.map_or("Aucune", Geste::nom)
}

/// Ce que le serveur fera du volume.
fn changement(gain: f32) -> SharedString {
    let suite = "pour rester au niveau des autres sons";
    match gain.round() {
        g if g < 0. => format!("Trop fort, baissé de {} dB {suite}", -g).into(),
        g if g > 0. => format!("Trop faible, monté de {g} dB {suite}").into(),
        _ => "Déjà au niveau des autres sons".into(),
    }
}

fn attente(texte: &'static str, hauteur: Pixels, cx: &App) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .h(hauteur)
        .taille(jetons::TEXTE_SECONDAIRE)
        .text_color(couleurs(cx).secondaire)
        .child(texte)
}

impl AjoutSon {
    pub fn new(etat: Entity<Etat>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let banque = banque(etat.entity_id(), cx);
        accorder(&etat, &banque, cx);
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
            cx.observe(&etat, |v, etat, cx| accorder(&etat, &v.banque, cx)),
            cx.subscribe_in(&nom, window, |v, _, ev, window, cx| match ev {
                InputEvent::PressEnter { .. } => v.ajouter(window, cx),
                _ => cx.notify(),
            }),
        ];
        let max = SON_VOLUME_MAX * 100.;
        let volume = cx.new(|_| SliderState::new().min(0.).max(max).step(5.).default_value(100.));
        let mut _abonnements = _abonnements;
        _abonnements.push(cx.observe(&volume, |_, _, cx| cx.notify()));
        let depot = banque.update(cx, |b, _| b.depot.take());
        let mut vue = Self {
            etat,
            banque,
            modale,
            nom,
            fichier: None,
            erreur: None,
            lecture: None,
            envoi: false,
            mesure: None,
            ecoute: None,
            volume,
            icone: ICONES[0].0,
            couleur: CouleurPad::Ciel,
            reaction: None,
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

    /// Le fichier de la maquette : rien n'est lu.
    fn charger(&mut self, fichier: &str, poids: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.erreur = refus(fichier, poids).map(Into::into);
        (self.fichier, self.mesure, self.ecoute) = (None, None, None);
        if self.erreur.is_none() {
            let courbe = exemple::COURBE.map(|n| f32::from(n) / 100.).to_vec();
            let fichier = Fichier {
                nom: fichier.to_string().into(),
                duree: exemple::DUREE,
                decoupe: (exemple::DEBUT, exemple::FIN),
                courbe,
                volume: Some(exemple::volume()),
                lu: None,
            };
            self.montrer(fichier, window, cx);
        }
        cx.notify();
    }

    fn montrer(&mut self, fichier: Fichier, window: &mut Window, cx: &mut Context<Self>) {
        let propose = nom_propose(&fichier.nom);
        self.fichier = Some(fichier);
        self.nom.update(cx, |n, cx| {
            n.set_value(propose, window, cx);
            n.focus(window, cx);
        });
        cx.notify();
    }

    /// Lit et décode hors du fil d'affichage. Un autre fichier choisi entre-temps le remplace.
    fn lire(&mut self, nom: String, chemin: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        (self.fichier, self.mesure, self.ecoute) = (None, None, None);
        let lecture = cx.background_executor().spawn(async move { lire(&chemin) });
        self.lecture = Some(cx.spawn_in(window, async move |vue, cx| {
            let lu = lecture.await;
            let _ = vue.update_in(cx, |v, window, cx| {
                v.lecture = None;
                match lu {
                    Ok(lu) => v.recevoir(nom, lu, window, cx),
                    Err(raison) => v.erreur = Some(raison),
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn recevoir(
        &mut self,
        nom: String,
        (lu, courbe): (Lu, Vec<f32>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let duree = lu.echantillons.len() as f32 / mesure::FREQUENCE;
        let fichier = Fichier {
            nom: nom.into(),
            duree,
            decoupe: (0., duree.min(DUREE_MAX)),
            courbe,
            volume: None,
            lu: Some(lu),
        };
        self.montrer(fichier, window, cx);
        self.mesurer(Duration::ZERO, cx);
    }

    /// Mesure le passage choisi. L'ancienne mesure reste à l'écran en attendant.
    fn mesurer(&mut self, repos: Duration, cx: &mut Context<Self>) {
        let Some((lu, decoupe)) =
            self.fichier.as_ref().and_then(|f| Some((f.lu.clone()?, f.decoupe)))
        else {
            return;
        };
        self.mesure = Some(cx.spawn(async move |vue, cx| {
            cx.background_executor().timer(repos).await;
            let calcul = async move {
                mesure::mesurer(mesure::passage(&lu.echantillons, decoupe), BARRES_VOLUME)
            };
            let volume = cx.background_executor().spawn(calcul).await;
            let _ = vue.update(cx, |v, cx| {
                v.mesure = None;
                if let Some(f) = &mut v.fichier {
                    f.volume = Some(volume);
                }
                cx.notify();
            });
        }));
    }

    fn deposer(&mut self, chemins: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let Some(chemin) = chemins.first() else { return };
        let fichier = chemin.file_name().map_or_default(|n| n.to_string_lossy().into_owned());
        match std::fs::metadata(chemin) {
            Ok(infos) if self.etat.read(cx).client.is_some() => {
                self.erreur = refus(&fichier, infos.len()).map(Into::into);
                if self.erreur.is_none() {
                    self.lire(fichier, chemin.clone(), window, cx);
                }
                cx.notify();
            }
            Ok(infos) => {
                self.charger(&fichier, infos.len(), window, cx);
                if let Some(f) = &mut self.fichier {
                    f.volume = None;
                    self.mesure = Some(cx.spawn(async move |vue, cx| {
                        cx.background_executor().timer(Duration::from_millis(600)).await;
                        let _ = vue.update(cx, |v, cx| {
                            v.mesure = None;
                            if let Some(f) = &mut v.fichier {
                                f.volume = Some(exemple::volume());
                            }
                            cx.notify();
                        });
                    }));
                }
            }
            Err(_) => {
                self.erreur = Some(ILLISIBLE.into());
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
            // Hors exemple, ce qui est lancé se finit : le bouton reste pris jusque-là.
            if f.lu.is_none() {
                self.ecoute = None;
            }
            self.mesurer(REPOS, cx);
            cx.notify();
        }
    }

    /// 1 : le volume commun.
    fn choisi(&self, cx: &App) -> f32 {
        self.volume.read(cx).value().end() / 100.
    }

    /// Celle qui partira : le choix, ou la proposition selon la durée du passage.
    fn reaction(&self) -> Option<Geste> {
        self.reaction.unwrap_or_else(|| {
            let f = self.fichier.as_ref()?;
            Some(Geste::d_un_son(((f.decoupe.1 - f.decoupe.0) * 1000.).round() as u32))
        })
    }

    fn choisir_reaction(&mut self, a: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let actuelle = self.reaction();
        let vue = cx.entity();
        let entrees = REACTIONS
            .map(|r| {
                let vue = vue.clone();
                Entree::action(nom_reaction(r), move |_, cx| {
                    vue.update(cx, |v, cx| {
                        v.reaction = Some(r);
                        cx.notify();
                    });
                })
                .radio(r == actuelle)
            })
            .into_iter()
            .collect();
        menu::ouvrir(a, entrees, window, cx);
    }

    /// Fait entendre le passage comme il sonnera, au volume choisi pour la soundboard.
    fn faire_entendre(&mut self, lu: &Lu, cx: &mut Context<Self>) {
        let Some(f) = &self.fichier else { return };
        let choisi = self.choisi(cx);
        let gain = f.volume.as_ref().map_or(1., |v| v.au_volume(choisi));
        let passage: Arc<[f32]> =
            mesure::passage(&lu.echantillons, f.decoupe).iter().map(|x| x * gain).collect();
        if self.etat.read(cx).phase() == Some(Phase::Dedans) {
            return self.etat.update(cx, |etat, _| etat.jouer_ici(passage));
        }
        let gardees = preferences(cx);
        let (sortie, volume) = (gardees.sortie, gardees.volumes[1] / 100.);
        let jouer = async move { audio::jouer_hors_appel(sortie, passage, volume) };
        let jouer = cx.background_executor().spawn(jouer);
        cx.spawn(async move |vue, cx| {
            if let Err(raison) = jouer.await {
                let _ = vue.update(cx, |v, cx| {
                    v.ecoute = None;
                    v.erreur = Some(raison.to_string().into());
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn ecouter(&mut self, cx: &mut Context<Self>) {
        if let Some(lu) = self.fichier.as_ref().and_then(|f| f.lu.clone()) {
            if self.ecoute.is_some() {
                return;
            }
            self.erreur = None;
            self.faire_entendre(&lu, cx);
        }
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
        let volume = self.fichier.as_ref().and_then(|f| f.volume.as_ref());
        volume.is_some_and(|v| !v.silencieux())
            && !self.envoi
            && !self.banque.read(cx).pleine()
            && nom_valide(self.nom.read(cx).value().trim())
    }

    fn ajouter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.pret(cx) {
            return;
        }
        let nom = self.nom.read(cx).value().trim().to_string();
        let (icone, couleur) = (self.icone, self.couleur);
        let volume = self.choisi(cx);
        let reaction = self.reaction();
        let etat = self.etat.read(cx);
        if let (Some(client), Some(f)) = (&etat.client, &self.fichier)
            && let Some(lu) = &f.lu
        {
            let ms = |s: f32| (s * 1000.).round() as u32;
            let debut_ms = ms(f.decoupe.0);
            let infos = protocole::AjoutSon {
                nom,
                icone: icone.into(),
                couleur: couleur_envoyee(couleur),
                debut_ms,
                // L'arrondi ne doit pas dépasser les dix secondes.
                fin_ms: ms(f.decoupe.1).min(debut_ms + SON_DUREE_MAX_MS),
                volume,
                reaction,
            };
            let octets = lu.octets.to_vec();
            let demande = client.ajouter_son(etat.serveur_des_sons(), infos, octets);
            (self.envoi, self.erreur) = (true, None);
            attendre_dans(demande, window, cx, |v, reponse, window, cx| {
                v.envoi = false;
                match reponse {
                    Ok(son) => {
                        v.etat.update(cx, |etat, cx| {
                            etat.ajouter_son(son);
                            cx.notify();
                        });
                        v.modale.update(cx, |m, cx| m.fermer(window, cx));
                    }
                    Err(raison) => v.erreur = Some(raison),
                }
            });
            cx.notify();
            return;
        }
        let duree_ms = self
            .fichier
            .as_ref()
            .map_or(0, |f| ((f.decoupe.1 - f.decoupe.0) * 1000.).round() as u32);
        self.banque.update(cx, |b, cx| {
            b.ajouter(Son { id: 0, nom, icone, couleur, reaction, duree_ms });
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
            .zip(&f.courbe)
            .map(|(i, n)| {
                // Centre de la barre : 11 points de marge, une tous les 5.
                let x = 12.5 + 5. * i as f32;
                let dedans = x >= gauche && x <= droite - 5.;
                Barre { niveau: *n, couleur: if dedans { c.texte } else { c.texte.opacity(0.22) } }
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

    fn volumes(&self, volume: &Volume, cx: &App) -> impl IntoElement + use<> {
        let c = couleurs(cx);
        let colonne = |titre: &'static str, lufs: f32, echelle: f32, couleur| {
            let barres = volume.courbe.iter();
            let barres = barres.map(|n| Barre { niveau: (n * echelle).min(1.), couleur }).collect();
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
                                .child(format!("−{} LUFS", lufs.abs().round())),
                        ),
                )
                .child(CourbeAudio::new(barres, e(11.)))
        };
        div()
            .flex()
            .items_center()
            .mt(e(6.))
            .child(colonne("Fichier d'origine", volume.lufs, 1., CouleurPad::Saumon.couleur()))
            .child(
                div()
                    .flex()
                    .justify_center()
                    .w(e(10.))
                    .pt(e(7.))
                    .child(icone("arrow-right", c.discret)),
            )
            .child(colonne("Dans OndCord", volume.lufs + volume.gain, volume.echelle, c.succes))
    }

    fn corps(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = couleurs(cx);
        let Some(f) = &self.fichier else {
            if self.lecture.is_some() {
                return attente("Lecture du fichier…", e(46.), cx).mt(e(4.)).into_any_element();
            }
            return self.zone_depot(cx);
        };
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
        let volumes = match &f.volume {
            None => attente("Mesure du volume…", e(25.), cx).mt(e(6.)).into_any_element(),
            Some(volume) if volume.silencieux() => {
                attente("Ce passage est silencieux. Choisis-en un autre.", e(25.), cx)
                    .mt(e(6.))
                    .into_any_element()
            }
            Some(volume) => div()
                .child(self.volumes(volume, cx))
                .child(petit().mt(e(2.5)).child(changement(volume.gain)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(e(3.))
                        .mt(e(3.))
                        .child(petit().flex_none().child("Volume de ce son"))
                        .child(Curseur::new(&self.volume, "Volume de ce son"))
                        .child(
                            div()
                                .flex_none()
                                .w(e(12.))
                                .text_right()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("{:.0} %", self.choisi(cx) * 100.)),
                        ),
                )
                .into_any_element(),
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(e(3.))
                    .mt(e(3.))
                    .child(petit().flex_1().child("Réaction des bonshommes"))
                    .child(
                        Bouton::new("reaction", nom_reaction(self.reaction()))
                            .icone("hand-waving")
                            .on_click(cx.listener(|v, ev: &ClickEvent, window, cx| {
                                v.choisir_reaction(ev.position(), window, cx);
                            })),
                    ),
            )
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
            self.erreur.clone().map(Into::into)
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
                let reel = self.fichier.as_ref().is_some_and(|f| f.lu.is_some());
                // shortcut: une écoute lancée va à son bout, dix secondes au plus ; à revoir si
                // `audio` sait la couper.
                let bouton = if reel {
                    let mesure = self.fichier.as_ref().is_some_and(|f| f.volume.is_some());
                    Bouton::new("ecouter", "Écouter")
                        .icone("play")
                        .desactive(self.ecoute.is_some() || !mesure)
                } else if self.ecoute.is_some() {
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
                Bouton::new("ajouter", if self.envoi { "Envoi…" } else { "Ajouter" })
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
                        .text_color(c.erreur)
                        .taille(jetons::TEXTE_SECONDAIRE)
                        .child(icone("warning-circle", c.erreur))
                        .child(texte),
                )
            })
            .child(actions);
        modale(&self.modale, "Ajouter un son", px(640.), contenu, cx)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    /// `/dev/zero` annonce zéro octet et n'en finit pas.
    #[cfg(unix)]
    #[test]
    fn la_lecture_s_arrete_a_vingt_cinq_megaoctets() {
        assert_eq!(lire(Path::new("/dev/zero")).err().unwrap().as_ref(), TROP_LOURD);
    }

    use gpui_kit::{TestAppContext, base::Root, test::TestWindowExt as _};
    use protocole::{CodeErreur, IdFichier, IdServeur, IdSon, IdUtilisateur};

    use super::*;
    use crate::{
        ecrans::soundboard::mesure::son_pur,
        etat::Ecran,
        exemple::LE_CANAPE,
        faux_serveur::{FauxServeur, attendre, personne, photographier, refuser, repondre},
    };

    /// Douze secondes : deux faibles, puis dix fortes.
    fn fichier() -> (Lu, Vec<f32>) {
        let echantillons: Arc<[f32]> =
            [son_pur(-40., 2.), son_pur(-5., 10.)].iter().flat_map(|s| s.iter().copied()).collect();
        let courbe = mesure::sommets(&echantillons, BARRES);
        (Lu { echantillons, octets: Arc::new(b"RIFF".to_vec()) }, courbe)
    }

    #[gpui_kit::test]
    fn decouper_mesurer_et_envoyer(cx: &mut TestAppContext) {
        // La première tentative échoue : tout reste en place, et la seconde passe.
        let corps = Arc::new(Mutex::new(Vec::new()));
        let recu = corps.clone();
        let reponses = move |demande: &str, octets: &[u8]| {
            assert_eq!(demande, "POST /serveurs/1/sons");
            let mut recu = recu.lock().unwrap();
            recu.push(String::from_utf8_lossy(octets).into_owned());
            if recu.len() == 1 {
                return refuser(CodeErreur::TropRapide, "Attends une minute.");
            }
            repondre(&protocole::Son {
                reaction: Some(protocole::Geste::Sursaut),
                id: IdSon(7),
                serveur: IdServeur(1),
                nom: "Trompette".into(),
                icone: "music-note".into(),
                couleur: protocole::CouleurPad::Ciel,
                position: 0,
                duree_ms: 9900,
                fichier: IdFichier("0".repeat(64)),
                ajoute_par: IdUtilisateur(1),
            })
        };
        let faux = FauxServeur::connecte(personne(1), reponses);
        cx.executor().allow_parking();
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let etat = cx.new(|_| Etat {
            client: Some(faux.client.clone()),
            ecran: Ecran::Vocal(LE_CANAPE),
            ..crate::exemple::etat()
        });
        let suivi = etat.clone();
        let mut vue = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let ajout = cx.new(|cx| AjoutSon::new(suivi, window, cx));
            vue = Some(ajout.clone());
            Root::new(ajout, window, cx)
        });
        let vue = vue.unwrap();
        vue.update_in(cx, |v, window, cx| {
            v.recevoir("trompette.wav".into(), fichier(), window, cx);
        });
        let mesure = |v: &AjoutSon| {
            let f = v.fichier.as_ref().unwrap();
            f.volume.as_ref().filter(|_| v.mesure.is_none()).map(|v| v.gain.round())
        };
        attendre("mesure", cx, |cx| vue.read_with(cx, |v, _| mesure(v)) == Some(-6.));

        // Ne garder que le passage faible change la mesure.
        vue.update(cx, |v, cx| v.regler(Poignee::Fin, 2., cx));
        attendre("nouvelle mesure", cx, |cx| {
            vue.read_with(cx, |v, _| mesure(v)).is_some_and(|gain| gain > 20.)
        });
        vue.update(cx, |v, cx| v.regler(Poignee::Fin, 12., cx));
        attendre("mesure du passage fort", cx, |cx| {
            vue.read_with(cx, |v, _| mesure(v)) == Some(-6.)
        });

        cx.update(|window, cx| window.press("enter", cx));
        attendre("refus", cx, |cx| {
            vue.read_with(cx, |v, _| v.erreur.as_deref() == Some("Attends une minute."))
        });
        vue.read_with(cx, |v, _| assert!(v.fichier.is_some() && !v.envoi));
        cx.update(|window, cx| window.press("enter", cx));
        attendre("ajout", cx, |cx| etat.read_with(cx, |e, _| e.sons.len() == 1));
        let recus = corps.lock().unwrap();
        for attendu in [r#""debut_ms":2000"#, r#""fin_ms":12000"#, r#""nom":"Trompette""#, "RIFF"] {
            assert!(recus[1].contains(attendu), "{attendu} absent de {}", recus[1]);
        }
    }

    #[test]
    #[ignore = "photographie la fenêtre avec un serveur, à regarder"]
    fn photo_ajout() {
        let faux = FauxServeur::connecte(personne(1), |_, _| repondre(&()));
        photographier(
            &faux,
            "ajout-vide",
            false,
            |etat, cx| {
                etat.aller(Ecran::Vocal(LE_CANAPE), cx);
                etat.ouvrir(crate::etat::Superposition::AjoutSon, cx);
            },
            &[],
        );
    }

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
