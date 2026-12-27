//! GIF en ligne, par KLIPY (<https://docs.klipy.com/gifs-api>).
//!
//! L'application lui parle directement, sans copie sur le disque : ses règles l'exigent. Il ne reçoit
//! que le texte cherché. La clé est dans le chemin des adresses, donc aucune adresse ne va dans une
//! erreur ni dans le journal.

use crate::{
    Echec,
    http::{hors_ligne, refus},
};
use protocole::{
    CodeErreur, Gif, PageGifs, Secret,
    limites::{GIF_COTE_MAX, GIF_DESCRIPTION_MAX, adresse_gif_valide, gif_valide},
};
use reqwest::{Client, ClientBuilder, RequestBuilder, StatusCode, redirect::Policy};
use serde_json::Value;
use std::{
    sync::{Arc, OnceLock},
    time::Duration,
};

const TEXTE_MAX: usize = 100;
const PAGE_MAX: u32 = 100;
const PAR_PAGE: u32 = 24;
const REPONSE_MAX: usize = 4 * 1024 * 1024;
const IMAGE_MAX: usize = 20 * 1024 * 1024;

/// À part du client du serveur : KLIPY ne reçoit ni jeton, ni version, ni système.
#[derive(Default)]
pub struct Klipy {
    pub client: OnceLock<Client>,
}

pub fn reglages() -> ClientBuilder {
    Client::builder()
        .user_agent("OndCord")
        .https_only(true)
        .no_proxy()
        .referer(false)
        // Une redirection mènerait hors des adresses contrôlées.
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(30))
}

/// « Chat  DANSE » et « chat danse » sont la même recherche.
pub fn normaliser(texte: &str, page: u32) -> Result<String, Echec> {
    let texte = texte.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if texte.chars().count() > TEXTE_MAX || !(1..=PAGE_MAX).contains(&page) {
        return Err(refus(CodeErreur::Invalide, "Cette recherche est trop longue."));
    }
    Ok(texte)
}

impl Klipy {
    /// Construit au premier appel, comme celui du serveur.
    fn client(&self) -> Result<&Client, Echec> {
        if let Some(client) = self.client.get() {
            return Ok(client);
        }
        let client = reglages().build().map_err(panne)?;
        Ok(self.client.get_or_init(|| client))
    }

    pub async fn chercher(&self, cle: &Secret, texte: &str, page: u32) -> Result<PageGifs, Echec> {
        let mut parametres = vec![
            ("page", page.to_string()),
            ("per_page", PAR_PAGE.to_string()),
            ("locale", "fr_FR".into()),
            ("content_filter", "medium".into()),
            ("format_filter", "gif".into()),
        ];
        let route = if texte.is_empty() { "trending" } else { "search" };
        if !texte.is_empty() {
            parametres.push(("q", texte.into()));
        }
        let adresse = format!("https://api.klipy.com/api/v1/{}/gifs/{route}", cle.0);
        let demande = self.client()?.get(adresse).query(&parametres);
        let octets = telecharger(demande, REPONSE_MAX, || {
            tracing::warn!("KLIPY refuse la clé du serveur");
            refus(
                CodeErreur::PasDisponible,
                "KLIPY refuse la clé de ce serveur. Préviens la personne qui l'a installé.",
            )
        })
        .await?;
        let reponse: Value = serde_json::from_slice(&octets).unwrap_or_default();
        let Some(resultats) = reponse["data"]["data"].as_array() else {
            tracing::warn!("KLIPY : réponse illisible");
            return Err(muet());
        };
        Ok(PageGifs {
            gifs: resultats.iter().filter_map(lire_resultat).collect(),
            reste_apres: reponse["data"]["has_next"] == true && page < PAGE_MAX,
        })
    }

    pub async fn image(&self, adresse: &str) -> Result<Arc<[u8]>, Echec> {
        if !adresse_gif_valide(adresse) {
            return Err(refus(CodeErreur::Invalide, "Ce GIF ne vient pas de KLIPY."));
        }
        let octets = telecharger(self.client()?.get(adresse), IMAGE_MAX, || {
            refus(CodeErreur::Introuvable, "Ce GIF n'existe plus chez KLIPY.")
        })
        .await?;
        let [b'G', b'I', b'F', b'8', b'7' | b'9', b'a', l0, l1, h0, h1, ..] = octets[..] else {
            tracing::warn!("KLIPY : ce n'est pas un GIF");
            return Err(muet());
        };
        let cote = u16::from_le_bytes([l0, l1]).max(u16::from_le_bytes([h0, h1]));
        if u32::from(cote) > GIF_COTE_MAX {
            tracing::warn!("KLIPY : GIF de {cote} pixels de côté");
            return Err(muet());
        }
        Ok(octets.into())
    }
}

/// Rien pour une publicité, ou pour un GIF que le serveur refuserait.
fn lire_resultat(resultat: &Value) -> Option<Gif> {
    if resultat["type"] != "gif" {
        return None;
    }
    let choisir = |tailles: [&str; 3]| {
        tailles.into_iter().find_map(|taille| {
            let gif = &resultat["file"][taille]["gif"];
            let adresse = gif["url"].as_str().filter(|a| adresse_gif_valide(a))?;
            let cote = |nom: &str| u32::try_from(gif[nom].as_u64()?).ok();
            Some((adresse.to_owned(), cote("width")?, cote("height")?))
        })
    };
    let (apercu, ..) = choisir(["sm", "xs", "md"])?;
    let (adresse, largeur, hauteur) = choisir(["md", "hd", "sm"])?;
    let titre = resultat["title"].as_str().unwrap_or_default();
    let description = titre.chars().filter(|c| !c.is_control()).take(GIF_DESCRIPTION_MAX).collect();
    Some(Gif { adresse, apercu, description, largeur, hauteur }).filter(gif_valide)
}

/// Sans jamais garder plus que `max` octets.
async fn telecharger(
    demande: RequestBuilder,
    max: usize,
    refuse: impl FnOnce() -> Echec,
) -> Result<Vec<u8>, Echec> {
    let mut reponse = demande.send().await.map_err(panne)?;
    match reponse.status() {
        StatusCode::OK => {}
        StatusCode::UNAUTHORIZED
        | StatusCode::FORBIDDEN
        | StatusCode::NOT_FOUND
        | StatusCode::GONE => return Err(refuse()),
        StatusCode::TOO_MANY_REQUESTS => {
            return Err(refus(
                CodeErreur::TropRapide,
                "Trop de recherches de GIF pour l'instant. Réessaie plus tard.",
            ));
        }
        statut => {
            tracing::warn!("KLIPY répond {}", statut.as_u16());
            return Err(muet());
        }
    }
    let mut octets = Vec::new();
    while let Some(morceau) = reponse.chunk().await.map_err(panne)? {
        if octets.len() + morceau.len() > max {
            tracing::warn!("KLIPY : plus de {max} octets");
            return Err(muet());
        }
        octets.extend_from_slice(&morceau);
    }
    Ok(octets)
}

/// Le texte d'une erreur de `reqwest` cite l'adresse, donc la clé.
fn panne(erreur: reqwest::Error) -> Echec {
    let (connexion, delai) = (erreur.is_connect(), erreur.is_timeout());
    tracing::warn!(connexion, delai, "KLIPY : {}", erreur.without_url());
    muet()
}

fn muet() -> Echec {
    hors_ligne("KLIPY ne répond pas. Réessaie dans un instant.")
}
