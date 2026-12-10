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

/// The clipboard's "HTML Format" entry, if it has one.
pub fn clipboard_html() -> Option<String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW};
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    // SAFETY: the clipboard is opened and closed on this thread; the locked memory is read
    // only within its reported size and unlocked before the clipboard closes.
    unsafe {
        let format = RegisterClipboardFormatW(windows::core::w!("HTML Format"));
        if format == 0 || OpenClipboard(None).is_err() {
            return None;
        }
        let html = GetClipboardData(format).ok().and_then(|handle| {
            let global = HGLOBAL(handle.0);
            let ptr = GlobalLock(global) as *const u8;
            if ptr.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(ptr, GlobalSize(global));
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            let html = crate::platform::cf_html(&bytes[..end]);
            let _ = GlobalUnlock(global);
            html
        });
        let _ = CloseClipboard();
        html
    }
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

/// Does what the page queued: shows and dismisses toasts, and sets the taskbar badge.
pub fn serve(window: &mut gpui::Window, cx: &mut gpui::App) {
    for request in QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut())) {
        match request {
            Request::Show { tag, title, body } => {
                cx.show_system_notification(gpui::SystemNotification { tag: tag.into(), title: title.into(), body: body.into(), actions: vec![] })
            }
            Request::Dismiss(tag) => cx.dismiss_system_notification(&tag).detach(),
            Request::Badge(label) => badge::show(window, label.as_deref()),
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

/// The unread count as an overlay on the taskbar button: a red circle with white text.
mod badge {
    use std::cell::Cell;

    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList};
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DestroyIcon, HICON, ICONINFO};
    use windows::core::HSTRING;

    const SIZE: usize = 32;

    thread_local! {
        /// The icon now on the taskbar, destroyed when it is replaced.
        static SHOWN: Cell<Option<HICON>> = const { Cell::new(None) };
    }

    /// What fits in the icon: one or two characters, `99+` beyond that, nothing for a dot.
    pub fn badge_text(label: &str) -> String {
        match label.chars().count() {
            _ if label == "•" => String::new(),
            0..=2 => label.to_string(),
            _ => "99+".to_string(),
        }
    }

    /// The badge as 32x32 BGRA pixels with straight alpha.
    pub fn badge_pixels(text: &str) -> Option<Vec<u8>> {
        let text = gdi_text(text)?;
        let mut out = vec![0u8; SIZE * SIZE * 4];
        let r = SIZE as f32 / 2.0;
        for y in 0..SIZE {
            for x in 0..SIZE {
                let d = ((x as f32 + 0.5 - r).powi(2) + (y as f32 + 0.5 - r).powi(2)).sqrt();
                let cover = (r - d + 0.5).clamp(0.0, 1.0);
                let t = text[y * SIZE + x] as f32 / 255.0;
                let mix = |red: u8| (red as f32 * (1.0 - t) + 255.0 * t).round() as u8;
                out[(y * SIZE + x) * 4..][..4].copy_from_slice(&[mix(0x5A), mix(0x1E), mix(0xE0), (cover * 255.0).round() as u8]);
            }
        }
        Some(out)
    }

    /// How much white text covers each pixel (0-255), drawn by GDI in bold Segoe UI.
    fn gdi_text(text: &str) -> Option<Vec<u8>> {
        let mut coverage = vec![0u8; SIZE * SIZE];
        if text.is_empty() {
            return Some(coverage);
        }
        // SAFETY: every GDI object made here is selected out and deleted before returning,
        // and the DIB's bits are read only while the bitmap is alive.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: SIZE as i32,
                    biHeight: -(SIZE as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let old_bitmap = SelectObject(dc, bitmap.into());
            let height = if text.chars().count() > 2 { -13 } else { -20 };
            let font = CreateFontW(height, 0, 0, 0, FW_BOLD.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, windows::core::w!("Segoe UI"));
            let old_font = SelectObject(dc, font.into());
            SetTextColor(dc, windows::Win32::Foundation::COLORREF(0x00FF_FFFF));
            SetBkMode(dc, TRANSPARENT);
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            let mut rect = RECT { left: 0, top: 0, right: SIZE as i32, bottom: SIZE as i32 };
            DrawTextW(dc, &mut wide, &mut rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            let _ = GdiFlush();
            let pixels = std::slice::from_raw_parts(bits as *const u8, SIZE * SIZE * 4);
            for (i, c) in coverage.iter_mut().enumerate() {
                *c = pixels[i * 4..][..3].iter().copied().max().unwrap_or(0);
            }
            SelectObject(dc, old_font);
            SelectObject(dc, old_bitmap);
            let _ = DeleteObject(font.into());
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(dc);
        }
        Some(coverage)
    }

    fn icon(text: &str) -> Option<HICON> {
        let pixels = badge_pixels(text)?;
        // SAFETY: the bitmaps outlive CreateIconIndirect, which copies them, and are deleted after.
        unsafe {
            let color = CreateBitmap(SIZE as i32, SIZE as i32, 1, 32, Some(pixels.as_ptr().cast()));
            let mask = CreateBitmap(SIZE as i32, SIZE as i32, 1, 1, None);
            let info = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
            let icon = CreateIconIndirect(&info).ok();
            let _ = DeleteObject(color.into());
            let _ = DeleteObject(mask.into());
            icon
        }
    }

    /// Puts the badge for `label` on this window's taskbar button, or clears it.
    pub fn show(window: &gpui::Window, label: Option<&str>) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
        let RawWindowHandle::Win32(raw) = handle.as_raw() else { return };
        let hwnd = HWND(raw.hwnd.get() as *mut _);
        let icon = label.and_then(|l| icon(&badge_text(l)));
        // SAFETY: COM is initialised on GPUI's main thread, where windows are served; the
        // previous icon is destroyed only after the taskbar has the new one.
        unsafe {
            let Ok(taskbar) = CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER) else { return };
            if taskbar.HrInit().is_err() {
                return;
            }
            let description = HSTRING::from(label.map(|l| format!("{l} unread")).unwrap_or_default());
            let _ = taskbar.SetOverlayIcon(hwnd, icon.unwrap_or_default(), &description);
            if let Some(old) = SHOWN.replace(icon) {
                let _ = DestroyIcon(old);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::badge::{badge_pixels, badge_text};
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

    /// GPUI draws emoji itself on Windows. At 14px on a 2x screen Chrome draws a 26px face; on
    /// macOS GPUI drew 33px, which is why `platform/macos/emoji.rs` exists. CI runners have no
    /// Segoe UI Emoji and rasterize nothing headless, so this runs on a PC:
    /// `cargo test -- --ignored gpui_draws_emoji`.
    #[test]
    #[ignore = "needs a Windows desktop with Segoe UI Emoji"]
    fn gpui_draws_emoji_at_the_size_chrome_does() {
        let ts = gpui_platform::current_platform(true).text_system();
        let font_id = ts.font_id(&gpui::font("Segoe UI Emoji")).unwrap();
        let glyph_id = ts.glyph_for_char(font_id, '🙂').unwrap();
        let params = gpui::RenderGlyphParams {
            font_id,
            glyph_id,
            font_size: gpui::px(14.0),
            subpixel_variant: Default::default(),
            scale_factor: 2.0,
            is_emoji: true,
            subpixel_rendering: false,
            dilation: 0,
        };
        let bounds = ts.glyph_raster_bounds(&params).unwrap();
        let (size, bytes) = ts.rasterize_glyph(&params, bounds).unwrap();
        let (w, h) = (size.width.0 as usize, size.height.0 as usize);
        let ink = (0..w).filter(|&x| (0..h).any(|y| bytes[(y * w + x) * 4 + 3] > 40)).count();
        assert!((22..=29).contains(&ink), "the face is {ink} device pixels wide; Chrome draws 26");
    }

    /// GPUI draws no frames while the window is minimized, which is when toasts and the badge
    /// matter most, so queuing wakes a task instead of waiting for the next frame.
    #[test]
    fn queuing_wakes_the_task_without_a_frame() {
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        WAKE.with(|w| *w.borrow_mut() = Some(tx));
        post_notification("dm", "Ana", "hi");
        assert_eq!(rx.try_next().ok().flatten(), Some(()));
        WAKE.with(|w| *w.borrow_mut() = None);
        QUEUE.with(|q| q.borrow_mut().clear());
    }

    /// The taskbar refuses overlays until the window's button exists, so the badge stays
    /// wanted until it has been applied.
    #[test]
    fn a_badge_waits_until_the_taskbar_takes_it() {
        HWND_SEEN.with(|h| h.set(None));
        BADGE_WANTED.with(|b| *b.borrow_mut() = Some(Some("3".into())));
        apply_badge();
        assert_eq!(BADGE_WANTED.with(|b| b.borrow().clone()), Some(Some("3".into())), "no window yet: still wanted");
        BADGE_WANTED.with(|b| *b.borrow_mut() = None);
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
