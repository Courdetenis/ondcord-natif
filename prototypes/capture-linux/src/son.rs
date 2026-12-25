//! Son des autres applications : notre nœud est relié à chaque flux de sortie sauf ceux d'OndCord.
//!
//! PipeWire additionne lui-même les flux reliés à une même entrée. Les liens appartiennent à notre
//! connexion : ils disparaissent avec elle, même après un arrêt brutal.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    rc::Rc,
    sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    time::Duration,
};

use anyhow::Result;
use pipewire::{
    self as pw,
    link::Link,
    node::{Node, NodeChangeMask, NodeListener},
    properties::properties,
    registry::{GlobalObject, RegistryRc},
    spa::{
        param::{
            ParamType,
            audio::{AudioFormat, AudioInfoRaw, MAX_CHANNELS},
        },
        pod::Property,
        sys as spa_sys,
        utils::{Direction, SpaTypes, dict::DictRef},
    },
    stream::{StreamFlags, StreamState},
    types::ObjectType,
};

use crate::ecran::{demarrer_pipewire, objet, pod};

/// À poser sur chaque nœud audio d'OndCord. Par `PULSE_PROP` pour les bibliothèques qui passent par
/// PulseAudio, comme celle du SDK LiveKit.
pub const MARQUE: &str = "ondcord.flux";
pub const CADENCE: u32 = 48_000;

#[derive(Debug, Clone)]
pub enum Mode {
    ToutSaufOndCord,
    /// Numéro de processus, nom d'application ou nom de programme.
    Application(String),
}

/// Échantillons reçus par le fil temps réel, et ceux refusés parce que personne ne les lisait.
#[derive(Default)]
pub struct Compteurs {
    pub recus: AtomicU64,
    pub perdus: AtomicU64,
}

type Dictionnaire = BTreeMap<String, String>;

/// Pourquoi un flux est relié ou non.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Relier,
    Ignorer(&'static str),
}

#[derive(Default)]
struct Noeud {
    nom: String,
    accepte: bool,
    /// Port, canal.
    sorties: Vec<(u32, String)>,
    entrees: Vec<(u32, String)>,
    /// Gardé pour rester abonné à la fiche du nœud.
    suivi: Option<(Node, NodeListener)>,
}

struct Etat {
    mode: Mode,
    /// Essais : ne regarder que les nœuds de ce préfixe, pour ne rien prendre des vrais programmes.
    prefixe: Option<String>,
    noeuds: HashMap<u32, Noeud>,
    /// Port de sortie et port d'entrée : lien.
    liens: HashMap<(u32, u32), Link>,
    notre_noeud: u32,
    noyau: pw::core::CoreRc,
}

fn verdict(mode: &Mode, prefixe: Option<&str>, p: &Dictionnaire) -> Verdict {
    let lire = |cle: &str| p.get(cle).map_or("", String::as_str);
    if p.contains_key(MARQUE) {
        return Verdict::Ignorer("OndCord");
    }
    if prefixe.is_some_and(|debut| !lire("node.name").starts_with(debut)) {
        return Verdict::Ignorer("hors de l'essai");
    }
    // Sortie d'un effet ou d'une boucle : son entrée a déjà été prise à la source. La relier
    // doublerait le son, et ferait revenir nos voix sans leur marque.
    if p.contains_key("node.link-group") {
        return Verdict::Ignorer("sortie d'un filtre");
    }
    match mode {
        Mode::ToutSaufOndCord => Verdict::Relier,
        Mode::Application(voulu) => {
            let correspond =
                ["application.process.id", "application.name", "application.process.binary"]
                    .iter()
                    .any(|cle| lire(cle).eq_ignore_ascii_case(voulu));
            if correspond { Verdict::Relier } else { Verdict::Ignorer("autre application") }
        }
    }
}

/// Entrées, gauche puis droite, qui reçoivent ce canal.
/// shortcut: 5.1 replié sans atténuation, à doser si un jeu en 5.1 sature.
fn entrees(canal: &str) -> &'static [&'static str] {
    match canal {
        "FL" | "RL" | "SL" | "FLC" | "TFL" | "TRL" | "AUX0" => &["FL"],
        "FR" | "RR" | "SR" | "FRC" | "TFR" | "TRR" | "AUX1" => &["FR"],
        "LFE" => &[],
        _ => &["FL", "FR"],
    }
}

impl Etat {
    /// Crée les liens qui manquent. Sans effet si rien n'a changé.
    fn relier(&mut self) {
        let Some(nous) = self.noeuds.get(&self.notre_noeud) else { return };
        for (id, noeud) in self.noeuds.iter().filter(|(_, n)| n.accepte) {
            for (sortie, canal) in &noeud.sorties {
                for (entree, _) in
                    nous.entrees.iter().filter(|(_, c)| entrees(canal).contains(&c.as_str()))
                {
                    if self.liens.contains_key(&(*sortie, *entree)) {
                        continue;
                    }
                    let lien = self.noyau.create_object::<Link>(
                        "link-factory",
                        &properties! {
                            "link.output.node" => id.to_string(),
                            "link.output.port" => sortie.to_string(),
                            "link.input.node" => self.notre_noeud.to_string(),
                            "link.input.port" => entree.to_string(),
                            // Ne tient pas éveillé un programme en pause.
                            "link.passive" => "true",
                        },
                    );
                    match lien {
                        Ok(lien) => {
                            eprintln!("son : relié {} ({canal})", noeud.nom);
                            self.liens.insert((*sortie, *entree), lien);
                        }
                        Err(e) => eprintln!("son : lien refusé pour {} : {e}", noeud.nom),
                    }
                }
            }
        }
    }

    fn retirer(&mut self, id: u32) {
        if let Some(noeud) = self.noeuds.remove(&id) {
            if noeud.accepte {
                eprintln!("son : parti {}", noeud.nom);
            }
            self.liens.retain(|(sortie, _), _| !noeud.sorties.iter().any(|(p, _)| p == sortie));
        }
        for noeud in self.noeuds.values_mut() {
            noeud.sorties.retain(|(p, _)| *p != id);
            noeud.entrees.retain(|(p, _)| *p != id);
        }
        self.liens.retain(|(sortie, entree), _| *sortie != id && *entree != id);
    }
}

fn copier(d: &DictRef) -> Dictionnaire {
    d.iter().map(|(c, v)| (c.to_owned(), v.to_owned())).collect()
}

/// Capture en 48 kHz stéréo entrelacé, valeurs entre -1 et 1, dans `sortie`.
pub fn capturer(
    mode: Mode,
    prefixe: Option<String>,
    mut sortie: rtrb::Producer<f32>,
    compteurs: &'static Compteurs,
    arret: &'static AtomicBool,
) -> Result<()> {
    demarrer_pipewire()?;
    let boucle = pw::main_loop::MainLoopRc::new(None)?;
    let contexte = pw::context::ContextRc::new(&boucle, None)?;
    let noyau = contexte.connect_rc(None)?;
    let registre = noyau.get_registry_rc()?;

    let flux = pw::stream::StreamRc::new(
        noyau.clone(),
        "ondcord-capture-son",
        properties! {
            *pw::keys::MEDIA_TYPE => "Audio",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::NODE_NAME => "ondcord-capture-son",
            *pw::keys::NODE_DESCRIPTION => "Son du partage OndCord",
            // Les liens sont notre affaire, pas celle du gestionnaire de session.
            *pw::keys::NODE_AUTOCONNECT => "false",
            MARQUE => "partage",
        },
    )?;

    let etat = Rc::new(RefCell::new(Etat {
        mode,
        prefixe,
        noeuds: HashMap::new(),
        liens: HashMap::new(),
        notre_noeud: u32::MAX,
        noyau,
    }));

    let _ecoute = flux
        .add_local_listener_with_user_data(())
        .state_changed({
            let (etat, boucle) = (Rc::downgrade(&etat), boucle.clone());
            move |flux, _, ancien, nouveau| {
                eprintln!("son : {ancien:?} -> {nouveau:?}");
                if let StreamState::Error(_) = nouveau {
                    boucle.quit();
                }
                if let Some(etat) = etat.upgrade() {
                    let mut etat = etat.borrow_mut();
                    etat.notre_noeud = flux.node_id();
                    etat.relier();
                }
            }
        })
        .process(move |flux, ()| {
            // Fil temps réel : ni allocation, ni verrou, ni journal.
            let Some(mut tampon) = flux.dequeue_buffer() else { return };
            let Some(donnee) = tampon.datas_mut().first_mut() else { return };
            let (debut, taille) =
                (donnee.chunk().offset() as usize, donnee.chunk().size() as usize);
            let Some(octets) = donnee.data().and_then(|d| d.get(debut..debut + taille)) else {
                return;
            };
            let valeurs = octets.len() / size_of::<f32>();
            compteurs.recus.fetch_add(valeurs as u64, Relaxed);
            let place = sortie.slots().min(valeurs) & !1;
            compteurs.perdus.fetch_add((valeurs - place) as u64, Relaxed);
            if let Ok(bloc) = sortie.write_chunk_uninit(place) {
                bloc.fill_from_iter(
                    octets.as_chunks::<4>().0.iter().map(|o| f32::from_le_bytes(*o)),
                );
            }
        })
        .register()?;

    let mut infos = AudioInfoRaw::new();
    infos.set_format(AudioFormat::F32LE);
    infos.set_rate(CADENCE);
    infos.set_channels(2);
    let mut canaux = [0; MAX_CHANNELS];
    canaux[0] = spa_sys::SPA_AUDIO_CHANNEL_FL;
    canaux[1] = spa_sys::SPA_AUDIO_CHANNEL_FR;
    infos.set_position(canaux);
    let format =
        objet(SpaTypes::ObjectParamFormat, ParamType::EnumFormat, Vec::<Property>::from(infos))?;
    flux.connect(
        Direction::Input,
        None,
        StreamFlags::MAP_BUFFERS | StreamFlags::RT_PROCESS,
        &mut [pod(&format)?],
    )?;

    let _suivi = registre
        .add_listener_local()
        .global({
            let (etat, registre) = (etat.clone(), registre.clone());
            move |objet| apparition(&etat, &registre, objet)
        })
        .global_remove({
            let etat = etat.clone();
            move |id| etat.borrow_mut().retirer(id)
        })
        .register();

    let minuterie = boucle.loop_().add_timer({
        let boucle = boucle.clone();
        move |_| {
            if arret.load(Relaxed) {
                boucle.quit();
            }
        }
    });
    let pas = Some(Duration::from_millis(200));
    minuterie.update_timer(pas, pas).into_result()?;
    boucle.run();
    flux.disconnect()?;
    Ok(())
}

fn apparition(etat: &Rc<RefCell<Etat>>, registre: &RegistryRc, objet: &GlobalObject<&DictRef>) {
    let Some(p) = objet.props else { return };
    match objet.type_ {
        ObjectType::Port => {
            let Some(noeud) = p.get("node.id").and_then(|v| v.parse::<u32>().ok()) else { return };
            let mut etat = etat.borrow_mut();
            let canal = p.get("audio.channel").unwrap_or("MONO").to_owned();
            // Nos ports peuvent être annoncés avant que nous connaissions notre numéro de nœud.
            let noeud = etat.noeuds.entry(noeud).or_default();
            match p.get("port.direction") {
                Some("out") => noeud.sorties.push((objet.id, canal)),
                _ => noeud.entrees.push((objet.id, canal)),
            }
            etat.relier();
        }
        ObjectType::Node if p.get("media.class") == Some("Stream/Output/Audio") => {
            // L'annonce ne contient pas toutes les propriétés, donc pas notre marque. Rien n'est
            // relié avant d'avoir lu la fiche complète du nœud.
            let Ok(noeud) = registre.bind::<Node, _>(objet) else { return };
            let id = objet.id;
            let ecoute = noeud
                .add_listener_local()
                .info({
                    let etat = Rc::downgrade(etat);
                    move |infos| {
                        // Un simple changement d'état arrive avec une fiche vide : la juger
                        // relierait nos propres voix, faute d'y voir la marque.
                        if !infos.change_mask().contains(NodeChangeMask::PROPS) {
                            return;
                        }
                        let (Some(etat), Some(p)) = (etat.upgrade(), infos.props()) else { return };
                        juger(&mut etat.borrow_mut(), id, &copier(p));
                    }
                })
                .register();
            etat.borrow_mut().noeuds.entry(id).or_default().suivi = Some((noeud, ecoute));
        }
        _ => {}
    }
}

fn juger(etat: &mut Etat, id: u32, p: &Dictionnaire) {
    let decision = verdict(&etat.mode, etat.prefixe.as_deref(), p);
    let Some(noeud) = etat.noeuds.get_mut(&id) else { return };
    let premier = noeud.nom.is_empty();
    noeud.nom = p.get("node.name").cloned().unwrap_or_else(|| format!("nœud {id}"));
    noeud.accepte = decision == Verdict::Relier;
    if let (true, Verdict::Ignorer(raison)) = (premier, &decision) {
        eprintln!("son : ignoré {} ({raison})", noeud.nom);
    }
    if noeud.accepte {
        etat.relier();
    } else {
        let Etat { noeuds, liens, .. } = etat;
        let ports = &noeuds[&id].sorties;
        liens.retain(|(sortie, _), _| !ports.iter().any(|(port, _)| port == sortie));
    }
}

/// Niveau d'une fréquence, en dB par rapport au maximum (Goertzel).
pub fn niveau(echantillons: impl Iterator<Item = f32>, frequence: f32) -> f32 {
    let w = std::f64::consts::TAU * f64::from(frequence) / f64::from(CADENCE);
    let k = 2.0 * w.cos();
    let (mut a, mut b, mut n) = (0.0f64, 0.0f64, 0usize);
    for x in echantillons {
        (a, b) = (f64::from(x) + k * a - b, a);
        n += 1;
    }
    let puissance = (a * a + b * b - k * a * b).max(0.0);
    (20.0 * (2.0 * puissance.sqrt() / n.max(1) as f64).max(1e-6).log10()) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fiche(paires: &[(&str, &str)]) -> Dictionnaire {
        paires.iter().map(|(c, v)| (c.to_string(), v.to_string())).collect()
    }

    #[test]
    fn exclut_ondcord_et_les_filtres() {
        let tout = Mode::ToutSaufOndCord;
        // Discord et le SDK LiveKit portent le même nom : seule la marque les distingue.
        let discord = [("node.name", "WEBRTC VoiceEngine")];
        assert_eq!(verdict(&tout, None, &fiche(&discord)), Verdict::Relier);
        let nous = [("node.name", "WEBRTC VoiceEngine"), (MARQUE, "voix")];
        assert_eq!(verdict(&tout, None, &fiche(&nous)), Verdict::Ignorer("OndCord"));
        let effet = [("node.name", "effet"), ("node.link-group", "loopback-1")];
        assert_ne!(verdict(&tout, None, &fiche(&effet)), Verdict::Relier);
        assert_ne!(verdict(&tout, Some("essai"), &fiche(&discord)), Verdict::Relier);
    }

    #[test]
    fn choisit_une_application() {
        let jeu = fiche(&[("application.process.id", "42"), ("application.name", "Jeu")]);
        for (voulu, attendu) in [("42", true), ("jeu", true), ("4", false)] {
            let mode = Mode::Application(voulu.into());
            assert_eq!(verdict(&mode, None, &jeu) == Verdict::Relier, attendu, "{voulu}");
        }
    }

    #[test]
    fn mesure_une_frequence() {
        let son = |f: f32| {
            (0..CADENCE)
                .map(move |i| 0.1 * (std::f32::consts::TAU * f * i as f32 / CADENCE as f32).sin())
        };
        assert!((niveau(son(440.0), 440.0) + 20.0).abs() < 0.1);
        assert!(niveau(son(440.0), 880.0) < -80.0);
    }
}
