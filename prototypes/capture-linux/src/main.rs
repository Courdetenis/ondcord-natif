//! Prototype jetable de la phase 1 : partage d'écran et son du système sous Linux.
#![allow(unsafe_code, clippy::unwrap_used, clippy::expect_used, clippy::undocumented_unsafe_blocks)]

#[cfg(target_os = "linux")]
mod chaine;
#[cfg(target_os = "linux")]
mod ecran;
#[cfg(target_os = "linux")]
mod gpu;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod mesures;
#[cfg(target_os = "linux")]
mod nvenc;
#[cfg(target_os = "linux")]
#[path = "../../../crates/capture-linux/src/nvenc_sys.rs"]
mod nvenc_sys;
#[cfg(target_os = "linux")]
mod portail;
#[cfg(target_os = "linux")]
mod salon;
#[cfg(target_os = "linux")]
mod son;

#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    linux::main()
}

#[cfg(not(target_os = "linux"))]
fn main() {}
