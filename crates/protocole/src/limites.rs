//! Limites communes. Le client les affiche, le serveur les impose.

use crate::Gif;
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
/// Volume le plus fort d'un ajout, avant le plafond.
pub const SON_VOLUME_MAX: f32 = 1.5;
pub const STATUT_MAX: usize = 60;
pub const NOTE_MAX: usize = 500;
pub const CATEGORIES_PAR_SERVEUR: usize = 20;
pub const EPINGLES_PAR_SALON: usize = 50;
pub const AUTOCOLLANTS_PAR_SERVEUR: usize = 50;
pub const AUTOCOLLANT_MAX_OCTETS: u64 = 1024 * 1024;
pub const AUTOCOLLANT_COTE_MAX: u32 = 512;
/// Délai minimal entre deux sons joués par la même personne.
pub const SON_INTERVALLE_MS: u64 = 1000;
pub const PERSONNES_EN_VOCAL: usize = 10;
pub const GIF_ADRESSE_MAX: usize = 512;
pub const GIF_DESCRIPTION_MAX: usize = 100;
pub const GIF_COTE_MAX: u32 = 4096;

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

/// Une adresse des fichiers de KLIPY : `https://static.klipy.com/…`, `https://static2.klipy.com/…`.
///
/// Sans ce contrôle, un membre ferait charger n'importe quelle adresse aux autres. Il porte sur le
/// texte même : deux lectures différentes d'une adresse ne peuvent pas le tromper.
pub fn adresse_gif_valide(adresse: &str) -> bool {
    let Some((numero, chemin)) =
        adresse.strip_prefix("https://static").and_then(|r| r.split_once(".klipy.com/"))
    else {
        return false;
    };
    adresse.len() <= GIF_ADRESSE_MAX
        && numero.len() <= 3
        && numero.bytes().all(|c| c.is_ascii_digit())
        && chemin.bytes().all(|c| c.is_ascii_graphic() && !b"\"#<>\\^`{|}".contains(&c))
}

pub fn gif_valide(gif: &Gif) -> bool {
    let cotes = 1..=GIF_COTE_MAX;
    adresse_gif_valide(&gif.adresse)
        && adresse_gif_valide(&gif.apercu)
        && cotes.contains(&gif.largeur)
        && cotes.contains(&gif.hauteur)
        && gif.description.chars().count() <= GIF_DESCRIPTION_MAX
        && !gif.description.contains(char::is_control)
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
    fn gifs_de_klipy_seulement() {
        let bon = Gif {
            adresse: "https://static.klipy.com/ii/a.gif".into(),
            apercu: "https://static2.klipy.com/x?y=z%20".into(),
            description: "Chat qui danse".into(),
            largeur: 1,
            hauteur: GIF_COTE_MAX,
        };
        assert!(gif_valide(&bon));
        let trop_long = format!("https://static.klipy.com/{}", "a".repeat(GIF_ADRESSE_MAX));
        for mauvaise in [
            "",
            "http://static.klipy.com/a.gif",
            "HTTPS://static.klipy.com/a.gif",
            " https://static.klipy.com/a.gif",
            "https://static.klipy.com",
            "https://static.klipy.com:8443/a.gif",
            "https://static.klipy.com.exemple.fr/a.gif",
            "https://staticx.klipy.com/a.gif",
            "https://static1234.klipy.com/a.gif",
            "https://static/.klipy.com/a.gif",
            "https://static.exemple.fr/.klipy.com/a.gif",
            "https://static\\.klipy.com/a.gif",
            "https://static.klipy.com@exemple.fr/a.gif",
            "https://static@exemple.klipy.com/a.gif",
            "https://x@static.klipy.com/a.gif",
            "https://api.klipy.com/a.gif",
            "https://exemple.fr/https://static.klipy.com/a.gif",
            "https://127.0.0.1/a.gif",
            "file:///etc/passwd",
            "https://static.klipy.com/a b.gif",
            "https://static.klipy.com/a\r\nHost: x",
            "https://static.klipy.com/a\\b",
            "https://static.klipy.com/é.gif",
            &trop_long,
        ] {
            assert!(!gif_valide(&Gif { adresse: mauvaise.into(), ..bon.clone() }), "{mauvaise}");
            assert!(!gif_valide(&Gif { apercu: mauvaise.into(), ..bon.clone() }), "{mauvaise}");
        }
        for mauvais in [
            Gif { largeur: 0, ..bon.clone() },
            Gif { hauteur: GIF_COTE_MAX + 1, ..bon.clone() },
            Gif { description: "é".repeat(GIF_DESCRIPTION_MAX + 1), ..bon.clone() },
            Gif { description: "a\u{7}".into(), ..bon.clone() },
        ] {
            assert!(!gif_valide(&mauvais), "{mauvais:?}");
        }
    }

    #[test]
    fn mots_de_passe() {
        assert!(!mot_de_passe_valide("123456789"));
        assert!(mot_de_passe_valide("1234567890"));
        assert!(!mot_de_passe_valide(&"x".repeat(257)));
    }
}
