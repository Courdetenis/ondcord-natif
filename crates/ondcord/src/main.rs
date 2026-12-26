//! Client OndCord : assemblage des modules.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    interface::application::lancer();
}
