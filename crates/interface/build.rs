//! Intègre au binaire toutes les icônes Phosphor de `assets/icones`.

use std::{env, fmt::Write as _, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let icones = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?).join("../../assets/icones");
    let mut table = String::from("&[\n");
    for genre in ["regular", "fill"] {
        let dossier = icones.join(genre);
        println!("cargo::rerun-if-changed={}", dossier.display());
        let mut fichiers = fs::read_dir(&dossier)?
            .map(|entree| entree.map(|e| e.path()))
            .collect::<Result<Vec<_>, _>>()?;
        fichiers.sort();
        for fichier in fichiers {
            let nom = fichier.file_name().and_then(|n| n.to_str()).ok_or("nom illisible")?;
            writeln!(
                table,
                "    (\"icones/{genre}/{nom}\", include_bytes!({:?}).as_slice()),",
                fichier.display().to_string()
            )?;
        }
    }
    table.push_str("]\n");
    fs::write(PathBuf::from(env::var("OUT_DIR")?).join("icones.rs"), table)?;
    Ok(())
}
