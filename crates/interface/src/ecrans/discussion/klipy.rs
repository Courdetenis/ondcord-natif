//! Les GIF de KLIPY à l'écran. Ses règles interdisent les copies : décodés en mémoire tant qu'ils
//! sont visibles, jamais écrits sur le disque.

use std::{collections::HashMap, sync::Arc};

use client_reseau::{Client, Echec};
use futures::{FutureExt as _, future::BoxFuture};
use gpui_kit::{App, Context, RenderImage, SharedString, Task};
use protocole::PageGifs;

use super::fil::Depot;
use crate::photos;

/// Pour tous les GIF affichés, en octets : une conversation pleine de GIF ne coûte pas plus.
const MEMOIRE: usize = 96 * 1024 * 1024;
/// Pour un seul.
const MEMOIRE_D_UN: usize = 24 * 1024 * 1024;

/// Ce qu'il faut dessiner à la place du GIF.
#[derive(Clone)]
pub enum Place {
    Attente,
    Image(Arc<RenderImage>),
    Perdue(SharedString),
}

struct Case {
    place: Place,
    octets: usize,
    /// Dernier dessin où il était visible.
    vu: u64,
    /// La lâcher abandonne le chargement.
    _demande: Option<Task<()>>,
}

#[derive(Default)]
pub struct Klipy {
    cases: HashMap<String, Case>,
    dessin: u64,
    vues: usize,
}

fn poids(image: &RenderImage) -> usize {
    (0..image.frame_count()).map(|i| image.as_bytes(i).map_or(0, <[u8]>::len)).sum()
}

impl Depot {
    /// Le GIF ou l'aperçu à cette adresse, demandé au premier appel. `cote` : son petit côté voulu,
    /// en pixels de l'écran.
    pub fn gif(&mut self, adresse: &str, cote: u32, cx: &mut Context<Self>) -> Place {
        let dessin = self.klipy.dessin;
        if let Some(case) = self.klipy.cases.get_mut(adresse) {
            case.vu = dessin;
            return case.place.clone();
        }
        let Some(client) = &self.client else { return Place::Attente };
        let demande = image(client, adresse, cx);
        let cle = adresse.to_owned();
        let suite = cx.spawn(async move |depot, cx| {
            let recu = demande.await;
            let libre = depot.read_with(cx, |d, _| {
                MEMOIRE.saturating_sub(d.klipy.cases.values().map(|c| c.octets).sum())
            });
            let Ok(libre) = libre else { return };
            let place = match recu {
                Ok(octets) => {
                    let lire = async move {
                        photos::vignette_animee(&octets, cote, libre.min(MEMOIRE_D_UN))
                    };
                    match cx.background_executor().spawn(lire).await {
                        Some(image) => Place::Image(image),
                        None => Place::Perdue("Ce GIF est abîmé.".into()),
                    }
                }
                Err(echec) => Place::Perdue(echec.message.into()),
            };
            let _ = depot.update(cx, |d, cx| {
                if let Some(case) = d.klipy.cases.get_mut(&cle) {
                    if let Place::Image(image) = &place {
                        case.octets = poids(image);
                    }
                    case.place = place;
                    cx.notify();
                }
            });
        });
        let case = Case { place: Place::Attente, octets: 0, vu: dessin, _demande: Some(suite) };
        self.klipy.cases.insert(adresse.to_owned(), case);
        Place::Attente
    }

    /// Au début de chaque dessin du fil : rend la mémoire de ce qui n'était plus visible au
    /// précédent.
    pub fn oublier_gifs_caches(&mut self, cx: &mut App) {
        let dessin = self.klipy.dessin;
        self.klipy.garder(|case| case.vu >= dessin, cx);
        self.klipy.dessin += 1;
    }

    /// Deux fils se croisent quand on change de salon : seul le dernier parti vide tout.
    pub fn fil_ouvert(&mut self) {
        self.klipy.vues += 1;
    }

    pub fn fil_ferme(&mut self, cx: &mut App) {
        self.klipy.vues -= 1;
        if self.klipy.vues == 0 {
            self.klipy.garder(|_| false, cx);
        }
    }

    #[cfg(test)]
    pub fn gifs_en_memoire(&self) -> usize {
        self.klipy.cases.len()
    }
}

impl Klipy {
    fn garder(&mut self, vrai: impl Fn(&Case) -> bool, cx: &mut App) {
        self.cases.retain(|_, case| {
            let garde = vrai(case);
            if let (false, Place::Image(image)) = (garde, &case.place) {
                cx.drop_image(image.clone(), None);
            }
            garde
        });
    }
}

/// KLIPY n'a pas de fausse adresse à offrir aux essais : ceci répond à sa place, à « page texte
/// numéro » ou à l'adresse d'une image.
#[cfg(test)]
#[allow(clippy::type_complexity)]
pub struct FauxKlipy {
    pub pages: Arc<dyn Fn(&str, u32) -> Result<PageGifs, Echec>>,
    pub images: Arc<dyn Fn(&str) -> Result<Vec<u8>, Echec>>,
}

#[cfg(test)]
impl gpui_kit::Global for FauxKlipy {}

pub fn page(
    client: &Client,
    texte: &str,
    page: u32,
    _cx: &App,
) -> BoxFuture<'static, Result<PageGifs, Echec>> {
    #[cfg(test)]
    if let Some(faux) = _cx.try_global::<FauxKlipy>() {
        return futures::future::ready((faux.pages)(texte, page)).boxed();
    }
    client.gifs(texte, page).boxed()
}

fn image(
    client: &Client,
    adresse: &str,
    _cx: &App,
) -> BoxFuture<'static, Result<Arc<[u8]>, Echec>> {
    #[cfg(test)]
    if let Some(faux) = _cx.try_global::<FauxKlipy>() {
        return futures::future::ready((faux.images)(adresse).map(Into::into)).boxed();
    }
    client.image_gif(adresse).boxed()
}
