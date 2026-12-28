//! Notifications par UserNotifications.

use crate::systeme::Passe;
use block2::{DynBlock, RcBlock};
use media_api::{Clic, ErreurMedia, Notification, RecepteurClics, Resultat};
use objc2::{
    AllocAnyThread, DefinedClass, define_class, msg_send,
    rc::Retained,
    runtime::{Bool, NSObject, ProtocolObject},
};
use objc2_foundation::{NSArray, NSBundle, NSError, NSObjectProtocol, NSString};
use objc2_user_notifications::*;
use std::sync::{Mutex, PoisonError};

define_class!(
    // SAFETY: NSObject n'impose rien à ses sous-classes, et celle-ci n'a pas de `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "OndCordNotifications"]
    #[ivars = Mutex<Option<RecepteurClics>>]
    struct Delegue;

    unsafe impl NSObjectProtocol for Delegue {}

    unsafe impl UNUserNotificationCenterDelegate for Delegue {
        // Sans cette réponse, macOS cache les notifications tant qu'OndCord est devant.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn presenter(
            &self,
            _centre: &UNUserNotificationCenter,
            _notification: &UNNotification,
            suite: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            let options =
                UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List;
            suite.call((options,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn cliquee(
            &self,
            _centre: &UNUserNotificationCenter,
            reponse: &UNNotificationResponse,
            suite: &DynBlock<dyn Fn()>,
        ) {
            let cle = reponse.notification().request().identifier().to_string();
            let mut recepteur = self.ivars().lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(recepteur) = recepteur.as_mut() {
                // Pas de jeton : sous macOS, la fenêtre s'active elle-même.
                recepteur(Clic { cle, jeton: None });
            }
            suite.call(());
        }
    }
);

#[derive(Default)]
pub struct Notifications {
    clics: Option<RecepteurClics>,
    /// Le délégué, que macOS ne garde pas. Présent une fois branché.
    delegue: Option<Passe<Retained<Delegue>>>,
}

/// Le programme lancé sans son application n'a pas droit aux notifications : macOS l'arrêterait net.
fn centre() -> Option<Retained<UNUserNotificationCenter>> {
    NSBundle::mainBundle().bundleIdentifier()?;
    Some(UNUserNotificationCenter::currentNotificationCenter())
}

impl media_api::Notifications for Notifications {
    fn sur_clic(&mut self, recepteur: RecepteurClics) {
        self.clics = Some(recepteur);
    }

    fn afficher(&mut self, notification: Notification) -> Resultat<()> {
        let centre = centre().ok_or_else(|| {
            ErreurMedia::NonPrisEnCharge("OndCord n'est pas ouvert depuis son application".into())
        })?;
        if self.delegue.is_none() {
            let delegue = Delegue::alloc().set_ivars(Mutex::new(self.clics.take()));
            // SAFETY: `init` de NSObject.
            let delegue: Retained<Delegue> = unsafe { msg_send![super(delegue), init] };
            centre.setDelegate(Some(ProtocolObject::from_ref(&*delegue)));
            self.delegue = Some(Passe(delegue));
        }
        let contenu = UNMutableNotificationContent::new();
        contenu.setTitle(&NSString::from_str(&notification.titre));
        contenu.setBody(&NSString::from_str(&notification.corps));
        let cle = NSString::from_str(&notification.cle);
        let demande =
            UNNotificationRequest::requestWithIdentifier_content_trigger(&cle, &contenu, None);
        // La question n'apparaît que la première fois ; ensuite, la réponse est immédiate.
        let suite = RcBlock::new(move |accordee: Bool, _: *mut NSError| {
            if accordee.as_bool() {
                UNUserNotificationCenter::currentNotificationCenter()
                    .addNotificationRequest_withCompletionHandler(&demande, None);
            }
        });
        centre.requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert,
            &suite,
        );
        Ok(())
    }

    fn retirer(&mut self, cle: &str) {
        if let Some(centre) = centre() {
            let cles = NSArray::from_retained_slice(&[NSString::from_str(cle)]);
            centre.removeDeliveredNotificationsWithIdentifiers(&cles);
        }
    }
}
