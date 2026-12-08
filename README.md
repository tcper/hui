<div align="center">

# hui

**Write desktop apps in HTML + JS. Rendered natively by GPUI. No browser inside.**

[![crates.io](https://img.shields.io/crates/v/hui-rs.svg)](https://crates.io/crates/hui-rs)
[![docs.rs](https://img.shields.io/docsrs/hui-rs)](https://docs.rs/hui-rs)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/rust-2024-orange.svg)
![Platform](https://img.shields.io/badge/platform-macOS-lightgrey.svg)
![Binary size](https://img.shields.io/badge/binary-~3%20MB-brightgreen.svg)
![Status](https://img.shields.io/badge/status-experimental-yellow.svg)

**[Website](https://tcper.github.io/hui)** · **[API docs](https://tcper.github.io/hui/api/hui/)** · **[crates.io](https://crates.io/crates/hui-rs)**

<img src="https://raw.githubusercontent.com/tcper/hui/main/docs/screenshot.png" alt="The hui starter app: a counter window drawn by GPUI from index.html" width="720">

</div>

---

hui (**H**TML **UI**) turns an `index.html` and a `main.js` into a native desktop window.
The HTML is parsed into [GPUI](https://www.gpui.rs) elements, the GPU-accelerated UI toolkit behind the [Zed](https://zed.dev) editor.
The JavaScript runs in an embedded [QuickJS](https://bellard.org/quickjs/) engine with a small DOM API.

There is no WebView, no Chromium and no system browser. The whole runtime is one Rust binary of about **3 MB**.

## Why

| | Electron | Tauri | **hui** |
|---|---|---|---|
| Renderer | Bundled Chromium | System WebView | **GPUI (native, GPU)** |
| JS engine | V8 | The WebView's | **QuickJS (embedded)** |
| Hello-world size | ~100 MB+ | ~2–10 MB | **~3 MB** |
| Looks the same on every OS | Yes | No (three engines) | Yes (one renderer) |
| Runs real websites | Yes | Yes | **No**, by design |

hui is not a browser. It is for small apps that you want to describe with familiar HTML, classes and a bit of JS, without shipping a web engine.

## Quick start

Install the CLI (needs a [Rust toolchain](https://rustup.rs)):

```sh
cargo install hui-rs
```

hui is published on crates.io as [`hui-rs`](https://crates.io/crates/hui-rs), because `hui` was taken. The command it installs is `hui`.

Create and run a project:

```sh
hui create myapp
cd myapp
hui run
```

## Hello, hui

`index.html`

```html
<!doctype html>
<html>
<head>
  <title>Hello hui</title>
</head>
<body class="p-6 flex flex-col gap-4 bg-[#f7f7f8]">
  <h1>Hello, hui</h1>
  <div class="flex items-center gap-3">
    <span>Count:</span>
    <span id="count" class="text-2xl font-bold">0</span>
  </div>
  <div>
    <button id="inc">+1</button>
    <button onclick="reset()" class="bg-[#6b7280]">Reset</button>
  </div>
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
index.html ──html5ever──▶ DOM (Rust arena) ──render──▶ GPUI elements ──▶ GPU
                              ▲      │
              textContent,    │      │ click
              setAttribute    │      ▼
main.js ──────────────── QuickJS ◀── __dispatch(node, "click")
```

1. **Parse.** `index.html` is parsed with `html5ever` into a small DOM that Rust owns.
2. **Script.** QuickJS runs a prelude that defines `document`, `Element` and `console`, then your scripts.
3. **Render.** Each frame, the DOM is walked into GPUI `div`s. Tag defaults and classes become GPUI style calls.
4. **Events.** A click calls back into JS, your handler changes the DOM, and GPUI redraws.

## What's supported

### HTML

| Tags | Behavior |
|---|---|
| `div`, `p`, `section`, … | Block layout |
| `h1` `h2` `h3` | Large bold text |
| `span` `a` `b` `strong` `i` `em` `code` `label` `small` | Inline. Mixed with text, they flow in a row |
| `button` | A styled, clickable button |
| `title` | The window title |
| `script` | `src="..."` or inline, run in document order |

### JavaScript

```js
document.getElementById(id)
el.textContent            // get / set
el.className              // get / set
el.getAttribute(name)
el.setAttribute(name, value)
el.addEventListener("click", fn)
<button onclick="...">    // inline handlers, with `event` and `this`
console.log(...)
```

### Classes (Tailwind-style)

| Group | Classes |
|---|---|
| Layout | `flex` `flex-col` `flex-row` `flex-wrap` `flex-1` `grow` `shrink-0` `hidden` `overflow-hidden` |
| Alignment | `items-{start,center,end}` `justify-{start,center,end,between}` |
| Spacing | `p-N` `px-N` `py-N` `pt/pb/pl/pr-N` `m-N` `mx/my/mt/mb/ml/mr-N` `gap-N` `gap-x-N` `gap-y-N` (N × 0.25 rem, or `px`) |
| Size | `w-N` `h-N` `size-N` `w-full` `h-full` `size-full` |
| Text | `text-{xs,sm,base,lg,xl,2xl,3xl}` `font-{medium,semibold,bold}` `italic` `underline` `text-{left,center,right}` |
| Color | `bg-*` `text-*` `border-*` with `[#rrggbb]` or `white` `black` `gray` `red` `green` `blue` `yellow` `purple` `transparent` |
| Shape | `rounded` `rounded-{md,lg,xl,full}` `border` `border-2` `cursor-pointer` |

Unknown classes are ignored.

## Roadmap

- [ ] `document.createElement`, `appendChild`, `removeChild`
- [ ] `setTimeout` / `setInterval`
- [ ] `<input>` and `<textarea>`
- [ ] `fetch`
- [ ] Hot reload on file save
- [ ] More events (`input`, `keydown`, `mouseenter`)
- [ ] `hui build`: bundle a project into one app binary (today: use the library with `include_str!`)
- [ ] Linux and Windows testing

## Project layout

```
src/
├── lib.rs          Public API (App, run, create) and the GPUI renderer
├── main.rs         The `hui` CLI
├── dom.rs          HTML parsing, the DOM, and the QuickJS bindings
├── prelude.js      The JS-side DOM API
├── style.rs        Tag defaults and the class → GPUI mapping
└── template/       The project that `hui create` writes
```

## Documentation

The website is **[tcper.github.io/hui](https://tcper.github.io/hui)**.
The full guide and API reference are at [tcper.github.io/hui/api/hui](https://tcper.github.io/hui/api/hui/) and on [docs.rs/hui-rs](https://docs.rs/hui-rs): supported tags, the JavaScript API, every class, and the page lifecycle.

## Development

```sh
cargo test               # parses the template, clicks, and checks the DOM
cargo run -- run path/to/project
cargo build --release    # ~3 MB binary in target/release/hui
```

GPUI is built with its `runtime_shaders` feature, so you do not need Xcode's Metal Toolchain.

## Status

The latest release is **v0.1.1**, on [crates.io](https://crates.io/crates/hui-rs) and as a [GitHub tag](https://github.com/tcper/hui/releases/tag/v0.1.1).

hui is an early experiment. Until 1.0, minor versions may break the API, and the HTML/CSS/DOM coverage is small on purpose.
Issues and pull requests are welcome.

## Changelog

### 0.1.1

- API docs on docs.rs: a full guide to the supported HTML, JavaScript and classes.
- Closing the window now quits the app.

### 0.1.0

- First release: the `hui create` and `hui run` commands, and the `hui` library (`App`, `run`, `create`).
- HTML to GPUI rendering, a QuickJS DOM API with click events, and Tailwind-style classes.

## License

[MIT](LICENSE)
