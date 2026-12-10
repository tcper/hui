//! Windows: fonts, links, storage, and toast notifications through GPUI.
//!
//! GPUI's toast calls need the app, which the page's host functions don't have, so
//! notifications are queued here and the window serves the queue each frame.

use std::cell::RefCell;
use std::path::PathBuf;

use crate::platform::EmojiRaster;

/// Chrome's `system-ui` on Windows.
pub const SYSTEM_UI_FONT: &str = "Segoe UI";
/// Chrome draws `monospace` in Consolas on Windows.
pub const MONOSPACE_FONT: &str = "Consolas";
/// `navigator.platform` and `navigator.userAgentData.platform`.
pub const NAVIGATOR_PLATFORM: (&str, &str) = ("Win32", "Windows");
/// The key held for shortcuts such as copy and select all (Ctrl).
pub const ACTION_KEY: keyboard_types::Modifiers = keyboard_types::Modifiers::CONTROL;
/// Whether `hui bundle` can make an app here.
pub const CAN_BUNDLE: bool = false;

/// Where `localStorage` files live: `%APPDATA%\hui\storage`, or the profile folder when
/// `APPDATA` is unset (a service account).
pub fn storage_dir() -> Option<PathBuf> {
    storage_dir_in(std::env::var_os("APPDATA"), std::env::var_os("USERPROFILE"))
}

fn storage_dir_in(appdata: Option<std::ffi::OsString>, profile: Option<std::ffi::OsString>) -> Option<PathBuf> {
    match appdata {
        Some(appdata) => Some(PathBuf::from(appdata).join("hui").join("storage")),
        None => Some(PathBuf::from(profile?).join(".hui").join("storage")),
    }
}

/// Opens a link in the default browser or mail app. `ShellExecuteW` takes the URL as one
/// argument, so `&` and spaces in it stay part of the link.
pub fn open_url(url: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (verb, file) = (wide("open"), wide(url));
    // SAFETY: both strings are NUL-terminated UTF-16 that outlive the call; the rest may be null.
    unsafe {
        ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
    }
}

pub fn clipboard_html() -> Option<String> {
    None
}

/// What the page asked of the notification center and the taskbar, for the window to do.
#[derive(Debug, PartialEq)]
enum Request {
    Show { tag: String, title: String, body: String },
    Dismiss(String),
    Badge(Option<String>),
}

thread_local! {
    static QUEUE: RefCell<Vec<Request>> = const { RefCell::new(vec![]) };
}

fn queue(request: Request) {
    QUEUE.with(|q| q.borrow_mut().push(request));
}

/// Sets the AppUserModelID toasts are shown under, and sends clicks back to the page.
pub fn start(cx: &mut gpui::App, id: &str, name: &str) {
    cx.set_app_identity(id, name);
    cx.on_system_notification_response(|response, cx| {
        crate::notify::tell(response.tag.to_string(), "click");
        cx.activate(true);
    });
}

/// Does what the page queued: shows and dismisses toasts.
pub fn serve(_window: &mut gpui::Window, cx: &mut gpui::App) {
    for request in QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut())) {
        match request {
            Request::Show { tag, title, body } => {
                cx.show_system_notification(gpui::SystemNotification { tag: tag.into(), title: title.into(), body: body.into(), actions: vec![] })
            }
            Request::Dismiss(tag) => cx.dismiss_system_notification(&tag).detach(),
            Request::Badge(_) => {}
        }
    }
}

/// GPUI cannot ask Windows whether toasts are on, and drops them silently when they are off.
pub fn request_notification_permission() {
    crate::notify::tell(String::new(), "granted");
}

pub fn post_notification(id: &str, title: &str, body: &str) {
    queue(Request::Show { tag: id.into(), title: title.into(), body: body.into() });
}

pub fn close_notification(id: &str) {
    queue(Request::Dismiss(id.into()));
}

pub fn set_badge(label: Option<&str>) {
    queue(Request::Badge(label.map(str::to_string)));
}

pub fn color_font_name(_data: &[u8], _index: u32) -> Option<String> {
    None
}

pub fn rasterize_emoji(_font: &str, _glyph: u16, _size: f32) -> Option<EmojiRaster> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_lives_in_appdata_and_falls_back_to_the_profile() {
        let os = |s: &str| Some(std::ffi::OsString::from(s));
        let profile = os(r"C:\Users\me");
        assert_eq!(
            storage_dir_in(os(r"C:\Users\me\AppData\Roaming"), profile.clone()).unwrap(),
            PathBuf::from(r"C:\Users\me\AppData\Roaming\hui\storage")
        );
        assert_eq!(storage_dir_in(None, profile).unwrap(), PathBuf::from(r"C:\Users\me\.hui\storage"));
        assert_eq!(storage_dir_in(None, None), None);
    }

    #[test]
    fn badge_text_fits_the_icon() {
        assert_eq!(badge_text("3"), "3");
        assert_eq!(badge_text("42"), "42");
        assert_eq!(badge_text("100"), "99+");
        assert_eq!(badge_text("•"), "");
    }

    #[test]
    fn a_badge_icon_is_a_red_dot_with_white_text() {
        let pixels = badge_pixels("8").expect("drawn");
        let at = |x: usize, y: usize| &pixels[(y * 32 + x) * 4..][..4];
        assert_eq!(at(4, 16)[..3], [0x5A, 0x1E, 0xE0], "red near the edge (BGRA)");
        assert_eq!(at(4, 16)[3], 255, "opaque inside the circle");
        let white = (8..24).flat_map(|y| (8..24).map(move |x| (x, y))).filter(|&(x, y)| at(x, y)[..3].iter().all(|&c| c > 200)).count();
        assert!(white > 10, "white text in the middle, found {white} pixels");
        assert_eq!(at(0, 0)[3], 0, "transparent corner");
    }

    #[test]
    fn notifications_queue_for_the_window_and_permission_is_granted() {
        let _sink = crate::notify::TEST_SINK.lock().unwrap_or_else(|e| e.into_inner());
        let (tx, rx) = std::sync::mpsc::channel();
        crate::notify::connect(tx, None);
        request_notification_permission();
        assert!(matches!(rx.try_recv(), Ok(crate::dom::Inbound::Notification { what: "granted", .. })));
        post_notification("dm", "Ana", "hi");
        post_notification("dm", "Ana", "hi again");
        close_notification("dm");
        let queued = QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()));
        assert_eq!(
            queued,
            vec![
                Request::Show { tag: "dm".into(), title: "Ana".into(), body: "hi".into() },
                Request::Show { tag: "dm".into(), title: "Ana".into(), body: "hi again".into() },
                Request::Dismiss("dm".into()),
            ]
        );
    }
}
