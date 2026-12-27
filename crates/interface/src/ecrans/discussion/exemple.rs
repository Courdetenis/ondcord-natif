//! Données d'exemple de la discussion. À retirer quand `client-reseau` existera.

use std::collections::HashMap;

use gpui_kit::{Hsla, Image, ImageFormat, ImageSource, SharedString, rgb};
use protocole::{IdSalon, IdUtilisateur};

use super::fil::{Charge, Envoi, Fil, Genre, Message, Piece};
use crate::exemple::{ALEXIS, BAPTOU, KIWI, NONO, ZELIE};

// `etat::png!` compte depuis le fichier qui l'appelle : il ne marche pas d'un sous-dossier.
macro_rules! image {
    ($format:ident, $chemin:literal) => {{
        static IMAGE: std::sync::LazyLock<std::sync::Arc<Image>> = std::sync::LazyLock::new(|| {
            std::sync::Arc::new(Image::from_bytes(
                ImageFormat::$format,
                include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/", $chemin))
                    .to_vec(),
            ))
        });
        ImageSource::Image(IMAGE.clone())
    }};
}

/// Icônes proposées en réaction. La première colonne est ce que le serveur gardera.
pub const REACTIONS: [(&str, &str); 8] = [
    ("thumbs-up", "J'aime"),
    ("heart", "Cœur"),
    ("fire", "Feu"),
    ("trophy", "Coupe"),
    ("couch", "Canapé"),
    ("confetti", "Fête"),
    ("skull", "Mort de rire"),
    ("smiley-wink", "Clin d'œil"),
];

/// Couleurs propres à deux réactions de la maquette : du contenu, pas de l'interface.
pub fn teinte(symbole: &str) -> Option<Hsla> {
    match symbole {
        "fire" => Some(rgb(0xFF8A4C).into()),
        "trophy" => Some(rgb(0xFFCB5C).into()),
        _ => None,
    }
}

pub const EMOJIS: [&str; 48] = [
    "😀", "😂", "🤣", "😅", "😉", "😊", "😍", "😘", "😎", "🤓", "🤔", "🤨", "😐", "🙄", "😏", "😴",
    "😭", "😤", "😡", "🤯", "😱", "🥶", "🥳", "🤡", "👍", "👎", "👏", "🙌", "🙏", "💪", "👀", "🤝",
    "🔥", "✨", "🎉", "💯", "❤", "💔", "💀", "👻", "🎮", "🏎", "🏆", "⚽", "🍕", "🍿", "🍺", "🌙",
];

pub fn image(nom: &str, source: ImageSource, largeur: u32, hauteur: u32) -> Piece {
    Piece {
        nom: nom.to_string().into(),
        genre: Genre::Image,
        animee: false,
        source: Some(source),
        chemin: None,
        image: None,
        fichier: None,
        octets: 48_000,
        largeur,
        hauteur,
        duree_ms: 0,
    }
}

pub fn gifs() -> Vec<Piece> {
    vec![
        image("bravo.gif", image!(Gif, "discussion/gif-bravo.gif"), 240, 240),
        image("danse.gif", image!(Gif, "discussion/gif-danse.gif"), 240, 240),
        image("course.gif", image!(Gif, "discussion/gif-course.gif"), 320, 180),
        image("parle.gif", image!(Gif, "discussion/gif-parle.gif"), 240, 240),
    ]
}

pub fn autocollants() -> Vec<Piece> {
    let autocollant =
        |nom: &str, source| Piece { genre: Genre::Autocollant, ..image(nom, source, 160, 160) };
    vec![
        autocollant("Salut", image!(Png, "discussion/autocollant-salut.png")),
        autocollant("Joie", image!(Png, "discussion/autocollant-joie.png")),
        autocollant("Malin", image!(Png, "discussion/autocollant-malin.png")),
        autocollant("Dodo", image!(Png, "discussion/autocollant-dodo.png")),
        autocollant("Rire", image!(Png, "discussion/autocollant-rire.png")),
        autocollant("Classe", image!(Png, "discussion/autocollant-classe.png")),
    ]
}

pub fn carte_salon(campement: bool, vide: bool) -> ImageSource {
    if vide && campement {
        image!(Png, "serveurs/decor-campement.png")
    } else if vide {
        image!(Png, "serveurs/decor-salon.png")
    } else if campement {
        image!(Png, "discussion/carte-campement.png")
    } else {
        image!(Png, "discussion/carte-salon.png")
    }
}

/// Qui écrit en ce moment.
pub fn ecrivent(salon: IdSalon) -> Vec<SharedString> {
    if salon == IdSalon(1) { vec!["Zélie".into()] } else { Vec::new() }
}

fn message(id: i64, auteur: IdUtilisateur, heure: &str, texte: &str) -> Message {
    Message::new(id, auteur, "Aujourd'hui", heure.to_string(), texte)
}

fn fichier(nom: &str, octets: u64) -> Piece {
    Piece {
        nom: nom.to_string().into(),
        genre: Genre::Fichier,
        animee: false,
        source: None,
        chemin: None,
        image: None,
        fichier: None,
        octets,
        largeur: 0,
        hauteur: 0,
        duree_ms: 0,
    }
}

/// Les salons de l'application d'exemple. Un salon absent est vide.
pub fn fils() -> HashMap<IdSalon, Fil> {
    let hier = |m: Message| m.jour_exemple("Hier");

    let mut general = vec![
        message(
            1,
            ZELIE,
            "20:41",
            "qui est chaud pour une course ce soir ? j'ai enfin réparé mon volant",
        ),
        message(2, BAPTOU, "20:43", "moi, mais je reste sur les enceintes, flemme du casque"),
        message(3, NONO, "20:58", "le dépassement de l'année, je m'en remets pas"),
        message(4, KIWI, "21:02", "<@1> à toi de lancer, on t'attend"),
    ];
    general[1].reactions = vec![("couch".into(), 3, true)];
    general[2].pieces = vec![Piece {
        genre: Genre::Video,
        duree_ms: 14_000,
        ..image("depassement.mp4", image!(Png, "exemples/course.png"), 1612, 907)
    }];
    general[2].reactions = vec![("fire".into(), 4, true), ("trophy".into(), 2, false)];

    let mut clips = vec![
        hier(message(
            11,
            NONO,
            "18:02",
            "mes **meilleurs** moments de la semaine, à vous de juger",
        )),
        message(12, BAPTOU, "19:10", ""),
        message(13, ZELIE, "19:11", ""),
        message(14, ALEXIS, "19:20", "le réglage du volant que j'utilise, prenez-le"),
        message(15, NONO, "19:24", "merci, je teste ce soir"),
        message(16, ALEXIS, "19:30", "celui-ci n'est pas parti"),
    ];
    clips[0].epingle = true;
    clips[1].pieces = vec![gifs().swap_remove(0)];
    clips[2].pieces = vec![autocollants().swap_remove(4)];
    clips[3].pieces = vec![fichier("volant.profil", 18_432)];
    clips[3].epingle = true;
    clips[4].reponse_a = Some(14);
    clips[4].modifie = true;
    clips[4].reactions = vec![("thumbs-up".into(), 1, false)];
    clips[5].envoi = Envoi::Echec;

    let bons_plans = vec![hier(message(
        21,
        KIWI,
        "12:30",
        "le jeu de rallye est à moitié prix jusqu'à lundi : https://exemple.fr/rallye",
    ))];
    let veillee = vec![message(31, ZELIE, "22:05", "qui ramène les marshmallows ?")];

    let pret = |messages| Fil { messages, ..Fil::default() };
    let mut fils = HashMap::from([
        (IdSalon(1), pret(general)),
        (IdSalon(2), pret(clips)),
        (IdSalon(3), pret(bons_plans)),
        (IdSalon(8), pret(veillee)),
        (IdSalon(10), Fil { charge: Charge::Echec, ..Fil::default() }),
    ]);
    if let Some(fil) = fils.get_mut(&IdSalon(3)) {
        fil.brouillon = "regardez ce que j'ai trouvé".into();
        fil.pieces = vec![
            image("course.png", image!(Png, "exemples/course.png"), 1612, 907),
            fichier("comparatif.pdf", 2_400_000),
        ];
    }
    if let Some(fil) = fils.get_mut(&IdSalon(8)) {
        fil.charge = Charge::EnCours;
    }
    fils
}
