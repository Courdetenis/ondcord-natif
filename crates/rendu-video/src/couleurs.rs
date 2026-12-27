//! De NV12 vers les pixels attendus par GPUI.

use media_api::Nv12;

/// Pixels convertis d'un coup, pour que le compilateur utilise les instructions vectorielles.
const LOT: usize = 16;

/// BT.709, plage limitée, comme un flux H.264 en haute définition. `None` si les plans sont trop
/// petits pour ces dimensions.
pub fn vers_bgra(nv12: &Nv12, largeur: u32, hauteur: u32) -> Option<Vec<u8>> {
    let (largeur, hauteur) = (largeur as usize, hauteur as usize);
    // Les plans vont jusqu'à un lot entier : le bord droit se convertit comme le reste.
    let utile = largeur.next_multiple_of(2);
    let (mut luma, mut chroma) = (vec![0; largeur + LOT], vec![128; largeur + LOT]);
    let mut ligne_bgra = vec![255; (largeur + LOT) * 4];
    let mut bgra = Vec::with_capacity(largeur * hauteur * 4);
    for ligne in 0..hauteur {
        let y = nv12.y.get(ligne * nv12.pas_y as usize..)?.get(..largeur)?;
        let uv = nv12.uv.get(ligne / 2 * nv12.pas_uv as usize..)?.get(..utile)?;
        luma[..largeur].copy_from_slice(y);
        chroma[..utile].copy_from_slice(uv);
        for ((y, uv), sortie) in luma
            .as_chunks::<LOT>()
            .0
            .iter()
            .zip(chroma.as_chunks::<LOT>().0)
            .zip(ligne_bgra.as_chunks_mut::<{ LOT * 4 }>().0)
        {
            convertir(y, uv, sortie);
        }
        bgra.extend_from_slice(&ligne_bgra[..largeur * 4]);
    }
    Some(bgra)
}

/// `a * b / 65536` : une seule instruction par lot.
#[inline(always)]
fn produit(a: i16, b: i16) -> i16 {
    ((i32::from(a) * i32::from(b)) >> 16) as i16
}

#[inline(always)]
fn octet(x: i16) -> u8 {
    ((x + 16) >> 5).clamp(0, 255) as u8
}

/// En virgule fixe, cinq bits après la virgule : tout tient dans 16 bits.
#[inline(always)]
fn convertir(y: &[u8; LOT], uv: &[u8; LOT], sortie: &mut [u8; LOT * 4]) {
    let cb: [i16; LOT] = std::array::from_fn(|i| (i16::from(uv[i & !1]) - 128) << 8);
    let cr: [i16; LOT] = std::array::from_fn(|i| (i16::from(uv[i | 1]) - 128) << 8);
    let y: [i16; LOT] =
        std::array::from_fn(|i| produit((i16::from(y[i]).clamp(16, 255) - 16) << 7, 19077));
    let bleu: [u8; LOT] = std::array::from_fn(|i| octet(y[i] + produit(cb[i], 17305)));
    let vert: [u8; LOT] =
        std::array::from_fn(|i| octet(y[i] - produit(cb[i], 1747) - produit(cr[i], 4366)));
    let rouge: [u8; LOT] = std::array::from_fn(|i| octet(y[i] + produit(cr[i], 14686)));
    for (i, pixel) in sortie.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        *pixel = [bleu[i], vert[i], rouge[i], 255];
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
            let mut sortie = [0; LOT * 4];
            let uv = std::array::from_fn(|i| if i % 2 == 0 { cb } else { cr });
            convertir(&[y; LOT], &uv, &mut sortie);
            let l = (f32::from(y.max(16)) - 16.0) * 255.0 / 219.0;
            let (u, v) = (f32::from(cb) - 128.0, f32::from(cr) - 128.0);
            let k = 255.0 / 224.0;
            let exact = [
                l + 1.8556 * k * u,
                l - 0.18732 * k * u - 0.46812 * k * v,
                l + 1.5748 * k * v,
                255.0,
            ];
            for (exact, obtenu) in exact.iter().zip(&sortie[LOT * 4 - 4..]) {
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
