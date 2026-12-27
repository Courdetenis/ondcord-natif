//! En-têtes H.264 écrits à la main, pour les pilotes VAAPI qui les demandent à l'application :
//! profil High, une seule référence, aucune B-frame.

/// `frame_num` sur huit bits.
pub const BITS_NUMERO: u32 = 8;
pub const NUMEROS: u32 = 1 << BITS_NUMERO;
/// Au-delà, une image clé remet les compteurs à zéro : 77 heures à 60 images par seconde.
pub const RANG_MAX: u32 = 1 << 24;
pub const QP: u8 = 26;

#[derive(Default)]
struct Bits {
    octets: Vec<u8>,
    /// Bits écrits.
    n: usize,
}

impl Bits {
    /// `n` bits de poids faible de `v`, le plus fort d'abord.
    fn u(&mut self, n: u32, v: u32) {
        for i in (0..n).rev() {
            if self.n.is_multiple_of(8) {
                self.octets.push(0);
            }
            self.octets[self.n / 8] |= ((v >> i & 1) as u8) << (7 - self.n % 8);
            self.n += 1;
        }
    }

    /// Exp-Golomb.
    fn ue(&mut self, v: u32) {
        let taille = (v + 1).ilog2();
        self.u(taille, 0);
        self.u(taille + 1, v + 1);
    }

    /// Unité complète, avec son départ. `fin` : ajoute le bit d'arrêt. Rend aussi le nombre de bits.
    fn unite(mut self, entete: u8, fin: bool) -> (Vec<u8>, usize) {
        if fin {
            self.u(1, 1);
        }
        let mut sortie = vec![0, 0, 0, 1, entete];
        let (mut zeros, mut ajoutes) = (0, 0);
        for o in self.octets {
            // Une suite 0, 0, 0 à 3 passerait pour un début d'unité.
            if zeros == 2 && o <= 3 {
                sortie.push(3);
                (zeros, ajoutes) = (0, ajoutes + 1);
            }
            zeros = if o == 0 { zeros + 1 } else { 0 };
            sortie.push(o);
        }
        (sortie, 40 + self.n + ajoutes * 8)
    }
}

/// Plus petit niveau qui accepte cette taille et cette cadence (tableau A-1 de la norme).
pub fn niveau((l, h): (u32, u32), ips: u32) -> u8 {
    let image = l * h;
    [(31, 3_600, 108_000), (40, 8_192, 245_760), (42, 8_704, 522_240), (51, 36_864, 983_040)]
        .into_iter()
        .find(|(_, taille, debit)| image <= *taille && image * ips <= *debit)
        .map_or(52, |(n, ..)| n)
}

/// SPS et PPS.
pub fn parametres(largeur: u32, hauteur: u32, ips: u32) -> Vec<u8> {
    let (l, h) = (largeur.div_ceil(16), hauteur.div_ceil(16));
    let mut s = Bits::default();
    s.u(8, 100); // High
    s.u(8, 0);
    s.u(8, niveau((l, h), ips).into());
    s.ue(0); // seq_parameter_set_id
    s.ue(1); // 4:2:0
    s.ue(0);
    s.ue(0); // 8 bits
    s.u(2, 0);
    s.ue(BITS_NUMERO - 4);
    s.ue(2); // Ordre d'affichage : celui du flux.
    s.ue(1); // Une référence.
    s.u(1, 0);
    s.ue(l - 1);
    s.ue(h - 1);
    s.u(2, 0b11); // Images entières, inférence directe 8 × 8.
    let (droite, bas) = ((l * 16 - largeur) / 2, (h * 16 - hauteur) / 2);
    s.u(1, (droite + bas > 0).into());
    if droite + bas > 0 {
        s.ue(0);
        s.ue(droite);
        s.ue(0);
        s.ue(bas);
    }
    s.u(1, 1); // VUI
    s.u(2, 0); // Ni proportions, ni surbalayage.
    s.u(1, 1);
    s.u(3, 5); // Format non précisé.
    s.u(1, 0); // Plage limitée.
    s.u(1, 1);
    s.u(24, 0x01_0101); // BT.709
    s.u(1, 0);
    s.u(1, 1);
    s.u(32, 1);
    s.u(32, ips * 2);
    s.u(1, 0);
    s.u(3, 0); // Ni HRD, ni structure d'image.
    // Sans cette mention, un décodeur peut retenir des images avant d'en rendre une.
    s.u(1, 1);
    s.u(1, 1);
    s.ue(0);
    s.ue(0);
    s.ue(15);
    s.ue(15);
    s.ue(0); // Aucune image réordonnée.
    s.ue(1); // Une image gardée.

    let mut p = Bits::default();
    p.ue(0);
    p.ue(0);
    p.u(1, 1); // CABAC
    p.u(1, 0);
    p.ue(0);
    p.ue(0);
    p.ue(0);
    p.u(3, 0);
    p.ue(0); // pic_init_qp : 26
    p.ue(0);
    p.ue(0);
    p.u(3, 0b100); // Réglage du filtre annoncé dans les tranches.
    p.u(2, 0b10); // Transformées 8 × 8.
    p.ue(0);
    [s.unite(0x67, true).0, p.unite(0x68, true).0].concat()
}

/// En-tête d'une tranche qui couvre toute l'image, et sa taille en bits. `rang` : images depuis la
/// dernière image clé.
pub fn tranche(cle: bool, rang: u32, id_cle: u16) -> (Vec<u8>, usize) {
    let mut t = Bits::default();
    t.ue(0);
    t.ue(if cle { 7 } else { 5 }); // Toutes les tranches de l'image sont de ce type.
    t.ue(0);
    t.u(BITS_NUMERO, rang % NUMEROS);
    if cle {
        t.ue(id_cle.into());
        t.u(2, 0); // Rien à garder de l'ancienne séquence.
    } else {
        t.u(2, 0); // Une référence, dans l'ordre.
        t.u(1, 0); // La plus ancienne est oubliée.
        t.ue(0); // cabac_init_idc
    }
    t.ue(0); // slice_qp_delta
    t.ue(0); // Filtre actif, sans décalage.
    t.ue(0);
    t.ue(0);
    t.unite(if cle { 0x65 } else { 0x41 }, false)
}

pub fn contient_sps(flux: &[u8]) -> bool {
    flux.windows(4).any(|o| o[..3] == [0, 0, 1] && o[3] & 0x1f == 7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecrit_les_codes_de_la_norme() {
        let mut b = Bits::default();
        for v in 0..5 {
            b.ue(v);
        }
        // 1 010 011 00100 00101
        assert_eq!((b.octets, b.n), (vec![0b1010_0110, 0b0100_0010, 0b1000_0000], 17));

        let mut b = Bits::default();
        b.u(32, 1);
        assert_eq!(b.unite(0x67, false), (vec![0, 0, 0, 1, 0x67, 0, 0, 3, 0, 1], 80));
        assert!(contient_sps(&parametres(1920, 1080, 60)));
        assert!(!contient_sps(&tranche(true, 0, 0).0));
    }

    #[test]
    fn choisit_le_niveau() {
        assert_eq!(niveau((80, 45), 30), 31);
        assert_eq!(niveau((120, 68), 30), 40);
        assert_eq!(niveau((120, 68), 60), 42);
        assert_eq!(niveau((160, 90), 60), 51);
        assert_eq!(niveau((240, 135), 60), 52);
    }

    /// ffmpeg relit nos en-têtes champ par champ, tranches comprises.
    #[test]
    #[ignore = "demande ffmpeg"]
    fn ffmpeg_les_comprend() {
        let chemin = std::env::temp_dir().join(format!("ondcord-h264-{}", std::process::id()));
        let mut flux = parametres(1920, 1080, 60);
        for rang in 0..3 {
            // Fin d'en-tête complétée comme le ferait la carte, puis des données sans valeur.
            flux.extend(tranche(rang == 0, rang, 0).0);
            flux.extend([0xAA; 64]);
        }
        std::fs::write(&chemin, flux).unwrap();
        let sortie = std::process::Command::new("ffmpeg")
            .args(["-v", "trace", "-f", "h264", "-i"])
            .arg(&chemin)
            .args(["-c", "copy", "-bsf:v", "trace_headers", "-f", "null", "-"])
            .output()
            .unwrap();
        std::fs::remove_file(&chemin).unwrap();
        let texte = String::from_utf8_lossy(&sortie.stderr);
        let champ = |nom: &str| -> Vec<&str> {
            let lignes = texte.lines().filter(|l| l.contains("trace_headers"));
            lignes
                .filter(|l| l.split_whitespace().any(|m| m == nom))
                .filter_map(|l| l.rsplit("= ").next())
                .collect()
        };
        assert_eq!(champ("profile_idc")[0], "100", "{texte}");
        assert_eq!(champ("pic_width_in_mbs_minus1")[0], "119");
        assert_eq!(champ("frame_crop_bottom_offset")[0], "4");
        assert_eq!(champ("time_scale")[0], "120");
        assert_eq!(champ("max_num_reorder_frames")[0], "0");
        assert_eq!(champ("max_dec_frame_buffering")[0], "1");
        assert_eq!(champ("transform_8x8_mode_flag")[0], "1");
        assert_eq!(champ("slice_type"), ["7", "5", "5"]);
        assert_eq!(champ("frame_num"), ["0", "1", "2"]);
        assert_eq!(champ("slice_beta_offset_div2"), ["0", "0", "0"]);
    }
}
