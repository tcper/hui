//! Windows: fonts, links and storage. Notifications, the taskbar badge, the HTML clipboard
//! and emoji drawing are step 2 of phase 9; until then they do nothing, and pages are told
//! notifications are denied so they don't believe one was shown.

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

pub fn request_notification_permission() {
    crate::notify::tell(String::new(), "denied");
}

pub fn post_notification(_id: &str, _title: &str, _body: &str) {}

pub fn close_notification(_id: &str) {}

pub fn set_badge(_label: Option<&str>) {}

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
    fn notifications_are_denied_until_windows_can_show_them() {
        let _sink = crate::notify::TEST_SINK.lock().unwrap_or_else(|e| e.into_inner());
        let (tx, rx) = std::sync::mpsc::channel();
        crate::notify::connect(tx, None);
        request_notification_permission();
        assert!(matches!(rx.try_recv(), Ok(crate::dom::Inbound::Notification { what: "denied", .. })));
    }
}
