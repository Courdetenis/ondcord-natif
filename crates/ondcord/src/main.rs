//! Client OndCord : assemblage des modules.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    capture_linux::limiter_memoire();
    interface::application::lancer();
}
