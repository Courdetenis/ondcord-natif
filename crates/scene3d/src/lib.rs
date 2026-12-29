//! Moteur 3D des persos et des pièces : `reference/` traduit en Rust et en wgpu. Sans GPUI.
#[cfg(test)]
mod conformite_v8;

pub mod atelier;
pub mod couleur;
pub mod familles;
pub mod geometrie;
pub mod gpu;
pub mod graphe;
pub mod pieces;
pub mod pixel;
pub mod portrait;
pub mod toile;
pub mod vie;
pub mod vivante;
