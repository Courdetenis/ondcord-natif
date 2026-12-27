//! Son des autres applications : notre nœud est relié à chaque flux de sortie sauf ceux d'OndCord.
//!
//! PipeWire additionne lui-même les flux reliés à une même entrée. Les liens appartiennent à notre
//! connexion : ils disparaissent avec elle, même après un arrêt brutal.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

use anyhow::Result;
use media_api::{CaptureSonSysteme, ModeSon, RecepteurSon, Resultat};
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
        sys as spa_sys,
        utils::{Direction, SpaTypes, dict::DictRef},
    },
    stream::{StreamFlags, StreamState},
    types::ObjectType,
};

use crate::{
    erreur,
    pw::{Fil, Ordre, objet, pod},
};

/// Posée par la crate `audio` sur chacun de ses nœuds. Le nom ne suffit pas : d'autres applications
/// portent le même que nous.
const MARQUE: &str = "ondcord.flux";
/// 10 ms de stéréo.
const BLOC: usize = 960;

#[derive(Default)]
pub struct Son(Option<Fil>);

impl CaptureSonSysteme for Son {
    fn demarrer(&mut self, mode: ModeSon, recepteur: RecepteurSon) -> Resultat<()> {
        self.arreter();
        let fil = Fil::lancer("ondcord-son", pw::channel::channel(), move |ordres, pret| {
            capturer(mode, recepteur, ordres, pret)
        });
        self.0 = Some(fil.map_err(erreur)?);
        Ok(())
    }

    fn arreter(&mut self) {
        self.0 = None;
    }
}

/// Découpe ce que PipeWire livre en blocs de taille fixe, sans allouer.
struct Decoupe {
    bloc: [f32; BLOC],
    n: usize,
    recepteur: RecepteurSon,
}

impl Decoupe {
    fn recevoir(&mut self, mut valeurs: &[f32]) {
        while !valeurs.is_empty() {
            let (debut, suite) = valeurs.split_at(valeurs.len().min(BLOC - self.n));
            self.bloc[self.n..self.n + debut.len()].copy_from_slice(debut);
            self.n += debut.len();
            valeurs = suite;
            if self.n == BLOC {
                (self.recepteur)(&self.bloc);
                self.n = 0;
            }
        }
    }
}

type Fiche = BTreeMap<String, String>;

#[derive(Default)]
struct Noeud {
    accepte: bool,
    /// Port, canal.
    sorties: Vec<(u32, String)>,
    entrees: Vec<(u32, String)>,
    /// Gardé pour rester abonné à la fiche du nœud. L'écoute disparaît avant ce qu'elle écoute.
    _suivi: Option<(NodeListener, Node)>,
}

struct Etat {
    mode: ModeSon,
    /// Client PipeWire et son processus.
    clients: HashMap<u32, String>,
    noeuds: HashMap<u32, Noeud>,
    /// Port de sortie et port d'entrée : lien.
    liens: HashMap<(u32, u32), Link>,
    notre_noeud: u32,
    coeur: pw::core::CoreRc,
}

fn a_relier(mode: ModeSon, p: &Fiche) -> bool {
    // `node.link-group` : sortie d'un effet ou d'une boucle, dont l'entrée a déjà été prise à la
    // source. La relier doublerait le son, et ferait revenir nos voix sans leur marque.
    if p.contains_key(MARQUE) || p.contains_key("node.link-group") {
        return false;
    }
    match mode {
        ModeSon::ToutSaufOndCord => true,
        ModeSon::Application { processus } => p
            .get("application.process.id")
            .and_then(|v| v.parse().ok())
            .is_some_and(|pid| descend_de(pid, processus)),
    }
}

/// Un jeu ou un navigateur joue souvent son son depuis un processus enfant, comme sous Windows où
/// tout l'arbre est capté.
fn descend_de(mut pid: u32, ancetre: u32) -> bool {
    for _ in 0..64 {
        if pid == ancetre {
            return true;
        }
        // Le nom entre parenthèses peut contenir des espaces : le parent suit la dernière.
        let parent = std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .ok()
            .and_then(|s| s.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok());
        match parent {
            Some(p) if p > 1 => pid = p,
            _ => return false,
        }
    }
    false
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
                    let lien = self.coeur.create_object::<Link>(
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
                        Ok(lien) => drop(self.liens.insert((*sortie, *entree), lien)),
                        Err(e) => tracing::warn!("son du partage, nœud {id} : {e}"),
                    }
                }
            }
        }
    }

    fn retirer(&mut self, id: u32) {
        self.clients.remove(&id);
        if let Some(noeud) = self.noeuds.remove(&id) {
            self.couper(&noeud.sorties);
        }
        for noeud in self.noeuds.values_mut() {
            noeud.sorties.retain(|(p, _)| *p != id);
            noeud.entrees.retain(|(p, _)| *p != id);
        }
        self.liens.retain(|(sortie, entree), _| *sortie != id && *entree != id);
    }

    fn couper(&mut self, sorties: &[(u32, String)]) {
        self.liens.retain(|(sortie, _), _| !sorties.iter().any(|(p, _)| p == sortie));
    }

    fn juger(&mut self, id: u32, mut fiche: Fiche) {
        // Un programme passé par PulseAudio donne son processus sur le nœud, un programme natif sur
        // son client.
        let client = fiche.get("client.id").and_then(|c| self.clients.get(&c.parse().ok()?));
        if let (Some(pid), false) = (client, fiche.contains_key("application.process.id")) {
            fiche.insert("application.process.id".into(), pid.clone());
        }
        let accepte = a_relier(self.mode, &fiche);
        let Some(noeud) = self.noeuds.get_mut(&id) else { return };
        noeud.accepte = accepte;
        if accepte {
            self.relier();
        } else {
            let sorties = noeud.sorties.clone();
            self.couper(&sorties);
        }
    }
}

fn capturer(
    mode: ModeSon,
    recepteur: RecepteurSon,
    ordres: pw::channel::Receiver<Ordre>,
    pret: &dyn Fn(),
) -> Result<()> {
    let boucle = pw::main_loop::MainLoopRc::new(None)?;
    let contexte = pw::context::ContextRc::new(&boucle, None)?;
    let coeur = contexte.connect_rc(None)?;
    let registre = coeur.get_registry_rc()?;
    let _ordres = ordres.attach(boucle.loop_(), {
        let boucle = boucle.clone();
        move |_| boucle.quit()
    });

    let flux = pw::stream::StreamRc::new(
        coeur.clone(),
        "ondcord-capture-son",
        properties! {
            *pw::keys::MEDIA_TYPE => "Audio",
            *pw::keys::MEDIA_CATEGORY => "Capture",
            *pw::keys::NODE_NAME => "ondcord-capture-son",
            *pw::keys::NODE_DESCRIPTION => "OndCord (son du partage)",
            // Les liens sont notre affaire, pas celle du gestionnaire de session.
            *pw::keys::NODE_AUTOCONNECT => "false",
            MARQUE => "partage",
        },
    )?;
    let etat = Rc::new(RefCell::new(Etat {
        mode,
        clients: HashMap::new(),
        noeuds: HashMap::new(),
        liens: HashMap::new(),
        notre_noeud: u32::MAX,
        coeur,
    }));

    let _ecoute = flux
        .add_local_listener_with_user_data(Decoupe { bloc: [0.0; BLOC], n: 0, recepteur })
        .state_changed({
            let (etat, boucle) = (Rc::downgrade(&etat), boucle.clone());
            move |flux, _, _, nouveau| {
                if let StreamState::Error(e) = nouveau {
                    tracing::warn!("son du partage : {e}");
                    boucle.quit();
                }
                if let Some(etat) = etat.upgrade() {
                    let mut etat = etat.borrow_mut();
                    etat.notre_noeud = flux.node_id();
                    etat.relier();
                }
            }
        })
        .process(|flux, decoupe| {
            // Fil temps réel : ni allocation, ni verrou, ni journal.
            let Some(mut tampon) = flux.dequeue_buffer() else { return };
            let Some(donnees) = tampon.datas_mut().first_mut() else { return };
            let (debut, taille) =
                (donnees.chunk().offset() as usize, donnees.chunk().size() as usize);
            let Some(octets) = donnees.data().and_then(|d| d.get(debut..debut + taille)) else {
                return;
            };
            // SAFETY: le format négocié est F32LE et tout motif de 32 bits est un f32 valide.
            let (_, valeurs, _) = unsafe { octets.align_to::<f32>() };
            decoupe.recevoir(valeurs);
        })
        .register()?;

    let mut infos = AudioInfoRaw::new();
    infos.set_format(AudioFormat::F32LE);
    infos.set_rate(48_000);
    infos.set_channels(2);
    let mut canaux = [0; MAX_CHANNELS];
    canaux[0] = spa_sys::SPA_AUDIO_CHANNEL_FL;
    canaux[1] = spa_sys::SPA_AUDIO_CHANNEL_FR;
    infos.set_position(canaux);
    let format = objet(SpaTypes::ObjectParamFormat, ParamType::EnumFormat, infos.into())?;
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
    pret();
    boucle.run();
    flux.disconnect()?;
    Ok(())
}

fn apparition(etat: &Rc<RefCell<Etat>>, registre: &RegistryRc, objet: &GlobalObject<&DictRef>) {
    let Some(p) = objet.props else { return };
    match objet.type_ {
        // Toujours annoncé avant ses nœuds.
        ObjectType::Client => {
            if let Some(pid) = p.get("pipewire.sec.pid") {
                etat.borrow_mut().clients.insert(objet.id, pid.to_owned());
            }
        }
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
                        let fiche = p.iter().map(|(c, v)| (c.to_owned(), v.to_owned())).collect();
                        etat.borrow_mut().juger(id, fiche);
                    }
                })
                .register();
            etat.borrow_mut().noeuds.entry(id).or_default()._suivi = Some((ecoute, noeud));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fiche(paires: &[(&str, &str)]) -> Fiche {
        paires.iter().map(|(c, v)| (c.to_string(), v.to_string())).collect()
    }

    #[test]
    fn exclut_ondcord_et_les_filtres() {
        let tout = ModeSon::ToutSaufOndCord;
        // Discord et le SDK LiveKit portent le même nom : seule la marque les distingue.
        assert!(a_relier(tout, &fiche(&[("node.name", "WEBRTC VoiceEngine")])));
        let nous = fiche(&[("node.name", "WEBRTC VoiceEngine"), (MARQUE, "voix")]);
        assert!(!a_relier(tout, &nous));
        assert!(!a_relier(tout, &fiche(&[("node.link-group", "loopback-1")])));
    }

    #[test]
    fn choisit_une_application_et_ses_enfants() {
        let nous = std::process::id();
        let mut enfant = std::process::Command::new("sleep").arg("5").spawn().unwrap();
        let joue = |pid: u32| fiche(&[("application.process.id", &pid.to_string())]);
        let mode = ModeSon::Application { processus: nous };
        assert!(a_relier(mode, &joue(nous)));
        assert!(a_relier(mode, &joue(enfant.id())));
        assert!(!a_relier(ModeSon::Application { processus: enfant.id() }, &joue(nous)));
        assert!(!a_relier(mode, &fiche(&[("node.name", "sans processus")])));
        enfant.kill().unwrap();
        enfant.wait().unwrap();
    }

    #[test]
    fn decoupe_en_blocs_de_dix_millisecondes() {
        let recus = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let copie = recus.clone();
        let mut d = Decoupe {
            bloc: [0.0; BLOC],
            n: 0,
            recepteur: Box::new(move |b| copie.lock().unwrap().push(b.to_vec())),
        };
        let tout: Vec<f32> = (0..BLOC * 5).map(|v| v as f32).collect();
        for morceau in tout.chunks(2 * 1024) {
            d.recevoir(morceau);
        }
        let recus = recus.lock().unwrap();
        assert!(recus.iter().all(|b| b.len() == BLOC));
        assert_eq!(recus.concat(), tout);
    }
}
