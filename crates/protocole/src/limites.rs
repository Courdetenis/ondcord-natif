//! Limites communes. Le client les affiche, le serveur les impose.

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

pub const PSEUDO_MIN: usize = 2;
pub const PSEUDO_MAX: usize = 24;
pub const MOT_DE_PASSE_MIN: usize = 10;
/// Borne le coût d'Argon2id.
pub const MOT_DE_PASSE_MAX: usize = 256;
pub const DESCRIPTION_MAX: usize = 190;
pub const MESSAGE_MAX: usize = 4000;
pub const PIECE_JOINTE_MAX_OCTETS: u64 = 25 * 1024 * 1024;
pub const SONS_PAR_SERVEUR: usize = 32;
pub const SON_DUREE_MAX_MS: u32 = 10_000;
pub const SON_VOLUME_LUFS: f32 = -14.0;
pub const SON_PLAFOND_DBTP: f32 = -1.0;
/// Délai minimal entre deux sons joués par la même personne.
pub const SON_INTERVALLE_MS: u64 = 1000;
pub const PERSONNES_EN_VOCAL: usize = 10;

/// Lettres (accents compris), chiffres, `_`, `-` et `.`.
pub fn pseudo_valide(pseudo: &str) -> bool {
    let longueur = pseudo.chars().count();
    (PSEUDO_MIN..=PSEUDO_MAX).contains(&longueur)
        && pseudo.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
        && cle_pseudo(pseudo).chars().any(char::is_alphanumeric)
}

/// Forme unique d'un pseudo, sans accent ni majuscule : « Zélie » et « zelie » sont la même personne.
/// C'est aussi le texte affiché après le `@`.
pub fn cle_pseudo(pseudo: &str) -> String {
    pseudo.nfkd().filter(|c| !is_combining_mark(*c)).flat_map(char::to_lowercase).collect()
}

pub fn mot_de_passe_valide(mot_de_passe: &str) -> bool {
    (MOT_DE_PASSE_MIN..=MOT_DE_PASSE_MAX).contains(&mot_de_passe.chars().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pseudos() {
        assert!(pseudo_valide("Zélie"));
        assert!(pseudo_valide("a.b-c_1"));
        for refuse in ["", "a", "a b", "@zelie", "../etc", "...", "a\u{200b}b", &"x".repeat(25)] {
            assert!(!pseudo_valide(refuse), "{refuse:?}");
        }
        assert_eq!(cle_pseudo("Zélie"), "zelie");
        assert_eq!(cle_pseudo("Ze\u{301}lie"), cle_pseudo("ZÉLIE"));
    }

    #[test]
    fn mots_de_passe() {
        assert!(!mot_de_passe_valide("123456789"));
        assert!(mot_de_passe_valide("1234567890"));
        assert!(!mot_de_passe_valide(&"x".repeat(257)));
    }
}
