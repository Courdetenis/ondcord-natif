//! Compteurs d'essais et calcul des mots de passe, tous deux bornés.

use crate::echec::{Resultat, echec, refus};
use argon2::{Argon2, PasswordHasher, PasswordVerifier, password_hash::phc::PasswordHash};
use axum::{
    extract::FromRequestParts,
    http::{HeaderMap, request::Parts},
};
use protocole::{CodeErreur, Secret};
use std::{
    collections::HashMap,
    convert::Infallible,
    net::IpAddr,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

const COMPTEURS_MAX: usize = 50_000;
/// Deux cœurs sur les quatre du NAS, 19 Mio chacun : le vocal garde les autres.
const HACHAGES: usize = 2;

pub fn hexa(octets: &[u8]) -> String {
    octets.iter().map(|o| format!("{o:02x}")).collect()
}

pub fn alea<const N: usize>() -> anyhow::Result<[u8; N]> {
    let mut octets = [0; N];
    getrandom::fill(&mut octets).map_err(|e| anyhow::anyhow!("aléa du système : {e}"))?;
    Ok(octets)
}

/// Adresse du client. Le serveur n'écoute que sur la machine : l'en-tête vient toujours de Caddy ou
/// de Cloudflare, qui écrivent l'adresse constatée en dernier.
pub struct Ip(pub String);

impl Ip {
    fn lire(entetes: &HeaderMap) -> String {
        let derniere = entetes.get_all("x-forwarded-for").iter().next_back();
        let adresse = derniere
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').next())
            .and_then(|v| v.trim().parse::<IpAddr>().ok());
        match adresse {
            // Un abonné IPv6 reçoit souvent plusieurs /64, au plus un /48.
            Some(IpAddr::V6(v6)) => format!("{:x?}", &v6.segments()[..3]),
            Some(v4) => v4.to_string(),
            None => "locale".into(),
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Ip {
    type Rejection = Infallible;
    async fn from_request_parts(parties: &mut Parts, _: &S) -> Result<Self, Infallible> {
        Ok(Self(Self::lire(&parties.headers)))
    }
}

#[derive(Default)]
pub struct Limites(Mutex<HashMap<String, (Instant, u32)>>);

impl Limites {
    /// Compte un essai avant de le traiter : des essais simultanés comptent tous.
    pub fn compter(&self, cle: String, max: u32, fenetre: Duration) -> Resultat<()> {
        let mut compteurs = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let maintenant = Instant::now();
        if compteurs.len() >= COMPTEURS_MAX {
            compteurs.retain(|_, (fin, _)| *fin > maintenant);
        }
        if compteurs.len() >= COMPTEURS_MAX && !compteurs.contains_key(&cle) {
            return refus(
                CodeErreur::TropRapide,
                "Le serveur est occupé. Réessaie dans un instant.",
            );
        }
        let nouveau = (maintenant + fenetre, 0);
        let compteur = compteurs.entry(cle).or_insert(nouveau);
        if compteur.0 <= maintenant {
            *compteur = nouveau;
        }
        if compteur.1 >= max {
            let minutes = (compteur.0 - maintenant).as_secs() / 60 + 1;
            return refus(
                CodeErreur::TropRapide,
                format!("Trop d'essais. Réessaie dans {minutes} min."),
            );
        }
        compteur.1 += 1;
        Ok(())
    }

    /// Un essai réussi ne compte pas.
    pub fn rendre(&self, cle: &str) {
        let mut compteurs = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(compteur) = compteurs.get_mut(cle) {
            compteur.1 = compteur.1.saturating_sub(1);
        }
    }
}

pub fn hacher_maintenant(mot_de_passe: &[u8]) -> anyhow::Result<String> {
    // Argon2id, 19 Mio, 2 passes : les réglages conseillés par l'OWASP.
    let empreinte: PasswordHash = Argon2::default()
        .hash_password(mot_de_passe)
        .map_err(|e| anyhow::anyhow!("mot de passe non haché : {e}"))?;
    Ok(empreinte.to_string())
}

pub struct Hacheur {
    places: Semaphore,
    /// Comparée quand le pseudo n'existe pas, pour que la réponse prenne le même temps.
    factice: String,
}

impl Hacheur {
    pub fn new() -> anyhow::Result<Self> {
        Ok(Self { places: Semaphore::new(HACHAGES), factice: hacher_maintenant(&alea::<32>()?)? })
    }

    async fn calculer<T: Send + 'static>(
        &self,
        calcul: impl FnOnce() -> T + Send + 'static,
    ) -> Resultat<T> {
        let place = tokio::time::timeout(Duration::from_secs(10), self.places.acquire()).await;
        let _place = place.map_err(|_| {
            echec(CodeErreur::TropRapide, "Le serveur est occupé. Réessaie dans un instant.")
        })??;
        Ok(tokio::task::spawn_blocking(calcul).await?)
    }

    pub async fn hacher(&self, mot_de_passe: Secret) -> Resultat<String> {
        Ok(self.calculer(move || hacher_maintenant(mot_de_passe.0.as_bytes())).await??)
    }

    pub async fn verifier(
        &self,
        mot_de_passe: Secret,
        empreinte: Option<String>,
    ) -> Resultat<bool> {
        let connu = empreinte.is_some();
        let empreinte = empreinte.unwrap_or_else(|| self.factice.clone());
        let bon = self.calculer(move || {
            PasswordHash::new(&empreinte).is_ok_and(|e| {
                Argon2::default().verify_password(mot_de_passe.0.as_bytes(), &e).is_ok()
            })
        });
        Ok(bon.await? && connu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn essais_comptes_et_rendus() {
        let limites = Limites::default();
        let minute = Duration::from_secs(60);
        for _ in 0..3 {
            assert!(limites.compter("a".into(), 3, minute).is_ok());
        }
        let refus = limites.compter("a".into(), 3, minute).unwrap_err();
        assert_eq!(refus.0.code, CodeErreur::TropRapide);
        assert!(limites.compter("b".into(), 3, minute).is_ok());
        limites.rendre("a");
        assert!(limites.compter("a".into(), 3, minute).is_ok());
        assert!(limites.compter("c".into(), 1, Duration::ZERO).is_ok());
        assert!(limites.compter("c".into(), 1, Duration::ZERO).is_ok());
    }

    #[test]
    fn table_pleine() {
        let limites = Limites::default();
        let minute = Duration::from_secs(60);
        for i in 0..COMPTEURS_MAX {
            assert!(limites.compter(i.to_string(), 2, minute).is_ok());
        }
        assert!(limites.compter("nouveau".into(), 2, minute).is_err());
        assert!(limites.compter("0".into(), 2, minute).is_ok());
        assert_eq!(limites.0.lock().unwrap().len(), COMPTEURS_MAX);
    }

    #[test]
    fn adresse_du_client() {
        let lue = |valeurs: &[&str]| {
            let mut entetes = HeaderMap::new();
            for v in valeurs {
                entetes.append("x-forwarded-for", v.parse().unwrap());
            }
            Ip::lire(&entetes)
        };
        assert_eq!(lue(&["1.1.1.1, 2.2.2.2"]), "2.2.2.2");
        assert_eq!(lue(&["1.1.1.1", "3.3.3.3"]), "3.3.3.3");
        assert_eq!(lue(&["2001:db8::1"]), lue(&["2001:db8::ffff:2"]));
        assert_eq!(lue(&["2001:db8::1"]), lue(&["2001:db8:0:1::1"]));
        assert_ne!(lue(&["2001:db8::1"]), lue(&["2001:db8:1::1"]));
        assert_eq!(lue(&["pas une adresse"]), "locale");
    }
}
