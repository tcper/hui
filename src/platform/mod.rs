//! Everything that differs between operating systems, behind the same names on each.
//!
//! The rest of hui calls `platform::…` and never names an OS. Each OS module provides the
//! same constants and functions; this module re-exports the current one.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::*;

/// The app's identity for the OS (Windows' AppUserModelID): `dev.hui.` and the storage key,
/// with anything but ASCII letters, digits, `.` and `-` replaced by `-`, at most 128 characters.
pub fn app_id(storage_key: &str) -> String {
    let safe: String = storage_key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '-' }).collect();
    format!("dev.hui.{safe}").chars().take(128).collect()
}

/// One glyph drawn by the OS: BGRA pixels with straight alpha, and where its top-left
/// corner sits relative to the pen position on the baseline, all in device pixels.
pub struct EmojiRaster {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub left: f32,
    pub top: f32,
}

#[cfg(test)]
mod tests {
    use super::app_id;

    #[test]
    fn app_ids_are_safe_for_windows() {
        assert_eq!(app_id("hui-test-chat"), "dev.hui.hui-test-chat");
        assert_eq!(app_id("dev.hui.my notes/ü"), "dev.hui.dev.hui.my-notes--");
        assert_eq!(app_id(&"x".repeat(300)).len(), 128);
    }
}
