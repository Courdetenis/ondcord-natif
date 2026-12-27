//! GIF en ligne, par KLIPY (<https://docs.klipy.com/gifs-api>).
//!
//! Seul le serveur lui parle : KLIPY voit le texte cherché, jamais qui cherche. La clé est dans le
//! chemin des adresses, donc aucune adresse ne va dans une erreur ni dans le journal.

use crate::{
    App, Etat,
    comptes::Moi,
    echec::{Echec, Resultat, echec, introuvable, refus},
    fichiers::{self, Usage},
    limites::hexa,
};
use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State},
    response::{IntoResponse, Response},
};
use protocole::{CodeErreur, Gif, PageGifs, PieceJointe};
use reqwest::{Client, StatusCode, Url, redirect::Policy};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, VecDeque},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

const HEURE: Duration = Duration::from_secs(3600);
/// Une clé gratuite s'arrête à 100 par heure.
const RECHERCHES_PAR_HEURE: usize = 95;
/// Une seule personne ne prend pas toutes les recherches des autres.
const RECHERCHES_PAR_PERSONNE: u32 = 40;
const TEXTE_MAX: usize = 100;
const PAGE_MAX: u32 = 100;
const PAR_PAGE: u32 = 24;
const REPONSE_MAX: usize = 4 * 1024 * 1024;
const APERCU_MAX: usize = 4 * 1024 * 1024;
const COPIE_MAX: usize = 20 * 1024 * 1024;

/// Où chercher, et de quelles adresses accepter un GIF.
pub struct Source {
    pub api: String,
    pub cle: String,
    pub media: fn(&Url) -> bool,
}

impl Source {
    pub fn klipy(cle: String) -> Self {
        Self { api: "https://api.klipy.com".into(), cle, media: media_klipy }
    }
}

fn media_klipy(adresse: &Url) -> bool {
    let numero =
        adresse.host_str().and_then(|h| h.strip_prefix("static")?.strip_suffix(".klipy.com"));
    adresse.scheme() == "https"
        && adresse.port().is_none()
        && adresse.username().is_empty()
        && adresse.password().is_none()
        && numero.is_some_and(|n| n.len() <= 3 && n.bytes().all(|c| c.is_ascii_digit()))
}

#[derive(Clone)]
struct Media {
    description: String,
    apercu: Url,
    copie: Url,
}

#[derive(Default)]
struct Memoire {
    pages: HashMap<(String, u32), (Instant, PageGifs)>,
    medias: HashMap<String, (Instant, Media)>,
    appels: VecDeque<Instant>,
}

pub struct Gifs {
    client: Client,
    /// Contient la clé.
    racine: String,
    media: fn(&Url) -> bool,
    memoire: Mutex<Memoire>,
}

/// Le texte d'une erreur de `reqwest` cite l'adresse, donc la clé.
fn panne(erreur: reqwest::Error) -> Echec {
    let (connexion, delai) = (erreur.is_connect(), erreur.is_timeout());
    tracing::warn!(connexion, delai, "KLIPY : {}", erreur.without_url());
    muet()
}

fn muet() -> Echec {
    echec(CodeErreur::Interne, "KLIPY ne répond pas. Réessaie dans un instant.")
}

impl Gifs {
    pub fn new(source: &Source) -> anyhow::Result<Self> {
        let client = Client::builder()
            .user_agent("ondcord")
            .no_proxy()
            .referer(false)
            // Une redirection mènerait hors des adresses contrôlées.
            .redirect(Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(reqwest::Error::without_url)?;
        Ok(Self {
            client,
            racine: format!("{}/api/v1/{}/gifs", source.api, source.cle),
            media: source.media,
            memoire: Mutex::default(),
        })
    }

    fn memoire(&self) -> MutexGuard<'_, Memoire> {
        let mut memoire = self.memoire.lock().unwrap_or_else(PoisonError::into_inner);
        let recent = |quand: &Instant| quand.elapsed() < HEURE;
        memoire.pages.retain(|_, (quand, _)| recent(quand));
        memoire.medias.retain(|_, (quand, _)| recent(quand));
        memoire.appels.retain(recent);
        memoire
    }

    /// Télécharge, sans jamais garder plus que `max` octets.
    async fn telecharger(&self, demande: reqwest::RequestBuilder, max: usize) -> Resultat<Vec<u8>> {
        let mut reponse = demande.send().await.map_err(panne)?;
        match reponse.status() {
            StatusCode::OK => {}
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                tracing::error!("KLIPY refuse la clé : vérifie KLIPY_CLE dans .env");
                return pas_disponible();
            }
            StatusCode::TOO_MANY_REQUESTS => return trop_de_recherches(),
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

    async fn chercher(&self, texte: &str, page: u32) -> Resultat<PageGifs> {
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
        let demande = self.client.get(format!("{}/{route}", self.racine)).query(&parametres);
        let octets = self.telecharger(demande, REPONSE_MAX).await?;
        let Ok(reponse) = serde_json::from_slice::<Value>(&octets) else {
            tracing::warn!("KLIPY : réponse illisible");
            return Err(muet());
        };
        let Some(resultats) = reponse["data"]["data"].as_array() else {
            tracing::warn!("KLIPY : réponse sans liste");
            return Err(muet());
        };
        let maintenant = Instant::now();
        let mut memoire = self.memoire();
        let mut gifs = Vec::new();
        for (gif, media) in resultats.iter().filter_map(|r| self.lire_resultat(r)) {
            memoire.medias.insert(gif.id.clone(), (maintenant, media));
            gifs.push(gif);
        }
        let reste_apres = reponse["data"]["has_next"] == true && page < PAGE_MAX;
        let trouvee = PageGifs { gifs, reste_apres };
        memoire.pages.insert((texte.into(), page), (maintenant, trouvee.clone()));
        Ok(trouvee)
    }

    /// Rien pour une publicité, ou pour un GIF rangé ailleurs que chez KLIPY.
    fn lire_resultat(&self, resultat: &Value) -> Option<(Gif, Media)> {
        if resultat["type"] != "gif" {
            return None;
        }
        let choisir = |tailles: [&str; 3]| {
            tailles.into_iter().find_map(|taille| {
                let gif = &resultat["file"][taille]["gif"];
                let adresse = Url::parse(gif["url"].as_str()?).ok().filter(self.media)?;
                let cote = |nom: &str| u32::try_from(gif[nom].as_u64()?).ok();
                Some((adresse, cote("width")?, cote("height")?))
            })
        };
        let (apercu, largeur, hauteur) = choisir(["sm", "xs", "md"])?;
        let (copie, ..) = choisir(["md", "hd", "sm"])?;
        let titre = resultat["title"].as_str().unwrap_or_default();
        let description: String =
            titre.chars().filter(|c| !c.is_control()).take(TEXTE_MAX).collect();
        // Une empreinte : rien de ce que KLIPY écrit ne finit dans nos adresses.
        let id = hexa(&Sha256::digest(copie.as_str())[..16]);
        let gif = Gif { id, description: description.clone(), largeur, hauteur };
        Some((gif, Media { description, apercu, copie }))
    }

    /// Seulement un GIF que le serveur a lui-même proposé depuis une heure.
    fn media(&self, id: &str) -> Resultat<Media> {
        match self.memoire().medias.get(id) {
            Some((_, media)) => Ok(media.clone()),
            None => introuvable(),
        }
    }

    async fn gif(&self, adresse: Url, max: usize) -> Resultat<Vec<u8>> {
        let octets = self.telecharger(self.client.get(adresse), max).await?;
        if fichiers::type_reel(&octets) != "image/gif" {
            tracing::warn!("KLIPY : ce n'est pas un GIF");
            return Err(muet());
        }
        Ok(octets)
    }

    #[cfg(test)]
    pub fn vieillir(&self, duree: Duration) {
        let mut memoire = self.memoire.lock().unwrap();
        let Memoire { pages, medias, appels } = &mut *memoire;
        let quand = pages.values_mut().map(|p| &mut p.0);
        for quand in quand.chain(medias.values_mut().map(|m| &mut m.0)).chain(appels) {
            *quand -= duree;
        }
    }
}

fn pas_disponible<T>() -> Resultat<T> {
    refus(CodeErreur::PasDisponible, "La recherche de GIF n'est pas activée sur ce serveur.")
}

fn trop_de_recherches<T>() -> Resultat<T> {
    refus(CodeErreur::TropRapide, "Trop de recherches de GIF pour l'instant. Réessaie plus tard.")
}

fn ouverts(etat: &Etat) -> Resultat<&Gifs> {
    etat.gifs.as_ref().map_or_else(pas_disponible, Ok)
}

#[derive(Deserialize)]
pub struct Recherche {
    #[serde(default)]
    texte: String,
    #[serde(default = "premiere")]
    page: u32,
}

fn premiere() -> u32 {
    1
}

pub async fn chercher(
    State(etat): App,
    moi: Moi,
    Query(q): Query<Recherche>,
) -> Resultat<Json<PageGifs>> {
    let gifs = ouverts(&etat)?;
    let texte = q.texte.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    if texte.chars().count() > TEXTE_MAX || !(1..=PAGE_MAX).contains(&q.page) {
        return refus(CodeErreur::Invalide, "Cette recherche est trop longue.");
    }
    etat.limites_membres.compter(format!("gif {}", moi.id), 60, Duration::from_secs(60))?;
    let cle = (texte, q.page);
    {
        let mut memoire = gifs.memoire();
        if let Some((_, page)) = memoire.pages.get(&cle) {
            let page = page.clone();
            for gif in &page.gifs {
                if let Some((quand, _)) = memoire.medias.get_mut(&gif.id) {
                    *quand = Instant::now();
                }
            }
            return Ok(Json(page));
        }
        let par_personne = format!("recherche de gif {}", moi.id);
        etat.limites_membres.compter(par_personne, RECHERCHES_PAR_PERSONNE, HEURE)?;
        if memoire.appels.len() >= RECHERCHES_PAR_HEURE {
            return trop_de_recherches();
        }
        memoire.appels.push_back(Instant::now());
    }
    Ok(Json(gifs.chercher(&cle.0, cle.1).await?))
}

pub async fn apercu(State(etat): App, moi: Moi, Path(id): Path<String>) -> Resultat<Response> {
    let gifs = ouverts(&etat)?;
    let media = gifs.media(&id)?;
    etat.limites_membres.compter(format!("aperçu {}", moi.id), 600, Duration::from_secs(60))?;
    let octets = gifs.gif(media.apercu, APERCU_MAX).await?;
    Ok((fichiers::entetes("image/gif", octets.len()), octets).into_response())
}

/// Le range au nom de la personne, réécrit comme tout GIF envoyé : elle seule peut le joindre.
pub async fn copier(
    State(etat): App,
    moi: Moi,
    Path(id): Path<String>,
) -> Resultat<Json<PieceJointe>> {
    let gifs = ouverts(&etat)?;
    let media = gifs.media(&id)?;
    etat.limites_membres.compter(format!("copie {}", moi.id), 30, Duration::from_secs(60))?;
    let octets = gifs.gif(media.copie, COPIE_MAX).await?;
    let flux = Body::from(octets).into_data_stream();
    let (recu, controle) = fichiers::recevoir(&etat, moi, flux, Usage::PieceJointe).await?;
    let nom = if media.description.is_empty() { "GIF" } else { &media.description };
    let mut a = etat.base.ecrire().await?;
    let nom = fichiers::nom_affiche(&format!("{nom}.gif"));
    let piece = fichiers::ranger(&etat, &mut a, moi, recu, controle, nom).await?;
    a.valider().await?;
    Ok(Json(piece))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresses_de_klipy_seulement() {
        for bonne in ["https://static.klipy.com/ii/a.gif", "https://static2.klipy.com/x?y=z"] {
            assert!(media_klipy(&Url::parse(bonne).unwrap()), "{bonne}");
        }
        for mauvaise in [
            "http://static.klipy.com/a.gif",
            "https://static.klipy.com:8443/a.gif",
            "https://static.klipy.com.exemple.fr/a.gif",
            "https://staticx.klipy.com/a.gif",
            "https://static.klipy.com@exemple.fr/a.gif",
            "https://x@static.klipy.com/a.gif",
            "https://api.klipy.com/a.gif",
            "https://exemple.fr/static.klipy.com",
            "https://127.0.0.1/a.gif",
            "file:///etc/passwd",
        ] {
            assert!(!media_klipy(&Url::parse(mauvaise).unwrap()), "{mauvaise}");
        }
    }
}
