//! Les images prêtes pour l'interface, une par vidéo regardée.

use crate::{GenreVideo, verrou};
use media_api::ImageVideo;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

pub type Cle = (i64, GenreVideo);
pub type Reveil = Arc<dyn Fn() + Send + Sync>;

/// Une vidéo est regardée tant qu'elle a sa place ici.
#[derive(Default)]
pub struct Images {
    places: Mutex<HashMap<Cle, Place>>,
    reveil: Mutex<Option<Reveil>>,
    appele: AtomicBool,
}

#[derive(Default)]
struct Place {
    image: Option<ImageVideo>,
    lues: u64,
}

impl Images {
    pub fn regarder(&self, cle: Cle, visible: bool) {
        let mut places = verrou(&self.places);
        if visible {
            places.entry(cle).or_default();
        } else {
            places.remove(&cle);
        }
    }

    pub fn regardee(&self, cle: Cle) -> bool {
        verrou(&self.places).contains_key(&cle)
    }

    /// Remplace l'image non lue. Sans effet si personne ne regarde.
    pub fn deposer(&self, cle: Cle, image: ImageVideo) {
        let Some(place) = verrou(&self.places).get_mut(&cle).map(|p| p.image.replace(image)) else {
            return;
        };
        drop(place);
        self.reveiller();
    }

    /// Une vidéo finie ne laisse pas sa dernière image à la suivante.
    pub fn vider(&self, cle: Cle) {
        let _ancienne = verrou(&self.places).get_mut(&cle).and_then(|p| p.image.take());
    }

    pub fn prendre(&self, cle: Cle) -> Option<ImageVideo> {
        // Avant de lire : une image déposée ensuite réveille de nouveau.
        self.appele.store(false, SeqCst);
        let mut places = verrou(&self.places);
        let place = places.get_mut(&cle)?;
        let image = place.image.take()?;
        place.lues += 1;
        Some(image)
    }

    pub fn lues(&self, cle: Cle) -> u64 {
        verrou(&self.places).get(&cle).map_or(0, |p| p.lues)
    }

    pub fn sur_image(&self, reveil: Reveil) {
        *verrou(&self.reveil) = Some(reveil);
    }

    pub fn reveiller(&self) {
        if !self.appele.swap(true, SeqCst)
            && let Some(reveil) = verrou(&self.reveil).clone()
        {
            reveil();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use media_api::factice::image_test;
    use std::sync::atomic::AtomicU32;

    #[test]
    fn un_seul_reveil_par_lecture_et_rien_sans_spectateur() {
        let (images, appels) = (Images::default(), Arc::new(AtomicU32::new(0)));
        images.sur_image(Arc::new({
            let appels = appels.clone();
            move || {
                appels.fetch_add(1, SeqCst);
            }
        }));
        let cle = (7, GenreVideo::Partage);
        images.deposer(cle, image_test(2, 2, 0, 1));
        assert_eq!(appels.load(SeqCst), 0);

        images.regarder(cle, true);
        images.deposer(cle, image_test(2, 2, 0, 1));
        images.deposer(cle, image_test(2, 2, 0, 2));
        assert_eq!(appels.load(SeqCst), 1);
        assert_eq!(images.prendre(cle).map(|i| i.horodatage_us), Some(2));
        assert!(images.prendre(cle).is_none());
        images.deposer(cle, image_test(2, 2, 0, 3));
        assert_eq!((appels.load(SeqCst), images.lues(cle)), (2, 1));

        images.regarder(cle, false);
        assert!(images.prendre(cle).is_none());
    }
}
