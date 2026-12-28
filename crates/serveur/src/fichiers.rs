//! Pièces jointes et images : reçues sur disque, contrôlées, rangées sous leur empreinte.

use crate::{
    App, Etat,
    base::{Action, maintenant},
    comptes::Moi,
    conversion::{Decoupe, convertir_a_part},
    echec::{Resultat, introuvable, refus},
    limites::{alea, hexa},
};
use anyhow::Context;
use axum::{
    Json,
    body::{Body, Bytes},
    extract::{Path, Query, State},
    http::{HeaderName, header},
    response::{IntoResponse, Response},
};
use futures_util::{Stream, StreamExt};
use image::{
    ImageDecoder, ImageFormat, ImageReader, codecs::webp::WebPDecoder, imageops::FilterType,
};
use protocole::{
    CodeErreur, IdFichier, PieceJointe,
    limites::{AUTOCOLLANT_COTE_MAX, AUTOCOLLANT_MAX_OCTETS, PIECE_JOINTE_MAX_OCTETS},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Read, Write},
    path::{Path as Chemin, PathBuf},
    time::Duration,
};
use tokio::io::AsyncWriteExt;
use tokio_util::io::ReaderStream;

pub const DOSSIER: &str = "fichiers";
/// 100 mégapixels : au-delà, une petite image pourrait remplir la mémoire du NAS.
const COTE_MAX: u32 = 12_000;
const MEMOIRE_MAX: u64 = 300 * 1024 * 1024;
const COTE_GIF_MAX: u16 = 4096;
/// Toutes les images d'un GIF ensemble, comme elles s'affichent : chacune remplit le cadre entier.
const PIXELS_GIF_MAX: u64 = 600_000_000;
const QUOTA: i64 = 2 << 30;
/// Un avatar ne s'affiche jamais plus grand.
const COTE_PHOTO: u32 = 512;
const JOUR: Duration = Duration::from_secs(24 * 3600);

/// Fichier de travail, effacé s'il n'est pas rangé.
pub struct Temporaire(pub PathBuf);

impl Drop for Temporaire {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

const INCONNU: &str = "application/octet-stream";

/// Type constaté dans les octets. Tout ce qui n'est pas reconnu se télécharge sans s'afficher.
fn type_reel(debut: &[u8]) -> &'static str {
    match debut {
        [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, ..] => "image/png",
        [0xFF, 0xD8, 0xFF, ..] => "image/jpeg",
        [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'A', b'V', b'E', ..] => "audio/wav",
        [_, _, _, _, b'f', b't', b'y', b'p', marque @ ..] => match marque.get(..4) {
            // Des images que le serveur ne sait pas réencoder.
            Some(b"avif" | b"avis" | b"heic" | b"heix" | b"mif1" | b"msf1") => INCONNU,
            Some(b"qt  ") => "video/quicktime",
            Some(b"M4A ") => "audio/mp4",
            _ => "video/mp4",
        },
        [0x1A, 0x45, 0xDF, 0xA3, suite @ ..] if suite.windows(4).any(|m| m == b"webm") => {
            "video/webm"
        }
        [0x1A, 0x45, 0xDF, 0xA3, ..] => "video/x-matroska",
        [b'O', b'g', b'g', b'S', ..] => "audio/ogg",
        [b'f', b'L', b'a', b'C', ..] => "audio/flac",
        [b'I', b'D', b'3', ..] | [0xFF, 0xFB | 0xFA | 0xF3 | 0xF2, ..] => "audio/mpeg",
        [b'%', b'P', b'D', b'F', b'-', ..] => "application/pdf",
        _ => INCONNU,
    }
}

/// Ce que devient un fichier reçu.
#[derive(Clone, Copy, PartialEq)]
pub enum Usage {
    PieceJointe,
    /// Une image fixe, recoupée en carré.
    Photo,
    /// Une petite image, animée si c'est un GIF.
    Autocollant,
    /// Un son découpé, ramené au volume commun et réécrit en Opus.
    Son(Decoupe),
}

pub struct Controle {
    empreinte: String,
    type_mime: &'static str,
    octets: u64,
    taille: Option<(u32, u32)>,
    duree_ms: Option<u32>,
}

/// Une image est décodée puis réécrite : ni position GPS, ni charge cachée, ni fichier piégé.
fn controler(chemin: &Chemin, usage: Usage) -> anyhow::Result<Result<Controle, &'static str>> {
    let mut debut = Vec::new();
    File::open(chemin)?.take(64).read_to_end(&mut debut)?;
    let mut type_mime = type_reel(&debut);
    let (mut taille, mut duree_ms) = (None, None);
    if usage == Usage::Photo && !matches!(type_mime, "image/png" | "image/jpeg" | "image/webp") {
        return Ok(Err("Choisis une image fixe : JPEG, PNG ou WebP."));
    }
    if usage == Usage::Autocollant && !matches!(type_mime, "image/png" | "image/gif" | "image/webp")
    {
        return Ok(Err("Un autocollant est un PNG, un WebP ou un GIF."));
    }
    if let Usage::Son(decoupe) = usage {
        let connu = ["audio/mpeg", "audio/wav", "audio/ogg", "audio/flac"].contains(&type_mime);
        let sortie = Temporaire(chemin.with_extension("son"));
        let resultat = if connu {
            convertir_a_part(chemin, &sortie.0, decoupe)
        } else {
            Err(anyhow::anyhow!("type {type_mime}"))
        };
        match resultat {
            Ok(duree) => {
                std::fs::rename(&sortie.0, chemin)?;
                (type_mime, duree_ms) = ("audio/ogg", Some(duree));
            }
            Err(erreur) => {
                tracing::info!("son refusé : {erreur:#}");
                return Ok(Err(
                    "Ce son est abîmé, silencieux, ou n'est pas un MP3, WAV, OGG ou FLAC.",
                ));
            }
        }
    } else if type_mime.starts_with("image/") {
        let sortie = Temporaire(chemin.with_extension("image"));
        let resultat = match type_mime {
            "image/gif" => reecrire_gif(chemin, &sortie.0).map(|t| ("image/gif", t)),
            _ => reecrire_image(chemin, &sortie.0, type_mime, usage),
        };
        match resultat {
            Ok((_, (largeur, hauteur)))
                if usage == Usage::Autocollant && largeur.max(hauteur) > AUTOCOLLANT_COTE_MAX =>
            {
                return Ok(Err("Un autocollant fait 512 pixels de côté au plus."));
            }
            Ok((nouveau, dimensions)) => (type_mime, taille) = (nouveau, Some(dimensions)),
            Err(erreur) => {
                tracing::info!("image refusée : {erreur:#}");
                return Ok(Err("Cette image est abîmée, trop grande, ou dans un format refusé."));
            }
        }
        std::fs::rename(&sortie.0, chemin)?;
    }
    let mut fichier = File::open(chemin)?;
    fichier.sync_all()?;
    let (mut empreinte, mut tampon, mut octets) = (Sha256::new(), vec![0; 64 * 1024], 0);
    loop {
        let lus = fichier.read(&mut tampon)?;
        if lus == 0 {
            break;
        }
        empreinte.update(&tampon[..lus]);
        octets += lus as u64;
    }
    Ok(Ok(Controle { empreinte: hexa(&empreinte.finalize()), type_mime, octets, taille, duree_ms }))
}

fn reecrire_image(
    entree: &Chemin,
    sortie: &Chemin,
    type_mime: &str,
    usage: Usage,
) -> anyhow::Result<(&'static str, (u32, u32))> {
    let format = ImageFormat::from_mime_type(type_mime).context("format inconnu")?;
    if format == ImageFormat::WebP {
        let animee = WebPDecoder::new(BufReader::new(File::open(entree)?))?.has_animation();
        anyhow::ensure!(!animee, "WebP animé");
    }
    let mut lecteur = ImageReader::with_format(BufReader::new(File::open(entree)?), format);
    let mut limites = image::Limits::default();
    limites.max_image_width = Some(COTE_MAX);
    limites.max_image_height = Some(COTE_MAX);
    limites.max_alloc = Some(MEMOIRE_MAX);
    lecteur.limits(limites.clone());
    let mut decodeur = lecteur.into_decoder()?;
    // `from_decoder` ne compte pas l'image elle-même.
    limites.reserve(decodeur.total_bytes())?;
    decodeur.set_limits(limites)?;
    let orientation = decodeur.orientation()?;
    let mut image = image::DynamicImage::from_decoder(decodeur)?;
    image.apply_orientation(orientation);
    if usage == Usage::Photo {
        let cote = image.width().min(image.height());
        let (x, y) = ((image.width() - cote) / 2, (image.height() - cote) / 2);
        image = image.crop_imm(x, y, cote, cote);
        if cote > COTE_PHOTO {
            image = image.resize_exact(COTE_PHOTO, COTE_PHOTO, FilterType::CatmullRom);
        }
    }
    let taille = (image.width(), image.height());
    let mut ecrit = BufWriter::new(File::create(sortie)?);
    // Le serveur ne sait pas écrire de WebP avec perte : une photo y grossirait dix fois.
    let en_jpeg =
        format == ImageFormat::Jpeg || (format == ImageFormat::WebP && !image.color().has_alpha());
    let type_mime = if en_jpeg {
        let encodeur = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut ecrit, 90);
        if image.color() == image::ColorType::L8 {
            image.write_with_encoder(encodeur)?;
        } else {
            image::DynamicImage::from(image.into_rgb8()).write_with_encoder(encodeur)?;
        }
        "image/jpeg"
    } else {
        image.write_to(&mut ecrit, ImageFormat::Png)?;
        "image/png"
    };
    ecrit.flush()?;
    Ok((type_mime, taille))
}

/// Image par image, avec les palettes d'origine : l'animation et les couleurs ne changent pas.
fn reecrire_gif(entree: &Chemin, sortie: &Chemin) -> anyhow::Result<(u32, u32)> {
    let mut options = gif::DecodeOptions::new();
    options.check_frame_consistency(true);
    let mut lecteur = options.read_info(BufReader::new(File::open(entree)?))?;
    let (largeur, hauteur) = (lecteur.width(), lecteur.height());
    anyhow::ensure!(largeur.max(hauteur) <= COTE_GIF_MAX, "GIF trop grand");
    let palette = lecteur.global_palette().unwrap_or_default().to_vec();
    let mut ecrit =
        gif::Encoder::new(BufWriter::new(File::create(sortie)?), largeur, hauteur, &palette)?;
    ecrit.set_repeat(lecteur.repeat())?;
    let mut pixels = 0;
    while let Some(image) = lecteur.read_next_frame()? {
        pixels += u64::from(largeur) * u64::from(hauteur);
        anyhow::ensure!(pixels <= PIXELS_GIF_MAX, "GIF trop long");
        ecrit.write_frame(image)?;
    }
    anyhow::ensure!(pixels > 0, "GIF vide");
    ecrit.into_inner()?.flush()?;
    Ok((largeur.into(), hauteur.into()))
}

/// Pour l'affichage seulement : jamais un chemin.
fn nom_affiche(nom: &str) -> String {
    let nom = nom.rsplit(['/', '\\']).next().unwrap_or_default();
    // Ceux qui changent le sens de lecture cacheraient la vraie extension.
    let retourne = |c: &char| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let nom: String = nom.chars().filter(|c| !c.is_control() && !retourne(c)).take(200).collect();
    let nom = nom.trim();
    if nom.is_empty() { "fichier".into() } else { nom.into() }
}

#[derive(Deserialize)]
pub struct DemandeEnvoi {
    nom: String,
}

pub async fn envoyer(
    State(etat): App,
    moi: Moi,
    Query(q): Query<DemandeEnvoi>,
    corps: Body,
) -> Resultat<Json<PieceJointe>> {
    let (recu, controle) =
        recevoir(&etat, moi, corps.into_data_stream(), Usage::PieceJointe).await?;
    let mut a = etat.base.ecrire().await?;
    let piece = ranger(&etat, &mut a, moi, recu, controle, nom_affiche(&q.nom)).await?;
    a.valider().await?;
    Ok(Json(piece))
}

/// Reçoit sur disque, puis contrôle. Rien n'est encore dans la base.
pub async fn recevoir<E>(
    etat: &Etat,
    moi: Moi,
    mut flux: impl Stream<Item = Result<Bytes, E>> + Unpin,
    usage: Usage,
) -> Resultat<(Temporaire, Controle)> {
    etat.limites_membres.compter(format!("fichier {}", moi.id), 30, Duration::from_secs(60))?;
    let dossier = etat.reglages.donnees.join(DOSSIER);
    if fs2::available_space(&dossier)? < etat.reglages.libre_min {
        return refus(
            CodeErreur::TropGros,
            "Le serveur n'a presque plus de place pour les fichiers. Préviens la personne qui le gère.",
        );
    }
    let recu = Temporaire(dossier.join(format!("envoi-{}.tmp", hexa(&alea::<16>()?))));
    let mut fichier = tokio::fs::File::create_new(&recu.0).await?;
    let (max, trop_gros) = match usage {
        Usage::Autocollant => (AUTOCOLLANT_MAX_OCTETS, "Un autocollant pèse 1 Mo au plus."),
        _ => (PIECE_JOINTE_MAX_OCTETS, "Fichier trop gros : 25 Mo au plus."),
    };
    let mut octets = 0;
    while let Some(morceau) = flux.next().await {
        let Ok(morceau) = morceau else {
            return refus(CodeErreur::Invalide, "L'envoi a été coupé. Réessaie.");
        };
        octets += morceau.len() as u64;
        if octets > max {
            return refus(CodeErreur::TropGros, trop_gros);
        }
        fichier.write_all(&morceau).await?;
    }
    if octets == 0 {
        return refus(CodeErreur::Invalide, "Ce fichier est vide.");
    }
    fichier.flush().await?;
    drop(fichier);

    let place = etat.images.clone().acquire_owned().await?;
    let chemin = recu.0.clone();
    let controle = tokio::task::spawn_blocking(move || {
        // Rendue à la fin du calcul, même si la requête est abandonnée avant.
        let _place = place;
        controler(&chemin, usage)
    });
    let Ok(controle) = controle.await else {
        return refus(CodeErreur::FormatRefuse, "Ce fichier est illisible.");
    };
    match controle? {
        Ok(controle) => Ok((recu, controle)),
        Err(raison) => refus(CodeErreur::FormatRefuse, raison),
    }
}

/// Range un fichier contrôlé au nom de cette personne, dans une écriture que l'appelant valide.
pub async fn ranger(
    etat: &Etat,
    a: &mut Action,
    moi: Moi,
    recu: Temporaire,
    controle: Controle,
    nom: String,
) -> Resultat<PieceJointe> {
    let Controle { empreinte, type_mime, octets, taille, duree_ms } = controle;
    let (largeur, hauteur) = taille.unzip();
    let dossier = etat.reglages.donnees.join(DOSSIER);
    let deja: i64 = sqlx::query_scalar(
        "SELECT coalesce(sum(octets), 0) FROM envois JOIN fichiers ON empreinte = fichier
         WHERE utilisateur = ? AND fichier <> ?",
    )
    .bind(moi.id)
    .bind(&empreinte)
    .fetch_one(&mut **a)
    .await?;
    if deja + i64::try_from(octets)? > QUOTA {
        return refus(
            CodeErreur::TropGros,
            "Tes fichiers occupent déjà 2 Go. Supprime des messages avec des fichiers, puis réessaie demain.",
        );
    }
    sqlx::query(
        "INSERT INTO fichiers (empreinte, type_mime, octets, largeur, hauteur)
         VALUES (?, ?, ?, ?, ?) ON CONFLICT DO NOTHING",
    )
    .bind(&empreinte)
    .bind(type_mime)
    .bind(i64::try_from(octets)?)
    .bind(largeur)
    .bind(hauteur)
    .execute(&mut **a)
    .await?;
    sqlx::query(
        "INSERT INTO envois (fichier, utilisateur, nom, envoye_le) VALUES (?, ?, ?, ?)
         ON CONFLICT DO UPDATE SET nom = excluded.nom, envoye_le = excluded.envoye_le",
    )
    .bind(&empreinte)
    .bind(moi.id)
    .bind(&nom)
    .bind(maintenant())
    .execute(&mut **a)
    .await?;
    std::fs::rename(&recu.0, dossier.join(&empreinte))?;
    File::open(&dossier)?.sync_all()?;
    Ok(PieceJointe {
        fichier: IdFichier(empreinte),
        nom,
        type_mime: type_mime.into(),
        octets,
        largeur,
        hauteur,
        duree_ms,
    })
}

pub async fn lire(State(etat): App, moi: Moi, Path(empreinte): Path<String>) -> Resultat<Response> {
    // Ce que la personne a envoyé, ce qui est joint ou collé dans un salon qu'elle lit, l'image, un
    // son ou un autocollant d'un de ses serveurs, la photo d'une personne dont elle voit le profil.
    // L'empreinte vient de la base : jamais un chemin choisi par le client.
    let fichier: Option<(String, String, i64)> = sqlx::query_as(
        "SELECT empreinte, type_mime, octets FROM fichiers WHERE empreinte = ?1 AND (
            EXISTS (SELECT 1 FROM envois WHERE fichier = ?1 AND utilisateur = ?2)
            OR EXISTS (SELECT 1 FROM pieces_jointes p JOIN messages m ON m.id = p.message
                JOIN acces a ON a.salon = m.salon WHERE p.fichier = ?1 AND a.utilisateur = ?2)
            OR EXISTS (SELECT 1 FROM serveurs s JOIN membres m ON m.serveur = s.id
                WHERE s.fichier = ?1 AND m.utilisateur = ?2)
            OR EXISTS (SELECT 1 FROM sons s JOIN membres m ON m.serveur = s.serveur
                WHERE s.fichier = ?1 AND m.utilisateur = ?2)
            OR EXISTS (SELECT 1 FROM autocollants s JOIN membres m ON m.serveur = s.serveur
                WHERE s.fichier = ?1 AND m.utilisateur = ?2)
            OR EXISTS (SELECT 1 FROM messages m JOIN acces a ON a.salon = m.salon
                WHERE m.autocollant_fichier = ?1 AND a.utilisateur = ?2)
            OR EXISTS (SELECT 1 FROM utilisateurs u JOIN connus c ON c.autre = u.id
                WHERE u.photo = ?1 AND c.moi = ?2))",
    )
    .bind(empreinte)
    .bind(moi.id)
    .fetch_optional(&mut *etat.base.lire().await?)
    .await?;
    let Some((empreinte, type_mime, octets)) = fichier else { return introuvable() };
    let fichier =
        tokio::fs::File::open(etat.reglages.donnees.join(DOSSIER).join(&empreinte)).await?;
    let entetes = entetes(&type_mime, octets);
    Ok((entetes, Body::from_stream(ReaderStream::new(fichier))).into_response())
}

fn entetes(type_mime: &str, octets: impl ToString) -> [(HeaderName, String); 6] {
    [
        (header::CONTENT_TYPE, type_mime.into()),
        (header::CONTENT_LENGTH, octets.to_string()),
        // Ouvert dans un navigateur, un fichier piégé se télécharge au lieu de s'exécuter.
        (header::CONTENT_DISPOSITION, "attachment".into()),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".into()),
        (header::CONTENT_SECURITY_POLICY, "sandbox; default-src 'none'".into()),
        // Le droit de lire peut se perdre : seul le cache de l'application le garde.
        (header::CACHE_CONTROL, "private, no-store".into()),
    ]
}

/// Efface les fichiers que plus rien n'utilise. D'abord le disque, puis la base : un fichier reste
/// donc jusqu'au passage suivant, et une sauvegarde en cours le trouve encore.
pub async fn nettoyer(etat: &Etat) -> Resultat<()> {
    let dossier = etat.reglages.donnees.join(DOSSIER);
    let mut a = etat.base.ecrire().await?;
    for entree in std::fs::read_dir(&dossier)? {
        let entree = entree?;
        let vieux = entree.metadata()?.modified()?.elapsed().is_ok_and(|age| age > JOUR);
        let connu: Option<i64> = sqlx::query_scalar("SELECT 1 FROM fichiers WHERE empreinte = ?")
            .bind(entree.file_name().to_string_lossy().into_owned())
            .fetch_optional(&mut *a)
            .await?;
        if vieux && connu.is_none() {
            std::fs::remove_file(entree.path())?;
        }
    }
    sqlx::query(
        "DELETE FROM fichiers WHERE empreinte NOT IN (SELECT fichier FROM pieces_jointes)
         AND empreinte NOT IN (SELECT fichier FROM serveurs WHERE fichier IS NOT NULL)
         AND empreinte NOT IN (SELECT fichier FROM sons)
         AND empreinte NOT IN (SELECT fichier FROM autocollants)
         AND empreinte NOT IN (
            SELECT autocollant_fichier FROM messages WHERE autocollant_fichier IS NOT NULL
         )
         AND empreinte NOT IN (SELECT photo FROM utilisateurs WHERE photo IS NOT NULL)
         AND empreinte NOT IN (SELECT fichier FROM envois WHERE envoye_le > ?)",
    )
    .bind(maintenant() - i64::try_from(JOUR.as_millis())?)
    .execute(&mut *a)
    .await?;
    Ok(a.valider().await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Peu de côtés mais 16 bits par couleur : la mémoire compte, pas seulement les pixels.
    #[test]
    fn nom_sans_chemin_ni_extension_cachee() {
        assert_eq!(nom_affiche("../a\\b/photo\u{202e}gpj.exe"), "photogpj.exe");
        assert_eq!(nom_affiche("été\n🎉.png"), "été🎉.png");
        assert_eq!(nom_affiche("\u{2066}\u{2069} "), "fichier");
    }

    #[test]
    fn memoire_d_une_image_comptee_avant() {
        fn crc(octets: &[u8]) -> u32 {
            !octets.iter().fold(u32::MAX, |crc, o| {
                (0..8).fold(crc ^ u32::from(*o), |c, _| {
                    (c >> 1) ^ if c & 1 == 1 { 0xEDB8_8320 } else { 0 }
                })
            })
        }
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgba16(1, 1).write_to(&mut png, ImageFormat::Png).unwrap();
        let mut png = png.into_inner();
        png[16..24].copy_from_slice(&[7000_u32.to_be_bytes(), 7000_u32.to_be_bytes()].concat());
        let somme = crc(&png[12..29]);
        png[29..33].copy_from_slice(&somme.to_be_bytes());
        let nom = format!("ondcord-essai-{}.png", hexa(&alea::<8>().unwrap()));
        let entree = Temporaire(std::env::temp_dir().join(nom));
        let sortie = Temporaire(entree.0.with_extension("sortie"));
        std::fs::write(&entree.0, png).unwrap();
        let refus =
            reecrire_image(&entree.0, &sortie.0, "image/png", Usage::PieceJointe).unwrap_err();
        assert!(matches!(refus.downcast_ref(), Some(image::ImageError::Limits(_))), "{refus:#}");
    }

    /// Des images d'un pixel dans un grand cadre : l'application garde chaque cadre en entier.
    #[test]
    fn cadre_d_un_gif_compte_en_entier() {
        let nom = format!("ondcord-essai-{}.gif", hexa(&alea::<8>().unwrap()));
        let entree = Temporaire(std::env::temp_dir().join(nom));
        let sortie = Temporaire(entree.0.with_extension("sortie"));
        let refus = |cote: u16, images: usize| {
            let fichier = File::create(&entree.0).unwrap();
            let mut gif = gif::Encoder::new(fichier, cote, cote, &[0; 6]).unwrap();
            for _ in 0..images {
                gif.write_frame(&gif::Frame::from_indexed_pixels(1, 1, [0], None)).unwrap();
            }
            drop(gif);
            reecrire_gif(&entree.0, &sortie.0).err().map(|e| e.to_string())
        };
        assert_eq!(refus(4096, 35), None);
        assert_eq!(refus(4096, 36).as_deref(), Some("GIF trop long"));
        assert_eq!(refus(4097, 1).as_deref(), Some("GIF trop grand"));
    }
}
