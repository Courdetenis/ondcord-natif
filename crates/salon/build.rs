//! Intègre les images au binaire : aucun chemin à retrouver chez l'utilisateur.

use std::{env, fmt::Write, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let assets = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?).join("../../assets");
    let mut code = String::from(
        "fn fichier(chemin: &str) -> Option<&'static [u8]> {\n    Some(match chemin {\n",
    );
    let dossiers = [
        "decors",
        "createur",
        "bonhommes",
        "bonhommes/face",
        "bonhommes/gauche",
        "bonhommes/droite",
        "bonhommes/debout",
        "bonhommes/debout/face",
    ];
    let icones = [
        "icones/fill/speaker-hifi-fill.svg",
        "icones/fill/microphone-slash-fill.svg",
        "icones/fill/headphones-slash-fill.svg",
    ];
    let mut chemins: Vec<String> = icones.iter().map(|s| s.to_string()).collect();
    for dossier in dossiers {
        println!("cargo:rerun-if-changed={}", assets.join(dossier).display());
        for entree in fs::read_dir(assets.join(dossier))? {
            let nom = entree?.file_name().into_string().map_err(|_| "nom illisible")?;
            // L'exemple d'assemblage n'est pas pour l'application.
            if (nom.ends_with(".png") || nom.ends_with(".json")) && !nom.starts_with("exemple") {
                chemins.push(format!("{dossier}/{nom}"));
            }
        }
    }
    chemins.sort();
    for chemin in chemins {
        let complet = assets.join(&chemin);
        println!("cargo:rerun-if-changed={}", complet.display());
        writeln!(code, "        {chemin:?} => include_bytes!({complet:?}),")?;
    }
    code.push_str("        _ => return None,\n    })\n}\n");
    fs::write(PathBuf::from(env::var("OUT_DIR")?).join("fichiers.rs"), code)?;
    Ok(())
}
