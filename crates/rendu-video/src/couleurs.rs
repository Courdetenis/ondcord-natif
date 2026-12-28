//! De NV12 vers les pixels attendus par GPUI.

use media_api::Nv12;

/// Les plans couvrent ces dimensions : [`vers_bgra`] réussira.
pub fn complete(nv12: &Nv12, largeur: u32, hauteur: u32) -> bool {
    let (largeur, hauteur) = (largeur as usize, hauteur as usize);
    let Some(derniere) = hauteur.checked_sub(1) else { return false };
    nv12.y.len() >= derniere * nv12.pas_y as usize + largeur
        && nv12.uv.len() >= derniere / 2 * nv12.pas_uv as usize + largeur.next_multiple_of(2)
}

/// BT.709, plage limitée, comme un flux H.264 en haute définition. `None` si les plans sont trop
/// petits pour ces dimensions.
pub fn vers_bgra(nv12: &Nv12, largeur: u32, hauteur: u32) -> Option<Vec<u8>> {
    let (largeur, hauteur) = (largeur as usize, hauteur as usize);
    // Une chroma vaut pour deux pixels : une largeur impaire déborde d'un pixel.
    let paire = largeur.next_multiple_of(2);
    let mut chroma = [vec![0; paire], vec![0; paire], vec![0; paire]];
    let mut pixels = vec![0; largeur * 4];
    let mut bgra = Vec::with_capacity(largeur * hauteur * 4);
    for ligne in 0..hauteur {
        let y = nv12.y.get(ligne * nv12.pas_y as usize..)?.get(..largeur)?;
        let uv = nv12.uv.get(ligne / 2 * nv12.pas_uv as usize..)?.get(..paire)?;
        convertir(y, uv, &mut chroma, &mut pixels);
        bgra.extend_from_slice(&pixels);
    }
    Some(bgra)
}

/// `a * b / 65536` : une seule instruction pour huit valeurs.
#[inline(always)]
fn produit(a: i16, b: i16) -> i16 {
    ((i32::from(a) * i32::from(b)) >> 16) as i16
}

/// Une ligne, en virgule fixe avec cinq bits après la virgule : tout tient dans 16 bits et le
/// compilateur en fait des instructions vectorielles, 1,8 ms par image 1080p.
fn convertir(y: &[u8], uv: &[u8], [bleu, vert, rouge]: &mut [Vec<i16>; 3], pixels: &mut [u8]) {
    let paires = bleu.as_chunks_mut::<2>().0.iter_mut();
    let paires = paires.zip(vert.as_chunks_mut::<2>().0).zip(rouge.as_chunks_mut::<2>().0);
    for (uv, ((bleu, vert), rouge)) in uv.as_chunks::<2>().0.iter().zip(paires) {
        let [cb, cr] = uv.map(|c| (i16::from(c) - 128) << 8);
        *bleu = [produit(cb, 17305); 2];
        *vert = [-produit(cb, 1747) - produit(cr, 4366); 2];
        *rouge = [produit(cr, 14686); 2];
    }
    let pixels = pixels.as_chunks_mut::<4>().0.iter_mut().zip(y);
    for ((((pixel, y), bleu), vert), rouge) in pixels.zip(bleu).zip(vert).zip(rouge) {
        let luma = produit((i16::from(*y).max(16) - 16) << 7, 19077) + 16;
        let octet = |chroma: i16| ((luma + chroma) >> 5).clamp(0, 255) as u32;
        *pixel =
            (octet(*bleu) | octet(*vert) << 8 | octet(*rouge) << 16 | 0xff00_0000).to_le_bytes();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Toutes les chromas et des lumas serrées, comparées au calcul exact.
    #[test]
    fn couleurs_exactes_a_un_pres() {
        for (y, cb, cr) in (0..=255u8)
            .flat_map(|cb| (0..=255u8).map(move |cr| (cb, cr)))
            .flat_map(|(cb, cr)| [0, 16, 60, 128, 200, 235, 255].map(move |y: u8| (y, cb, cr)))
        {
            let nv12 = Nv12 { y: vec![y; 2], pas_y: 2, uv: vec![cb, cr], pas_uv: 2 };
            let sortie = vers_bgra(&nv12, 2, 1).unwrap();
            let l = (f32::from(y.max(16)) - 16.0) * 255.0 / 219.0;
            let (u, v) = (f32::from(cb) - 128.0, f32::from(cr) - 128.0);
            let k = 255.0 / 224.0;
            let exact = [
                l + 1.8556 * k * u,
                l - 0.18732 * k * u - 0.46812 * k * v,
                l + 1.5748 * k * v,
                255.0,
            ];
            for (exact, obtenu) in exact.iter().zip(&sortie[4..]) {
                let ecart = (exact.clamp(0.0, 255.0) - f32::from(*obtenu)).abs();
                assert!(ecart <= 1.5, "{y} {cb} {cr} : {exact} devient {obtenu}");
            }
        }
    }

    #[test]
    fn dimensions_quelconques() {
        for (l, h) in [(1, 1), (17, 3), (32, 2), (854, 480)] {
            let nv12 = Nv12 {
                y: vec![235; (l + 5) * h],
                pas_y: l as u32 + 5,
                uv: vec![128; (l + 6) * h.div_ceil(2)],
                pas_uv: l as u32 + 6,
            };
            assert!(complete(&nv12, l as u32, h as u32));
            assert!(!complete(&nv12, l as u32 + 200, h as u32 + 1));
            assert!(!complete(&nv12, l as u32, 0));
            let bgra = vers_bgra(&nv12, l as u32, h as u32).unwrap();
            assert_eq!(bgra.len(), l * h * 4);
            assert!(bgra.iter().all(|x| *x >= 254));
            assert!(vers_bgra(&nv12, l as u32 + 200, h as u32 + 1).is_none());
        }
    }

    #[test]
    #[ignore = "mesure"]
    fn duree() {
        let (l, h) = (1920usize, 1080usize);
        let y = (0..l * h).map(|i| i as u8).collect();
        let nv12 = Nv12 { y, pas_y: 1920, uv: vec![90; l * h / 2], pas_uv: 1920 };
        let depart = std::time::Instant::now();
        for _ in 0..200 {
            std::hint::black_box(vers_bgra(&nv12, 1920, 1080));
        }
        println!("{:.2} ms par image 1080p", depart.elapsed().as_secs_f32() * 5.0);
    }
}
