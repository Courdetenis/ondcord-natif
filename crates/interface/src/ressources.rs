//! Polices et icônes intégrées au binaire.

use std::borrow::Cow;

use gpui_kit::{App, AssetSource, Result, SharedString};

pub(crate) const TEXTE: &str = "OndCord Figtree";
pub(crate) const TITRE: &str = "OndCord Bricolage";

const ICONES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/icones.rs"));

/// L'onde du logo, telle que dans les maquettes.
const LOGO: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100"><path d="M8 50C17 12 30 12 38 50S56 88 64 50S83 12 92 50" fill="none" stroke="#000" stroke-width="14" stroke-linecap="round"/></svg>"##;

/// Source d'actifs : `icones/regular/…`, `icones/fill/…` et `logo/onde.svg`.
pub struct Ressources;

impl AssetSource for Ressources {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let octets = if path == "logo/onde.svg" {
            Some(LOGO)
        } else {
            ICONES.iter().find(|(nom, _)| *nom == path).map(|(_, octets)| *octets)
        };
        Ok(octets.map(Cow::Borrowed))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(ICONES
            .iter()
            .filter(|(nom, _)| nom.starts_with(path))
            .map(|(nom, _)| SharedString::from(*nom))
            .collect())
    }
}

/// Instances statiques tirées de `assets/polices` par `polices/generer.py`.
pub fn charger_polices(cx: &mut App) -> Result<()> {
    cx.text_system().add_fonts(vec![
        Cow::Borrowed(include_bytes!("../polices/figtree-400.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../polices/figtree-500.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../polices/figtree-600.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../polices/bricolage-600.ttf").as_slice()),
    ])
}
