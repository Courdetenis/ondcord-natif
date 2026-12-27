//! Les GIF de KLIPY à l'écran, et les images animées jointes. Les règles de KLIPY interdisent les
//! copies : décodés en mémoire tant qu'ils sont visibles, jamais écrits sur le disque.

use std::{collections::HashMap, sync::Arc};

use client_reseau::{Client, Echec};
use futures::{FutureExt as _, future::BoxFuture};
use gpui_kit::{App, Context, ImageSource, RenderImage, SharedString, Task};
use protocole::PageGifs;

use super::fil::{self, Depot, Piece};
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
        if let Some(place) = self.deja(adresse) {
            return place;
        }
        let Some(client) = &self.client else { return Place::Attente };
        let demande = image(client, adresse, cx);
        self.decoder(adresse.to_owned(), demande, cote, cx)
    }

    /// Ce qu'il faut dessiner pour une image jointe. Une image animée passe par la même mémoire
    /// bornée : GPUI la garderait en entier, chaque image à sa pleine taille.
    pub fn joint(
        &mut self,
        piece: &Piece,
        cote: u32,
        cx: &mut Context<Self>,
    ) -> Option<ImageSource> {
        if !piece.animee {
            let recue = || piece.fichier.as_ref();
            return piece.source.clone().or_else(|| self.image(recue()?, cx));
        }
        let cle = format!("{cote} {:?}", (&piece.chemin, &piece.fichier, &piece.nom));
        let place = self.deja(&cle).unwrap_or_else(|| {
            let demande = if piece.image.is_some() || piece.chemin.is_some() {
                fil::lire(piece).map(|lu| lu.map(Into::into)).boxed()
            } else if let (Some(client), Some(fichier)) = (&self.client, &piece.fichier) {
                client.fichier(fichier).boxed()
            } else {
                return Place::Attente;
            };
            self.decoder(cle, demande, cote, cx)
        });
        match place {
            Place::Image(image) => Some(ImageSource::Render(image)),
            // Perdue, sa place reste grise.
            Place::Attente | Place::Perdue(_) => None,
        }
    }

    fn deja(&mut self, cle: &str) -> Option<Place> {
        let case = self.klipy.cases.get_mut(cle)?;
        case.vu = self.klipy.dessin;
        Some(case.place.clone())
    }

    fn decoder(
        &mut self,
        adresse: String,
        demande: BoxFuture<'static, Result<Arc<[u8]>, Echec>>,
        cote: u32,
        cx: &mut Context<Self>,
    ) -> Place {
        let cle = adresse.clone();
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
        let case =
            Case { place: Place::Attente, octets: 0, vu: self.klipy.dessin, _demande: Some(suite) };
        self.klipy.cases.insert(adresse, case);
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

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, TestAppContext};

    use super::*;
    use crate::ecrans::discussion::fil::Piece;

    /// GPUI garderait les images entières d'un GIF de plusieurs mégapixels.
    #[gpui_kit::test]
    fn un_gif_joint_est_reduit_puis_oublie(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let danse = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/discussion/gif-danse.gif");
        let piece = Piece::depuis(danse.into()).unwrap();
        let etat = cx.new(|_| crate::exemple::etat());
        let depot = cx.update(|cx| Depot::de(&etat, cx));
        assert!(depot.update(cx, |d, cx| d.joint(&piece, 60, cx)).is_none());
        cx.run_until_parked();
        let image = depot.update(cx, |d, cx| d.joint(&piece, 60, cx));
        let Some(ImageSource::Render(image)) = image else { panic!("pas décodée") };
        let taille = image.size(0);
        assert_eq!(taille.width.0.min(taille.height.0), 60);
        assert!(image.frame_count() > 1 && poids(&image) <= MEMOIRE_D_UN);
        // Hors de l'écran pendant un dessin : la mémoire est rendue.
        for reste in [1, 0] {
            depot.update(cx, |d, cx| d.oublier_gifs_caches(cx));
            depot.read_with(cx, |d, _| assert_eq!(d.gifs_en_memoire(), reste));
        }
    }
}
