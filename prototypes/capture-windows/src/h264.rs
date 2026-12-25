//! Lecture minimale d'un flux H.264 au format Annex B.

const TRANCHE: u8 = 1;
const TRANCHE_IDR: u8 = 5;
const SPS: u8 = 7;
const PPS: u8 = 8;
const DELIMITEUR: u8 = 9;

fn genre(unite: &[u8]) -> u8 {
    unite[0] & 0x1f
}

/// Unités NAL non vides, sans leur code de départ.
pub fn unites(flux: &[u8]) -> Vec<&[u8]> {
    let mut debuts = vec![];
    let mut i = 0;
    while i + 3 <= flux.len() {
        if flux[i..i + 3] == [0, 0, 1] {
            debuts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let fins = debuts.iter().skip(1).map(|d| d - 3).chain([flux.len()]);
    debuts
        .iter()
        .zip(fins)
        .map(|(&debut, fin)| {
            let mut unite = &flux[debut..fin];
            // Le premier zéro d'un code de départ de 4 octets, ou du bourrage.
            while let [reste @ .., 0] = unite {
                unite = reste;
            }
            unite
        })
        .filter(|u| !u.is_empty())
        .collect()
}

/// Entier Exp-Golomb non signé.
fn ue(octets: &[u8], position: &mut usize) -> Option<u32> {
    let mut bit = || {
        let octet = octets.get(*position / 8)?;
        let valeur = octet >> (7 - *position % 8) & 1;
        *position += 1;
        Some(u32::from(valeur))
    };
    let mut zeros = 0;
    while bit()? == 0 {
        zeros += 1;
        if zeros > 31 {
            return None;
        }
    }
    let mut valeur = 1u32;
    for _ in 0..zeros {
        valeur = valeur << 1 | bit()?;
    }
    Some(valeur - 1)
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Analyse {
    pub cle: bool,
    /// Profil et niveau lus dans le SPS, par exemple (100, 42).
    pub sps: Option<(u8, u8)>,
    pub pps: bool,
    pub b_frame: bool,
}

pub fn analyser(image: &[u8]) -> Analyse {
    let mut a = Analyse::default();
    for unite in unites(image) {
        match genre(unite) {
            SPS if unite.len() >= 4 => a.sps = Some((unite[1], unite[3])),
            PPS => a.pps = true,
            g @ (TRANCHE | TRANCHE_IDR) => {
                a.cle |= g == TRANCHE_IDR;
                let mut position = 0;
                let _premier_macrobloc = ue(&unite[1..], &mut position);
                a.b_frame |= ue(&unite[1..], &mut position).is_some_and(|t| t % 5 == 1);
            }
            _ => {}
        }
    }
    a
}

/// Garde SPS et PPS, et les remet devant les images clés qui arrivent sans.
#[derive(Default)]
pub struct EnTetes(Vec<u8>);

impl EnTetes {
    pub fn memoriser(&mut self, flux: &[u8]) {
        let trouves: Vec<_> =
            unites(flux).into_iter().filter(|u| matches!(genre(u), SPS | PPS)).collect();
        if trouves.iter().any(|u| genre(u) == SPS) && trouves.iter().any(|u| genre(u) == PPS) {
            self.0 = assembler(&trouves);
        }
    }

    pub fn completer(&mut self, image: Vec<u8>, analyse: &Analyse) -> Vec<u8> {
        if !analyse.cle {
            return image;
        }
        if analyse.sps.is_some() && analyse.pps {
            self.memoriser(&image);
            return image;
        }
        let unites = unites(&image);
        // Le délimiteur doit rester la première unité.
        let apres = usize::from(genre(unites[0]) == DELIMITEUR);
        let reste: Vec<_> =
            unites[apres..].iter().copied().filter(|u| !matches!(genre(u), SPS | PPS)).collect();
        [assembler(&unites[..apres]), self.0.clone(), assembler(&reste)].concat()
    }
}

fn assembler(unites: &[&[u8]]) -> Vec<u8> {
    unites.iter().flat_map(|u| [&[0, 0, 0, 1], *u].concat()).collect()
}

/// Découpe un fichier Annex B en images complètes.
pub fn images(flux: &[u8]) -> Vec<Vec<u8>> {
    let mut images = vec![];
    let mut image: Vec<&[u8]> = vec![];
    let mut tranche_vue = false;
    for unite in unites(flux) {
        let tranche = matches!(genre(unite), TRANCHE | TRANCHE_IDR);
        // Une tranche qui commence au macrobloc 0 ouvre une image.
        let ouvre = !tranche || ue(&unite[1..], &mut 0) == Some(0);
        if tranche_vue && ouvre {
            images.push(assembler(&std::mem::take(&mut image)));
            tranche_vue = false;
        }
        tranche_vue |= tranche;
        image.push(unite);
    }
    if tranche_vue {
        images.push(assembler(&image));
    }
    images
}

#[cfg(test)]
mod tests {
    use super::*;

    // Premier macrobloc 0 (`1`), puis type : 7 = I (`0001000`), 5 = P (`00110`), 6 = B (`00111`).
    const I: &[u8] = &[0, 0, 0, 1, 0x65, 0b1000_1000, 0x80];
    const P: &[u8] = &[0, 0, 0, 1, 0x41, 0b1001_1010, 0x80];
    const B: &[u8] = &[0, 0, 0, 1, 0x01, 0b1001_1110, 0x80];
    const SPS_PPS: &[u8] = &[0, 0, 0, 1, 0x67, 100, 0, 42, 0x99, 0, 0, 0, 1, 0x68, 0xee];
    const AUD: &[u8] = &[0, 0, 0, 1, 9, 0xf0];

    #[test]
    fn decoupe_les_codes_de_depart_de_3_et_4_octets() {
        let flux = [0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 2, 0, 0, 1, 0x65, 0, 0, 3, 1, 0, 0];
        assert_eq!(unites(&flux), [&[0x67, 1][..], &[0x68, 2], &[0x65, 0, 0, 3, 1]]);
        assert!(unites(&[]).is_empty());
        assert!(unites(&[0, 0, 1]).is_empty());
        assert!(unites(&[1, 2, 3]).is_empty());
    }

    #[test]
    fn reconnait_les_types_d_images() {
        let cle = analyser(&[SPS_PPS, I].concat());
        assert_eq!(cle, Analyse { cle: true, sps: Some((100, 42)), pps: true, b_frame: false });
        assert_eq!(analyser(P), Analyse::default());
        assert!(analyser(B).b_frame);
        assert_eq!(analyser(&[0, 0, 1, 0x65]), Analyse { cle: true, ..Default::default() });
    }

    #[test]
    fn ajoute_sps_et_pps_aux_images_cles() {
        let mut en_tetes = EnTetes::default();
        en_tetes.memoriser(SPS_PPS);
        let nue = [AUD, I].concat();
        let complete = en_tetes.completer(nue.clone(), &analyser(&nue));
        assert_eq!(complete, [AUD, SPS_PPS, I].concat());
        let deja = [SPS_PPS, I].concat();
        assert_eq!(en_tetes.completer(deja.clone(), &analyser(&deja)), deja);
        assert_eq!(en_tetes.completer(P.to_vec(), &analyser(P)), P);
    }

    #[test]
    fn separe_les_images_d_un_fichier() {
        let cle = [AUD, SPS_PPS, I].concat();
        // Seconde tranche de la même image : premier macrobloc 1 (`010`).
        let suite = [0, 0, 0, 1, 0x41, 0b0100_0110, 0x80];
        let p = [P, &suite].concat();
        assert_eq!(images(&[&cle[..], &p, P].concat()), [cle, p, P.to_vec()]);
        assert!(images(SPS_PPS).is_empty());
    }
}
