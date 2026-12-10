# Windows, step 2: native parts — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** On Windows, notifications show as toasts that bring the window forward when clicked, the taskbar icon shows the unread count, pasting HTML from Chrome or Word keeps its formatting, and emoji are drawn at the right size.

**Architecture:** Toasts go through GPUI's own Windows notifications (`App::show_system_notification`, `dismiss_system_notification`, `on_system_notification_response`, `set_app_identity`), which already handle the AppUserModelID and Windows' threading rules. Those calls need the app context, so `platform/windows.rs` queues requests and the window serves them each frame through a new `platform::serve(window, cx)`, as it already serves the clipboard. The badge is a taskbar overlay icon (`ITaskbarList3::SetOverlayIcon`) drawn with GDI. HTML paste reads the clipboard's `HTML Format` and slices it with an OS-neutral parser.

**Tech Stack:** Rust; GPUI `gpui-pre` 0.3.16; `windows` 0.62 (already in `Cargo.lock` through GPUI) replacing `windows-sys` in hui; `raw-window-handle` 0.6.

**Spec:** `design/2026-12-10-windows.md` (step 2 of "Steps").

## Global Constraints

- Windows 10 and 11 on x64; macOS behaviour and tests unchanged.
- No `#[cfg(target_os)]` outside `src/platform/` (the guard test enforces it).
- No GPUI fork or `[patch]`.
- **Ruling (rich text):** the spec's exit says "bold text pastes into Word with its formatting". hui puts only plain text on the clipboard on macOS too; what macOS does is *read* HTML on paste. Step 2 matches macOS: paste from Chrome or Word into hui keeps formatting. Writing HTML to the clipboard is new on both OSes and is not in this step. Cost if wrong: copying out of hui stays plain text on both OSes.
- **Ruling (permission):** GPUI cannot ask Windows whether toasts are allowed and drops them silently when they are off, so `Notification.requestPermission()` answers `"granted"` on Windows, as `hui run` does on macOS. Cost if wrong: a page believes a toast showed when the user has turned toasts off.
- The AppUserModelID is `dev.hui.` plus the page's storage key with anything but ASCII letters, digits and `.`/`-` replaced by `-`, cut to 128 characters; the name is the page title, else `hui`.
- Commits: author `Loki <tcper@163.com>`, ending `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. Two notifications with the same tag: the second replaces the first (GPUI replaces by tag); `close()` removes it. Covered by the queue test in Task 1; the visible result is checked on a PC.
2. A badge label longer than two characters (`"100"`): the icon shows `99+`, never clipped digits (Task 2 test).
3. `setAppBadge()` before the window exists, or after it closed: queued, applied when a window serves the queue, never a crash (Task 2: `serve` skips when there is no HWND).
4. CF_HTML from Word with CRLF line ends and non-ASCII text (`café`): offsets are byte offsets into UTF-8, so the slice is exact (Task 3 test).
5. A clipboard with only plain text: `clipboard_html()` is `None` and paste falls back to text (Task 3 test of the parser on a string without the header).

---

### Task 1: Toasts through GPUI

**Files:**
- Modify: `src/platform/mod.rs` (doc), `src/platform/macos/mod.rs`, `src/platform/windows.rs`, `src/lib.rs` (`open`, `View::render`), `src/dom.rs` (`Page` keeps its storage key)

**Interfaces:**
- Produces, on both OSes:
  - `pub fn start(cx: &mut gpui::App, id: &str, name: &str)` — macOS: nothing. Windows: `cx.set_app_identity(id, name)` and `cx.on_system_notification_response(|r, cx| { crate::notify::tell(r.tag.to_string(), "click"); cx.activate(true); })`.
  - `pub fn serve(window: &mut gpui::Window, cx: &mut gpui::App)` — macOS: nothing. Windows: drains the queue (below), calling `cx.show_system_notification(SystemNotification { tag, title, body, actions: vec![] })` or `cx.dismiss_system_notification(&tag).detach()`, and applies a queued badge (Task 2).
  - `pub fn app_id(storage_key: &str) -> String` in `src/platform/mod.rs` (OS-neutral; rule in Global Constraints).
- Windows internals: `enum Request { Show { tag: String, title: String, body: String }, Dismiss(String), Badge(Option<String>) }` in a `thread_local! { static QUEUE: RefCell<Vec<Request>> }`; `post_notification` / `close_notification` / `set_badge` push to it. `request_notification_permission` tells `"granted"`.
- `Page` gains `pub storage_key: String`; `open` calls `platform::start(cx, &platform::app_id(&page.storage_key), &title)` before opening the window; `View::render` calls `platform::serve(window, cx)` next to `serve_clipboard`.

- [ ] **Step 1: Write the failing tests**

In `src/platform/mod.rs` tests (run on both OSes):

```rust
#[test]
fn app_ids_are_safe_for_windows() {
    assert_eq!(app_id("hui-test-chat"), "dev.hui.hui-test-chat");
    assert_eq!(app_id("dev.hui.my notes/ü"), "dev.hui.dev.hui.my-notes--");
    assert_eq!(app_id(&"x".repeat(300)).len(), 128);
}
```

In `src/platform/windows.rs` tests (Windows CI), replacing `notifications_are_denied_until_windows_can_show_them`:

```rust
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
    assert_eq!(queued, vec![
        Request::Show { tag: "dm".into(), title: "Ana".into(), body: "hi".into() },
        Request::Show { tag: "dm".into(), title: "Ana".into(), body: "hi again".into() },
        Request::Dismiss("dm".into()),
    ]);
}
```

- [ ] **Step 2: Run on macOS** — `cargo test --lib app_ids_are_safe` → FAIL (no `app_id`).
- [ ] **Step 3: Implement** as in Interfaces. `Request` derives `Debug, PartialEq`.
- [ ] **Step 4: Run** `cargo test --locked && cargo clippy --all-targets` on macOS → green, no new warnings.
- [ ] **Step 5: Commit** — `Windows: notifications as toasts through GPUI`

### Task 2: The taskbar badge

**Files:**
- Modify: `src/platform/windows.rs`, `Cargo.toml` (`windows` 0.62 with `Win32_Foundation`, `Win32_Graphics_Gdi`, `Win32_System_Com`, `Win32_UI_Shell`, `Win32_UI_WindowsAndMessaging`, `Win32_System_DataExchange`, `Win32_System_Memory`; `raw-window-handle = "0.6"`; drop `windows-sys` and move `open_url` to `windows`)

**Interfaces:**
- Consumes: `Request::Badge`, `serve` from Task 1.
- Produces (Windows): `fn badge_text(label: &str) -> String` (`"•"` → `""` meaning a plain dot; one or two characters kept; longer → `"99+"`); `fn badge_icon(text: &str) -> Option<HICON>` drawing a 32×32 red (`#E01E5A`) circle with white bold `Segoe UI` text centred, through a 32-bit DIB section and `CreateIconIndirect`; in `serve`, the HWND comes from `window.window_handle()` (`RawWindowHandle::Win32`), and `ITaskbarList3` (`CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)`, `HrInit`) gets `SetOverlayIcon(hwnd, icon, "<n> unread")`, or a null icon for `None`. The previous icon is destroyed after it is replaced.

- [ ] **Step 1: Write the failing tests** (Windows CI)

```rust
#[test]
fn badge_text_fits_the_icon() {
    assert_eq!(badge_text("3"), "3");
    assert_eq!(badge_text("42"), "42");
    assert_eq!(badge_text("100"), "99+");
    assert_eq!(badge_text("•"), "");
}

#[test]
fn a_badge_icon_is_a_red_dot_with_white_text() {
    let pixels = badge_pixels("7").expect("drawn");
    let at = |x: usize, y: usize| &pixels[(y * 32 + x) * 4..][..4];
    assert_eq!(at(4, 16)[..3], [0x5A, 0x1E, 0xE0], "red near the edge (BGRA)");
    assert!((10..22).any(|x| at(x, 16)[..3] == [0xFF, 0xFF, 0xFF]), "white text across the middle");
    assert_eq!(at(0, 0)[3], 0, "transparent corner");
}
```

`badge_pixels(text) -> Option<Vec<u8>>` is the drawing half of `badge_icon` (BGRA, 32×32), split out so the test reads pixels.

- [ ] **Step 2: Push and read Windows CI** — expect FAIL (functions missing).
- [ ] **Step 3: Implement** as in Interfaces.
- [ ] **Step 4: Push** — Windows, macOS and frontend jobs green.
- [ ] **Step 5: Commit** — `Windows: unread count on the taskbar icon`

### Task 3: HTML paste

**Files:**
- Modify: `src/platform/mod.rs` (parser and its tests), `src/platform/windows.rs` (`clipboard_html`)

**Interfaces:**
- Produces: `pub fn cf_html(raw: &[u8]) -> Option<String>` in `src/platform/mod.rs` — reads the `StartHTML:` and `EndHTML:` byte offsets from the header and returns that UTF-8 slice; `None` without a header or with offsets out of range. Windows `clipboard_html()`: `OpenClipboard`, `RegisterClipboardFormatW("HTML Format")`, `GetClipboardData`, `GlobalLock`/`GlobalSize`, bytes up to the first NUL, `cf_html`, `CloseClipboard` on every path.

- [ ] **Step 1: Write the failing test** (both OSes)

```rust
#[test]
fn cf_html_slices_the_document_by_byte_offsets() {
    let doc = "<html><body><!--StartFragment--><b>café</b><!--EndFragment--></body></html>";
    let header = |start: usize, end: usize| format!("Version:0.9\r\nStartHTML:{start:010}\r\nEndHTML:{end:010}\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n");
    let len = header(0, 0).len();
    let raw = format!("{}{doc}", header(len, len + doc.len()));
    assert_eq!(cf_html(raw.as_bytes()).as_deref(), Some(doc));
    assert_eq!(cf_html(b"just text"), None);
    assert_eq!(cf_html(format!("{}{doc}", header(len, len + doc.len() + 50)).as_bytes()), None);
}
```

- [ ] **Step 2: Run on macOS** → FAIL (no `cf_html`).
- [ ] **Step 3: Implement**; **Step 4:** macOS suite and Windows CI green; **Step 5: Commit** — `Windows: paste keeps HTML formatting`

### Task 4: Emoji size under DirectWrite

**Files:**
- Modify: `src/platform/windows.rs` (test; a fix only if it fails)

- [ ] **Step 1: Write the test** (Windows CI): through `gpui_platform::current_platform(true).text_system()`, look up `Segoe UI Emoji`, the glyph for 🙂, and its `raster_bounds` at font size 14 and scale 2. Assert the width is at most 30 device pixels (28 plus GPUI's 1px dilation on each side) — the size Chrome draws — so a too-large emoji like macOS's 33px fails.
- [ ] **Step 2: Push and read CI.** If it passes, DirectWrite draws emoji at the right size and no code changes; commit the test. If it fails, rasterize colour glyphs with DirectWrite at device size in `rasterize_emoji` (mirroring `platform/macos/emoji.rs`) and return their names from `color_font_name`, until it passes.
- [ ] **Step 3: Commit** — `Windows: check emoji size` (plus the fix if one was needed).

### Task 5: Docs

- [ ] README "Status": notifications, the taskbar badge and HTML paste work on Windows (not yet tried on a PC); `hui bundle` is still macOS only. Changelog lines under "Unreleased". Commit `README: Windows step 2`.

Deferred to the PC check (no Windows PC now): a toast appears and clicking it focuses the window; the badge is legible at 100% and 150% scaling; pasting from Word keeps bold and lists.
