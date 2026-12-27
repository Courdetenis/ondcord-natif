//! Nom et icône d'OndCord pour le bureau : portails, notifications, raccourcis.

use std::{fs, path::PathBuf};

use anyhow::{Context, Result};
use ashpd::zbus::Connection;

pub const APPLICATION: &str = "fr.ondcord.OndCord";

/// L'onde des maquettes, sur l'accent du thème par défaut.
const ICONE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><rect width="128" height="128" rx="32" fill="#FF9CC9"/><path transform="translate(24 24) scale(.8)" d="M8 50C17 12 30 12 38 50S56 88 64 50S83 12 92 50" fill="none" stroke="#2B1025" stroke-width="14" stroke-linecap="round"/></svg>
"##;

fn fiche(executable: &str) -> String {
    // Dans une valeur entre guillemets, la norme demande d'échapper ces quatre signes, et `%`.
    let mut chemin = String::new();
    for signe in executable.chars() {
        match signe {
            '"' | '`' | '$' | '\\' => chemin.extend(["\\\\", &signe.to_string()]),
            '%' => chemin.push_str("%%"),
            _ => chemin.push(signe),
        }
    }
    format!(
        "[Desktop Entry]\nType=Application\nName=OndCord\nComment=Discuter entre amis\n\
         Exec=\"{chemin}\"\nIcon={APPLICATION}\nCategories=Network;InstantMessaging;\n\
         StartupWMClass={APPLICATION}\n"
    )
}

/// Vrai si seule la ligne `Exec` change : l'application a été déplacée, personne n'a touché au reste.
fn seulement_deplacee(ancienne: &str, neuve: &str) -> bool {
    let reste =
        |t: &str| t.lines().filter(|l| !l.starts_with("Exec=")).collect::<Vec<_>>().join("\n");
    reste(ancienne) == reste(neuve)
}

/// Pose la fiche et l'icône d'OndCord. Un fichier modifié par la personne reste tel quel.
fn poser() -> Result<()> {
    let donnees = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|d| d.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))
        .context("dossier personnel inconnu")?;
    let mut programme = std::env::current_exe()?;
    // Une AppImage tourne dans un dossier qui disparaît à la fermeture : le lanceur l'ouvre, elle.
    // Lancé depuis une autre AppImage, OndCord hérite de ses variables sans être dans son dossier.
    if let (Some(dossier), Some(image)) = (std::env::var_os("APPDIR"), std::env::var_os("APPIMAGE"))
        && programme.starts_with(dossier)
    {
        programme = image.into();
    }
    let neuve = fiche(programme.to_str().context("chemin du programme illisible")?);
    let chemin = donnees.join(format!("applications/{APPLICATION}.desktop"));
    let poser = match fs::read_to_string(&chemin) {
        Ok(ancienne) => ancienne != neuve && seulement_deplacee(&ancienne, &neuve),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    };
    let icone = donnees.join(format!("icons/hicolor/scalable/apps/{APPLICATION}.svg"));
    for (chemin, contenu, poser) in [(&icone, ICONE, !icone.exists()), (&chemin, &neuve, poser)] {
        if poser {
            fs::create_dir_all(chemin.parent().context("chemin sans dossier")?)?;
            fs::write(chemin, contenu)?;
        }
    }
    Ok(())
}

/// Sans fiche, le bureau montre un nom et une icône par défaut : pas de quoi refuser le reste.
pub fn installer() {
    if let Err(e) = poser() {
        tracing::warn!("fiche de l'application : {e:#}");
    }
}

/// Une connexion au bus de session, au nom d'OndCord.
///
/// Une connexion neuve à chaque fois : le portail n'accepte d'être informé du nom que par le premier
/// message, et GPUI partage déjà celle d'`ashpd`. Sans nom, le bureau range nos raccourcis sous celui
/// du terminal, ou les refuse.
pub async fn connexion() -> Result<Connection> {
    installer();
    let connexion = Connection::session().await.context("bus de session")?;
    let nom = ashpd::AppID::try_from(APPLICATION).context("identifiant")?;
    if let Err(e) = ashpd::register_host_app_with_connection(connexion.clone(), nom).await {
        tracing::debug!("identifiant refusé par le portail : {e}");
    }
    Ok(connexion)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_fiche_suit_le_programme_sans_ecraser_la_personne() {
        let (ancienne, neuve) = (fiche("/opt/a b/ondcord"), fiche("/home/x/On\"d$/100%"));
        assert!(neuve.contains("Exec=\"/home/x/On\\\\\"d\\\\$/100%%\"\n"), "{neuve}");
        assert!(seulement_deplacee(&ancienne, &neuve));
        assert!(!seulement_deplacee(&ancienne.replace("Name=OndCord", "Name=Moi"), &neuve));
    }
}
