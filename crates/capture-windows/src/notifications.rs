//! Notifications toast, avec l'identifiant d'application et le raccourci du menu Démarrer que
//! Windows réclame à un programme sans installeur.

use crate::systeme::texte;
use anyhow::{Context, Result};
use media_api::{Clic, ErreurMedia, Notification, RecepteurClics, Resultat};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    mem::ManuallyDrop,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};
use windows::{
    Data::Xml::Dom::XmlDocument,
    Foundation::TypedEventHandler,
    UI::Notifications::{ToastNotification, ToastNotificationManager, ToastNotifier},
    Win32::{
        Foundation::MAX_PATH,
        Storage::EnhancedStorage::PKEY_AppUserModel_ID,
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READWRITE,
                StructuredStorage::{
                    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
                },
            },
            Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW},
            Variant::VT_LPWSTR,
        },
        UI::Shell::{
            FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, PropertiesSystem::IPropertyStore,
            SHGetKnownFolderPath, SLGP_RAWPATH, ShellLink,
        },
    },
    core::{HSTRING, Interface, PWSTR, h, w},
};

const IDENTIFIANT: &HSTRING = h!("fr.ondcord.OndCord");
/// Avec l'étiquette, désigne une notification à remplacer ou à retirer.
const GROUPE: &HSTRING = h!("ondcord");

/// Sans son : il passerait à côté du mixage, et reviendrait dans le micro des enceintes.
const MODELE: &HSTRING = h!(
    r#"<toast><visual><binding template="ToastGeneric"><text/><text/></binding></visual><audio silent="true"/></toast>"#
);

enum Demande {
    Afficher(Notification),
    Retirer(String),
}

/// Les appels à Windows ont leur propre fil : pendant leur attente, celui de l'interface traiterait
/// ses messages au milieu d'une mise à jour.
#[derive(Default)]
pub struct Notifications {
    demandes: Option<Sender<Demande>>,
    clics: Clics,
}

type Clics = Arc<Mutex<Option<RecepteurClics>>>;

impl media_api::Notifications for Notifications {
    fn sur_clic(&mut self, recepteur: RecepteurClics) {
        *self.clics.lock().unwrap_or_else(PoisonError::into_inner) = Some(recepteur);
    }

    fn afficher(&mut self, notification: Notification) -> Resultat<()> {
        let envoi = self.demandes.get_or_insert_with(|| {
            let (envoi, reception) = mpsc::channel();
            let clics = self.clics.clone();
            thread::spawn(move || traiter(&reception, &clics));
            envoi
        });
        envoi
            .send(Demande::Afficher(notification))
            .map_err(|_| ErreurMedia::Systeme("le fil des notifications s'est arrêté".into()))
    }

    fn retirer(&mut self, cle: &str) {
        if let Some(envoi) = &self.demandes {
            let _ = envoi.send(Demande::Retirer(cle.into()));
        }
    }
}

/// Jusqu'à la destruction de [`Notifications`]. Le contenu ne va jamais dans le journal.
fn traiter(reception: &Receiver<Demande>, clics: &Clics) {
    // SAFETY: fil neuf, sans réglage COM. Le menu Démarrer demande un appartement à fil unique.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if let Err(e) = poser_identite() {
        tracing::warn!("identité de l'application : {e:#}");
    }
    let mut notifieur = None;
    // Lâchée, une notification ne raconterait plus son clic.
    let mut montrees = HashMap::new();
    for demande in reception {
        let resultat = match demande {
            Demande::Afficher(n) => afficher(&mut notifieur, &n, clics).map(|toast| {
                montrees.insert(n.cle, toast);
            }),
            Demande::Retirer(cle) => {
                montrees.remove(&cle);
                retirer(&cle)
            }
        };
        if let Err(e) = resultat {
            tracing::warn!("notification : {e:#}");
        }
    }
    drop((notifieur, montrees));
    // SAFETY: équilibre l'ouverture, sans objet COM restant.
    unsafe { CoUninitialize() };
}

fn afficher(
    notifieur: &mut Option<ToastNotifier>,
    n: &Notification,
    clics: &Clics,
) -> Result<ToastNotification> {
    let notifieur = match notifieur {
        Some(notifieur) => notifieur,
        vide => vide.insert(
            ToastNotificationManager::CreateToastNotifierWithId(IDENTIFIANT)
                .context("CreateToastNotifierWithId")?,
        ),
    };
    let document = XmlDocument::new().context("XmlDocument")?;
    document.LoadXml(MODELE).context("LoadXml")?;
    let textes = document.GetElementsByTagName(h!("text")).context("GetElementsByTagName")?;
    for (place, contenu) in [(0, &n.titre), (1, &n.corps)] {
        let contenu = HSTRING::from(nettoyer(contenu));
        textes.Item(place).and_then(|t| t.SetInnerText(&contenu)).context("texte")?;
    }
    let toast =
        ToastNotification::CreateToastNotification(&document).context("CreateToastNotification")?;
    toast.SetTag(&etiquette(&n.cle)).context("SetTag")?;
    toast.SetGroup(GROUPE).context("SetGroup")?;
    let (cle, clics) = (n.cle.clone(), clics.clone());
    // Appelé sur un fil de Windows, sans passer par celui-ci. Le corps du toast est le seul endroit où
    // cliquer.
    let clic = TypedEventHandler::new(move |_, _| {
        if let Some(recepteur) = &mut *clics.lock().unwrap_or_else(PoisonError::into_inner) {
            recepteur(Clic { cle: cle.clone(), jeton: None });
        }
        Ok(())
    });
    toast.Activated(&clic).context("Activated")?;
    notifieur.Show(&toast).context("Show")?;
    Ok(toast)
}

fn retirer(cle: &str) -> Result<()> {
    ToastNotificationManager::History()
        .and_then(|h| h.RemoveGroupedTagWithId(&etiquette(cle), GROUPE, IDENTIFIANT))
        .context("retrait")
}

/// Windows refuse une étiquette de plus de 64 caractères : la clé est résumée.
fn etiquette(cle: &str) -> HSTRING {
    let mut resume = DefaultHasher::new();
    cle.hash(&mut resume);
    format!("{:016x}", resume.finish()).into()
}

/// Ce texte vient d'autres personnes. Windows refuse un message de plus de 5 Ko, et les caractères
/// que XML interdit.
fn nettoyer(texte: &str) -> String {
    texte
        .chars()
        .filter(|&c| c == '\n' || !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}'))
        .take(300)
        .collect()
}

fn poser_identite() -> Result<()> {
    // Donne le nom affiché tout de suite : le raccourci met quelques secondes à être connu.
    let nom = w!("OndCord");
    // SAFETY: chaînes constantes terminées par zéro ; la taille compte ce zéro, en octets.
    unsafe {
        let cle = w!(r"Software\Classes\AppUserModelId\fr.ondcord.OndCord");
        let octets = (nom.len() as u32 + 1) * 2;
        let valeur = Some(nom.as_ptr().cast());
        RegSetKeyValueW(HKEY_CURRENT_USER, cle, w!("DisplayName"), REG_SZ.0, valeur, octets)
            .ok()
            .context("RegSetKeyValueW")?;
    }
    // SAFETY: en cas de succès, la chaîne rendue est à libérer par l'appelant.
    let menu = unsafe {
        let brut = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None)
            .context("menu Démarrer")?;
        let menu = PathBuf::from(brut.to_hstring().to_os_string());
        CoTaskMemFree(Some(brut.as_ptr().cast()));
        menu
    };
    poser_raccourci(&menu.join("OndCord.lnk"), &std::env::current_exe()?)
}

/// Crée le raccourci, ou le répare si OndCord a été déplacé. Tout autre raccourci déjà là reste
/// comme la personne l'a laissé.
fn poser_raccourci(chemin: &Path, programme: &Path) -> Result<()> {
    // SAFETY: création standard d'un objet du système, sur un fil où COM est ouvert.
    let lien: IShellLinkW =
        unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }.context("ShellLink")?;
    let fichier: IPersistFile = lien.cast().context("IPersistFile")?;
    let proprietes: IPropertyStore = lien.cast().context("IPropertyStore")?;
    let nom = HSTRING::from(chemin);
    // SAFETY: les interfaces sont valides ; les chaînes et la variante vivent pendant les appels,
    // qui copient leur contenu.
    unsafe {
        if chemin.exists() {
            fichier.Load(&nom, STGM_READWRITE).context("lecture du raccourci")?;
            let mut cible = [0; MAX_PATH as usize];
            let _ = lien.GetPath(&mut cible, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32);
            // Illisible, il n'est pas à nous.
            let identifiant = proprietes.GetValue(&PKEY_AppUserModel_ID);
            let a_nous = identifiant.is_ok_and(|i| *IDENTIFIANT == i.to_string().as_str());
            if !a_nous || Path::new(&texte(&cible)).exists() {
                return Ok(());
            }
        }
        lien.SetPath(&HSTRING::from(programme)).context("SetPath")?;
        if let Some(dossier) = programme.parent() {
            lien.SetWorkingDirectory(&HSTRING::from(dossier)).context("SetWorkingDirectory")?;
        }
        // `ManuallyDrop` : la chaîne appartient à IDENTIFIANT.
        let valeur = ManuallyDrop::new(PROPVARIANT {
            Anonymous: PROPVARIANT_0 {
                Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                    vt: VT_LPWSTR,
                    wReserved1: 0,
                    wReserved2: 0,
                    wReserved3: 0,
                    Anonymous: PROPVARIANT_0_0_0 {
                        pwszVal: PWSTR(IDENTIFIANT.as_ptr().cast_mut()),
                    },
                }),
            },
        });
        proprietes.SetValue(&PKEY_AppUserModel_ID, &*valeur).context("identifiant")?;
        proprietes.Commit().context("Commit")?;
        fichier.Save(&nom, true).context("écriture du raccourci")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::systeme::machine_jetable;

    fn ouvrir_com() {
        // SAFETY: fil de test neuf.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    }

    fn sous_wine() -> bool {
        use windows::{
            Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress},
            core::s,
        };
        // SAFETY: ntdll est toujours chargée, les noms sont constants.
        unsafe {
            GetModuleHandleW(w!("ntdll.dll"))
                .is_ok_and(|ntdll| GetProcAddress(ntdll, s!("wine_get_version")).is_some())
        }
    }

    #[test]
    fn texte_des_autres() {
        assert_eq!(nettoyer("<b>&\u{0}\u{7}été\n\u{ffff}"), "<b>&été\n");
        assert_eq!(nettoyer(&"é".repeat(9000)).chars().count(), 300);
        assert_eq!(etiquette("salon-1"), etiquette("salon-1"));
        assert_ne!(etiquette("salon-1"), etiquette("salon-2"));
        assert_eq!(etiquette(&"x".repeat(500)).len(), 16);
    }

    #[test]
    fn raccourci_cree_garde_et_repare() {
        ouvrir_com();
        let dossier = std::env::temp_dir().join(format!("ondcord-essai-{}", std::process::id()));
        std::fs::create_dir_all(&dossier).unwrap();
        let (lien, un, deux) =
            (dossier.join("OndCord.lnk"), dossier.join("un.exe"), dossier.join("deux.exe"));
        std::fs::write(&un, "").unwrap();
        std::fs::write(&deux, "").unwrap();

        poser_raccourci(&lien, &un).unwrap();
        let premier = std::fs::read(&lien).unwrap();
        // La cible existe encore : rien ne change, même lancé depuis une autre copie.
        poser_raccourci(&lien, &deux).unwrap();
        assert_eq!(std::fs::read(&lien).unwrap(), premier);
        // Déplacé : le raccourci suit.
        std::fs::remove_file(&un).unwrap();
        poser_raccourci(&lien, &deux).unwrap();
        let repare = std::fs::read(&lien).unwrap();
        if repare == premier && sous_wine() {
            eprintln!("SAUTÉ, réparation du raccourci : Wine ne sait pas relire l'identifiant");
        } else {
            assert_ne!(repare, premier);
        }
        // Réparé, il est de nouveau laissé tranquille.
        poser_raccourci(&lien, &un).unwrap();
        assert_eq!(std::fs::read(&lien).unwrap(), repare);
        std::fs::remove_dir_all(&dossier).unwrap();
    }

    #[test]
    fn notification_reelle() {
        if !machine_jetable("notifications") {
            return;
        }
        ouvrir_com();
        poser_identite().unwrap();
        let mut notifieur = None;
        for corps in ["premier <message> & suite", "second"] {
            let n = Notification { cle: "a".into(), titre: "Kiwi".into(), corps: corps.into() };
            if let Err(e) = afficher(&mut notifieur, &n, &Clics::default()) {
                return eprintln!("SAUTÉ, notifications : {e:#}");
            }
        }
        if let Err(e) = retirer("a") {
            eprintln!("SAUTÉ, retrait d'une notification : {e:#}");
        }
    }
}
