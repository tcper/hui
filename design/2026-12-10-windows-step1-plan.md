# Windows, step 1: builds and runs — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** hui and `examples/chat` build and pass their tests on Windows x64, with every macOS-only call behind one `platform` module.

**Architecture:** A new `src/platform/` module has one folder or file per OS and re-exports the current OS's functions under the same names. Today's macOS code moves into `platform/macos/` unchanged; `platform/windows.rs` holds the Windows versions, which in this step are real for fonts, links, storage and `navigator.platform`, and stubs for notifications, the badge, HTML clipboard and emoji (step 2). Nothing outside `src/platform/` names an OS.

**Tech Stack:** Rust, GPUI `gpui-pre` 0.3.16 (Windows backend), `objc2-*` 0.3 (macOS only), `windows-sys` 0.61 (Windows only, already in `Cargo.lock`), GitHub Actions `windows-latest`.

**Spec:** `design/2026-12-10-windows.md` (step 1 of "Steps").

## Global Constraints

- Windows 10 and 11 on x64 only (`x86_64-pc-windows-msvc`).
- GPUI stays the published `gpui-pre` 0.3.16; no `[patch]`.
- macOS gets no worse: the macOS suite (`cargo test --locked`) and `cargo test --features screenshot --test visual` stay green with unchanged numbers.
- No `#[cfg(target_os)]` outside `src/platform/` and `Cargo.toml` (anti-goal in the spec). `#[cfg(test)]` is fine anywhere.
- Storage on Windows is `%APPDATA%\hui\storage`; macOS keeps `~/.hui/storage`.
- Fonts on Windows: `system-ui` → `Segoe UI`; `monospace` → `Consolas`. **Ruling:** the spec says "Cascadia Mono (fall back to Consolas)"; Chrome on Windows draws `monospace` in Consolas and Windows 10 ships without Cascadia Mono, so Consolas alone matches Chrome on every target. Cost if wrong: code looks slightly different from Windows Terminal, not from Chrome.
- `navigator.platform` is `"MacIntel"` on macOS and `"Win32"` on Windows; `navigator.userAgentData.platform` is `"macOS"` / `"Windows"`.
- Commits: author `Loki <tcper@163.com>`, ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. Paths with backslashes and drive letters (`C:\Users\me\app\index.html`, a picked file `C:\Users\me\Desktop\a.pdf`): app files load, the picked-file allowlist matches the same path the picker returned, and uploads stream from it. Covered by the existing upload and chat tests running on Windows CI (Task 3); a failure there is a real bug to fix, not a test to gate.
2. `hui bundle` run on Windows: it must fail with a clear message, not write a useless `.app` folder (Task 2 adds the check).
3. `APPDATA` unset (a service account): storage falls back to `%USERPROFILE%\.hui\storage` rather than losing data silently (Task 2 test).
4. A link with `&` or spaces (`https://example.com/a?b=1&c=2`) opens whole: `ShellExecuteW` gets the URL as one argument, never through `cmd /c start` (Task 2).
5. Notification permission on Windows before step 2: pages see `"denied"`, so they don't believe a mention was shown (Task 2 test).

---

### Task 1: The `platform` module, macOS moved into it

A pure move: macOS behaves exactly as before.

**Files:**
- Create: `src/platform/mod.rs`, `src/platform/macos/mod.rs`, `src/platform/macos/notify.rs`
- Move: `src/emoji.rs` → `src/platform/macos/emoji.rs`
- Modify: `src/notify.rs` (keeps `connect`, `tell`, the `#[cfg(test)]` `POSTED`/`BADGE` hooks; native code leaves), `src/lib.rs` (`mod emoji` → `mod platform`; `pasteboard_html` body), `src/dom.rs` (`storage_path`, `openExternal`), `src/render.rs` (`family`, `font_family`, `color_font`, `emoji`), `Cargo.toml`

**Interfaces:**
- Produces, in `src/platform/mod.rs`:
  - `pub struct EmojiRaster { pub width: u32, pub height: u32, pub bgra: Vec<u8>, pub left: f32, pub top: f32 }` (today's `emoji::Raster`, moved here because both OSes return it)
  - `#[cfg(target_os = "macos")] mod macos; #[cfg(target_os = "macos")] pub use macos::*;` and the same for `windows` (Task 2)
- Produces, from each OS module (same names, same signatures):
  - `pub const SYSTEM_UI_FONT: &str` — macOS `".SystemUIFont"`
  - `pub const MONOSPACE_FONT: &str` — macOS `"Menlo"`
  - `pub const NAVIGATOR_PLATFORM: (&str, &str)` — macOS `("MacIntel", "macOS")`
  - `pub const CAN_BUNDLE: bool` — macOS `true`
  - `pub fn storage_dir() -> Option<PathBuf>` — macOS `~/.hui/storage`
  - `pub fn open_url(url: &str)` — macOS spawns `open <url>`
  - `pub fn clipboard_html() -> Option<String>` — today's `pasteboard_html` body
  - `pub fn request_notification_permission()`, `pub fn post_notification(id: &str, title: &str, body: &str)`, `pub fn close_notification(id: &str)`, `pub fn set_badge(label: Option<&str>)` — today's native parts of `notify.rs`; they report back through `crate::notify::tell(id: String, what: &'static str)`, which becomes `pub(crate)`
  - `pub fn color_font_name(data: &[u8], index: u32) -> Option<String>`, `pub fn rasterize_emoji(font: &str, glyph: u16, size: f32) -> Option<EmojiRaster>`
- `src/notify.rs` keeps its public functions (`connect`, `request_permission`, `post`, `close`, `set_badge`) with today's signatures. Each records the test hook, returns early under `cfg!(test)` (granting permission, as today), and otherwise calls the platform function.

- [ ] **Step 1: Add a guard test that no code outside `src/platform/` names an OS**

In `src/lib.rs` tests:

```rust
#[test]
fn only_the_platform_module_names_an_operating_system() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut offenders = vec![];
    for entry in std::fs::read_dir(&src).unwrap().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            if ["objc2", "target_os", "NSPasteboard", "CoreText", "windows_sys"].iter().any(|w| text.contains(w)) {
                offenders.push(path.file_name().unwrap().to_string_lossy().to_string());
            }
        }
    }
    assert!(offenders.is_empty(), "OS-specific code outside src/platform: {offenders:?}");
}
```

(It reads only the top level of `src/`, so `src/platform/**` and `src/dom/*` test files are outside its scan; `src/dom/*.rs` contain no OS code.)

- [ ] **Step 2: Run it to see it fail**

Run: `cargo test --lib only_the_platform_module`
Expected: FAIL listing `emoji.rs`, `lib.rs`, `notify.rs` (and this test's own `lib.rs` — the word list must not match itself: build the words with `concat!("obj", "c2")` etc. so the test file stays clean).

- [ ] **Step 3: Move the code**

Move as described in Interfaces. `render.rs` uses `crate::platform::{SYSTEM_UI_FONT, MONOSPACE_FONT, color_font_name, rasterize_emoji}`; `dom.rs` uses `platform::storage_dir()` (file name stays `{safe}.json`) and `platform::open_url` (keep the `http(s)`/`mailto:` check and the `cfg!(test)` skip in `dom.rs`); `lib.rs`'s paste path calls `platform::clipboard_html()`. The emoji unit test moves with `emoji.rs`.

`Cargo.toml`: move `objc2`, `objc2-foundation`, `objc2-app-kit`, `objc2-user-notifications`, `block2`, `objc2-core-foundation`, `objc2-core-graphics`, `objc2-core-text` under `[target.'cfg(target_os = "macos")'.dependencies]`.

- [ ] **Step 4: Run the macOS suite and the visual tests**

Run: `cargo test --locked && cargo test --features screenshot --test visual && cargo clippy --all-targets --features screenshot`
Expected: all pass, the guard test included; visual numbers identical to `main` (emoji 0.00%); no new clippy warnings.

- [ ] **Step 5: Commit** — `Platform module: move macOS-only code into src/platform/macos`

### Task 2: `platform/windows.rs`, `navigator.platform`, and the bundle guard

**Files:**
- Create: `src/platform/windows.rs`
- Modify: `src/platform/mod.rs`, `src/prelude.js` (navigator), `src/dom.rs` (pass the platform strings to the prelude), `src/lib.rs` (`bundle` checks `CAN_BUNDLE`), `examples/chat/ui/app.js` (shortcut titles), `Cargo.toml`

**Interfaces:**
- Consumes: every name in Task 1's "Produces".
- Produces (Windows values): `SYSTEM_UI_FONT = "Segoe UI"`, `MONOSPACE_FONT = "Consolas"`, `NAVIGATOR_PLATFORM = ("Win32", "Windows")`, `CAN_BUNDLE = false`; `storage_dir()` = `%APPDATA%\hui\storage`, else `%USERPROFILE%\.hui\storage`; `open_url` = `ShellExecuteW(null, "open", url, null, null, SW_SHOWNORMAL)`; `request_notification_permission()` = `crate::notify::tell(String::new(), "denied")`; `post_notification`, `close_notification`, `set_badge`, `clipboard_html`, `color_font_name`, `rasterize_emoji` = no-op / `None` (step 2 fills them).
- `Cargo.toml`: `[target.'cfg(target_os = "windows")'.dependencies] windows-sys = { version = "0.61", features = ["Win32_Foundation", "Win32_UI_Shell", "Win32_UI_WindowsAndMessaging"] }`.

- [ ] **Step 1: Write the failing tests**

In `src/dom.rs` tests (runs on both OSes):

```rust
#[test]
fn navigator_names_the_platform() {
    let page = Page::load("<p></p>", Files::Embedded(vec![]), "test").unwrap();
    let (platform, ua) = crate::platform::NAVIGATOR_PLATFORM;
    assert_eq!(js(&page, "navigator.platform"), platform);
    assert_eq!(js(&page, "navigator.userAgentData.platform"), ua);
    assert_eq!(js(&page, "navigator.userAgentData.mobile"), "false");
}
```

In `src/lib.rs` tests:

```rust
#[test]
fn bundling_is_refused_where_the_platform_cannot_bundle() {
    let dir = std::env::temp_dir().join(format!("hui-bundle-guard-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), "<title>T</title>").unwrap();
    let result = super::bundle(&dir, &dir);
    if crate::platform::CAN_BUNDLE {
        assert!(result.is_ok());
    } else {
        assert_eq!(result.unwrap_err(), "hui bundle makes macOS apps for now; Windows bundles come in a later release.");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
```

In `src/platform/windows.rs` (Windows only, `#[cfg(test)] mod tests`):

```rust
#[test]
fn storage_lives_in_appdata_and_falls_back_to_the_profile() {
    // SAFETY: tests in this module don't run in parallel with other env readers of these keys.
    unsafe { std::env::set_var("APPDATA", r"C:\Users\me\AppData\Roaming") };
    assert_eq!(storage_dir().unwrap(), std::path::PathBuf::from(r"C:\Users\me\AppData\Roaming\hui\storage"));
    unsafe { std::env::remove_var("APPDATA"); std::env::set_var("USERPROFILE", r"C:\Users\me") };
    assert_eq!(storage_dir().unwrap(), std::path::PathBuf::from(r"C:\Users\me\.hui\storage"));
}

#[test]
fn notifications_are_denied_until_windows_can_show_them() {
    let (tx, rx) = std::sync::mpsc::channel();
    crate::notify::connect(tx, None);
    request_notification_permission();
    assert!(matches!(rx.try_recv(), Ok(crate::dom::Inbound::Notification { what: "denied", .. })));
}
```

- [ ] **Step 2: Run on macOS to see the shared tests fail**

Run: `cargo test --lib navigator_names_the_platform bundling_is_refused`
Expected: `navigator_names_the_platform` FAILS (`navigator.platform` is `""` today); `bundling_is_refused` passes on macOS (it guards Windows; it is proven on Windows CI in Task 3).

- [ ] **Step 3: Implement**

`prelude.js` reads the two strings from the host object `dom.rs` already passes (add `H.platform = [platform, ua]` beside the other host values) and sets `navigator.platform` and `navigator.userAgentData = { platform, mobile: false, brands: [] }`. `bundle` returns the exact error above first thing when `!platform::CAN_BUNDLE`. `examples/chat/ui/app.js`: at start, if `navigator.platform.startsWith("Win")`, replace `Cmd+` with `Ctrl+` in every `#toolbar button` title.

- [ ] **Step 4: Run the macOS suite**

Run: `cargo test --locked && cargo clippy --all-targets`
Expected: all pass, no new warnings. (`windows.rs` is not compiled on macOS; Task 3 compiles it.)

- [ ] **Step 5: Commit** — `Windows platform: fonts, links, storage, navigator.platform; refuse hui bundle`

### Task 3: Windows CI, and fixes it finds

**Files:**
- Modify: `.github/workflows/ci.yml`
- Modify: whatever the Windows run shows broken (expected: path handling in `src/files.rs` / `src/dom.rs`, tests that assume `/`)

- [ ] **Step 1: Add the job**

```yaml
  windows:
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2
      - run: cargo test --locked
```

- [ ] **Step 2: Push the branch and read the run**

Run: `git push -u origin windows-step1` (ssh remote `github-personal`), then `GH_CONFIG_DIR=~/.config/gh-tcper gh run watch --repo tcper/hui --exit-status $(GH_CONFIG_DIR=~/.config/gh-tcper gh run list --repo tcper/hui --branch windows-step1 --workflow CI --limit 1 --json databaseId -q '.[0].databaseId')`
Expected: the first run may fail to compile or fail tests. Each failure is fixed at its cause, with a test that fails first where the cause is hui's logic (paths: a unit test with a `C:\...` path in `src/files.rs` tests). A test may be gated to macOS only if it exercises macOS-only behavior (the emoji raster test already lives in `platform/macos`). Never gate a test to make Windows pass.

- [ ] **Step 3: Repeat until the `windows` job and both macOS jobs are green**

Expected: `test`, `frontend` and `windows` jobs all pass on the same commit.

- [ ] **Step 4: Commit each fix as it lands**, then a last commit: README "Status" says Windows x64 builds and runs from source; changelog line under "Unreleased".

### Task 4: Check on the user's Windows PC

- [ ] **Step 1: The user runs, on Windows 11 x64 with Rust and Visual Studio Build Tools:**

```
git clone https://github.com/tcper/hui && cd hui && git switch windows-step1
cargo run --release --example chat
```

- [ ] **Step 2: Exit check, with the user:** the window opens; typing (including an input method if they use one), Ctrl+B, Ctrl+A in the link field, scrolling the message list (scrollbar shows), attaching and sending a file, and clicking a link (opens the browser) all work. Text and emoji look like Chrome on the same PC. Anything wrong becomes a failing test and a fix before merge, or a step 2 item if it is a native part.
