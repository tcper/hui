<div align="center">

# hui

**Write desktop apps in HTML, CSS and JS. Drawn natively by GPUI. No browser inside.**

[![crates.io](https://img.shields.io/crates/v/hui-rs.svg)](https://crates.io/crates/hui-rs)
[![docs.rs](https://img.shields.io/docsrs/hui-rs)](https://docs.rs/hui-rs)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/rust-2024-orange.svg)
![Platform](https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20(experimental)-lightgrey.svg)
![Binary size](https://img.shields.io/badge/binary-~10%20MB-brightgreen.svg)
![Status](https://img.shields.io/badge/status-experimental-yellow.svg)

**[Website](https://tcper.github.io/hui)** · **[API docs](https://tcper.github.io/hui/api/hui/)** · **[Roadmap](ROADMAP.md)** · **[crates.io](https://crates.io/crates/hui-rs)**

<img src="https://raw.githubusercontent.com/tcper/hui/main/docs/screenshot.png" alt="The todo example: a card with a text input, three todos with checkboxes and a filter bar, drawn by GPUI" width="570">

</div>

---

hui (**H**TML **UI**) turns an `index.html`, its CSS and its JavaScript into a native desktop window.

- **Real CSS.** The page is styled and laid out by [Blitz](https://github.com/DioxusLabs/blitz): the cascade comes from Stylo (Firefox's style engine), and block, inline, flex and grid layout come from Taffy and parley.
- **Native drawing.** [GPUI](https://www.gpui.rs), the GPU-accelerated UI toolkit behind the [Zed](https://zed.dev) editor, draws the result.
- **A real DOM and web APIs.** Scripts run in an embedded [QuickJS](https://bellard.org/quickjs/) engine with the DOM, events, timers, promises, ES modules, `fetch`, `WebSocket`, `EventSource` and `localStorage`. The browser builds of **Preact, Vue and React** run unchanged.

There is no WebView, no Chromium and no system browser. The whole runtime is one Rust binary of about **10 MB**.

## Why

| | Electron | Tauri | **hui** |
|---|---|---|---|
| Renderer | Bundled Chromium | System WebView | **GPUI (native, GPU)** |
| CSS engine | Chromium | The WebView's | **Stylo (from Firefox)** |
| JS engine | V8 | The WebView's | **QuickJS (embedded)** |
| Hello-world size | ~100 MB+ | ~2–10 MB | **~10 MB** |
| Looks the same on every OS | Yes | No (three engines) | Yes (one engine) |
| Runs real websites | Yes | Yes | **No**, it runs apps |

hui is not a browser. It is for desktop apps that you want to write with HTML, CSS and JavaScript, without shipping a web engine.

## Quick start

**Download it** (macOS, no Rust needed). Get the archive for your Mac from the [latest release](https://github.com/tcper/hui/releases/latest): `aarch64` for Apple silicon, `x86_64` for Intel. It has the `hui` binary and the examples:

```sh
tar xzf hui-rs-*.tar.gz && cd hui-rs-*/
xattr -d com.apple.quarantine hui   # the binary is not signed, so macOS blocks it until you do this
./hui run examples/showcase
```

**Or install it with Cargo.** `cargo binstall hui-rs` downloads the same binary. `cargo install hui-rs` compiles it, which takes a few minutes and needs a [Rust toolchain](https://rustup.rs).

**On Windows** (x64, experimental), build it from source: install [Rust](https://rustup.rs) and the Visual Studio Build Tools (the "Desktop development with C++" workload), then run `cargo install hui-rs`, or `cargo run --release --example chat` in a clone of this repository. There is no prebuilt Windows binary or npm package yet, and `hui bundle` makes macOS apps only.

hui is published on crates.io as [`hui-rs`](https://crates.io/crates/hui-rs), because `hui` was taken. The command it installs is `hui`.

Create and run a project:

```sh
hui create myapp
cd myapp
hui run
```

While you work on it, run `hui dev` instead. It reloads the window whenever a file changes, and F12 opens an element inspector.

Or try the examples in this repository:

```sh
hui run examples/login               # a form: select, radios, textarea, range, submit
hui run examples/todo                # a todo app in plain JS
hui run examples/frameworks/react    # the same idea in React 18
hui run examples/frameworks/vue      # ... in Vue 3
hui run examples/frameworks/preact   # ... in Preact
hui run examples/showcase            # grid, flex, custom properties, calc()
cargo run --example chat             # a Slack-style chat client with its own local server
```

### What the examples look like

Each image is a real `hui` window, rendered offscreen with `hui shot`.

| `examples/showcase` | `examples/login` |
|---|---|
| <img src="https://raw.githubusercontent.com/tcper/hui/main/docs/showcase.png" alt="The showcase example: a header with links, a three-column grid of cards with styled text, a red and black list, a wide card with an orange circle, and primary and secondary buttons" width="420"> | <img src="https://raw.githubusercontent.com/tcper/hui/main/docs/login.png" alt="The login example: email, masked password, role select, plan radios, a remember-me checkbox, a bio and an experience slider" width="300"> |
| Grid, flex, custom properties, `calc()`, lists and buttons. | Every common form control, with validation and `FormData`. |

| `examples/chat` |
|---|
| <img src="https://raw.githubusercontent.com/tcper/hui/main/docs/chat.png" alt="The chat example: a purple sidebar with three channels and an unread count, a list of messages with avatars, a sent message with bold text, a code span and a highlighted mention, and a composer showing an @mention completion" width="420"> |
| Channels, 10,000 messages of history over `WebSocket`, and `<hui-composer>`: bold, lists, @mentions, a toolbar, pasted images. |

The todo example is the image at the top. `examples/frameworks` has the same todo app in React, Vue and Preact.

## Hello, hui

`index.html`

```html
<!doctype html>
<html>
<head>
  <title>Hello hui</title>
  <style>
    body { padding: 24px; font-family: system-ui, sans-serif; background: #f7f7f8; }
    .counter { display: flex; align-items: center; gap: 12px; }
    #count { font-size: 24px; font-weight: 700; }
    button { padding: 6px 14px; border: 0; border-radius: 6px; background: #3355ff; color: white; }
    button:hover { background: #2443e0; }
  </style>
</head>
<body>
  <h1>Hello, hui</h1>
  <div class="counter">
    <span>Count:</span>
    <span id="count">0</span>
  </div>
  <button id="inc">+1</button>
  <button onclick="reset()">Reset</button>
  <script src="main.js"></script>
</body>
</html>
```

`main.js`

```js
let count = 0;
const countEl = document.getElementById("count");

function render() {
  countEl.textContent = count;
}

function reset() {
  count = 0;
  render();
}

document.getElementById("inc").addEventListener("click", () => {
  count++;
  render();
});
```

`<title>` becomes the window title. Scripts run in order, both `<script src="...">` and inline `<script>` blocks.

## Use it in a front-end project

hui runs the build output of a Vite project (React, Vue, Svelte, or plain TypeScript):

```sh
npm i -D hui-rs        # the hui command and its types; installs only the binary for your Mac (macOS only for now)
npx hui dev            # vite build --watch + a native window that reloads on save
npx hui run dist       # run the last build
npx hui bundle         # vite build, then a double-clickable <title>.app
```

The official `npm create vite` templates run unchanged; their builds are in [`examples/vite`](examples/vite). Hash and history routers both work (React Router's `BrowserRouter` is tested), links to `http(s)` open in the system browser, and APIs need absolute URLs. To call Rust from the page, `import { invoke, on } from "hui-rs"` (see below).

## Call Rust from JavaScript

Register Rust functions, then call them from the page. Each call runs on its own thread, and arguments and results travel as JSON:

```rust
let app = hui::App::new(include_str!("ui/index.html")).file("main.js", include_str!("ui/main.js"));
let events = app.emitter();
app.command("greet", |name: String| format!("Hello, {name}!"))
    .command("read", |path: String| std::fs::read_to_string(path))   // an Err rejects the promise
    .command("work", move |steps: u32| {
        for done in 1..=steps {
            events.emit("progress", (done, steps));   // Rust → JS, from any thread
        }
        "done"
    })
    .run();
```

```js
const text = await hui.invoke("greet", "Ada");             // "Hello, Ada!"
hui.on("progress", ([done, of]) => (bar.style.width = `${(done / of) * 100}%`));
await hui.invoke("work", 20);
```

Pages can call only the commands you register. `cargo run --example native` runs a complete example.

For a front-end project, compile its whole build into the binary with [`include_dir`](https://docs.rs/include_dir), hashed file names and images included:

```rust
static UI: include_dir::Dir = include_dir::include_dir!("$CARGO_MANIFEST_DIR/dist");

fn main() {
    hui::App::embed(&UI).command("greet", |name: String| format!("Hello, {name}!")).run();
}
```

## Use as a library

Add hui to your own Rust app and ship **one binary with the UI built in**:

```sh
cargo add hui-rs   # imported as `hui`
```

```rust
fn main() {
    hui::App::new(include_str!("ui/index.html"))
        .file("main.js", include_str!("ui/main.js"))
        .run();
}
```

Or open a folder at runtime with `hui::run("ui")`, or scaffold one with `hui::create("ui")`.

## How it works

```
index.html ──▶ Blitz: html5ever → Stylo (cascade) → Taffy + parley (layout) ──▶ GPUI draws boxes and text
                 ▲                                         │
                 │ DOM mutations                           │ mouse and keyboard
                 │                                         ▼
main.js ──▶ QuickJS ◀──── capture / target / bubble ── Blitz event driver (hit testing, focus, input editing)
```

1. **Parse and style.** Blitz parses the HTML and applies every stylesheet with Stylo.
2. **Script.** QuickJS runs a prelude that defines `document`, `Element`, `Event` and `console`, then your scripts.
3. **Lay out and draw.** Blitz computes every box and every line of text. GPUI draws them at those positions.
4. **Events.** GPUI's mouse and keyboard input goes to Blitz, which hit-tests, updates `:hover` and focus, edits text inputs, and produces DOM events. Each event runs through your listeners, and the page is laid out and drawn again.

## What works today

- **CSS:** selectors, the cascade, custom properties, `calc()`, block, inline, flex and grid layout, absolute and fixed positioning, `z-index`, `:hover`, transitions and `@keyframes` animations. Drawn: backgrounds, linear and radial gradients, `translate` (and `rotate`/`scale` for a box's background and borders), borders, `border-radius`, `box-shadow`, `outline`, `opacity`, `overflow` clipping and scrolling, images, list markers, and text with its font, weight, style, decorations and shadow. Eight test pages match Chrome's rendering.
- **DOM:** finding (`querySelector`, `closest`), tree changes (`createElement`, `append`, `insertBefore`, `remove`, `cloneNode`), content (`textContent`, `innerHTML`), attributes (`classList`, `dataset`, `style`), forms (`value`, `checked`, `focus`), and layout (`getBoundingClientRect`).
- **Events:** capture, target and bubble phases, `preventDefault`, `stopPropagation`, `once`, inline `on*` handlers and `on*` properties, and mouse, click, keyboard, `input`, `change`, focus and blur events.
- **Web APIs:** timers, `requestAnimationFrame`, promises, `<script type="module">`, `<link rel="stylesheet">`, `fetch` and `XMLHttpRequest` (app files and http, binary and `FormData` uploads with progress, binary responses), images from http URLs, `WebSocket` (`ws` and `wss`), `EventSource` (reconnects with `Last-Event-ID`), `IntersectionObserver` and `ResizeObserver` (from layout, after every frame), `navigator.clipboard` (`readText`, `writeText`), `paste` events with text and files, dropped files (`dragover`/`drop` with `dataTransfer.files`), `Notification` and `navigator.setAppBadge`, `localStorage`, `location.hash` and `history`.
- **Forms:** text, password, select (with a popup list), radio, checkbox, textarea, range and file inputs (with the system file picker), labels, Tab focus, `submit` and `reset` with `required` checks, `FormData`, and IME text input.
- **Frameworks:** Preact, Vue 3 and React 18 browser builds, tested by typing and clicking through each example.

The full list is in the [API docs](https://tcper.github.io/hui/api/hui/). What comes next is in the [roadmap](ROADMAP.md).

## Project layout

```
src/
├── lib.rs          Public API (App, run, create) and the GPUI window
├── main.rs         The `hui` CLI
├── dom.rs          The Blitz document, the QuickJS bindings, events, timers and fetch
├── files.rs        App files: stylesheets, ES modules and fetch read from here
├── prelude.js      The JS-side DOM and web APIs: Node, Element, Event, timers, fetch
├── socket.rs       WebSocket and EventSource connections, one thread each
├── render.rs       Draws Blitz's boxes and text with GPUI
├── geometry.rs     Where text sits on screen, for Range rects and caretPositionFromPoint
├── composer.js     <hui-composer>, the message composer
├── notify.rs       The Notification API's side of notifications and the app badge
├── platform/       Everything that differs by OS: macos/ (AppKit, UserNotifications, Core Text emoji)
│                   and windows.rs (fonts, links, storage, toasts, taskbar badge, HTML paste)
└── template/       The project that `hui create` writes
examples/
├── login/          A form with every common control, also used as a test
├── todo/           A todo app, also used as a test
├── frameworks/     The same todo app in Preact, Vue and React, also used as a test
├── native/         A Rust app whose page calls Rust commands (`cargo run --example native`)
├── chat/           A Slack-style client and its local chat server (`cargo run --example chat`)
└── showcase/       A CSS layout showcase
```

## Development

```sh
cargo test                                         # DOM, events, timers, frameworks, scrolling
cargo test --features screenshot --test visual     # compares tests/visual pages with Chrome
cargo run -- dev examples/todo                     # reloads on change, F12 inspects
cargo run --features screenshot -- shot examples/todo todo.png   # render offscreen to a PNG
cargo build --release                              # ~10 MB binary in target/release/hui
```

The Chrome reference images in `tests/visual/chrome` are made with `tests/visual/update-chrome.sh`.

GPUI is built with its `runtime_shaders` feature, so you do not need Xcode's Metal Toolchain.

On Windows, `cargo test` runs the same suite (CI runs it on every push). `hui shot` and the visual tests are macOS only, because GPUI has no offscreen renderer on Windows. A few checks need a Windows desktop and are skipped on CI; run them with `cargo test -- --ignored`.

### Releasing

1. Set the version in `Cargo.toml`, rename the changelog's "Unreleased" heading to it, and commit.
2. `cargo publish`, then push the tag: `git tag v0.7.0 && git push origin main v0.7.0`.
3. The Release workflow builds the macOS binaries, attaches them to the GitHub release, and stages the npm packages (`hui-rs`, `hui-rs-darwin-arm64`, `hui-rs-darwin-x64`).
4. On npmjs.com, open **Staged Packages** and approve the three versions with your two-factor code. Approve the platform packages before `hui-rs`.

The npm job signs in with npm trusted publishing, so it needs no token. Each of the three packages lists `tcper/hui` and `release.yml` as its trusted publisher (package Settings → Trusted publishing). To stage a version again, run the Release workflow by hand (Actions → Release → Run workflow).

## Status

The latest release is **v0.8.0**, on [crates.io](https://crates.io/crates/hui-rs), on [npm](https://www.npmjs.com/package/hui-rs), and as a [GitHub release](https://github.com/tcper/hui/releases/tag/v0.8.0) with prebuilt macOS binaries.

Windows x64 support is in progress ([phase 9](ROADMAP.md)): it builds from source and passes the test suite on CI, with notifications (toasts), the taskbar unread badge and rich-text paste. It has not yet been tried on a real Windows PC. Prebuilt Windows binaries, npm packages and `hui bundle` for Windows are next.

hui is an early experiment. Until 1.0, minor versions may break the API.
Issues and pull requests are welcome.

## Changelog

### Unreleased

- Selected page text is highlighted. Before, dragging across text selected it (Cmd+C copied it) but drew nothing.
- Inline backgrounds and borders (inline `code`, highlighted mentions) cover the text, not the whole line height, as in browsers.
- Windows x64 (experimental, from source). CI builds and tests every push on Windows. The macOS-only code moved into `src/platform`. On Windows:
  - `system-ui` is Segoe UI and `monospace` is Consolas, as in Chrome.
  - Shortcuts use Ctrl (copy, paste, select all, the composer's formatting keys).
  - `Notification` shows toasts, also while the window is minimized, and clicking one brings the window forward.
  - `navigator.setAppBadge(n)` puts the count on the taskbar button.
  - Pasting from Chrome or Word keeps formatting.
  - Links open in the default browser, and `localStorage` lives in `%APPDATA%\hui\storage`.
  - `hui bundle` refuses with a message; Windows bundles come later.
- `navigator.platform` and `navigator.userAgentData.platform` name the OS.
- App file paths cannot leave the app folder through `\` or a drive letter, so `fetch("C:/...")` cannot read other files on Windows.
- Emoji are drawn at their true size. Before, an emoji at text sizes was drawn about a quarter larger than the space it took, so it overlapped its neighbours and the caret. hui now asks Core Text for the emoji at the screen's pixel size, as browsers do.
- File uploads: `fetch` sends `FormData` as `multipart/form-data` and sends `Blob`, `File`, `ArrayBuffer` and typed arrays as raw bytes, with the matching `Content-Type`. Before, these bodies were sent as JSON text. A file the user picked is streamed from disk.
- Binary responses: `arrayBuffer()`, `bytes()` and `blob()` on `Response`.
- `XMLHttpRequest`, with `upload.onprogress`, `responseType` (`text`, `json`, `arraybuffer`, `blob`) and `abort()`.
- `<img>` loads from `http(s)` URLs. Before, only app files and `data:` URLs loaded.
- `URLSearchParams` encodes a space as `+`, as browsers do.
- Text inputs: a one-line `<input>` centers its text and caret in a taller box, and the caret blinks. It hides when the window is inactive. A selection in an input or textarea (Cmd+A, Shift+arrows, dragging) is now drawn; before, it was invisible.
- Scrollbars: scrolling elements show a macOS-style overlay thumb while they scroll. It fades out after about 0.7 s, and it can be dragged while it shows. Before, no scrollbar was drawn.
- `examples/chat`: the toolbar uses matching SVG icons, and shortcut hints say Ctrl on Windows.
- `examples/chat`: a 📎 button attaches any file (up to 10 MB). The file starts uploading as soon as it is attached, with a progress bar, and the message shows an image or a file card. Set `CHAT_UPLOAD_URL` to upload to another endpoint, such as `https://httpbin.org/anything`.

### 0.8.0

- `<hui-composer>`, a message composer in the style of Slack's, built into hui:
  - **Formatting:** bold, italic, strike, inline code, links, bulleted and numbered lists (with indent), quotes and code blocks, from a toolbar, Slack's shortcuts or markdown typed as you go (`*bold*`, `- `, `> `, three backticks).
  - **Chips:** @mentions and other chips, with autocomplete through the `trigger` event and `complete()`. The app draws the list.
  - **Keys:** Enter sends (`submit`), except in lists and code blocks and when an input method is confirming a word. Undo and redo work, and so do copy and paste that keep formatting, including rich paste from other apps.
  - **Value:** JSON blocks close to Slack's rich text, plus `text` and `markdown`.
  - **Styling and frameworks:** page CSS styles it (`hc-*` classes). It works from React, Vue and Svelte through a ref, and the `hui-rs` npm package types it.
  - **Speed:** a keystroke on a 2,000-character message takes under 2 ms.
- `examples/chat` uses `<hui-composer>`, with a formatting toolbar, @mention, #channel and :emoji: completion, and messages rendered from their blocks.
- `Range.getClientRects()`/`getBoundingClientRect()` and `document.caretPositionFromPoint()`, from text layout.
- macOS text services (the press-and-hold accent menu, dictation, reconversion) now see the real text and selection of an `<input>`, `<textarea>` or composer, and can replace committed text. They used to see an empty field.
- Paste events carry `text/html` from the clipboard.

### 0.7.0

- `WebSocket` and `EventSource` with the browser API, for live data such as chat. Each connection runs on a Rust thread and wakes the window when a message arrives; `wss` uses rustls.
- Scrolling from scripts: `scrollTop`/`scrollLeft` (read and set), `scrollHeight`, `clientHeight`, `scrollTo`, `scrollBy`, `scrollIntoView` (scroll containers too), `window.scrollY`, and `scroll` events on elements and the page.
- Real `IntersectionObserver` (with `root`, `rootMargin`, thresholds, and clipping by scroll containers) and `ResizeObserver`, so infinite scroll, read markers and virtual lists work. They were no-ops.
- `getBoundingClientRect` is right for a scrolled element: it no longer moves by its own scroll offset.
- Copy, cut and paste work in text fields (Cmd+C, Cmd+X, Cmd+V); they did nothing before.
- Cmd+V sends a `paste` event to the focused element with `clipboardData`: the text, and pasted images as `File`s, so a chat box can take a screenshot. Cancelling it stops the text going into a field.
- `navigator.clipboard.readText()` and `writeText()`.
- Files dragged onto the window from Finder send `dragenter`, `dragover`, `dragleave` and `drop` events. A drop's `dataTransfer.files` can be read like files from a file input.
- `Notification` (with `requestPermission`, `tag`, and `click`, `show` and `close` events) posts macOS notifications, and `navigator.setAppBadge(n)` puts a count on the dock icon. In a bundled app (`hui bundle`), clicking a notification brings the window forward and fires `click`. `hui run` and `hui dev` show notifications through `osascript`, which cannot report clicks, because macOS only lets bundled apps use its notification center.
- Input methods (Chinese, Japanese, Korean) send `compositionstart`, `compositionupdate` and `compositionend`, and `keydown` and `input` events during a composition have `isComposing` set. A chat box can then tell the Enter that confirms a word from the Enter that sends.
- `examples/chat`: a Slack-style client with its own local chat server. It has channels with unread counts, 10,000 messages of history that load as you scroll up, and a `<textarea>` composer: Enter sends, but not the Enter that confirms an input-method word. The composer also does @mention completion, `*bold*`/`_italic_`/`` `code` ``, pasted or dropped images, and notifications. A test drives it headless against the same server.
- Backgrounds and borders of inline elements are drawn (a `<code>` span, a highlighted mention, a link with a background).
- An exception in an event listener or observer callback is reported like any uncaught error (red bar and terminal), with its message. It was printed to stdout without the message.
- `replaceChildren` and `document.hasFocus()`.
- Text fields have `selectionStart`, `selectionEnd`, `selectionDirection`, `setSelectionRange`, `select()` and `setRangeText`, for features such as @mention completion in a `<textarea>`.
- Long pages are fast: only what is inside the window (or a scroll container's visible area) is drawn, and layout reruns only when an event handler or observer changed the DOM. With 10,000 chat messages, drawing a frame went from 112 ms to 1 ms, and a scroll frame takes about 6 ms.

### 0.6.0

- `hui bundle <dir>` makes a macOS app (`<title>.app`) from a built front end, with no Rust toolchain needed. Its `localStorage` is kept per bundle identifier (`App::storage_key`).
- History routing: `location.pathname` starts at `/`, `pushState`/`back`/`forward` restore the right URL, and in-app links navigate with `popstate`, so `BrowserRouter`-style routers work. `http(s)` and `mailto` links open in the system browser.
- `App::embed` runs a whole folder compiled into the binary (`include_dir`), so a Rust app can ship a front end's `dist` and its commands as one file.
- CI runs the tests and the front-end path (a fresh Vite React app → `npm i -D hui-rs` → `npx hui dev` → `npx hui bundle`) on every push.
- An npm package, `hui-rs`, for front-end projects: `npx hui dev` runs `vite build --watch` with a window that reloads, `import { invoke, on } from "hui-rs"` is typed, and npm installs only the binary for your Mac.
- The official Vite templates for React, Vue, Svelte and TypeScript run unchanged (`examples/vite`), tested by clicking through each.
- SVG images are drawn: `<img src="x.svg">`, inline `<svg>`, `data:` SVGs, and sprite icons (`<use href="icons.svg#name">`).
- `letter-spacing`, CSS border triangles, and `ui-monospace`/`monospace` drawn in Menlo as Chrome does on macOS.
- `DocumentFragment` is a real node, with `template.content`, `document.importNode` and `CSS.escape` (Svelte 5 needs them).

### 0.5.0

- Call Rust from JavaScript: `App::command` and `hui.invoke`, and events back with `App::emitter` and `hui.on`. `App::dir` and `App::dev` build folder apps the same way. See `examples/native`.
- `innerHTML` and `insertAdjacentHTML` now work. They did nothing before, because Blitz had no HTML parser for fragments. `outerHTML` writes valid HTML.
- Unhandled promise rejections, such as an error in an `async` listener or after a module's top-level `await`, are now reported in the error bar and the terminal.
- Prebuilt `hui` binaries for macOS (Apple silicon and Intel) on each GitHub Release, with the examples. `cargo binstall hui-rs` uses them.

### 0.4.0

- `<input type="file">` opens the system file picker. `File`, `Blob` and files in `FormData`; scripts can read only the files the user picked.
- `TextDecoder` now decodes non-ASCII UTF-8 correctly.
- Drawing: radial gradients, linear gradients with any number of stops, transforms, elliptical corners, and rounded borders with a color per side.

### 0.3.0

- Forms: `submit` and `reset` events with `required` checks, `FormData`, `<select>` with a popup list, radio groups, labels, range inputs, masked passwords, textarea values, and IME text input.
- Clicks follow the browser's activation order, so `preventDefault()` on a checkbox, submit button or label works.
- CSS transitions and `@keyframes` animations.
- `hui dev`: reloads the app when a file changes, with an F12 element inspector.

### 0.2.0

- Real CSS: pages are styled and laid out by Blitz (Stylo, Taffy, parley). The Tailwind-style class mapping from 0.1 is removed; use a `<style>` block or any CSS.
- A real DOM in JavaScript: tree changes, `querySelector`, `classList`, `dataset`, `style`, and events with capture and bubbling.
- Keyboard input and text editing in `<input>`, checkboxes, `:hover` and focus.
- An event loop: timers, promises, ES modules, `<link>` stylesheets, `fetch`, `localStorage`, and `location.hash`.
- Preact, Vue 3 and React 18 run unchanged.
- CSS drawing: gradients, shadows, outlines, clipping, scrolling, `z-index`, fixed positioning, images and list markers, checked against Chrome.
- `hui shot` renders a page offscreen to a PNG (`screenshot` feature).
- GPUI is now `gpui-pre` 0.3, the version gpui-kit uses.

### 0.1.1

- API docs on docs.rs: a full guide to the supported HTML, JavaScript and classes.
- Closing the window now quits the app.

### 0.1.0

- First release: the `hui create` and `hui run` commands, and the `hui` library (`App`, `run`, `create`).
- HTML to GPUI rendering, a QuickJS DOM API with click events, and Tailwind-style classes.

## License

[MIT](LICENSE)
