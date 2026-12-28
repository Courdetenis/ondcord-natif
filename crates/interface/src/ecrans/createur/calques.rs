//! Les images du bonhomme hors du salon, composées par `salon` puis gardées.
//! Ce qui sort d'un cache quitte aussi l'atlas de GPUI, qui ne le ferait pas seul.

use std::{cell::RefCell, sync::Arc, thread::LocalKey};

use gpui_kit::{App, RenderImage};
use protocole::Bonhomme;

/// Du moins au plus récemment servi.
type Cache<K> = RefCell<Vec<(K, Arc<RenderImage>)>>;

thread_local! {
    static DEBOUT: Cache<(Bonhomme, bool)> = RefCell::default();
    static BUSTES: Cache<(Bonhomme, bool)> = RefCell::default();
    static VIGNETTES: Cache<Bonhomme> = RefCell::default();
    static PROFILS: Cache<(Bonhomme, u32)> = RefCell::default();
}

fn garder<K: PartialEq + 'static>(
    cache: &'static LocalKey<Cache<K>>,
    places: usize,
    cle: K,
    cx: &mut App,
    composer: impl FnOnce(&K) -> Option<Arc<RenderImage>>,
) -> Option<Arc<RenderImage>> {
    let trouvee = cache.with_borrow_mut(|c| {
        let entree = c.remove(c.iter().position(|(k, _)| *k == cle)?);
        let image = entree.1.clone();
        c.push(entree);
        Some(image)
    });
    if trouvee.is_some() {
        return trouvee;
    }
    let image = composer(&cle)?;
    let sortie = cache.with_borrow_mut(|c| {
        let sortie = (c.len() >= places).then(|| c.remove(0));
        c.push((cle, image.clone()));
        sortie
    });
    if let Some((_, ancienne)) = sortie {
        cx.drop_image(ancienne, None);
    }
    Some(image)
}

/// Le grand aperçu sur son pouf. Près de 4 Mo pièce : on en garde peu.
pub(crate) fn debout(b: &Bonhomme, bouche_ouverte: bool, cx: &mut App) -> Option<Arc<RenderImage>> {
    garder(&DEBOUT, 4, (*b, bouche_ouverte), cx, |(b, o)| salon::debout(b, *o))
}

/// Le buste des tuiles de la Grille. Moins d'un Mo pièce : dix personnes, bouche fermée et ouverte.
pub(crate) fn buste(b: &Bonhomme, bouche_ouverte: bool, cx: &mut App) -> Option<Arc<RenderImage>> {
    garder(&BUSTES, 20, (*b, bouche_ouverte), cx, |(b, o)| salon::buste(b, *o))
}

/// L'image d'une carte de choix.
pub(crate) fn vignette(b: &Bonhomme, cx: &mut App) -> Option<Arc<RenderImage>> {
    garder(&VIGNETTES, 64, *b, cx, salon::vignette)
}

/// Le portrait carré d'un profil, `pixels` de côté.
pub(crate) fn profil(b: &Bonhomme, pixels: u32, cx: &mut App) -> Option<Arc<RenderImage>> {
    garder(&PROFILS, 16, (*b, pixels), cx, |(b, p)| salon::profil(b, *p))
}
