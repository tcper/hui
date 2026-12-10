//! Desktop notifications and the app icon's badge, for the page's `Notification` API.
//!
//! The OS side lives in `platform`; this keeps where answers and clicks go, and records
//! what tests post.

#[cfg(test)]
use std::cell::RefCell;
use std::sync::Mutex;
use std::sync::mpsc::Sender;

use crate::dom::{Inbound, ring};
use crate::platform;

type Bell = Option<futures::channel::mpsc::UnboundedSender<()>>;

/// Where clicks and permission answers go: the bridge of the page that last used notifications.
static SINK: Mutex<Option<(Sender<Inbound>, Bell)>> = Mutex::new(None);

#[cfg(test)]
thread_local! {
    /// Notifications posted in tests: id, title and body.
    pub static POSTED: RefCell<Vec<(String, String, String)>> = const { RefCell::new(vec![]) };
    pub static BADGE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Held by tests that connect a sink, so they don't take each other's answers.
#[cfg(test)]
pub static TEST_SINK: Mutex<()> = Mutex::new(());

pub fn connect(tx: Sender<Inbound>, bell: Bell) {
    *SINK.lock().unwrap() = Some((tx, bell));
}

/// Reports a click (`"click"`) or a permission answer (`"granted"`, `"denied"`) to the page.
pub(crate) fn tell(id: String, what: &'static str) {
    if let Some((tx, bell)) = &*SINK.lock().unwrap() {
        let _ = tx.send(Inbound::Notification { id, what });
        ring(bell);
    }
}

/// Asks the user to allow notifications; the answer arrives as an `Inbound::Notification`.
pub fn request_permission() {
    if cfg!(test) {
        return tell(String::new(), "granted");
    }
    platform::request_notification_permission();
}

pub fn post(id: &str, title: &str, body: &str) {
    #[cfg(test)]
    POSTED.with(|p| p.borrow_mut().push((id.into(), title.into(), body.into())));
    if !cfg!(test) {
        platform::post_notification(id, title, body);
    }
}

pub fn close(id: &str) {
    if !cfg!(test) {
        platform::close_notification(id);
    }
}

/// The app icon's badge: a count or a dot, or none.
pub fn set_badge(label: Option<String>) {
    #[cfg(test)]
    BADGE.with(|b| *b.borrow_mut() = label.clone());
    if !cfg!(test) {
        platform::set_badge(label.as_deref());
    }
}
