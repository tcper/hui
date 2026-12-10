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

/// One glyph drawn by the OS: BGRA pixels with straight alpha, and where its top-left
/// corner sits relative to the pen position on the baseline, all in device pixels.
pub struct EmojiRaster {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub left: f32,
    pub top: f32,
}
