//! Le bonhomme hors du salon : debout sur son pouf, de face sur les cartes du
//! créateur et sur le profil. Calques rendus par `blender/debout.py`.
//!
//! Rien n'est gardé ici : chaque appel recompose, à l'appelant de mettre en cache.

use std::sync::Arc;

use gpui_kit::RenderImage;
use image::{RgbaImage, imageops};
use protocole::{Accessoire, Bonhomme};

use crate::images::{charger, nom_accessoire, recolorer, texture};

/// Coin du cadre des calques debout dans le décor de 864 × 1080.
const PLACE: (i64, i64) = (162, 180);

fn calque(dossier: &str, nom: &str) -> Option<RgbaImage> {
    charger(&format!("bonhommes/debout{dossier}/{nom}.png"))
}

/// Pose sur `fond` les calques du bonhomme, dans l'ordre. Les bras n'existent
/// que debout.
fn habiller(
    fond: &mut RgbaImage,
    b: &Bonhomme,
    bouche_ouverte: bool,
    dossier: &str,
    (x, y): (i64, i64),
) -> Option<()> {
    let bouche = if bouche_ouverte { "parle" } else { "ferme" };
    let mut noms = vec![
        format!("corps-{}", b.corps.calque()),
        format!("joues-{}", b.joues.calque()),
        format!("visage-{}-{bouche}", b.regard.calque()),
    ];
    if dossier.is_empty() {
        noms.push(format!("bras-{}", b.corps.calque()));
    }
    for nom in noms {
        imageops::overlay(fond, &calque(dossier, &nom)?, x, y);
    }
    if let Some(a) = b.accessoire {
        let mut image = calque(dossier, &nom_accessoire(a, b.corps))?;
        if let Some(couleur) = b.couleur_accessoire
            && !a.suit_le_corps()
        {
            recolorer(&mut image, a, couleur);
        }
        // Seules la casquette et le bonnet couvrent assez le front pour y porter une ombre.
        if dossier.is_empty() && matches!(a, Accessoire::Casquette | Accessoire::Bonnet) {
            imageops::overlay(fond, &calque("", &format!("ombre-{}", a.calque()))?, x, y);
        }
        imageops::overlay(fond, &image, x, y);
    }
    Some(())
}

/// Grand aperçu : le décor au pouf et le bonhomme debout qui salue, 864 × 1080.
pub fn debout(b: &Bonhomme, bouche_ouverte: bool) -> Option<Arc<RenderImage>> {
    let mut image = charger("createur/fond.png")?;
    imageops::overlay(&mut image, &calque("", "ombre")?, PLACE.0, PLACE.1);
    habiller(&mut image, b, bouche_ouverte, "", PLACE)?;
    Some(texture(image))
}

/// Coin des calques debout dans le carré du buste.
const BUSTE: (i64, i64) = (-28, 10);
const COTE_BUSTE: u32 = 484;

/// Le haut du corps avec ses bras, sans décor : carré, coupé en bas (maquette 31).
pub fn buste(b: &Bonhomme, bouche_ouverte: bool) -> Option<Arc<RenderImage>> {
    let mut image = RgbaImage::new(COTE_BUSTE, COTE_BUSTE);
    habiller(&mut image, b, bouche_ouverte, "", BUSTE)?;
    Some(texture(image))
}

/// Le bonhomme de face, sans bras, devant `fond`. Le cadre recule quand
/// l'accessoire dépasse de la tête, comme sur les maquettes.
fn de_face(b: &Bonhomme, fond: &str, pixels: u32) -> Option<Arc<RenderImage>> {
    use Accessoire::{Antennes, Bonnet, Cornes, Feuille};
    let mut image = calque("/face", &format!("fond-{fond}"))?;
    habiller(&mut image, b, false, "/face", (0, 0))?;
    // Côté et haut du carré, sur les 512 du rendu (objectif 100, cadré pour 104 et 122).
    let (cote, haut) = match b.accessoire {
        Some(Antennes | Bonnet | Cornes | Feuille) => (492, 10),
        _ => (420, 89),
    };
    let carre = imageops::crop_imm(&image, (512 - cote) / 2, haut, cote, cote).to_image();
    let pixels = pixels.clamp(1, cote);
    Some(texture(imageops::resize(&carre, pixels, pixels, imageops::FilterType::Triangle)))
}

/// Carte du créateur : de face, sans bras, devant le mur violet.
pub fn vignette(b: &Bonhomme) -> Option<Arc<RenderImage>> {
    de_face(b, "violet", 260)
}

/// Portrait carré du profil, devant le fond de la couleur du bonhomme.
pub fn profil(b: &Bonhomme, pixels: u32) -> Option<Arc<RenderImage>> {
    de_face(b, b.corps.calque(), pixels)
}

#[cfg(test)]
mod tests {
    use protocole::{CouleurAccessoire, CouleurCorps, CouleurJoues, Regard};

    use super::*;

    fn octets(image: Option<Arc<RenderImage>>) -> Vec<u8> {
        image.and_then(|i| i.as_bytes(0).map(<[u8]>::to_vec)).unwrap_or_default()
    }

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
            assert_eq!(octets(vignette(&b)).len(), 260 * 260 * 4, "{b:?}");
            assert_eq!(octets(profil(&b, 352)).len(), 352 * 352 * 4, "{b:?}");
        }
        for bouche in [false, true] {
            assert_eq!(octets(debout(&base, bouche)).len(), 864 * 1080 * 4);
            let buste = octets(buste(&base, bouche));
            assert_eq!(buste.len(), (COTE_BUSTE * COTE_BUSTE * 4) as usize);
            assert!(buste[..4] == [0; 4], "le coin reste transparent");
        }
    }

    #[test]
    fn seule_la_matiere_principale_change_de_couleur() {
        for &accessoire in Accessoire::TOUS {
            let de = |couleur_accessoire| {
                let b = Bonhomme {
                    accessoire: Some(accessoire),
                    couleur_accessoire,
                    ..Bonhomme::default()
                };
                (octets(debout(&b, false)), octets(vignette(&b)))
            };
            let (origine, brique) = (de(None), de(Some(CouleurAccessoire::Brique)));
            assert_eq!(origine.0 != brique.0, !accessoire.suit_le_corps(), "{accessoire:?}");
            assert_eq!(origine.1 != brique.1, !accessoire.suit_le_corps(), "{accessoire:?}");
        }
    }
}
