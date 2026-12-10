//! Write desktop apps in HTML, CSS and JavaScript, drawn natively by [GPUI](https://www.gpui.rs).
//!
//! hui is not a WebView. It parses the page with [Blitz](https://github.com/DioxusLabs/blitz),
//! which computes the CSS cascade with Stylo (Firefox's style engine) and the layout with
//! Taffy and parley. GPUI draws the result. Scripts run in an embedded
//! [QuickJS](https://bellard.org/quickjs/) engine with a DOM API.
//!
//! # Quick start
//!
//! The crate is `hui-rs` on crates.io and is imported as `hui`:
//!
//! ```sh
//! cargo add hui-rs
//! ```
//!
//! Embed the UI in your binary with [`App`]:
//!
//! ```no_run
//! hui::App::new(r#"
//!     <title>Greeter</title>
//!     <style>
//!       body { font-family: system-ui; padding: 24px; }
//!       button { padding: 6px 14px; border-radius: 6px; }
//!     </style>
//!     <h1 id="greeting">Hello</h1>
//!     <button id="wave">Wave</button>
//!     <script src="main.js"></script>
//! "#)
//! .file("main.js", r#"
//!     document.getElementById("wave").addEventListener("click", () => {
//!       document.getElementById("greeting").textContent = "Hello, hui!";
//!     });
//! "#)
//! .run();
//! ```
//!
//! In a real app, keep the files next to your source and use `include_str!`:
//!
//! ```ignore
//! hui::App::new(include_str!("ui/index.html"))
//!     .file("main.js", include_str!("ui/main.js"))
//!     .run();
//! ```
//!
//! Or load a project folder at runtime with [`run`], scaffold one with [`create`], and turn a
//! built front end into a double-clickable macOS app with [`bundle`].
//! The `hui` command does both: `cargo install hui-rs`, then `hui create myapp` and
//! `hui run myapp`. While you work on it, `hui dev myapp` ([`dev`]) reloads the app whenever
//! a file changes, and F12 opens an element inspector.
//!
//! # Page lifecycle
//!
//! 1. The HTML is parsed and its `<style>` elements are applied.
//! 2. The `<title>` becomes the window title.
//! 3. Scripts run once, in document order: `<script src="...">` and inline `<script>`.
//! 4. The page is laid out and drawn. After every input event, styles and layout are
//!    updated and the page is drawn again.
//!
//! A script error does not close the app. It is printed to stderr and shown in a red bar at
//! the bottom of the window.
//!
//! # CSS
//!
//! Selectors, the cascade, inheritance, custom properties, `calc()`, units, media queries,
//! block, inline, flex and grid layout, and absolute positioning all come from Blitz and
//! behave as in a browser.
//!
//! Drawn: backgrounds, linear and radial gradients, borders, `border-radius` (elliptical
//! too), `box-shadow`, `outline`, `opacity`, `overflow` clipping and scrolling, `z-index`,
//! `position: fixed`, `<img>` with `object-fit`, `background-image: url()`, list markers,
//! and text with its font, weight, style, decorations and shadow. `transition` and
//! `@keyframes` animations run, sampled at the real clock every frame.
//!
//! Transforms: `translate` is exact. `rotate` and `scale` turn and scale a box's background
//! color and borders (enough for a CSS spinner), but its text, images and children only
//! move with it. A diagonal linear gradient keeps only its first and last stops. Not drawn
//! yet: filters, `clip-path` and masks.
//!
//! # JavaScript
//!
//! Scripts run in QuickJS (ES2023). The DOM API covers what apps use most:
//!
//! | Area | API |
//! |---|---|
//! | Finding | `getElementById`, `querySelector`, `querySelectorAll`, `closest`, `matches`, `getElementsByTagName`, `getElementsByClassName` |
//! | Tree | `createElement`, `createTextNode`, `createDocumentFragment`, `appendChild`, `insertBefore`, `removeChild`, `replaceChild`, `append`, `prepend`, `before`, `after`, `remove`, `replaceWith`, `cloneNode` |
//! | Navigation | `parentNode`, `children`, `childNodes`, `firstChild`, `nextSibling`, `nextElementSibling`, and the rest |
//! | Content | `textContent`, `innerHTML`, `outerHTML`, `insertAdjacentHTML` |
//! | Attributes | `getAttribute`, `setAttribute`, `removeAttribute`, `toggleAttribute`, `id`, `className`, `classList`, `dataset` |
//! | Style | `el.style.*`, `style.setProperty`, `getComputedStyle` |
//! | Forms | `value`, `checked`, `focus()`, `blur()`, `form`, `elements`, `requestSubmit()`, `reset()`, `FormData`, `options`, `selectedIndex`, `new Option()`, `label.control` |
//! | Layout | `getBoundingClientRect`, `offsetWidth`, `offsetHeight`, `clientWidth`, `clientHeight`, `ResizeObserver`, `IntersectionObserver` |
//! | Scrolling | `scrollTop`, `scrollLeft`, `scrollHeight`, `scrollWidth`, `scrollTo`, `scrollBy`, `scrollIntoView`, `window.scrollY`, `scroll` events |
//! | Network | `fetch`, `XMLHttpRequest`, `WebSocket`, `EventSource` |
//! | Clipboard and files | `navigator.clipboard.readText`/`writeText`, `paste` events with `clipboardData` (text and images), dropped files in `dataTransfer.files`, `<input type="file">` |
//! | System | `Notification`, `navigator.setAppBadge`/`clearAppBadge`, `hui.invoke` |
//! | Text | `Range.getClientRects`, `document.caretPositionFromPoint`, `<hui-composer>` (a Slack-style message composer: `value`, `markdown`, `toggle`, `setBlock`, `complete`, and `submit`, `trigger` and `formatchange` events) |
//! | Events | `addEventListener` with `capture` and `once`, `removeEventListener`, `dispatchEvent`, `preventDefault`, `stopPropagation`, inline `on*` attributes |
//!
//! Events follow the DOM order: capture from the document down, the target, then bubbling
//! up. Clicks follow the browser's activation order: checkboxes and radios flip first, then
//! listeners run, then the default action (submit, reset, label, select), unless prevented.
//! A `submit` event is sent for submit buttons and Enter in a text field; hui never
//! navigates away. `<select>` opens a popup list, and IME input works in text fields. Mouse, pointer, click, double-click, keyboard, `input`, `change` (checkboxes and
//! radios), focus and blur events are sent. Typing into `<input>` and `<textarea>` works.
//!
//! # Web APIs
//!
//! | Area | API |
//! |---|---|
//! | Event loop | `setTimeout`, `setInterval`, `requestAnimationFrame`, `queueMicrotask`, `requestIdleCallback`, `MessageChannel`, promises |
//! | Loading | `<script type="module">` with relative `import`, `defer`, `<link rel="stylesheet">`, `DOMContentLoaded`, `load` |
//! | Network | `fetch` for app files (`fetch("data.json")`) and `http(s)` URLs, with string, `URLSearchParams`, `Blob`/`File`, `ArrayBuffer` and `FormData` (multipart) bodies, and `text()`, `json()`, `arrayBuffer()`, `bytes()` and `blob()` responses; `XMLHttpRequest` with upload progress; `Response`, `Headers`; `<img>` from `http(s)` URLs |
//! | Storage | `localStorage` (saved under `~/.hui/storage`), `sessionStorage` |
//! | Navigation | `location.hash` with `hashchange`, `history.pushState`, `popstate`, `URL`, `URLSearchParams` |
//! | Files | `<input type="file">` opens the system file picker; `input.files`, `File`, `Blob` (`text()`, `arrayBuffer()`, `bytes()`, `slice()`), and files in `FormData`. Scripts can read and upload only the files the user picked; an upload streams a picked file from disk. |
//! | Other | `performance.now`, `TextEncoder`, `TextDecoder`, `atob`, `btoa`, `structuredClone`, `matchMedia`, `navigator` |
//!
//! Files are served from the app root as `hui://app/`, so `/assets/x.js` and `./x.js` both
//! work. Imports must be relative or root paths; bare imports such as `import "react"`
//! need a bundler, as in a browser. Builds from Vite and similar tools load as they are.
//!
//! The browser builds of Preact, Vue 3 and React 18 run unchanged: see `examples/frameworks`
//! in the repository.
//!
//! # Calling Rust from JavaScript
//!
//! Register Rust functions with [`App::command`], and call them from the page with
//! `hui.invoke`. Send events the other way with an [`Emitter`] and `hui.on`:
//!
//! ```no_run
//! let app = hui::App::dir("ui");
//! let events = app.emitter();
//! app.command("greet", |name: String| format!("Hello, {name}!"))
//!     .command("read", |path: String| std::fs::read_to_string(path))
//!     .command("work", move |steps: u32| {
//!         for done in 1..=steps {
//!             events.emit("progress", (done, steps));
//!         }
//!         "done"
//!     })
//!     .run();
//! ```
//!
//! ```js
//! const text = await hui.invoke("greet", "Ada");          // "Hello, Ada!"
//! const off = hui.on("progress", ([done, of]) => render(done, of));
//! try { await hui.invoke("read", "missing.txt"); } catch (e) { e.message }  // the io error
//! ```
//!
//! Arguments and results travel as JSON through serde. Each call runs on its own thread
//! and the promise settles when it returns, so slow work never blocks the window. See
//! `examples/native` in the repository: `cargo run --example native`.
//!
//! # Platforms
//!
//! hui is tested on macOS. GPUI also supports Linux and Windows, but hui has not been tested
//! there yet.
//!
//! [`run`] and [`App::run`] start the GPUI event loop and block until the window is closed,
//! which quits the app. Call them from `main`, on the main thread.

#![warn(missing_docs)]

mod dom;
mod files;
mod geometry;
mod notify;
mod platform;
mod render;
mod socket;

use blitz_traits::events::{
    BlitzImeEvent, BlitzKeyEvent, BlitzPointerEvent, BlitzPointerId, BlitzWheelDelta, BlitzWheelEvent, KeyState,
    MouseEventButton, MouseEventButtons,
    PointerCoords, PointerDetails, UiEvent,
};
use dom::{Bridge, Page};
use std::rc::Rc;
use files::Files;
use std::time::{Duration, Instant, SystemTime};
use gpui::{prelude::FluentBuilder, *};
use keyboard_types::{Code, Key, Location};
use std::{fs, path::{Path, PathBuf}, process::exit};

const INDEX_HTML: &str = include_str!("template/index.html");
const MAIN_JS: &str = include_str!("template/main.js");

/// Writes the starter `index.html` and `main.js` into `dir`.
///
/// `dir` is created if it is missing.
///
/// # Errors
///
/// Returns an error if `dir` exists and is not empty, or if a file cannot be written.
///
/// ```no_run
/// hui::create("myapp").unwrap();
/// hui::run("myapp");
/// ```
pub fn create(dir: impl AsRef<Path>) -> Result<(), String> {
    let dir = dir.as_ref();
    if dir.exists() && fs::read_dir(dir).map_err(|e| e.to_string())?.next().is_some() {
        return Err(format!("{} already exists and is not empty", dir.display()));
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("index.html"), INDEX_HTML).map_err(|e| e.to_string())?;
    fs::write(dir.join("main.js"), MAIN_JS).map_err(|e| e.to_string())?;
    Ok(())
}

/// Opens `dir/index.html` in a window and runs until the window closes.
///
/// `<script src>` paths resolve against `dir`. Files are read once, at startup.
///
/// If `index.html` cannot be read, the error is printed and the process exits with status 1.
///
/// ```no_run
/// hui::run("ui");
/// ```
pub fn run(dir: impl AsRef<Path>) {
    App::dir(dir).run();
}

/// Opens the app in `dir` like [`run`], and reloads it whenever a file in `dir` changes.
///
/// Script errors show at the bottom of the window. Press F12 to inspect: the element under
/// the mouse is outlined with its selector and size, and clicking it prints its box and
/// main computed styles to the terminal.
///
/// ```no_run
/// hui::dev("ui");
/// ```
pub fn dev(dir: impl AsRef<Path>) {
    App::dir(dir).dev().run();
}

fn load_dir(dir: &Path, key: Option<&str>, bridge: Rc<Bridge>) -> Result<Page, String> {
    let files = Files::Dir(dir.to_path_buf());
    let html = files.read("index.html")?;
    let key = key.map(str::to_string).unwrap_or_else(|| fs::canonicalize(dir).map(|p| p.display().to_string()).unwrap_or_default());
    Page::load_with(&html, files, &key, bridge)
}

/// Makes a macOS app bundle, `<title>.app`, in `out` from a built front end in `dir`.
///
/// The bundle holds a copy of the running `hui` binary and the files of `dir`. Opened from
/// Finder, it runs them like [`run`]. The app is named after the page's `<title>` (or the
/// folder), and takes its version from a `package.json` next to `dir`, if there is one.
/// Returns the path of the `.app`.
///
/// ```no_run
/// let app = hui::bundle("dist", ".").unwrap();   // ./My App.app
/// ```
pub fn bundle(dir: impl AsRef<Path>, out: impl AsRef<Path>) -> Result<PathBuf, String> {
    if !platform::CAN_BUNDLE {
        return Err("hui bundle makes macOS apps for now; Windows bundles come in a later release.".into());
    }
    let dir = dir.as_ref();
    let html = fs::read_to_string(dir.join("index.html")).map_err(|e| format!("{}: {e}", dir.join("index.html").display()))?;
    let title = html.split_once("<title>").and_then(|(_, rest)| rest.split_once("</title>")).map(|(t, _)| t.trim().to_string());
    let folder = fs::canonicalize(dir).ok().and_then(|d| d.file_name().map(|n| n.to_string_lossy().to_string()));
    let name: String = title
        .filter(|t| !t.is_empty())
        .or(folder)
        .unwrap_or_else(|| "App".into())
        .chars()
        .filter(|c| !matches!(c, '/' | ':' | '\\'))
        .collect();
    let id: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let id = format!("dev.hui.{}", id.trim_matches('-'));
    let version = fs::read_to_string(dir.join("../package.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|p| p["version"].as_str().map(str::to_string))
        .unwrap_or_else(|| "1.0.0".into());

    let app = out.as_ref().join(format!("{name}.app"));
    if app.exists() {
        fs::remove_dir_all(&app).map_err(|e| format!("{}: {e}", app.display()))?;
    }
    let contents = app.join("Contents");
    fs::create_dir_all(contents.join("MacOS")).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    fs::copy(&exe, contents.join("MacOS").join(&name)).map_err(|e| format!("{}: {e}", exe.display()))?;
    copy_dir(dir, &contents.join("Resources/app")).map_err(|e| e.to_string())?;
    let escape = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;");
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>{n}</string>
  <key>CFBundleDisplayName</key><string>{n}</string>
  <key>CFBundleExecutable</key><string>{n}</string>
  <key>CFBundleIdentifier</key><string>{id}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>{v}</string>
  <key>CFBundleVersion</key><string>{v}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
"#,
        n = escape(&name),
        v = escape(&version),
    );
    fs::write(contents.join("Info.plist"), plist).map_err(|e| e.to_string())?;
    // An ad-hoc signature keeps macOS from calling a downloaded copy "damaged"; best effort.
    let _ = std::process::Command::new("codesign").args(["--force", "--deep", "--sign", "-"]).arg(&app).output();
    Ok(app)
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &to.join(entry.file_name()))?;
        } else {
            fs::copy(entry.path(), to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

/// If `exe` is the binary of an app made by [`bundle`], its files and bundle identifier.
fn bundled_app(exe: &Path) -> Option<(PathBuf, String)> {
    let contents = exe.parent()?.parent()?;
    let app = contents.join("Resources/app");
    let plist = fs::read_to_string(contents.join("Info.plist")).ok()?;
    let id = plist.split_once("<key>CFBundleIdentifier</key>")?.1.split_once("<string>")?.1.split_once("</string>")?.0;
    app.join("index.html").is_file().then(|| (app, id.to_string()))
}

/// Runs the app this binary was bundled with by [`bundle`], and returns `false` when it was
/// not bundled. The `hui` command calls it when started with no arguments, as Finder does.
pub fn run_bundled() -> bool {
    let Some((dir, id)) = std::env::current_exe().ok().and_then(|exe| bundled_app(&exe)) else { return false };
    App::dir(dir).storage_key(id).run();
    true
}

/// The latest modification time of anything under `dir`, skipping hidden folders and build output.
fn newest_change(dir: &Path) -> Option<SystemTime> {
    let own = fs::metadata(dir).and_then(|m| m.modified()).ok();
    let entries = fs::read_dir(dir).ok()?.flatten().filter(|e| {
        let name = e.file_name();
        let name = name.to_string_lossy();
        !name.starts_with('.') && name != "node_modules" && name != "target"
    });
    let children = entries.filter_map(|e| {
        let m = e.metadata().ok()?;
        if m.is_dir() { newest_change(&e.path()) } else { m.modified().ok() }
    });
    children.chain(own).max()
}

/// Renders a page offscreen and returns the image, without opening a window.
///
/// `path` is a project folder (its `index.html` is used) or an `.html` file. The page runs
/// its scripts and timers until it is idle, then one frame is drawn at 2x scale, the way a
/// Retina screen draws it. Requires the `screenshot` feature.
#[cfg(feature = "screenshot")]
pub fn screenshot(path: impl AsRef<Path>, width: f32, height: f32) -> Result<image::RgbaImage, String> {
    let path = path.as_ref();
    let (dir, entry) = if path.extension().is_some_and(|e| e == "html") {
        (path.parent().unwrap_or(Path::new(".")).to_path_buf(), path.file_name().unwrap().to_string_lossy().to_string())
    } else {
        (path.to_path_buf(), "index.html".to_string())
    };
    let files = Files::Dir(dir);
    let html = files.read(&entry)?;
    let mut page = Page::load(&html, files, "screenshot")?;
    page.settle(50);
    let mut cx = gpui::HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        std::sync::Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let window = cx
        .open_window(size(px(width), px(height)), |window, cx| cx.new(|cx| View::new(page, window, cx)))
        .map_err(|e| e.to_string())?;
    cx.run_until_parked();
    cx.capture_screenshot(window.into()).map_err(|e| e.to_string())
}

/// An app: its page, the Rust commands the page can call, and how it is opened.
///
/// [`App::new`] keeps the HTML and scripts in memory, so they can be compiled into the
/// binary with `include_str!`. [`App::dir`] loads a project folder at runtime.
///
/// ```ignore
/// hui::App::new(include_str!("ui/index.html"))
///     .file("main.js", include_str!("ui/main.js"))
///     .command("greet", |name: String| format!("Hello, {name}!"))
///     .run();
/// ```
pub struct App {
    source: Source,
    dev: bool,
    storage: Option<String>,
    bridge: Bridge,
}

enum Source {
    Embedded { html: String, files: Vec<(String, String)> },
    Static(&'static include_dir::Dir<'static>),
    Dir(PathBuf),
}

/// What a command returns to JavaScript.
///
/// A plain value (a string, number, bool, `()`, `Vec`, `Option` or `serde_json::Value`)
/// resolves the `hui.invoke` promise with that value. A `Result` resolves it with the `Ok`
/// value or rejects it with an `Error` whose message is the `Err`. Return your own
/// `Serialize` types inside `Ok(...)` or [`Json`].
pub trait Reply {
    /// The value as JSON, or the error message.
    fn into_reply(self) -> Result<String, String>;
}

fn to_json(value: &impl serde::Serialize) -> Result<String, String> {
    serde_json::to_string(value).map_err(|e| e.to_string())
}

impl<T: serde::Serialize, E: std::fmt::Display> Reply for Result<T, E> {
    fn into_reply(self) -> Result<String, String> {
        self.map_err(|e| e.to_string()).and_then(|v| to_json(&v))
    }
}

macro_rules! plain_reply {
    ($($t:ty),*) => {
        $(impl Reply for $t {
            fn into_reply(self) -> Result<String, String> {
                to_json(&self)
            }
        })*
    };
}
plain_reply!(String, &'static str, bool, char, i8, i16, i32, i64, u8, u16, u32, u64, isize, usize, f32, f64, (), serde_json::Value);

impl<T: serde::Serialize> Reply for Vec<T> {
    fn into_reply(self) -> Result<String, String> {
        to_json(&self)
    }
}

impl<T: serde::Serialize> Reply for Option<T> {
    fn into_reply(self) -> Result<String, String> {
        to_json(&self)
    }
}

/// Returns any `Serialize` value from a command: `Json(my_struct)`.
pub struct Json<T>(pub T);

impl<T: serde::Serialize> Reply for Json<T> {
    fn into_reply(self) -> Result<String, String> {
        to_json(&self.0)
    }
}

/// Sends events from Rust to the page, from any thread. JavaScript receives them with
/// `hui.on(name, data => ...)`. Get one with [`App::emitter`]; it is cheap to clone.
#[derive(Clone)]
pub struct Emitter {
    tx: std::sync::mpsc::Sender<dom::Inbound>,
    bell: Option<futures::channel::mpsc::UnboundedSender<()>>,
}

impl Emitter {
    /// Sends `payload`, as JSON, to every `hui.on(event, ...)` listener. Events sent before
    /// the page has loaded are delivered once it has.
    pub fn emit(&self, event: &str, payload: impl serde::Serialize) {
        let json = serde_json::to_string(&payload).unwrap_or_else(|_| "null".into());
        let _ = self.tx.send(dom::Inbound::Event { name: event.into(), json });
        dom::ring(&self.bell);
    }
}

impl App {
    /// Creates an app from the contents of an `index.html`.
    pub fn new(index_html: impl Into<String>) -> Self {
        App::with(Source::Embedded { html: index_html.into(), files: vec![] })
    }

    /// Creates an app from a whole folder compiled into the binary, such as a front end's
    /// `dist`, with its `index.html`, scripts, styles and images. Embed the folder with the
    /// [`include_dir`](https://docs.rs/include_dir) crate:
    ///
    /// ```ignore
    /// static UI: include_dir::Dir = include_dir::include_dir!("$CARGO_MANIFEST_DIR/dist");
    ///
    /// fn main() {
    ///     hui::App::embed(&UI).command("greet", |name: String| format!("Hello, {name}!")).run();
    /// }
    /// ```
    pub fn embed(dir: &'static include_dir::Dir<'static>) -> Self {
        App::with(Source::Static(dir))
    }

    /// Creates an app from a project folder with an `index.html`, read when the app starts.
    pub fn dir(dir: impl AsRef<Path>) -> Self {
        App::with(Source::Dir(dir.as_ref().to_path_buf()))
    }

    fn with(source: Source) -> Self {
        App { source, dev: false, storage: None, bridge: Bridge::new(true) }
    }

    /// Names the `localStorage` of this app. It is saved in `~/.hui/storage/<key>.json`. By
    /// default an [`App::dir`] app uses its folder's path and an [`App::new`] app shares
    /// `embedded`, so give a shipped app its own key, such as a bundle identifier.
    pub fn storage_key(mut self, key: impl Into<String>) -> Self {
        self.storage = Some(key.into());
        self
    }

    /// Provides the contents for `<script src="path">` in the HTML of an [`App::new`] app.
    ///
    /// `path` must match the `src` attribute exactly. A `src` with no matching file
    /// shows an error in the window. An [`App::dir`] app reads its files from the folder.
    pub fn file(mut self, path: impl Into<String>, contents: impl Into<String>) -> Self {
        if let Source::Embedded { files, .. } = &mut self.source {
            files.push((path.into(), contents.into()));
        }
        self
    }

    /// Lets the page call `f` as `await hui.invoke(name, ...args)`.
    ///
    /// The arguments arrive as JSON and are decoded into `A` with serde: one argument
    /// decodes as itself, several as a tuple (`|(a, b): (i32, i32)|`), and none as `()`.
    /// The result goes back as described in [`Reply`]. Each call runs on its own thread, so
    /// slow work does not freeze the window. Pages can call only the commands you add here.
    ///
    /// ```no_run
    /// hui::App::dir("ui")
    ///     .command("add", |(a, b): (i64, i64)| a + b)
    ///     .command("read", |path: String| std::fs::read_to_string(path))
    ///     .run();
    /// ```
    pub fn command<A, R>(mut self, name: impl Into<String>, f: impl Fn(A) -> R + Send + Sync + 'static) -> Self
    where
        A: serde::de::DeserializeOwned,
        R: Reply,
    {
        let name = name.into();
        let label = name.clone();
        let command: dom::Command = std::sync::Arc::new(move |json: &str| {
            let args: A = serde_json::from_str(json).map_err(|e| format!("{label}: bad arguments: {e}"))?;
            f(args).into_reply()
        });
        self.bridge.commands.insert(name, command);
        self
    }

    /// An [`Emitter`] for sending events to the page. Make it before [`App::run`], then move
    /// it into a thread or a command.
    pub fn emitter(&self) -> Emitter {
        Emitter { tx: self.bridge.tx.clone(), bell: self.bridge.bell.clone() }
    }

    /// Reloads the page whenever a file in the folder changes, as [`dev`] does. Only an
    /// [`App::dir`] app has files to watch.
    pub fn dev(mut self) -> Self {
        self.dev = true;
        self
    }

    fn page(self) -> (Result<Page, String>, Option<PathBuf>) {
        let bridge = Rc::new(self.bridge);
        match self.source {
            Source::Embedded { html, files } => {
                let key = self.storage.as_deref().unwrap_or("embedded");
                (Page::load_with(&html, Files::Embedded(files), key, bridge), None)
            }
            Source::Dir(dir) => (load_dir(&dir, self.storage.as_deref(), bridge), self.dev.then_some(dir)),
            Source::Static(dir) => {
                let files = Files::Static(dir);
                let key = self.storage.as_deref().unwrap_or("embedded");
                (files.read("index.html").and_then(|html| Page::load_with(&html, files, key, bridge)), None)
            }
        }
    }

    /// Opens the window and runs until it closes.
    pub fn run(self) {
        let (page, dev) = self.page();
        open(page, dev);
    }
}

fn open(page: Result<Page, String>, dev: Option<PathBuf>) {
    let page = page.unwrap_or_else(|e| {
        eprintln!("{e}");
        exit(1);
    });
    for e in &page.errors {
        eprintln!("{e}");
    }
    let title = page.title.clone().unwrap_or_else(|| "hui".into());
    let app_id = platform::app_id(&page.storage_key);
    gpui_platform::application().run(move |cx: &mut gpui::App| {
        platform::start(cx, &app_id, &title);
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions { title: Some(title.into()), ..Default::default() }),
            ..Default::default()
        };
        let window = cx.open_window(options, |window, cx| {
            cx.new(|cx| {
                let mut view = View::new(page, window, cx);
                if let Some(dir) = dev {
                    view.watch(dir, cx);
                }
                view
            })
        });
        window.detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}

struct View {
    page: Page,
    focus: FocusHandle,
    reported: usize,
    wake: Option<(Instant, Task<()>)>,
    /// The focused input's caret (see `render::caret_key`) and when it last moved.
    caret: Option<(String, Instant)>,
    /// Redraws the caret when its blink next changes.
    blink: Option<Task<()>>,
    caches: render::Caches,
    marked: Option<std::ops::Range<usize>>,
    dev: Option<Dev>,
    /// Files being dragged over the window from another app.
    drag: Option<blitz_traits::events::BlitzDragEvent>,
}

struct Dev {
    dir: PathBuf,
    inspecting: bool,
    hovered: Option<blitz_dom::NodeId>,
}

fn selector(doc: &blitz_dom::BaseDocument, id: blitz_dom::NodeId) -> String {
    let Some(el) = doc.get_node(id).and_then(|n| n.element_data()) else { return "#text".into() };
    let mut s = el.name.local.to_string();
    if let Some(id) = el.attr(blitz_dom::local_name!("id")) {
        s += &format!("#{id}");
    }
    for class in el.attr(blitz_dom::local_name!("class")).unwrap_or("").split_whitespace() {
        s += &format!(".{class}");
    }
    s
}

/// Cmd+V on macOS, Ctrl+V on Windows.
fn is_paste(k: &Keystroke) -> bool {
    k.key == "v" && mods(&k.modifiers).contains(platform::ACTION_KEY)
}

fn mods(m: &Modifiers) -> keyboard_types::Modifiers {
    let mut out = keyboard_types::Modifiers::empty();
    out.set(keyboard_types::Modifiers::SHIFT, m.shift);
    out.set(keyboard_types::Modifiers::CONTROL, m.control);
    out.set(keyboard_types::Modifiers::ALT, m.alt);
    out.set(keyboard_types::Modifiers::META, m.platform);
    out
}

fn pointer(pos: Point<Pixels>, button: Option<MouseButton>, pressed: bool, m: &Modifiers) -> BlitzPointerEvent {
    let (x, y) = (f32::from(pos.x), f32::from(pos.y));
    let button = match button {
        Some(MouseButton::Right) => MouseEventButton::Secondary,
        Some(MouseButton::Middle) => MouseEventButton::Auxiliary,
        _ => MouseEventButton::Main,
    };
    BlitzPointerEvent {
        id: BlitzPointerId::MOUSE,
        is_primary: true,
        coords: PointerCoords { page_x: x, page_y: y, screen_x: x, screen_y: y, client_x: x, client_y: y },
        button,
        buttons: if pressed { MouseEventButtons::Primary } else { MouseEventButtons::None },
        mods: mods(m),
        details: PointerDetails::default(),
        element: Default::default(),
        active_pointers: Default::default(),
    }
}

fn key_name(key: &str) -> Option<&'static str> {
    Some(match key {
        "enter" => "Enter",
        "backspace" => "Backspace",
        "delete" => "Delete",
        "left" => "ArrowLeft",
        "right" => "ArrowRight",
        "up" => "ArrowUp",
        "down" => "ArrowDown",
        "escape" => "Escape",
        "tab" => "Tab",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        _ => return None,
    })
}

fn key_event(k: &Keystroke, state: KeyState) -> BlitzKeyEvent {
    let named = key_name(&k.key);
    let text = k.key_char.clone().unwrap_or_else(|| if k.key == "space" { " ".into() } else { k.key.clone() });
    let key = match named {
        Some(n) => n.parse().unwrap_or(Key::Character(text.clone())),
        None => Key::Character(text.clone()),
    };
    BlitzKeyEvent {
        key,
        code: Code::Unidentified,
        modifiers: mods(&k.modifiers),
        location: Location::Standard,
        is_auto_repeating: false,
        is_composing: false,
        state,
        text: named.is_none().then(|| text.into()),
    }
}

impl View {
    fn new(page: Page, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        if let Some(mut bell) = page.bridge.bell_rx.borrow_mut().take() {
            cx.spawn(async move |this, cx| {
                use futures::StreamExt;
                while bell.next().await.is_some() {
                    while bell.try_recv().is_ok() {}
                    let delivered = this.update(cx, |view, cx| {
                        view.page.tick();
                        cx.notify();
                    });
                    if delivered.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        View { page, focus, reported: 0, wake: None, caret: None, blink: None, caches: Default::default(), marked: None, dev: None, drag: None }
    }

    fn watch(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        let mut seen = newest_change(&dir);
        self.dev = Some(Dev { dir: dir.clone(), inspecting: false, hovered: None });
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let now = newest_change(&dir);
            if now == seen {
                continue;
            }
            seen = now;
            if this.update(cx, |view, cx| view.reload(cx)).is_err() {
                break;
            }
        })
        .detach();
    }

    fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(dev) = &mut self.dev else { return };
        match load_dir(&dev.dir, None, self.page.bridge.clone()) {
            Ok(page) => {
                self.page = page;
                self.reported = 0;
                self.wake = None;
                self.marked = None;
                self.caches = Default::default();
                dev.hovered = None;
                eprintln!("[hui] reloaded");
            }
            Err(e) => eprintln!("[hui] reload failed: {e}"),
        }
        cx.notify();
    }

    fn inspector(&self) -> Option<Div> {
        let node = self.dev.as_ref().filter(|d| d.inspecting)?.hovered?;
        let doc = self.page.doc.borrow();
        let r = doc.get_client_bounding_rect(node)?;
        let label = format!("{}  {}×{}", selector(&doc, node), r.width.round(), r.height.round());
        let (x, y, w, h) = (r.x as f32, r.y as f32, r.width as f32, r.height as f32);
        let label_top = if y >= 20.0 { y - 20.0 } else { y + h };
        Some(
            div()
                .absolute()
                .size_full()
                .child(div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).bg(hsla(0.58, 0.9, 0.6, 0.25)).border_1().border_color(hsla(0.58, 0.9, 0.5, 1.0)))
                .child(div().absolute().left(px(x.max(0.0))).top(px(label_top)).px_1().bg(rgb(0x1e293b)).text_color(rgb(0xffffff)).text_xs().child(label)),
        )
    }

    fn print_element(&self, node: blitz_dom::NodeId) {
        let doc = self.page.doc.borrow();
        let r = doc.get_client_bounding_rect(node);
        eprintln!("[hui] {}  {:?}", selector(&doc, node), r.map(|r| (r.x, r.y, r.width, r.height)));
        for prop in ["display", "position", "margin", "padding", "font-size", "color", "background-color"] {
            eprintln!("        {prop}: {}", doc.resolved_style_value(node, prop));
        }
    }

    fn editing_text(&self) -> bool {
        if self.page.focused_is_composer() {
            return true;
        }
        let doc = self.page.doc.borrow();
        doc.get_focussed_node_id()
            .and_then(|id| doc.get_node(id))
            .and_then(|n| n.element_data())
            .is_some_and(|e| e.text_input_data().is_some())
    }

    fn caret_bounds(&self) -> Option<Bounds<Pixels>> {
        let doc = self.page.doc.borrow();
        let id = doc.get_focussed_node_id()?;
        if self.page.focused_is_composer() {
            // The composer draws its own caret as an element.
            let caret = doc.query_selector_in(id, ".hc-caret").ok().flatten()?;
            let r = doc.get_client_bounding_rect(caret)?;
            return Some(Bounds::new(point(px(r.x as f32), px(r.y as f32)), size(px(1.0), px((r.height as f32).max(1.0)))));
        }
        let node = doc.get_node(id)?;
        let input = node.element_data()?.text_input_data()?;
        let rect = doc.get_client_bounding_rect(id)?;
        let l = node.final_layout();
        let k = 1.0 / doc.viewport().hidpi_scale;
        let caret = input.editor.cursor_geometry(1.0)?;
        Some(Bounds::new(
            point(
                px(rect.x as f32 + l.padding.left + l.border.left + caret.x0 as f32 * k),
                px(rect.y as f32 + l.padding.top + l.border.top + caret.y0 as f32 * k),
            ),
            size(px(1.0), px(((caret.y1 - caret.y0) as f32 * k).max(1.0))),
        ))
    }

    fn select_popup(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let select = self.page.open_select.get()?;
        let doc = self.page.doc.borrow();
        let rect = doc.get_client_bounding_rect(select)?;
        let options = render::select_options(&doc, select);
        drop(doc);
        let chosen = options.iter().position(|o| o.2).unwrap_or(0);
        Some(
            div()
                .id("hui-select-popup")
                .absolute()
                .left(px(rect.x as f32))
                .top(px((rect.y + rect.height) as f32 + 2.0))
                .min_w(px(rect.width as f32))
                .py_1()
                .bg(white())
                .border_1()
                .border_color(rgb(0xd1d5db))
                .rounded_md()
                .shadow_lg()
                .text_size(px(13.0))
                .text_color(rgb(0x16181d))
                .children(options.into_iter().map(|(i, label, _)| {
                    div()
                        .id(("hui-option", i))
                        .px_3()
                        .py_1()
                        .whitespace_nowrap()
                        .when(i == chosen, |d| d.bg(rgb(0x3355ff)).text_color(white()))
                        .when(i != chosen, |d| d.hover(|h| h.bg(rgb(0xe5e7eb))))
                        .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.page.open_select.set(None);
                            this.page.choose_option(select, i);
                            cx.notify();
                        }))
                        .child(label)
                }))
                .into_any_element(),
        )
    }

    fn send(&mut self, event: UiEvent, cx: &mut Context<Self>) {
        self.page.handle(event);
        cx.notify();
    }

    /// Cmd+V: the page gets a `paste` event with the clipboard's text and images.
    fn paste(&mut self, cx: &mut Context<Self>) {
        let item = cx.read_from_clipboard();
        let text = item.as_ref().and_then(|i| i.text()).unwrap_or_default();
        let images = item.iter().flat_map(|i| i.entries()).filter_map(|e| match e {
            ClipboardEntry::Image(img) => Some((img.format.mime_type().to_string(), img.bytes.clone())),
            _ => None,
        });
        self.page.paste(text, platform::clipboard_html(), images.collect());
        cx.notify();
    }

    /// Does what text fields and `navigator.clipboard` asked of the clipboard.
    fn serve_clipboard(&mut self, cx: &mut Context<Self>) {
        let (copy, reads) = self.page.shell.take_requests();
        if let Some(text) = copy {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        for id in reads {
            let text = cx.read_from_clipboard().and_then(|i| i.text()).unwrap_or_default();
            self.page.clipboard_text(id, text);
        }
    }

    fn drag_event(&mut self, position: Point<Pixels>, paths: &[PathBuf]) -> blitz_traits::events::BlitzDragEvent {
        let coords = pointer(position, None, false, &Modifiers::default()).coords;
        let event = self.drag.get_or_insert_with(|| {
            let mut transfer = blitz_traits::events::BlitzDataTransfer::new();
            for p in paths {
                transfer.add_file(p.clone());
            }
            blitz_traits::events::BlitzDragEvent::new(coords, transfer)
        });
        event.coords = coords;
        event.clone()
    }
}

fn utf16_to_byte(s: &str, utf16: usize) -> usize {
    let mut units = 0;
    for (i, c) in s.char_indices() {
        if units >= utf16 {
            return i;
        }
        units += c.len_utf16();
    }
    s.len()
}

impl EntityInputHandler for View {
    // macOS text services (the accent menu, dictation, reconversion) read the field's text
    // and selection and may replace committed text. During a composition the input method
    // sees only the marked text, as before.
    fn text_for_range(&mut self, range: std::ops::Range<usize>, actual: &mut Option<std::ops::Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        if self.marked.is_some() {
            return None;
        }
        let (text, _, _) = self.page.text_state()?;
        let units: Vec<u16> = text.encode_utf16().collect();
        let range = range.start.min(units.len())..range.end.min(units.len());
        *actual = Some(range.clone());
        Some(String::from_utf16_lossy(&units[range]))
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let state = self.marked.is_none().then(|| self.page.text_state()).flatten();
        let range = state.map_or(0..0, |(_, start, end)| start..end);
        Some(UTF16Selection { range, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<std::ops::Range<usize>> {
        self.marked.clone()
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.marked.take().is_some() {
            self.send(UiEvent::Ime(BlitzImeEvent::Preedit(String::new(), None)), cx);
        }
    }

    fn replace_text_in_range(&mut self, range: Option<std::ops::Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        if self.marked.take().is_some() {
            self.send(UiEvent::Ime(BlitzImeEvent::Commit(text.to_string())), cx);
            return;
        }
        // A text service replacing committed text (the accent menu swaps the typed letter).
        if let Some(range) = range.filter(|_| self.page.text_state().is_some()) {
            self.page.replace_text(range.start, range.end, text);
            cx.notify();
            return;
        }
        for state in [KeyState::Pressed, KeyState::Released] {
            let event = BlitzKeyEvent {
                key: Key::Character(text.to_string()),
                code: Code::Unidentified,
                modifiers: keyboard_types::Modifiers::empty(),
                location: Location::Standard,
                is_auto_repeating: false,
                is_composing: false,
                state,
                text: Some(text.into()),
            };
            self.send(if state == KeyState::Pressed { UiEvent::KeyDown(event) } else { UiEvent::KeyUp(event) }, cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<std::ops::Range<usize>>,
        text: &str,
        selected: Option<std::ops::Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = (!text.is_empty()).then(|| 0..text.encode_utf16().count());
        let cursor = selected.map(|r| (utf16_to_byte(text, r.start), utf16_to_byte(text, r.end)));
        self.send(UiEvent::Ime(BlitzImeEvent::Preedit(text.to_string(), cursor)), cx);
    }

    fn bounds_for_range(&mut self, _: std::ops::Range<usize>, element: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        self.caret_bounds().map(|b| Bounds::new(element.origin + b.origin, b.size))
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        self.page.set_viewport(f32::from(size.width) as u32, f32::from(size.height) as u32, window.scale_factor());
        self.serve_clipboard(cx);
        platform::serve(window, cx);
        self.page.window_active.set(window.is_window_active());
        // A file drag that left the window without a drop
        if !cx.has_active_drag() && let Some(event) = self.drag.take() {
            self.page.handle(UiEvent::DragLeave(event));
        }
        self.page.resolve();
        if let Some((input, multiple)) = self.page.pick_files.take() {
            let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple, prompt: None });
            cx.spawn(async move |this, cx| {
                if let Ok(Ok(Some(paths))) = picked.await {
                    let _ = this.update(cx, |view, cx| {
                        view.page.choose_files(input, paths);
                        cx.notify();
                    });
                }
            })
            .detach();
        }
        match self.page.next_wake() {
            Some(at) if self.wake.as_ref().is_none_or(|(t, _)| *t != at) => {
                let delay = at.saturating_duration_since(Instant::now());
                let task = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(delay).await;
                    let _ = this.update(cx, |view, cx| {
                        view.wake = None;
                        view.page.tick();
                        cx.notify();
                    });
                });
                self.wake = Some((at, task));
            }
            None => self.wake = None,
            _ => {}
        }
        for e in &self.page.errors[self.reported..] {
            eprintln!("{e}");
        }
        self.reported = self.page.errors.len();
        if let Some(title) = self.dev.as_ref().and(self.page.title.as_ref()) {
            window.set_window_title(title);
        }

        let doc = self.page.doc.borrow();
        let mut boxes = vec![];
        let scroll = doc.viewport_scroll();
        let mut painter = render::Painter::new(&doc, &mut self.caches, &self.page.files);
        let now = Instant::now();
        match render::caret_key(&doc) {
            Some(key) if window.is_window_active() => {
                if self.caret.as_ref().is_none_or(|(k, _)| *k != key) {
                    self.caret = Some((key, now));
                }
                let (on, next) = render::caret_on(now - self.caret.as_ref().map_or(now, |c| c.1));
                painter.caret_on = on;
                self.blink = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(next).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                }));
            }
            _ => (self.caret, self.blink, painter.caret_on) = (None, None, false),
        }
        painter.paint(doc.root_element().id, -scroll.x as f32, -scroll.y as f32, &mut boxes);
        if painter.fading {
            window.request_animation_frame();
        }
        let page_bg = render::canvas_color(&doc);
        drop(doc);

        let errors = self.page.errors.clone();
        let popup = self.select_popup(cx);
        let inspector = self.inspector();
        let ime = self.editing_text().then(|| {
            let (focus, entity) = (self.focus.clone(), cx.entity());
            canvas(|_, _, _| (), move |bounds, _, window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, entity.clone()), cx);
            })
            .absolute()
            .size_full()
        });
        div()
            .id("hui-root")
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(page_bg)
            .track_focus(&self.focus)
            .children(boxes)
            .children(ime)
            .children(popup)
            .children(inspector)
            .when(!errors.is_empty(), |d| {
                d.child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .p_2()
                        .bg(rgb(0xfee2e2))
                        .text_color(rgb(0x991b1b))
                        .text_sm()
                        .children(errors.into_iter().rev().take(3)),
                )
            })
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if cx.has_active_drag() {
                    return;
                }
                if let Some(dev) = this.dev.as_mut().filter(|d| d.inspecting) {
                    dev.hovered = this.page.doc.borrow().element_from_point(f32::from(e.position.x), f32::from(e.position.y));
                    cx.notify();
                    return;
                }
                let pressed = e.pressed_button.is_some();
                this.send(UiEvent::PointerMove(pointer(e.position, e.pressed_button, pressed, &e.modifiers)), cx);
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, window, cx| {
                window.focus(&this.focus, cx);
                if let Some(node) = this.dev.as_ref().filter(|d| d.inspecting).and_then(|d| d.hovered) {
                    this.print_element(node);
                    return;
                }
                if this.page.open_select.take().is_some() {
                    cx.notify();
                    return;
                }
                this.send(UiEvent::PointerDown(pointer(e.position, Some(e.button), true, &e.modifiers)), cx);
            }))
            .on_drag_move(cx.listener(|this, e: &DragMoveEvent<ExternalPaths>, _, cx| {
                let event = this.drag_event(e.event.position, e.drag(cx).paths());
                this.send(UiEvent::DragOver(event), cx);
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                let event = this.drag_event(window.mouse_position(), paths.paths());
                this.drag = None;
                this.page.allow_files(paths.paths());
                this.send(UiEvent::Drop(event), cx);
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, e: &MouseUpEvent, _, cx| {
                if cx.has_active_drag() {
                    return;
                }
                this.send(UiEvent::PointerUp(pointer(e.position, Some(e.button), false, &e.modifiers)), cx);
            }))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                let (x, y) = (f32::from(e.position.x), f32::from(e.position.y));
                let delta = match e.delta {
                    ScrollDelta::Pixels(p) => BlitzWheelDelta::Pixels(f32::from(p.x) as f64, f32::from(p.y) as f64),
                    ScrollDelta::Lines(l) => BlitzWheelDelta::Lines(l.x as f64, l.y as f64),
                };
                this.send(UiEvent::PointerMove(pointer(e.position, None, false, &e.modifiers)), cx);
                this.send(
                    UiEvent::Wheel(BlitzWheelEvent {
                        delta,
                        phase: Default::default(),
                        source: Default::default(),
                        coords: PointerCoords { page_x: x, page_y: y, screen_x: x, screen_y: y, client_x: x, client_y: y },
                        buttons: MouseEventButtons::None,
                        mods: mods(&e.modifiers),
                        element: Default::default(),
                    }),
                    cx,
                );
            }))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                let k = &e.keystroke;
                if k.key == "f12" && let Some(dev) = &mut this.dev {
                    dev.inspecting = !dev.inspecting;
                    dev.hovered = None;
                    cx.notify();
                    return;
                }
                if k.key == "escape" && this.page.open_select.take().is_some() {
                    cx.notify();
                    return;
                }
                let printable = k.key_char.is_some() && !k.modifiers.control && !k.modifiers.platform && key_name(&k.key).is_none();
                if this.marked.is_some() || (printable && this.editing_text()) {
                    return;
                }
                this.send(UiEvent::KeyDown(key_event(k, KeyState::Pressed)), cx);
                if is_paste(k) {
                    this.paste(cx);
                }
            }))
            .on_key_up(cx.listener(|this, e: &KeyUpEvent, _, cx| {
                this.send(UiEvent::KeyUp(key_event(&e.keystroke, KeyState::Released)), cx);
            }))
    }
}

#[cfg(test)]
#[path = "../examples/chat/server.rs"]
mod chat_server;

#[cfg(test)]
mod tests {
    /// The chat example against its own server: history loads and older pages load on
    /// scroll, a message with formatting and a mention is sent, the reply arrives while
    /// another channel is open, and that raises the unread count and a notification.
    #[test]
    fn the_chat_example_loads_history_sends_messages_and_notifies() {
        use blitz_traits::events::{BlitzKeyEvent, KeyState, UiEvent};
        let url = super::chat_server::start();
        let ui = |f: &str| std::fs::read_to_string(format!("{}/examples/chat/ui/{f}", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let app = super::App::new(ui("index.html"))
            .file("app.js", ui("app.js"))
            .file("style.css", ui("style.css"))
            .command("server", move |_: ()| url.clone())
            .command("upload", |_: ()| None::<String>);
        let mut page = app.page().0.unwrap();
        page.bridge.bell_rx.borrow_mut().take();
        page.set_viewport(1000, 700, 1.0);
        let js = |page: &super::Page, expr: &str| page.eval_string(expr);
        let wait = |page: &mut super::Page, expr: &str| {
            for _ in 0..1000 {
                page.tick();
                page.resolve();
                if js(page, expr) == "true" {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            panic!("timed out waiting for {expr}: {:?}", page.errors);
        };
        let count = "document.querySelectorAll('#messages .message').length";

        wait(&mut page, &format!("{count} === 50 && list.scrollTop > 0"));
        assert_eq!(js(&page, "document.querySelector('#messages .message:last-child .text').textContent"), js(&page, "'' + state.messages.general.at(-1).text"));
        assert_eq!(js(&page, "list.scrollTop + list.clientHeight === list.scrollHeight"), "true", "opens at the newest message");

        page.eval("scroll", "list.scrollTop = 0;");
        wait(&mut page, &format!("{count} === 100"));
        assert_eq!(js(&page, "list.scrollTop > 0"), "true", "the messages on screen stay put while older ones load above");

        let key = |page: &mut super::Page, key: keyboard_types::Key| {
            let text = match &key {
                keyboard_types::Key::Character(c) => Some(c.as_str().into()),
                _ => None,
            };
            for state in [KeyState::Pressed, KeyState::Released] {
                let ev = BlitzKeyEvent {
                    key: key.clone(),
                    code: keyboard_types::Code::Unidentified,
                    modifiers: Default::default(),
                    location: keyboard_types::Location::Standard,
                    is_auto_repeating: false,
                    is_composing: false,
                    state,
                    text: text.clone(),
                };
                page.handle(if state == KeyState::Pressed { UiEvent::KeyDown(ev) } else { UiEvent::KeyUp(ev) });
            }
            page.resolve();
        };
        page.eval("focus", "input.focus();");
        page.resolve();
        for c in "hello *world* @an".chars() {
            key(&mut page, keyboard_types::Key::Character(c.to_string()));
        }
        assert_eq!(js(&page, "[...document.querySelectorAll('#mentions .option')].map((o) => o.textContent).join()"), "@ana", "the mention list shows ana");
        key(&mut page, keyboard_types::Key::Named(keyboard_types::NamedKey::Enter));
        assert_eq!(js(&page, "JSON.stringify(input.value[0].content)"), r#"[{"text":"hello "},{"text":"world","bold":true},{"text":" "},{"chip":{"kind":"user","id":"ana","label":"@ana"}},{"text":" "}]"#, "Enter picks the mention");
        key(&mut page, keyboard_types::Key::Named(keyboard_types::NamedKey::Enter));
        assert_eq!(js(&page, "input.isEmpty"), "true", "Enter sends and clears the composer");
        page.eval("switch", "document.querySelector('[data-channel=random]').click();");
        wait(&mut page, "state.unread.general === 1");
        page.eval("back", "document.querySelector('[data-channel=general]').click();");
        page.resolve();
        assert_eq!(
            js(&page, "[...document.querySelectorAll('#messages .message')].slice(-2).map((m) => m.querySelector('.text').innerHTML).join(' / ')"),
            r#"hello <b>world</b> <span class="mention">@ana</span>  / On it! I'll take a look after lunch."#
        );
        let posted = crate::notify::POSTED.with(|p| p.borrow().clone());
        assert_eq!(posted.iter().map(|(_, title, _)| title.as_str()).collect::<Vec<_>>(), ["ana in #general"]);

        // A file from the 📎 picker uploads when the message is sent, and the message links to it.
        let dir = std::env::temp_dir().join(format!("hui-chat-upload-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (report, huge) = (dir.join("report.pdf"), dir.join("huge.zip"));
        let bytes: Vec<u8> = (0..200_000).map(|i| (i % 251) as u8).collect();
        std::fs::write(&report, &bytes).unwrap();
        std::fs::write(&huge, vec![0u8; 11 << 20]).unwrap();
        let picker = page.doc.borrow().get_element_by_id("picker").unwrap();
        page.choose_files(picker, vec![huge]);
        page.resolve();
        assert_eq!(js(&page, "document.getElementById('attachment').textContent.includes('up to 10 MB')"), "true", "a file over 10 MB is refused");
        page.choose_files(picker, vec![report]);
        page.resolve();
        assert_eq!(js(&page, "document.getElementById('attachment').textContent.includes('report.pdf')"), "true");
        wait(&mut page, "document.querySelector('#attachment .status').textContent === 'Uploaded'");
        page.eval("focus", "input.focus();");
        key(&mut page, keyboard_types::Key::Named(keyboard_types::NamedKey::Enter));
        wait(&mut page, "!!document.querySelector('#messages .message:last-child a.file')");
        assert_eq!(js(&page, "document.querySelector('#messages .message:last-child a.file').textContent"), "report.pdf195 KB");
        let href = js(&page, "document.querySelector('#messages .message:last-child a.file').getAttribute('href')");
        let served = ureq::get(&href).call().unwrap().body_mut().with_config().limit(1 << 20).read_to_vec().unwrap();
        assert!(served == bytes, "the server has the file byte for byte");
        assert_eq!(js(&page, "document.getElementById('attachment').hidden"), "true", "the attachment clears after sending");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(page.errors.is_empty(), "{:?}", page.errors);
    }

    #[test]
    fn an_embedded_vite_build_runs_with_its_assets() {
        static UI: include_dir::Dir = include_dir::include_dir!("$CARGO_MANIFEST_DIR/examples/vite/vanilla/dist");
        let mut page = super::App::embed(&UI).page().0.unwrap();
        page.settle(50);
        let doc = page.doc.borrow();
        let counter = doc.query_selector(".counter").unwrap().unwrap();
        assert_eq!(doc.get_node(counter).unwrap().text_content().trim(), "Count is 0");
        let images = doc.query_selector_all("img").unwrap();
        assert!(!images.is_empty());
        assert!(images.iter().all(|&img| doc.get_node(img).unwrap().element_data().unwrap().image_data().is_some()));
        assert!(page.errors.is_empty(), "{:?}", page.errors);
    }

    #[test]
    fn paste_is_the_platforms_action_key_and_v() {
        use keyboard_types::Modifiers as M;
        let action = crate::platform::ACTION_KEY;
        let ks = |m: gpui::Modifiers| gpui::Keystroke { modifiers: m, key: "v".into(), key_char: None };
        let held = gpui::Modifiers { platform: action.contains(M::META), control: action.contains(M::CONTROL), ..Default::default() };
        let other = gpui::Modifiers { platform: !held.platform, control: !held.control, ..Default::default() };
        assert!(super::is_paste(&ks(held)));
        assert!(!super::is_paste(&ks(other)), "the other modifier is not paste");
        assert!(!super::is_paste(&ks(gpui::Modifiers::default())));
    }

    #[test]
    fn only_the_platform_module_names_an_operating_system() {
        let words = [concat!("obj", "c2"), concat!("target", "_os"), concat!("NSPaste", "board"), concat!("Core", "Text"), concat!("windows", "_sys")];
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut offenders = vec![];
        for entry in std::fs::read_dir(&src).unwrap().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                if words.iter().any(|w| text.contains(w)) {
                    offenders.push(path.file_name().unwrap().to_string_lossy().to_string());
                }
            }
        }
        offenders.sort();
        assert!(offenders.is_empty(), "OS-specific code outside src/platform: {offenders:?}");
    }

    #[test]
    fn bundling_is_refused_where_the_platform_cannot_bundle() {
        let dir = std::env::temp_dir().join(format!("hui-bundle-guard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<title>T</title>").unwrap();
        let out = dir.with_extension("out");
        let result = super::bundle(&dir, &out);
        if crate::platform::CAN_BUNDLE {
            assert!(result.is_ok(), "{result:?}");
        } else {
            assert_eq!(result.unwrap_err(), "hui bundle makes macOS apps for now; Windows bundles come in a later release.");
        }
        std::fs::remove_dir_all(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&out);
    }

    #[test]
    fn bundle_makes_an_app_that_finds_its_files() {
        if !crate::platform::CAN_BUNDLE {
            return;
        }
        let root = std::env::temp_dir().join(format!("hui-bundle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("project/dist/assets")).unwrap();
        std::fs::write(root.join("project/package.json"), r#"{"name": "notes", "version": "2.3.4"}"#).unwrap();
        std::fs::write(root.join("project/dist/index.html"), "<title>My Notes</title><script src=/assets/a.js></script>").unwrap();
        std::fs::write(root.join("project/dist/assets/a.js"), "1").unwrap();

        let app = super::bundle(root.join("project/dist"), &root).unwrap();
        assert_eq!(app, root.join("My Notes.app"));
        let contents = app.join("Contents");
        let plist = std::fs::read_to_string(contents.join("Info.plist")).unwrap();
        for line in ["<key>CFBundleExecutable</key><string>My Notes</string>", "<string>dev.hui.my-notes</string>", "<string>2.3.4</string>"] {
            assert!(plist.contains(line), "{line} in {plist}");
        }
        assert!(contents.join("Resources/app/assets/a.js").is_file());
        let exe = contents.join("MacOS/My Notes");
        assert!(exe.is_file());
        assert_eq!(super::bundled_app(&exe), Some((contents.join("Resources/app"), "dev.hui.my-notes".to_string())));
        assert_eq!(super::bundled_app(&root.join("project/dist/hui")), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn pages_invoke_rust_commands_and_receive_emitted_events() {
        let html = r#"<p id="out"></p><script>
            const log = [];
            const show = () => (document.getElementById("out").textContent = log.join("|"));
            hui.on("progress", (d) => { log.push("progress " + d.done + "/" + d.of); show(); });
            Promise.all([
              hui.invoke("add", 2, 3),
              hui.invoke("greet", "Loki"),
              hui.invoke("user", 7),
              hui.invoke("fail").catch((e) => "rejected: " + e.message),
              hui.invoke("missing").catch((e) => e.message),
              hui.invoke("add", "x").catch(() => "bad arguments"),
            ]).then((r) => { log.push(...r.map((v) => JSON.stringify(v))); show(); });
            </script>"#;
        #[derive(serde::Serialize)]
        struct User {
            id: u32,
            name: &'static str,
        }
        let app = super::App::new(html)
            .command("add", |(a, b): (i64, i64)| a + b)
            .command("greet", |name: String| format!("Hello, {name}!"))
            .command("user", |id: u32| super::Json(User { id, name: "Ada" }))
            .command("fail", |_: ()| Err::<(), _>("disk full"));
        let events = app.emitter();
        let mut page = app.page().0.unwrap();
        page.bridge.bell_rx.borrow_mut().take();
        let out = |page: &super::Page| {
            let d = page.doc.borrow();
            d.get_node(d.get_element_by_id("out").unwrap()).unwrap().text_content()
        };
        for _ in 0..200 {
            page.tick();
            if !out(&page).is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(
            out(&page),
            r#"5|"Hello, Loki!"|{"id":7,"name":"Ada"}|"rejected: disk full"|"unknown command: missing"|"bad arguments""#
        );
        std::thread::spawn(move || events.emit("progress", serde_json::json!({ "done": 3, "of": 4 }))).join().unwrap();
        page.tick();
        assert!(out(&page).ends_with("|progress 3/4"), "{}", out(&page));
    }

    #[test]
    fn dev_notices_edited_added_and_removed_files_but_not_hidden_ones() {
        let dir = std::env::temp_dir().join(format!("hui-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("css")).unwrap();
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(dir.join("css/app.css"), "a{}").unwrap();
        let mut seen = super::newest_change(&dir);
        let mut changed = |step: &dyn Fn()| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            step();
            let now = super::newest_change(&dir);
            std::mem::replace(&mut seen, now) != now
        };
        assert!(changed(&|| std::fs::write(dir.join("css/app.css"), "b{}").unwrap()));
        assert!(changed(&|| std::fs::write(dir.join("new.js"), "").unwrap()));
        assert!(changed(&|| std::fs::remove_file(dir.join("new.js")).unwrap()));
        assert!(!changed(&|| std::fs::write(dir.join(".git/HEAD"), "x").unwrap()));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
