//! Les émojis fournis : images Fluent de `assets/emojis`, leur caractère et leur `:nom:`.
//!
//! Le texte envoyé garde le caractère Unicode : un autre client l'affiche sans rien savoir de nous.

use protocole::limites::cle_pseudo;

pub struct Emoji {
    /// Chemin de l'image dans les ressources.
    pub image: &'static str,
    pub car: &'static str,
    /// Entre deux-points : `:feu:`.
    pub nom: &'static str,
    mots: &'static str,
    pub categorie: &'static str,
}

macro_rules! emoji {
    ($categorie:literal, $fichier:literal, $car:literal, $nom:literal, $mots:literal) => {
        Emoji {
            image: concat!("emojis/", $fichier, ".png"),
            car: $car,
            nom: $nom,
            mots: $mots,
            categorie: $categorie,
        }
    };
}

/// Ceux que propose le menu d'un message.
pub const RAPIDES: [&str; 6] = ["😂", "🔥", "💯", "😭", "👏", "💀"];

#[rustfmt::skip]
pub const EMOJIS: &[Emoji] = &[
    emoji!("Visages", "grin", "😀", "sourire", "content heureux"),
    emoji!("Visages", "joy", "😂", "mort_de_rire", "rire larmes mdr"),
    emoji!("Visages", "rofl", "🤣", "roule_de_rire", "rire mdr"),
    emoji!("Visages", "wink", "😉", "clin_oeil", ""),
    emoji!("Visages", "yum", "😋", "miam", "langue bon"),
    emoji!("Visages", "cool", "😎", "cool", "lunettes soleil"),
    emoji!("Visages", "hearteyes", "😍", "amoureux", "coeur yeux"),
    emoji!("Visages", "star", "🤩", "emerveille", "etoiles wow"),
    emoji!("Visages", "think", "🤔", "reflechit", "hmm doute"),
    emoji!("Visages", "melt", "🫠", "fond", "fondu chaud"),
    emoji!("Visages", "smirk", "😏", "malin", "narquois"),
    emoji!("Visages", "unamused", "😒", "blase", "pas content"),
    emoji!("Visages", "roll", "🙄", "leve_les_yeux", "soupir"),
    emoji!("Visages", "upside", "🙃", "a_l_envers", "ironie"),
    emoji!("Visages", "sleep", "😴", "dort", "sommeil fatigue"),
    emoji!("Visages", "sob", "😭", "pleure", "triste larmes"),
    emoji!("Visages", "scream", "😱", "cri", "peur"),
    emoji!("Visages", "exploding", "🤯", "tete_qui_explose", "choc incroyable"),
    emoji!("Visages", "hot", "🥵", "chaud", "chaleur"),
    emoji!("Visages", "cold", "🥶", "gele", "froid"),
    emoji!("Visages", "party", "🥳", "fete", "anniversaire"),
    emoji!("Visages", "zany", "🤪", "fou", "dingue"),
    emoji!("Visages", "nerd", "🤓", "intello", "lunettes"),
    emoji!("Visages", "cowboy", "🤠", "cowboy", "chapeau"),
    emoji!("Visages", "salute", "🫡", "a_vos_ordres", "salut chef"),
    emoji!("Visages", "clown", "🤡", "clown", ""),
    emoji!("Visages", "ghost", "👻", "fantome", ""),
    emoji!("Visages", "skull", "💀", "crane", "mort"),
    emoji!("Visages", "robot", "🤖", "robot", "bot"),
    emoji!("Gestes", "thumbs", "👍", "pouce", "oui ok bravo"),
    emoji!("Gestes", "clap", "👏", "bravo", "applaudir"),
    emoji!("Gestes", "wave", "👋", "coucou", "salut bonjour"),
    emoji!("Gestes", "pray", "🙏", "merci", "priere stp"),
    emoji!("Gestes", "muscle", "💪", "muscle", "force"),
    emoji!("Gestes", "eyes", "👀", "yeux", "regarde"),
    emoji!("Gestes", "heart", "❤️", "coeur", "amour"),
    emoji!("Gestes", "hundred", "💯", "cent", "parfait"),
    emoji!("Gestes", "sparkles", "✨", "etincelles", "brille"),
    emoji!("Gestes", "mindfire", "🔥", "feu", "flamme chaud"),
    emoji!("Gestes", "zzz", "💤", "zzz", "dodo sommeil"),
    emoji!("Animaux et nature", "cat", "🐱", "chat", "miaou"),
    emoji!("Animaux et nature", "frog", "🐸", "grenouille", ""),
    emoji!("Animaux et nature", "moon", "🌙", "lune", "nuit"),
    emoji!("Nourriture", "pizza", "🍕", "pizza", ""),
    emoji!("Nourriture", "cheese", "🧀", "fromage", "raclette"),
    emoji!("Nourriture", "popcorn", "🍿", "popcorn", "film"),
    emoji!("Nourriture", "beer", "🍻", "biere", "sante apero"),
    emoji!("Nourriture", "coffee", "☕", "cafe", "the"),
    emoji!("Activités et objets", "game", "🎮", "manette", "jeu"),
    emoji!("Activités et objets", "car", "🏎️", "course", "voiture formule"),
    emoji!("Activités et objets", "trophy", "🏆", "coupe", "victoire"),
    emoji!("Activités et objets", "tada", "🎉", "tada", "fete bravo confettis"),
    emoji!("Activités et objets", "music", "🎶", "musique", "notes"),
    emoji!("Activités et objets", "rocket", "🚀", "fusee", "go"),
    emoji!("Activités et objets", "couch", "🛋️", "canape", "salon"),
];

/// L'image de ce symbole de réaction, s'il fait partie des fournis. Les anciens noms d'icônes
/// Phosphor des réactions gardent une image.
pub fn image(symbole: &str) -> Option<&'static str> {
    let ancien = match symbole {
        "thumbs-up" => "👍",
        "heart" => "❤️",
        "fire" => "🔥",
        "trophy" => "🏆",
        "couch" => "🛋️",
        "confetti" => "🎉",
        "skull" => "💀",
        "smiley-wink" => "😉",
        autre => autre,
    };
    // Le sélecteur de variante ne change pas l'émoji.
    let nu = |c: &str| c.trim_end_matches('\u{fe0f}').to_string();
    EMOJIS.iter().find(|e| nu(e.car) == nu(ancien)).map(|e| e.image)
}

/// Ceux dont le nom ou un mot voisin contient la recherche, sans accent ni casse.
pub fn chercher(mot: &str) -> Vec<&'static Emoji> {
    let mot = cle_pseudo(mot.trim().trim_matches(':')).replace(' ', "_");
    EMOJIS.iter().filter(|e| e.nom.contains(&mot) || e.mots.contains(&mot)).collect()
}

/// Remplace les `:nom:` connus par leur émoji. Le reste ne change pas.
pub fn remplacer_noms(texte: &str) -> String {
    let mut morceaux = texte.split(':');
    let mut sortie = morceaux.next().unwrap_or_default().to_string();
    // Vrai quand le deux-points précédent a déjà fermé un nom.
    let mut consomme = false;
    let mut morceaux = morceaux.peekable();
    while let Some(morceau) = morceaux.next() {
        let trouve = EMOJIS.iter().find(|e| e.nom == morceau);
        match trouve {
            Some(e) if !consomme && morceaux.peek().is_some() => {
                sortie.push_str(e.car);
                consomme = true;
            }
            _ => {
                if !consomme {
                    sortie.push(':');
                }
                sortie.push_str(morceau);
                consomme = false;
            }
        }
    }
    sortie
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_images_et_recherche() {
        assert_eq!(remplacer_noms("au :feu: :cafe::cent:"), "au 🔥 ☕💯");
        for intact in ["à 20:30", "::", ":inconnu:", "http://a.fr:80/x", ":feu", "feu:"] {
            assert_eq!(remplacer_noms(intact), intact);
        }
        assert_eq!(image("❤"), Some("emojis/heart.png"));
        assert_eq!(image("fire"), Some("emojis/mindfire.png"));
        assert_eq!(image("🦆"), None);
        assert_eq!(chercher("Canapé")[0].nom, "canape");
        assert!(chercher("zzzzzz").is_empty());
        // Chaque image existe et n'est pas vide.
        let racine = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/");
        for e in EMOJIS {
            let octets = std::fs::metadata(format!("{racine}{}", e.image)).map(|m| m.len());
            assert!(octets.unwrap_or(0) > 0, "{}", e.image);
        }
    }
}
