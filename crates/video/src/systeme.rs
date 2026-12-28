//! Le seul endroit qui choisit les crates de capture.

#[cfg(test)]
pub use crate::factices::{capture_ecran, capture_son, encodeur, webcam};
#[cfg(all(target_os = "linux", not(test)))]
pub use capture_linux::{capture_ecran, capture_son, encodeur, webcam};
#[cfg(all(target_os = "macos", not(test)))]
pub use capture_macos::{capture_ecran, capture_son, encodeur, webcam};
#[cfg(all(windows, not(test)))]
pub use capture_windows::{capture_ecran, capture_son, encodeur, webcam};
