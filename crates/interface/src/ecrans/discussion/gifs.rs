//! Recherche de GIF, au-dessus du champ d'écriture. Seul le serveur parle au service.

use std::{collections::HashMap, sync::Arc, time::Duration};

use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, RenderImage, SharedString, Task, Window,
    base::input::{InputEvent, InputState},
};
use protocole::{CodeErreur, Gif};

use super::{Discussion, fil::Piece};
use crate::photos;

/// Le service compte les recherches : on attend une vraie pause dans la frappe.
const PAUSE: Duration = Duration::from_millis(500);
/// Côté d'une vignette, en pixels d'un écran à deux fois l'échelle.
const COTE: u32 = 160;

pub(super) enum Refus {
    /// Le serveur n'a pas de clé : chercher encore n'y changera rien.
    SansCle,
    Echec(SharedString),
}

pub(super) struct Gifs {
    pub champ: Entity<InputState>,
    pub trouves: Vec<Gif>,
    /// Vide tant que l'aperçu n'est pas là.
    apercus: HashMap<String, Option<Arc<RenderImage>>>,
    page: u32,
    pub reste: bool,
    pub refus: Option<Refus>,
    recherche: Option<Task<()>>,
    /// En cours de copie sur le serveur.
    pub choisi: Option<String>,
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
        Self {
            champ,
            trouves: Vec::new(),
            apercus: HashMap::new(),
            page: 0,
            reste: false,
            refus: None,
            recherche: None,
            choisi: None,
        }
    }

    pub fn en_cours(&self) -> bool {
        self.recherche.is_some()
    }

    pub fn apercu(&self, id: &str) -> Option<Arc<RenderImage>> {
        self.apercus.get(id)?.clone()
    }

    /// Rend la mémoire des aperçus : panneau fermé, ou autre recherche.
    pub fn vider(&mut self, cx: &mut gpui_kit::App) {
        for image in self.apercus.drain().filter_map(|(_, image)| image) {
            cx.drop_image(image, None);
        }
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
        self.gifs.vider(cx);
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
            let reponse = client.gifs(&texte, page).await;
            let _ = vue.update(cx, |vue, cx| {
                vue.gifs.recherche = None;
                match reponse {
                    Ok(recus) => {
                        (vue.gifs.page, vue.gifs.reste) = (page, recus.reste_apres);
                        for gif in recus.gifs {
                            // Un même GIF peut revenir d'une page à l'autre.
                            if !vue.gifs.apercus.contains_key(&gif.id) {
                                vue.charger_apercu(gif.id.clone(), cx);
                                vue.gifs.trouves.push(gif);
                            }
                        }
                    }
                    Err(echec) => {
                        vue.gifs.refus = Some(match echec.code {
                            Some(CodeErreur::PasDisponible) => Refus::SansCle,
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

    fn charger_apercu(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(client) = &self.etat.read(cx).client else { return };
        let demande = client.apercu_gif(&id);
        self.gifs.apercus.insert(id.clone(), None);
        cx.spawn(async move |vue, cx| {
            // En cas d'échec la case reste grise, avec sa description.
            let Ok(octets) = demande.await else { return };
            let lire = async move { photos::vignette_animee(&octets, COTE) };
            let image = cx.background_executor().spawn(lire).await;
            let _ = vue.update(cx, |vue, cx| {
                // Une autre recherche a pu vider la place.
                if let Some(place) = vue.gifs.apercus.get_mut(&id) {
                    *place = image;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn envoyer_gif(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(client) = self.etat.read(cx).client.clone().filter(|_| self.gifs.choisi.is_none())
        else {
            return;
        };
        let demande = client.choisir_gif(&id);
        self.gifs.choisi = Some(id);
        cx.spawn(async move |vue, cx| {
            let reponse = demande.await;
            let _ = vue.update(cx, |vue, cx| {
                vue.gifs.choisi = None;
                match reponse {
                    Ok(piece) => {
                        vue.fermer_panneau(cx);
                        vue.envoyer("", vec![Piece::recue(piece)], cx);
                    }
                    Err(echec) => vue.gifs.refus = Some(Refus::Echec(echec.message.into())),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use gpui_kit::{Entity, TestAppContext, VisualTestContext, base::Root};
    use protocole::{Erreur, IdFichier, PageGifs, PieceJointe};

    use super::*;
    use crate::{
        ecrans::discussion::{GENERAL, Panneau},
        etat::Ecran,
        faux_serveur::{FauxServeur, attendre, personne, photographier},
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

    fn erreur(code: CodeErreur, message: &str) -> (u16, Vec<u8>) {
        let erreur = Erreur { code, message: message.into() };
        (code.statut_http(), serde_json::to_vec(&erreur).unwrap())
    }

    #[gpui_kit::test]
    fn chercher_puis_envoyer(cx: &mut TestAppContext) {
        let gif = |id: &str| Gif {
            id: id.into(),
            description: "Un chat".into(),
            largeur: 220,
            hauteur: 160,
        };
        let page = move |ids: &[&str], reste_apres| {
            let gifs = ids.iter().map(|id| gif(id)).collect();
            (200, serde_json::to_vec(&PageGifs { gifs, reste_apres }).unwrap())
        };
        let panne = AtomicBool::new(true);
        let reponses = move |demande: &str, _: &[u8]| match demande {
            "GET /gifs?texte=&page=1" => page(&["un", "deux"], true),
            "GET /gifs?texte=&page=2" => page(&["deux", "trois"], false),
            "GET /gifs?texte=chat&page=1" if panne.swap(false, Ordering::Relaxed) => {
                erreur(CodeErreur::TropRapide, "Trop de recherches.")
            }
            "GET /gifs?texte=chat&page=1" => page(&["chat"], false),
            "POST /gifs/chat" => {
                let piece = PieceJointe {
                    fichier: IdFichier("0".repeat(64)),
                    nom: "chat.gif".into(),
                    type_mime: "image/gif".into(),
                    octets: 9,
                    largeur: Some(4),
                    hauteur: Some(4),
                    duree_ms: None,
                };
                (200, serde_json::to_vec(&piece).unwrap())
            }
            d if d.ends_with("/apercu") => {
                (200, include_bytes!("../../../../../assets/discussion/gif-danse.gif").to_vec())
            }
            _ => erreur(CodeErreur::Introuvable, "Rien ici."),
        };
        let faux = FauxServeur::connecte(personne(1), reponses);
        let (vue, cx) = ouvrir(&faux, cx);
        let trouves = |cx: &mut VisualTestContext| {
            vue.read_with(cx, |v, _| -> Vec<String> {
                v.gifs.trouves.iter().map(|g| g.id.clone()).collect()
            })
        };
        attendre("tendances", cx, |cx| trouves(cx) == ["un", "deux"]);
        vue.update(cx, |v, cx| v.suite_gifs(Duration::ZERO, cx));
        attendre("page suivante", cx, |cx| trouves(cx) == ["un", "deux", "trois"]);
        attendre("aperçus", cx, |cx| {
            vue.read_with(cx, |v, _| v.gifs.apercu("trois").is_some_and(|i| i.frame_count() > 1))
        });

        // Une seule recherche pour quatre lettres ; l'erreur du serveur s'affiche, puis on réessaie.
        cx.simulate_input("chat");
        let refuse = |v: &Discussion| matches!(&v.gifs.refus, Some(Refus::Echec(m)) if m == "Trop de recherches.");
        attendre("refus", cx, |cx| vue.read_with(cx, |v, _| refuse(v)));
        vue.update(cx, |v, cx| v.suite_gifs(Duration::ZERO, cx));
        attendre("résultats", cx, |cx| trouves(cx) == ["chat"]);
        let cherches = faux.recues().into_iter().filter(|d| d.contains("texte=c")).count();
        assert_eq!(cherches, 2, "{:?}", faux.recues());

        vue.update(cx, |v, cx| v.envoyer_gif("chat".into(), cx));
        attendre("envoi", cx, |cx| vue.read_with(cx, |v, _| v.panneau.is_none()));
        vue.read_with(cx, |v, cx| {
            let fil = &v.depot.read(cx).fils[&GENERAL];
            assert_eq!(fil.messages.last().unwrap().pieces[0].nom, "chat.gif");
            assert!(v.gifs.trouves.is_empty() && v.gifs.apercus.is_empty(), "mémoire rendue");
        });
    }

    #[gpui_kit::test]
    fn sans_cle_on_le_dit(cx: &mut TestAppContext) {
        let reponses = |_: &str, _: &[u8]| erreur(CodeErreur::PasDisponible, "Pas de clé.");
        let faux = FauxServeur::connecte(personne(1), reponses);
        let (vue, cx) = ouvrir(&faux, cx);
        attendre("explication", cx, |cx| {
            vue.read_with(cx, |v, _| matches!(v.gifs.refus, Some(Refus::SansCle)))
        });
    }

    #[test]
    #[ignore = "photographie le panneau, à regarder"]
    fn photo_gifs() {
        let gifs: [&[u8]; 4] = [
            include_bytes!("../../../../../assets/discussion/gif-danse.gif"),
            include_bytes!("../../../../../assets/discussion/gif-bravo.gif"),
            include_bytes!("../../../../../assets/discussion/gif-course.gif"),
            include_bytes!("../../../../../assets/discussion/gif-parle.gif"),
        ];
        let reponses = move |demande: &str, _: &[u8]| match demande {
            "GET /gifs?texte=&page=1" => {
                let gif = |id: usize| Gif {
                    id: id.to_string(),
                    description: "Un GIF".into(),
                    largeur: 220,
                    hauteur: 160,
                };
                let page = PageGifs { gifs: (0..12).map(gif).collect(), reste_apres: true };
                (200, serde_json::to_vec(&page).unwrap())
            }
            d if d.ends_with("/apercu") => {
                let id: usize = d.trim_matches(|c: char| !c.is_ascii_digit()).parse().unwrap();
                (200, gifs[id % 4].to_vec())
            }
            _ => erreur(CodeErreur::Introuvable, "Rien ici."),
        };
        let sans_cle = |_: &str, _: &[u8]| erreur(CodeErreur::PasDisponible, "Pas de clé.");
        let bouton = [(1061., 852.)];
        let salon = |etat: &mut crate::etat::Etat, cx: &mut Context<_>| {
            etat.aller(Ecran::Texte(GENERAL), cx)
        };
        let faux = FauxServeur::connecte(personne(1), reponses);
        photographier(&faux, "gifs", false, salon, &bouton);
        photographier(&faux, "gifs-clair", true, salon, &bouton);
        let faux = FauxServeur::connecte(personne(1), sans_cle);
        photographier(&faux, "gifs-sans-cle", false, salon, &bouton);
    }
}
