/// Range les jetons de session. Les appels peuvent bloquer : ils ont leur propre fil.
pub trait Trousseau: Send + Sync + 'static {
    fn lire(&self, cle: &str) -> Result<Option<String>, String>;
    fn ecrire(&self, cle: &str, secret: &str) -> Result<(), String>;
    fn effacer(&self, cle: &str) -> Result<(), String>;
}

/// Secret Service sous Linux, gestionnaire d'identifiants sous Windows, trousseau de
/// session sous macOS.
pub struct TrousseauSysteme;

#[cfg(target_os = "linux")]
mod systeme {
    use super::*;
    use futures::executor::block_on;
    use oo7::Keyring;

    async fn ouvrir() -> oo7::Result<Keyring> {
        let trousseau = Keyring::new().await?;
        trousseau.unlock().await?;
        Ok(trousseau)
    }

    fn attributs(cle: &str) -> [(&str, &str); 2] {
        [("application", "ondcord"), ("session", cle)]
    }

    impl Trousseau for TrousseauSysteme {
        fn lire(&self, cle: &str) -> Result<Option<String>, String> {
            block_on(async {
                let trouves = ouvrir().await?.search_items(&attributs(cle)).await?;
                let Some(element) = trouves.first() else { return Ok(None) };
                let secret = element.secret().await?;
                Ok(Some(String::from_utf8_lossy(&secret).into_owned()))
            })
            .map_err(|e: oo7::Error| e.to_string())
        }

        fn ecrire(&self, cle: &str, secret: &str) -> Result<(), String> {
            block_on(async {
                ouvrir().await?.create_item("OndCord", &attributs(cle), secret, true).await
            })
            .map_err(|e| e.to_string())
        }

        fn effacer(&self, cle: &str) -> Result<(), String> {
            block_on(async { ouvrir().await?.delete(&attributs(cle)).await })
                .map_err(|e| e.to_string())
        }
    }
}

#[cfg(target_os = "macos")]
mod systeme {
    use super::*;
    use security_framework::{
        base::Error,
        passwords::{delete_generic_password, get_generic_password, set_generic_password},
    };

    const SERVICE: &str = "OndCord";
    /// `errSecItemNotFound`.
    const ABSENT: i32 = -25300;

    fn ou_rien<T>(resultat: Result<T, Error>) -> Result<Option<T>, String> {
        match resultat {
            Ok(valeur) => Ok(Some(valeur)),
            Err(e) if e.code() == ABSENT => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    impl Trousseau for TrousseauSysteme {
        fn lire(&self, cle: &str) -> Result<Option<String>, String> {
            let secret = ou_rien(get_generic_password(SERVICE, cle))?;
            Ok(secret.map(|s| String::from_utf8_lossy(&s).into_owned()))
        }

        fn ecrire(&self, cle: &str, secret: &str) -> Result<(), String> {
            set_generic_password(SERVICE, cle, secret.as_bytes()).map_err(|e| e.to_string())
        }

        fn effacer(&self, cle: &str) -> Result<(), String> {
            ou_rien(delete_generic_password(SERVICE, cle)).map(drop)
        }
    }
}

#[cfg(windows)]
mod systeme {
    use super::*;
    use keyring_core::{Entry, Error, api::CredentialStoreApi};
    use windows_native_keyring_store::Store;

    fn entree(cle: &str) -> Result<Entry, Error> {
        Store::new()?.build("OndCord", cle, None)
    }

    fn ou_rien<T>(resultat: Result<T, Error>) -> Result<Option<T>, String> {
        match resultat {
            Ok(valeur) => Ok(Some(valeur)),
            Err(Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    impl Trousseau for TrousseauSysteme {
        fn lire(&self, cle: &str) -> Result<Option<String>, String> {
            ou_rien(entree(cle).and_then(|e| e.get_password()))
        }

        fn ecrire(&self, cle: &str, secret: &str) -> Result<(), String> {
            entree(cle).and_then(|e| e.set_password(secret)).map_err(|e| e.to_string())
        }

        fn effacer(&self, cle: &str) -> Result<(), String> {
            ou_rien(entree(cle).and_then(|e| e.delete_credential())).map(drop)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "écrit dans le trousseau du système : à lancer sur un bus D-Bus ou un Wine à part"]
    fn aller_retour() {
        let (a, b) = ("compte-essai-a", "compte-essai-b");
        let trousseau = TrousseauSysteme;
        assert_eq!(trousseau.lire(a), Ok(None));
        trousseau.ecrire(a, "premier").unwrap();
        trousseau.ecrire(a, "jeton é").unwrap();
        trousseau.ecrire(b, "autre").unwrap();
        assert_eq!(trousseau.lire(a).unwrap().as_deref(), Some("jeton é"));
        trousseau.effacer(a).unwrap();
        trousseau.effacer(a).unwrap();
        assert_eq!(trousseau.lire(a), Ok(None));
        assert_eq!(trousseau.lire(b).unwrap().as_deref(), Some("autre"));
        trousseau.effacer(b).unwrap();
    }
}
