//! macOS: AppKit, UserNotifications and Core Text.

mod emoji;
mod notify;

pub use emoji::{color_font_name, rasterize_emoji};
pub use notify::{close_notification, post_notification, request_notification_permission, set_badge};

use std::path::PathBuf;

/// The font GPUI knows the system UI font by.
pub const SYSTEM_UI_FONT: &str = ".SystemUIFont";
/// Chrome draws `monospace` in Menlo on macOS.
pub const MONOSPACE_FONT: &str = "Menlo";

/// `navigator.platform` and `navigator.userAgentData.platform`.
pub const NAVIGATOR_PLATFORM: (&str, &str) = ("MacIntel", "macOS");
/// The key held for shortcuts such as copy and select all (Cmd).
pub const ACTION_KEY: keyboard_types::Modifiers = keyboard_types::Modifiers::META;
/// Whether `hui bundle` can make an app here.
pub const CAN_BUNDLE: bool = true;

/// Called once at startup with the app's identity. macOS takes it from the bundle.
pub fn start(_cx: &mut gpui::App, _id: &str, _name: &str) {}

/// Called each frame with the window. macOS posts notifications as they are made.
pub fn serve(_window: &mut gpui::Window, _cx: &mut gpui::App) {}

/// Where `localStorage` files live.
pub fn storage_dir() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join(".hui").join("storage"))
}

/// Opens a link in the default browser or mail app.
pub fn open_url(url: &str) {
    let _ = std::process::Command::new("open").arg(url).spawn();
}

/// The clipboard's HTML, which GPUI's clipboard does not carry (it has text and images).
pub fn clipboard_html() -> Option<String> {
    use objc2_app_kit::{NSPasteboard, NSPasteboardTypeHTML};
    let html = NSPasteboard::generalPasteboard().stringForType(unsafe { NSPasteboardTypeHTML })?;
    Some(html.to_string())
}
