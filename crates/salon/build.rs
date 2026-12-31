//! Intègre les icônes et les images de secours au binaire : aucun chemin à retrouver chez l'utilisateur.

use std::{env, fmt::Write, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let ici = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let assets = ici.join("../../assets");
    let mut code = String::from(
        "fn fichier(chemin: &str) -> Option<&'static [u8]> {\n    Some(match chemin {\n",
    );
    for chemin in [
        "icones/fill/speaker-hifi-fill.svg",
        "icones/fill/microphone-slash-fill.svg",
        "icones/fill/headphones-slash-fill.svg",
    ] {
        let complet = assets.join(chemin);
        println!("cargo:rerun-if-changed={}", complet.display());
        writeln!(code, "        {chemin:?} => include_bytes!({complet:?}),")?;
    }
    // Les images sans carte graphique, refaites par `examples/secours.rs`.
    let secours = ici.join("secours");
    println!("cargo:rerun-if-changed={}", secours.display());
    for f in fs::read_dir(&secours).into_iter().flatten() {
        let f = f?;
        let chemin = format!("secours/{}", f.file_name().to_string_lossy());
        writeln!(code, "        {chemin:?} => include_bytes!({:?}),", f.path())?;
    }
    code.push_str("        _ => return None,\n    })\n}\n");
    fs::write(PathBuf::from(env::var("OUT_DIR")?).join("fichiers.rs"), code)?;
    Ok(())
}
