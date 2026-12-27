//! Le seul endroit qui choisit les crates de capture.
// shortcut: implémentations factices, à remplacer par `capture-linux` et `capture-windows`

pub use crate::factices::{capture_ecran, capture_son, encodeur, webcam};
