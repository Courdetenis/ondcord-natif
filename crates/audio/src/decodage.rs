//! Lecture des sons : fichiers du serveur et fichiers choisis par la personne.

use media_api::{ErreurMedia, Resultat};
use std::sync::Arc;

/// Fichier Opus du serveur vers 48 kHz mono, pour `MoteurAudio::jouer_son`.
pub fn lire_opus(_octets: &[u8]) -> Resultat<Arc<[f32]>> {
    Err(ErreurMedia::NonPrisEnCharge("lecture des sons".into()))
}

/// Fichier choisi par la personne, pour l'aperçu et la découpe : MP3, WAV, OGG, FLAC.
pub fn lire_fichier(_octets: &[u8]) -> Resultat<Arc<[f32]>> {
    Err(ErreurMedia::NonPrisEnCharge("lecture des sons".into()))
}
