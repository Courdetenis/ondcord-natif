//! Icône et informations de version de `OndCord.exe`. Sans effet sous Linux.

use std::{env, error::Error, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    let icone =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR")?).join("../../paquets/windows/ondcord.ico");
    println!("cargo:rerun-if-changed={}", icone.display());
    let icone = icone.display().to_string().replace('\\', "/");
    let version = env::var("CARGO_PKG_VERSION")?;
    let nombres = ["MAJOR", "MINOR", "PATCH"]
        .map(|n| env::var(format!("CARGO_PKG_VERSION_{n}")).unwrap_or_default())
        .join(",");
    // GPUI prend l'icône numéro 1 pour ses fenêtres. 040C et 04B0 : français, Unicode.
    let ressources = format!(
        r#"1 ICON "{icone}"
1 VERSIONINFO
FILEVERSION {nombres},0
PRODUCTVERSION {nombres},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040C04B0"
    BEGIN
      VALUE "CompanyName", "OndCord"
      VALUE "FileDescription", "OndCord"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "ondcord"
      VALUE "OriginalFilename", "OndCord.exe"
      VALUE "ProductName", "OndCord"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x040C, 1200
  END
END
"#
    );
    let fichier = PathBuf::from(env::var("OUT_DIR")?).join("ondcord.rc");
    fs::write(&fichier, ressources)?;
    embed_resource::compile(&fichier, embed_resource::NONE).manifest_required()?;
    Ok(())
}
