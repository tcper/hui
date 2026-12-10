//! Notifications through `UNUserNotificationCenter`, and the dock badge.
//!
//! macOS shows notifications only for apps with a bundle identifier. A bundled app (made by
//! `hui bundle`) posts through `UNUserNotificationCenter`, where clicking a notification
//! brings the app forward and reaches the page. `hui run` and `hui dev` fall back to
//! `osascript`, whose notifications cannot report clicks.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::{Bool, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::NSApplication;
use objc2_foundation::{NSArray, NSBundle, NSError, NSObject, NSObjectProtocol, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationPresentationOptions,
    UNNotificationRequest, UNNotificationResponse, UNNotificationSound, UNUserNotificationCenter,
    UNUserNotificationCenterDelegate,
};

use crate::notify::tell;

thread_local! {
    // The center holds its delegate weakly.
    static DELEGATE: RefCell<Option<Retained<Delegate>>> = const { RefCell::new(None) };
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HuiNotificationDelegate"]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        // Show notifications while the app is in front too, as browsers do.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            handler: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            handler.call((UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::Sound,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            handler: &block2::DynBlock<dyn Fn()>,
        ) {
            #[allow(deprecated)]
            NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
            tell(response.notification().request().identifier().to_string(), "click");
            handler.call(());
        }
    }
);

fn bundled() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some()
}

fn center(mtm: MainThreadMarker) -> Retained<UNUserNotificationCenter> {
    let center = UNUserNotificationCenter::currentNotificationCenter();
    DELEGATE.with(|d| {
        let mut d = d.borrow_mut();
        if d.is_none() {
            let delegate: Retained<Delegate> = unsafe { msg_send![super(mtm.alloc::<Delegate>().set_ivars(())), init] };
            center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            *d = Some(delegate);
        }
    });
    center
}

/// Asks the user to allow notifications; the answer arrives through `tell`.
pub fn request_notification_permission() {
    match MainThreadMarker::new() {
        Some(mtm) if bundled() => {
            let answer = block2::RcBlock::new(|granted: Bool, _: *mut NSError| {
                tell(String::new(), if granted.as_bool() { "granted" } else { "denied" });
            });
            let options = UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound | UNAuthorizationOptions::Badge;
            center(mtm).requestAuthorizationWithOptions_completionHandler(options, &answer);
        }
        _ => tell(String::new(), "granted"),
    }
}

pub fn post_notification(id: &str, title: &str, body: &str) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    if !bundled() {
        let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        let script = format!("display notification {} with title {}", quote(body), quote(title));
        let _ = std::process::Command::new("osascript").args(["-e", &script]).spawn();
        return;
    }
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(body));
    content.setSound(Some(&UNNotificationSound::defaultSound()));
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(id), &content, None);
    center(mtm).addNotificationRequest_withCompletionHandler(&request, None);
}

pub fn close_notification(id: &str) {
    if let Some(mtm) = MainThreadMarker::new().filter(|_| bundled()) {
        center(mtm).removeDeliveredNotificationsWithIdentifiers(&NSArray::from_retained_slice(&[NSString::from_str(id)]));
    }
}

/// The dock icon's badge: a count or a dot, or none.
pub fn set_badge(label: Option<&str>) {
    if let Some(mtm) = MainThreadMarker::new() {
        NSApplication::sharedApplication(mtm).dockTile().setBadgeLabel(label.map(NSString::from_str).as_deref());
    }
}
