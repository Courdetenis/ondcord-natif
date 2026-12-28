//! Recherche de GIF, au-dessus du champ d'écriture. L'application parle elle-même à KLIPY, avec la
//! clé du serveur.

use std::time::Duration;

use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, SharedString, Task, Window,
    base::input::{InputEvent, InputState},
};
use protocole::{CodeErreur, Gif};

use super::{Discussion, fil::Joint, klipy};

/// Le service compte les recherches : on attend une vraie pause dans la frappe.
const PAUSE: Duration = Duration::from_millis(500);

pub(super) enum Refus {
    /// Pas de clé, ou refusée : chercher encore n'y changera rien.
    SansCle(SharedString),
    Echec(SharedString),
}

pub(super) struct Gifs {
    pub champ: Entity<InputState>,
    pub trouves: Vec<Gif>,
    page: u32,
    pub reste: bool,
    pub refus: Option<Refus>,
    recherche: Option<Task<()>>,
}

impl Gifs {
    pub fn new(window: &mut Window, cx: &mut Context<Discussion>) -> Self {
        // La mention du service est exigée par ses conditions.
        let champ = cx.new(|cx| InputState::new(window, cx).placeholder("Rechercher sur KLIPY"));
        cx.subscribe(&champ, |vue, _, evenement, cx| {
            if matches!(evenement, InputEvent::Change) {
                vue.chercher_gifs(PAUSE, cx);
            }
        })
        .detach();
        Self { champ, trouves: Vec::new(), page: 0, reste: false, refus: None, recherche: None }
    }

    pub fn en_cours(&self) -> bool {
        self.recherche.is_some()
    }

    /// Panneau fermé, ou autre recherche.
    pub fn vider(&mut self) {
        self.trouves.clear();
        (self.page, self.reste, self.refus, self.recherche) = (0, false, None, None);
    }
}

impl Discussion {
    /// À l'ouverture du panneau : les tendances, et le champ prêt à écrire.
    pub(super) fn ouvrir_gifs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.etat.read(cx).client.is_some() {
            window.focus(&self.gifs.champ.focus_handle(cx), cx);
            self.chercher_gifs(Duration::ZERO, cx);
        }
    }

    /// Reprend à la première page de ce qui est écrit, après cette pause.
    pub(super) fn chercher_gifs(&mut self, pause: Duration, cx: &mut Context<Self>) {
        self.gifs.vider();
        self.suite_gifs(pause, cx);
    }

    /// Demande la page suivante.
    pub(super) fn suite_gifs(&mut self, pause: Duration, cx: &mut Context<Self>) {
        let Some(client) = self.etat.read(cx).client.clone() else { return };
        let texte = self.gifs.champ.read(cx).value().trim().to_string();
        let page = self.gifs.page + 1;
        // Remplacer la tâche abandonne la recherche précédente.
        self.gifs.recherche = Some(cx.spawn(async move |vue, cx| {
            cx.background_executor().timer(pause).await;
            let Ok(demande) = vue.update(cx, |_, cx| klipy::page(&client, &texte, page, cx)) else {
                return;
            };
            let reponse = demande.await;
            let _ = vue.update(cx, |vue, cx| {
                vue.gifs.recherche = None;
                match reponse {
                    Ok(recus) => {
                        (vue.gifs.page, vue.gifs.reste) = (page, recus.reste_apres);
                        for gif in recus.gifs {
                            // Un même GIF peut revenir d'une page à l'autre.
                            if vue.gifs.trouves.iter().all(|g| g.adresse != gif.adresse) {
                                vue.gifs.trouves.push(gif);
                            }
                        }
                    }
                    Err(echec) => {
                        vue.gifs.refus = Some(match echec.code {
                            Some(CodeErreur::PasDisponible) => Refus::SansCle(echec.message.into()),
                            _ => Refus::Echec(echec.message.into()),
                        });
                    }
                }
                cx.notify();
            });
        }));
        self.gifs.refus = None;
        cx.notify();
    }

    pub(super) fn envoyer_gif(&mut self, gif: Gif, cx: &mut Context<Self>) {
        self.fermer_panneau(cx);
        self.envoyer_avec("", Joint { gif: Some(gif), ..Joint::default() }, cx);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    };

    use client_reseau::Echec;
    use gpui_kit::{Entity, TestAppContext, VisualTestContext, base::Root};
    use protocole::{EnvoiMessage, IdUtilisateur, PageGifs};

    use super::*;
    use crate::{
        ecrans::discussion::{
            Charge, GENERAL, Panneau,
            klipy::{FauxKlipy, Place},
        },
        etat::Ecran,
        faux_serveur::{FauxServeur, attendre, personne, photographier, refuser},
        preferences::preferences,
    };

    fn ouvrir<'a>(
        faux: &FauxServeur,
        cx: &'a mut TestAppContext,
    ) -> (Entity<Discussion>, &'a mut VisualTestContext) {
        // Les réponses arrivent d'un autre fil.
        cx.executor().allow_parking();
        cx.update(|cx| crate::initialiser(cx).unwrap());
        let client = faux.client.clone();
        let mut vue = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let etat =
                cx.new(|_| crate::etat::Etat { client: Some(client), ..crate::exemple::etat() });
            let discussion = cx.new(|cx| Discussion::new(etat, GENERAL, window, cx));
            vue = Some(discussion.clone());
            Root::new(discussion, window, cx)
        });
        let vue = vue.unwrap();
        vue.update_in(cx, |v, window, cx| {
            v.basculer(Panneau::Gif, cx);
            v.ouvrir_gifs(window, cx);
        });
        (vue, cx)
    }

    fn gif(nom: &str) -> Gif {
        Gif {
            adresse: format!("https://static.klipy.com/{nom}.gif"),
            apercu: format!("https://static.klipy.com/{nom}-petit.gif"),
            description: format!("GIF {nom}"),
            largeur: 220,
            hauteur: 160,
        }
    }

    fn echec(code: CodeErreur, message: &str) -> Echec {
        Echec { code: Some(code), message: message.into() }
    }

    const DANSE: &[u8] = include_bytes!("../../../../../assets/discussion/gif-danse.gif");

    #[gpui_kit::test]
    fn chercher_puis_envoyer(cx: &mut TestAppContext) {
        let page = move |noms: &[&str], reste_apres| {
            Ok(PageGifs { gifs: noms.iter().map(|n| gif(n)).collect(), reste_apres })
        };
        let panne = AtomicBool::new(true);
        let cherches = Arc::new(Mutex::new(Vec::new()));
        let notees = cherches.clone();
        let pages = move |texte: &str, numero: u32| {
            notees.lock().unwrap().push(format!("{texte} {numero}"));
            match (texte, numero) {
                ("", 1) => page(&["un", "deux"], true),
                ("", 2) => page(&["deux", "trois"], false),
                _ if panne.swap(false, Ordering::Relaxed) => {
                    Err(echec(CodeErreur::TropRapide, "Trop de recherches."))
                }
                _ => page(&["chat"], false),
            }
        };
        let images = |adresse: &str| match adresse {
            "https://static.klipy.com/deux-petit.gif" => {
                Err(echec(CodeErreur::Introuvable, "Ce GIF n'existe plus chez KLIPY."))
            }
            _ => Ok(DANSE.to_vec()),
        };
        cx.update(|cx| {
            cx.set_global(FauxKlipy { pages: Arc::new(pages), images: Arc::new(images) })
        });
        // Le serveur reçoit le GIF avec le message, rien d'autre.
        let recus = Arc::new(Mutex::new(Vec::new()));
        let envoyes = recus.clone();
        let faux = FauxServeur::connecte(personne(1), move |_, corps| {
            if let Ok(envoi) = serde_json::from_slice::<EnvoiMessage>(corps) {
                envoyes.lock().unwrap().push((envoi.texte, envoi.gif.unwrap().adresse));
            }
            refuser(CodeErreur::Introuvable, "Rien ici.")
        });
        let (vue, cx) = ouvrir(&faux, cx);
        let trouves = |cx: &mut VisualTestContext| {
            vue.read_with(cx, |v, _| -> Vec<String> {
                v.gifs.trouves.iter().map(|g| g.description.clone()).collect()
            })
        };
        attendre("tendances", cx, |cx| trouves(cx) == ["GIF un", "GIF deux"]);
        vue.update(cx, |v, cx| v.suite_gifs(Duration::ZERO, cx));
        attendre("page suivante", cx, |cx| trouves(cx).len() == 3);
        attendre("aperçus", cx, |cx| {
            vue.update(cx, |v, cx| {
                v.depot.update(cx, |d, cx| {
                    let mut place = |nom: &str| d.gif(&gif(nom).apercu, 88, cx);
                    matches!(place("trois"), Place::Image(i) if i.frame_count() > 1)
                        && matches!(place("deux"), Place::Perdue(m) if m.contains("n'existe plus"))
                })
            })
        });

        // Une seule recherche pour quatre lettres ; l'erreur s'affiche, puis on réessaie.
        cx.simulate_input("chat");
        let refuse = |v: &Discussion| matches!(&v.gifs.refus, Some(Refus::Echec(m)) if m == "Trop de recherches.");
        attendre("refus", cx, |cx| vue.read_with(cx, |v, _| refuse(v)));
        vue.update(cx, |v, cx| v.suite_gifs(Duration::ZERO, cx));
        attendre("résultats", cx, |cx| trouves(cx) == ["GIF chat"]);
        assert_eq!(*cherches.lock().unwrap(), [" 1", " 2", "chat 1", "chat 1"]);

        vue.update(cx, |v, cx| v.envoyer_gif(gif("chat"), cx));
        attendre("envoi", cx, |_| !recus.lock().unwrap().is_empty());
        assert_eq!(*recus.lock().unwrap(), [(String::new(), gif("chat").adresse)]);
        vue.update(cx, |v, cx| v.depot.update(cx, |d, _| d.fil(GENERAL).charge = Charge::Pret));
        attendre("le GIF seul reste en mémoire", cx, |cx| {
            vue.update(cx, |_, cx| cx.notify());
            vue.read_with(cx, |v, cx| v.depot.read(cx).gifs_en_memoire()) == 1
        });
        vue.read_with(cx, |v, cx| {
            let fil = &v.depot.read(cx).fils[&GENERAL];
            assert_eq!(fil.messages.last().unwrap().gif, Some(gif("chat")));
            assert_eq!(preferences(cx).gifs_recents, [gif("chat")]);
        });
        // Fil fermé : plus aucune image.
        let depot = vue.read_with(cx, |v, _| v.depot.clone());
        cx.update(|window, _| window.remove_window());
        drop(vue);
        cx.run_until_parked();
        assert_eq!(depot.read_with(cx, |d, _| d.gifs_en_memoire()), 0);
    }

    #[gpui_kit::test]
    fn les_messages_repartent_au_retour_du_reseau(cx: &mut TestAppContext) {
        let coupe = Arc::new(AtomicBool::new(true));
        let recus = Arc::new(Mutex::new(Vec::new()));
        let (etat, arrives) = (coupe.clone(), recus.clone());
        let faux = FauxServeur::connecte(personne(1), move |_, corps| {
            let Ok(envoi) = serde_json::from_slice::<EnvoiMessage>(corps) else {
                return refuser(CodeErreur::Introuvable, "Rien ici.");
            };
            if etat.load(Ordering::Relaxed) {
                return (503, Vec::new());
            }
            arrives.lock().unwrap().push(envoi.texte);
            refuser(CodeErreur::Interdit, "Tu ne peux pas écrire ici.")
        });
        let (vue, cx) = ouvrir(&faux, cx);
        let depot = vue.read_with(cx, |v, _| v.depot.clone());
        let moi = IdUtilisateur(1);
        let attendent = |cx: &mut VisualTestContext| {
            depot.read_with(cx, |d, _| {
                d.fils[&GENERAL].messages.iter().filter(|m| m.attend_le_reseau()).count()
            })
        };
        depot.update(cx, |d, cx| {
            for texte in ["un", "deux", "trois"] {
                d.envoyer(GENERAL, moi, texte, Default::default(), cx);
            }
        });
        attendre("coupure", cx, |cx| attendent(cx) == 3);
        coupe.store(false, Ordering::Relaxed);
        depot.update(cx, |d, cx| d.reprendre(moi, cx));
        attendre("reprise", cx, |cx| attendent(cx) == 0 && recus.lock().unwrap().len() == 3);
        cx.run_until_parked();
        // Un refus du serveur est définitif : rien ne repart.
        depot.update(cx, |d, cx| d.reprendre(moi, cx));
        cx.run_until_parked();
        assert_eq!(*recus.lock().unwrap(), ["un", "deux", "trois"]);
    }

    #[gpui_kit::test]
    fn sans_cle_on_le_dit(cx: &mut TestAppContext) {
        let reponses = |_: &str, _: &[u8]| refuser(CodeErreur::PasDisponible, "Pas de clé.");
        let faux = FauxServeur::connecte(personne(1), reponses);
        let (vue, cx) = ouvrir(&faux, cx);
        attendre("explication", cx, |cx| {
            vue.read_with(
                cx,
                |v, _| matches!(&v.gifs.refus, Some(Refus::SansCle(m)) if m == "Pas de clé."),
            )
        });
        // Le champ de recherche n'est plus là : Échap ferme quand même.
        cx.simulate_keystrokes("escape");
        assert!(vue.read_with(cx, |v, _| v.panneau.is_none()));
    }

    #[test]
    #[ignore = "photographie le panneau, à regarder"]
    fn photo_autocollants() {
        // Le client vérifie l'empreinte de ce qu'il reçoit.
        const FICHIERS: [&str; 4] = [
            "aa6ddf2757dabc401a97abd2b5f1560539464a3bc1da9e5490a696489c1094e4",
            "417e05916fb36c3d33ccf66411c06386fe5fb6599932d63ccc6f2ac76105055b",
            "c02b6e350183ddcd1b2d283eaa27a4e9ef6d4d3ae7f482a650b3e7a507565022",
            "0000000000000000000000000000000000000000000000000000000000000000",
        ];
        let images: [&[u8]; 3] = [
            include_bytes!("../../../../../assets/discussion/autocollant-salut.png"),
            DANSE,
            include_bytes!("../../../../../assets/discussion/autocollant-joie.png"),
        ];
        let faux = FauxServeur::connecte(personne(1), move |demande, _| {
            let numero = FICHIERS.iter().position(|f| demande == format!("GET /fichiers/{f}"));
            match numero.and_then(|n| images.get(n)) {
                Some(image) => (200, image.to_vec()),
                None => refuser(CodeErreur::Introuvable, "Fichier introuvable."),
            }
        });
        let colle = |n: i64, serveur| protocole::Autocollant {
            id: protocole::IdAutocollant(n),
            serveur,
            nom: ["Salut", "Danse", "Joie", "Perdu"][n as usize].into(),
            fichier: protocole::IdFichier(FICHIERS[n as usize].into()),
            largeur: 320,
            hauteur: 320,
            ajoute_par: IdUtilisateur(1 + n % 2),
        };
        let salon = move |ecran: fn(protocole::IdServeur) -> Ecran, nombre: i64| {
            move |etat: &mut crate::etat::Etat, cx: &mut Context<_>| {
                let serveur = etat.serveur;
                etat.autocollants = (0..nombre).map(|n| colle(n, serveur)).collect();
                let etat_partage = cx.entity();
                cx.defer(move |cx| {
                    let depot = crate::ecrans::discussion::fil::Depot::de(&etat_partage, cx);
                    depot.update(cx, |d, cx| {
                        d.fil(GENERAL).charge = Charge::Pret;
                        for n in [0, 3, 1] {
                            let autocollant = Some(colle(n, serveur));
                            let joint = Joint { autocollant, ..Joint::default() };
                            d.envoyer(GENERAL, IdUtilisateur(2 + n % 2), "", joint, cx);
                        }
                        for m in &mut d.fil(GENERAL).messages {
                            m.envoi = crate::ecrans::discussion::fil::Envoi::Recu;
                        }
                    });
                });
                etat.aller(ecran(serveur), cx)
            }
        };
        let (fil, reglages) = (|_| Ecran::Texte(GENERAL), Ecran::ReglagesServeur);
        let bouton = [(1091., 852.)];
        for (nom, clair) in [("autocollants", false), ("autocollants-clair", true)] {
            photographier(&faux, nom, clair, salon(fil, 4), &bouton);
        }
        photographier(&faux, "autocollants-aucun", false, salon(fil, 0), &bouton);
        photographier(&faux, "autocollants-page", false, salon(reglages, 4), &[(124., 307.)]);
        photographier(&faux, "autocollants-page-aucun", true, salon(reglages, 0), &[(124., 307.)]);
    }

    #[test]
    #[ignore = "photographie le panneau, à regarder"]
    fn photo_gifs() {
        let images = |adresse: &str| {
            let gifs: [&[u8]; 4] = [
                DANSE,
                include_bytes!("../../../../../assets/discussion/gif-bravo.gif"),
                include_bytes!("../../../../../assets/discussion/gif-course.gif"),
                include_bytes!("../../../../../assets/discussion/gif-parle.gif"),
            ];
            let numero: String = adresse.chars().filter(char::is_ascii_digit).collect();
            match numero.parse::<usize>() {
                Ok(n) if n != 9 => Ok(gifs[n % 4].to_vec()),
                _ => Err(echec(CodeErreur::Introuvable, "Ce GIF n'existe plus chez KLIPY.")),
            }
        };
        let pages = |_: &str, _: u32| {
            let gifs = (0..12).map(|n| gif(&n.to_string())).collect();
            Ok(PageGifs { gifs, reste_apres: true })
        };
        let salon = move |etat: &mut crate::etat::Etat, cx: &mut Context<_>| {
            cx.set_global(FauxKlipy { pages: Arc::new(pages), images: Arc::new(images) });
            let etat_partage = cx.entity();
            cx.defer(move |cx| {
                let depot = crate::ecrans::discussion::fil::Depot::de(&etat_partage, cx);
                depot.update(cx, |d, cx| {
                    d.fil(GENERAL).charge = Charge::Pret;
                    for (qui, n) in [(2, "9"), (3, "2")] {
                        {
                            let joint = Joint { gif: Some(gif(n)), ..Joint::default() };
                            d.envoyer(GENERAL, IdUtilisateur(qui), "", joint, cx)
                        };
                    }
                    for m in &mut d.fil(GENERAL).messages {
                        m.envoi = crate::ecrans::discussion::fil::Envoi::Recu;
                    }
                });
            });
            etat.aller(Ecran::Texte(GENERAL), cx)
        };
        let sans_cle = |_: &str, _: &[u8]| {
            refuser(CodeErreur::PasDisponible, "Ce serveur n'a pas de clé KLIPY.")
        };
        let bouton = [(1061., 852.)];
        let faux = FauxServeur::connecte(personne(1), sans_cle);
        photographier(&faux, "gifs-fil", false, salon, &[]);
        photographier(&faux, "gifs", false, salon, &bouton);
        photographier(&faux, "gifs-clair", true, salon, &bouton);
        let aller = |etat: &mut crate::etat::Etat, cx: &mut Context<_>| {
            etat.aller(Ecran::Texte(GENERAL), cx)
        };
        photographier(&faux, "gifs-sans-cle", false, aller, &bouton);
    }
}
