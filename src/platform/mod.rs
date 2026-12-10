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

/// The HTML in a clipboard entry in the CF_HTML format Windows uses ("HTML Format"): a
/// header of `Key:value` lines, where `StartHTML` and `EndHTML` are byte offsets of the
/// document in the whole entry.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn cf_html(raw: &[u8]) -> Option<String> {
    let header = std::str::from_utf8(&raw[..raw.len().min(512)]).unwrap_or_else(|e| std::str::from_utf8(&raw[..e.valid_up_to()]).unwrap_or(""));
    let offset = |key: &str| header.lines().find_map(|l| l.strip_prefix(key)?.trim().parse::<usize>().ok());
    let (start, end) = (offset("StartHTML:")?, offset("EndHTML:")?);
    String::from_utf8(raw.get(start..end)?.to_vec()).ok()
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

    #[test]
    fn cf_html_slices_the_document_by_byte_offsets() {
        let doc = "<html><body><!--StartFragment--><b>café</b><!--EndFragment--></body></html>";
        let header = |start: usize, end: usize| {
            format!("Version:0.9\r\nStartHTML:{start:010}\r\nEndHTML:{end:010}\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n")
        };
        let len = header(0, 0).len();
        let raw = format!("{}{doc}", header(len, len + doc.len()));
        assert_eq!(super::cf_html(raw.as_bytes()).as_deref(), Some(doc));
        assert_eq!(super::cf_html(b"just text"), None);
        assert_eq!(super::cf_html(format!("{}{doc}", header(len, len + doc.len() + 50)).as_bytes()), None);
    }
}
