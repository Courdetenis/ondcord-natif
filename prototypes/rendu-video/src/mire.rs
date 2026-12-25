//! Vidéo synthétique : une liste de rectangles par image, la même pour le GPU et le CPU.

pub const LARGEUR: u32 = 1920;
pub const HAUTEUR: u32 = 1080;
pub const IMAGES_PAR_SECONDE: u32 = 60;

/// Coordonnées paires, pour que les plans NV12 tombent juste.
#[derive(Clone, Copy)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub l: u32,
    pub h: u32,
    pub rvb: [u8; 3],
}

/// Barres de couleur du haut. La première sert aussi au test de couleur.
pub const BARRES: [[u8; 3]; 8] = [
    [191, 191, 191],
    [191, 191, 0],
    [0, 191, 191],
    [0, 191, 0],
    [191, 0, 191],
    [191, 0, 0],
    [0, 0, 191],
    [24, 24, 32],
];

/// Segments allumés de 0 à 9, dans l'ordre : haut, haut droit, bas droit, bas, bas gauche,
/// haut gauche, milieu.
const CHIFFRES: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];

fn fond() -> impl Iterator<Item = Rect> {
    let l = LARGEUR / 8;
    (0..8).map(move |i| Rect { x: i * l, y: 0, l, h: 720, rvb: BARRES[i as usize] }).chain(
        (0..16).map(|i| {
            let gris = (i * 17) as u8;
            Rect { x: i * 120, y: 720, l: 120, h: 360, rvb: [gris; 3] }
        }),
    )
}

/// Ce qui bouge : une barre qui avance de 32 pixels par image et le numéro de l'image.
fn mobile(numero: u64) -> impl Iterator<Item = Rect> {
    let x = (numero * 32 % u64::from(LARGEUR)) as u32;
    let barre = Rect { x, y: 0, l: 32, h: HAUTEUR, rvb: [255, 255, 255] };
    let cadre = Rect { x: 640, y: 400, l: 640, h: 200, rvb: [0, 0, 0] };
    let chiffres = (0..6u32).flat_map(move |rang| {
        let chiffre = CHIFFRES[(numero / 10u64.pow(5 - rang) % 10) as usize];
        let (x, y) = (672 + rang * 100, 430);
        [
            (x, y, 70, 14),
            (x + 56, y, 14, 70),
            (x + 56, y + 70, 14, 70),
            (x, y + 126, 70, 14),
            (x, y + 70, 14, 70),
            (x, y, 14, 70),
            (x, y + 64, 70, 14),
        ]
        .into_iter()
        .enumerate()
        .filter(move |(i, _)| chiffre >> i & 1 == 1)
        .map(|(_, (x, y, l, h))| Rect { x, y, l, h, rvb: [255, 200, 40] })
    });
    [barre, cadre].into_iter().chain(chiffres)
}

pub fn rects(numero: u64) -> impl Iterator<Item = Rect> {
    fond().chain(mobile(numero))
}

/// BT.709, plage limitée, comme un flux H.264 en haute définition.
pub fn yuv([r, v, b]: [u8; 3]) -> [u8; 3] {
    let (r, v, b) = (f32::from(r) / 255., f32::from(v) / 255., f32::from(b) / 255.);
    let y = 0.2126 * r + 0.7152 * v + 0.0722 * b;
    let (cb, cr) = ((b - y) / 1.8556, (r - y) / 1.5748);
    [16. + 219. * y, 128. + 224. * cb, 128. + 224. * cr].map(|c| c.round() as u8)
}

fn remplir<const N: usize>(plan: &mut [u8], pas: u32, r: (u32, u32, u32, u32), pixel: [u8; N]) {
    let (x, y, l, h) = r;
    for ligne in plan.chunks_exact_mut(pas as usize).skip(y as usize).take(h as usize) {
        for p in ligne[x as usize * N..(x + l) as usize * N].as_chunks_mut::<N>().0 {
            *p = pixel;
        }
    }
}

/// Dessine les images dans la mémoire centrale. Le fond n'est calculé qu'une fois, pour que le
/// coût de la source reste proche d'une simple copie, comme la sortie d'un décodeur.
pub struct Peintre {
    fond_bgra: Vec<u8>,
    fond_y: Vec<u8>,
    fond_uv: Vec<u8>,
}

impl Default for Peintre {
    fn default() -> Self {
        let pixels = (LARGEUR * HAUTEUR) as usize;
        let mut peintre = Self {
            fond_bgra: vec![255; pixels * 4],
            fond_y: vec![0; pixels],
            fond_uv: vec![0; pixels / 2],
        };
        fond().for_each(|r| bgra(&mut peintre.fond_bgra, r));
        fond().for_each(|r| nv12(&mut peintre.fond_y, &mut peintre.fond_uv, r));
        peintre
    }
}

fn bgra(plan: &mut [u8], r: Rect) {
    let [rouge, vert, bleu] = r.rvb;
    remplir(plan, LARGEUR * 4, (r.x, r.y, r.l, r.h), [bleu, vert, rouge, 255]);
}

fn nv12(y: &mut [u8], uv: &mut [u8], r: Rect) {
    let [luma, cb, cr] = yuv(r.rvb);
    remplir(y, LARGEUR, (r.x, r.y, r.l, r.h), [luma]);
    remplir(uv, LARGEUR, (r.x / 2, r.y / 2, r.l / 2, r.h / 2), [cb, cr]);
}

impl Peintre {
    pub fn bgra(&self, numero: u64) -> Vec<u8> {
        let mut plan = self.fond_bgra.clone();
        mobile(numero).for_each(|r| bgra(&mut plan, r));
        plan
    }

    pub fn nv12(&self, numero: u64, y: &mut [u8], uv: &mut [u8]) {
        y.copy_from_slice(&self.fond_y);
        uv.copy_from_slice(&self.fond_uv);
        mobile(numero).for_each(|r| nv12(y, uv, r));
    }
}

/// Inverse de `yuv`, en virgule fixe. Une bibliothèque vectorisée à la main irait plus vite.
pub fn nv12_vers_bgra(y: &[u8], uv: &[u8]) -> Vec<u8> {
    let largeur = LARGEUR as usize;
    let mut bgra = vec![255; y.len() * 4];
    for (ligne, sortie) in bgra.chunks_exact_mut(largeur * 4).enumerate() {
        let y = &y[ligne * largeur..][..largeur];
        let uv = &uv[ligne / 2 * largeur..][..largeur];
        for ((y, uv), sortie) in y
            .as_chunks::<2>()
            .0
            .iter()
            .zip(uv.as_chunks::<2>().0)
            .zip(sortie.as_chunks_mut::<8>().0)
        {
            let [cb, cr] = uv.map(|c| i32::from(c) - 128);
            for (y, pixel) in y.iter().zip(sortie.as_chunks_mut::<4>().0) {
                let y = (i32::from(*y) - 16) * 76_309 + 32_768;
                let octet = |valeur: i32| (valeur >> 16).clamp(0, 255) as u8;
                pixel[0] = octet(y + 138_438 * cb);
                pixel[1] = octet(y - 13_975 * cb - 34_925 * cr);
                pixel[2] = octet(y + 117_489 * cr);
            }
        }
    }
    bgra
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversion_retrouve_les_couleurs() {
        let peintre = Peintre::default();
        let pixels = (LARGEUR * HAUTEUR) as usize;
        let (mut y, mut uv) = (vec![0; pixels], vec![0; pixels / 2]);
        peintre.nv12(123, &mut y, &mut uv);
        let obtenu = nv12_vers_bgra(&y, &uv);
        for (attendu, obtenu) in peintre.bgra(123).iter().zip(&obtenu) {
            assert!(attendu.abs_diff(*obtenu) <= 3, "{attendu} devient {obtenu}");
        }
    }
}
