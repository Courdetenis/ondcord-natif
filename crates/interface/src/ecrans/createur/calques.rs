//! Fusion des calques de face, en attendant `salon::portrait` : supprimer [`portrait`] et
//! ses calques, puis écrire `use salon::portrait;`. La vignette suppose que le portrait
//! garde le cadrage d'origine des calques (carré, non rogné).

use std::{cell::RefCell, collections::HashMap, sync::Arc};

use gpui_kit::{Image, ImageFormat, RenderImage, SvgRenderer};
use protocole::Bonhomme;

use crate::Ressources;

macro_rules! calques {
    ($($nom:literal)*) => {
        const CALQUES: &[(&str, &[u8])] = &[$(
            ($nom, include_bytes!(concat!("../../../../../assets/bonhommes/face/", $nom, ".png")))
        ),*];
    };
}

calques!(
    "corps-corail" "corps-soleil" "corps-ciel" "corps-menthe"
    "corps-bonbon" "corps-creme" "corps-pomme" "corps-lavande"
    "joues-peche" "joues-abricot" "joues-rose" "joues-mauve" "joues-miel" "joues-menthe"
    "visage-grands-ferme" "visage-grands-parle" "visage-malin-ferme" "visage-malin-parle"
    "visage-content-ferme" "visage-content-parle" "visage-fatigue-ferme" "visage-fatigue-parle"
    "accessoire-casquette" "accessoire-casque" "accessoire-feuille" "accessoire-lunettes"
    "accessoire-noeud" "accessoire-cornes" "accessoire-bonnet"
    "accessoire-oreilles-corail" "accessoire-oreilles-soleil" "accessoire-oreilles-ciel"
    "accessoire-oreilles-menthe" "accessoire-oreilles-bonbon" "accessoire-oreilles-creme"
    "accessoire-oreilles-pomme" "accessoire-oreilles-lavande"
    "accessoire-antennes-corail" "accessoire-antennes-soleil" "accessoire-antennes-ciel"
    "accessoire-antennes-menthe" "accessoire-antennes-bonbon" "accessoire-antennes-creme"
    "accessoire-antennes-pomme" "accessoire-antennes-lavande"
);

thread_local! {
    static DECODEES: RefCell<HashMap<&'static str, Arc<RenderImage>>> = RefCell::default();
    static PORTRAITS: RefCell<HashMap<(Bonhomme, bool), Arc<RenderImage>>> = RefCell::default();
    static VIGNETTES: RefCell<HashMap<Bonhomme, Arc<RenderImage>>> = RefCell::default();
}

/// PNG intégré, décodé en BGRA par GPUI, une seule fois.
fn decoder(nom: &'static str, octets: &[u8]) -> Option<Arc<RenderImage>> {
    if let Some(image) = DECODEES.with_borrow(|d| d.get(nom).cloned()) {
        return Some(image);
    }
    let image = image(ImageFormat::Png, octets.to_vec())?;
    DECODEES.with_borrow_mut(|d| d.insert(nom, image.clone()));
    Some(image)
}

fn image(format: ImageFormat, octets: Vec<u8>) -> Option<Arc<RenderImage>> {
    let rendu = SvgRenderer::new(Arc::new(Ressources));
    Image::from_bytes(format, octets).to_image_data(rendu).ok()
}

fn cote(image: &RenderImage) -> usize {
    i32::from(image.size(0).width) as usize
}

/// Pose `dessus` sur `fond` (BGRA, alpha droit), décalé de `(x, y)` dans `dessus`.
fn poser(fond: &mut [u8], largeur: usize, dessus: &[u8], source: usize, x: isize, y: isize) {
    for (i, p) in fond.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (sx, sy) = ((i % largeur) as isize + x, (i / largeur) as isize + y);
        if sx < 0 || sy < 0 || sx as usize >= source {
            continue;
        }
        let debut = (sy as usize * source + sx as usize) * 4;
        let Some(s) = dessus.get(debut..debut + 4) else { continue };
        let a = u32::from(s[3]);
        let dessous = u32::from(p[3]) * (255 - a) / 255;
        let total = a + dessous;
        if total == 0 {
            continue;
        }
        for c in 0..3 {
            p[c] = ((u32::from(s[c]) * a + u32::from(p[c]) * dessous) / total) as u8;
        }
        p[3] = total as u8;
    }
}

/// Une image GPUI à partir de pixels BGRA, en passant par un BMP à canal alpha : la crate
/// n'a pas `image` pour construire la texture directement.
fn texture(pixels: &[u8], cote: usize) -> Option<Arc<RenderImage>> {
    const ENTETE: u32 = 14 + 108;
    let mut bmp = Vec::with_capacity(ENTETE as usize + pixels.len());
    bmp.extend_from_slice(b"BM");
    let cote = cote as i32;
    for mot in [
        ENTETE + pixels.len() as u32,
        0,
        ENTETE,
        108,
        cote as u32,
        (-cote) as u32, // lignes de haut en bas
        1 | 32 << 16,   // un plan, 32 bits
        3,              // masques de couleurs
        pixels.len() as u32,
        0,
        0,
        0,
        0,
        0x00FF_0000,
        0x0000_FF00,
        0x0000_00FF,
        0xFF00_0000,
        0x7352_4742, // sRGB
    ] {
        bmp.extend_from_slice(&mot.to_le_bytes());
    }
    bmp.resize(ENTETE as usize, 0);
    bmp.extend_from_slice(pixels);
    image(ImageFormat::Bmp, bmp)
}

/// Le bonhomme entier de face, au cadrage des calques. `pixels` sera utile à `salon` ; ici
/// la carte graphique met à l'échelle.
/// Une couleur d'accessoire sans calque garde le calque d'origine.
pub(super) fn portrait(
    b: &Bonhomme,
    bouche_ouverte: bool,
    _pixels: u32,
) -> Option<Arc<RenderImage>> {
    let cle = (*b, bouche_ouverte);
    if let Some(image) = PORTRAITS.with_borrow(|p| p.get(&cle).cloned()) {
        return Some(image);
    }
    let bouche = if bouche_ouverte { "parle" } else { "ferme" };
    let mut noms = vec![
        format!("corps-{}", b.corps.calque()),
        format!("joues-{}", b.joues.calque()),
        format!("visage-{}-{bouche}", b.regard.calque()),
    ];
    if let Some(a) = b.accessoire {
        noms.push(if a.suit_le_corps() {
            format!("accessoire-{}-{}", a.calque(), b.corps.calque())
        } else {
            format!("accessoire-{}", a.calque())
        });
    }
    let mut pixels = Vec::new();
    let mut taille = 0;
    for nom in noms {
        let (nom, octets) = CALQUES.iter().find(|(n, _)| *n == nom)?;
        let calque = decoder(nom, octets)?;
        if pixels.is_empty() {
            taille = cote(&calque);
            pixels = calque.as_bytes(0)?.to_vec();
        } else {
            poser(&mut pixels, taille, calque.as_bytes(0)?, cote(&calque), 0, 0);
        }
    }
    let image = texture(&pixels, taille)?;
    PORTRAITS.with_borrow_mut(|p| p.insert(cle, image.clone()));
    Some(image)
}

/// L'image d'une carte : le portrait cadré sur la tête et le corps, devant le mur violet.
pub(super) fn vignette(b: &Bonhomme) -> Option<Arc<RenderImage>> {
    if let Some(image) = VIGNETTES.with_borrow(|v| v.get(b).cloned()) {
        return Some(image);
    }
    use protocole::Accessoire::{Antennes, Bonnet, Cornes, Feuille};
    // Cadrages des maquettes, sur 512 : plus large quand l'accessoire dépasse.
    let haut = matches!(b.accessoire, Some(Antennes | Bonnet | Cornes | Feuille));
    let (fond, x, y) = if haut {
        let fond = include_bytes!("../../../../../assets/createur/vignette-haute.png");
        (decoder("vignette-haute", fond)?, 43, 14)
    } else {
        let fond = include_bytes!("../../../../../assets/createur/vignette.png");
        (decoder("vignette", fond)?, 74, 57)
    };
    let devant = portrait(b, false, 512)?;
    let taille = cote(&fond);
    let mut pixels = fond.as_bytes(0)?.to_vec();
    poser(&mut pixels, taille, devant.as_bytes(0)?, cote(&devant), x, y);
    let image = texture(&pixels, taille)?;
    VIGNETTES.with_borrow_mut(|v| v.insert(*b, image.clone()));
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocole::{Accessoire, CouleurCorps, CouleurJoues, Regard};

    #[test]
    fn chaque_choix_se_dessine() {
        let base = Bonhomme::default();
        let mut tous: Vec<Bonhomme> =
            CouleurCorps::TOUS.iter().map(|&corps| Bonhomme { corps, ..base }).collect();
        tous.extend(CouleurJoues::TOUS.iter().map(|&joues| Bonhomme { joues, ..base }));
        tous.extend(Regard::TOUS.iter().map(|&regard| Bonhomme { regard, ..base }));
        for &a in Accessoire::TOUS {
            tous.extend(CouleurCorps::TOUS.iter().map(|&corps| Bonhomme {
                corps,
                accessoire: Some(a),
                ..base
            }));
        }
        for b in tous {
            assert!(vignette(&b).is_some(), "{b:?}");
            assert!(portrait(&b, true, 512).is_some(), "{b:?}");
        }
    }

    #[test]
    fn la_texture_garde_les_pixels_et_l_alpha() {
        let pixels = [1, 2, 3, 255, 4, 5, 6, 128, 7, 8, 9, 0, 10, 11, 12, 255];
        let image = texture(&pixels, 2).unwrap();
        assert_eq!(image.as_bytes(0).unwrap(), pixels);
    }
}
