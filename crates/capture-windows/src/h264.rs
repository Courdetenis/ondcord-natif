//! Lecture minimale d'un flux H.264 au format Annex B.

const TRANCHE_IDR: u8 = 5;
const SPS: u8 = 7;
const PPS: u8 = 8;
const DELIMITEUR: u8 = 9;

fn genre(unite: &[u8]) -> u8 {
    unite[0] & 0x1f
}

/// Unités NAL non vides, sans leur code de départ.
fn unites(flux: &[u8]) -> Vec<&[u8]> {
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

/// Garde SPS et PPS, et les remet devant les images clés qui arrivent sans.
#[derive(Default)]
pub struct EnTetes(Vec<u8>);

impl EnTetes {
    pub fn memoriser(&mut self, flux: &[u8]) {
        let trouves: Vec<_> =
            unites(flux).into_iter().filter(|u| matches!(genre(u), SPS | PPS)).collect();
        if [SPS, PPS].iter().all(|voulu| trouves.iter().any(|u| genre(u) == *voulu)) {
            self.0 = assembler(&trouves);
        }
    }

    /// Rend l'image complète, et vrai si c'est une image clé.
    pub fn completer(&mut self, image: Vec<u8>) -> (Vec<u8>, bool) {
        let unites = unites(&image);
        let contient = |voulu| unites.iter().any(|u| genre(u) == voulu);
        if !contient(TRANCHE_IDR) {
            return (image, false);
        }
        if contient(SPS) && contient(PPS) {
            self.memoriser(&image);
            return (image, true);
        }
        // Le délimiteur doit rester la première unité.
        let apres = usize::from(genre(unites[0]) == DELIMITEUR);
        let reste: Vec<_> =
            unites[apres..].iter().copied().filter(|u| !matches!(genre(u), SPS | PPS)).collect();
        ([assembler(&unites[..apres]), self.0.clone(), assembler(&reste)].concat(), true)
    }
}

fn assembler(unites: &[&[u8]]) -> Vec<u8> {
    unites.iter().flat_map(|u| [&[0, 0, 0, 1], *u].concat()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const I: &[u8] = &[0, 0, 0, 1, 0x65, 0b1000_1000, 0x80];
    const P: &[u8] = &[0, 0, 0, 1, 0x41, 0b1001_1010, 0x80];
    const SPS_PPS: &[u8] = &[0, 0, 0, 1, 0x67, 100, 0, 42, 0x99, 0, 0, 0, 1, 0x68, 0xee];
    const AUD: &[u8] = &[0, 0, 0, 1, 9, 0xf0];

    #[test]
    fn decoupe_les_codes_de_depart_de_3_et_4_octets() {
        let flux = [0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 2, 0, 0, 1, 0x65, 0, 0, 3, 1, 0, 0];
        assert_eq!(unites(&flux), [&[0x67, 1][..], &[0x68, 2], &[0x65, 0, 0, 3, 1]]);
        for vide in [&[][..], &[0, 0, 1], &[1, 2, 3]] {
            assert!(unites(vide).is_empty());
            assert_eq!(EnTetes::default().completer(vide.to_vec()), (vide.to_vec(), false));
        }
    }

    #[test]
    fn ajoute_sps_et_pps_aux_images_cles() {
        let mut en_tetes = EnTetes::default();
        en_tetes.memoriser(SPS_PPS);
        let complete = en_tetes.completer([AUD, I].concat());
        assert_eq!(complete, ([AUD, SPS_PPS, I].concat(), true));
        let deja = [SPS_PPS, I].concat();
        assert_eq!(en_tetes.completer(deja.clone()), (deja, true));
        assert_eq!(en_tetes.completer(P.to_vec()), (P.to_vec(), false));
    }
}
