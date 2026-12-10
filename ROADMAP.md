# Roadmap: 90% of web apps

## Goal

Run the HTML, CSS and JavaScript that people write for apps, including the production
builds of React, Vue, Svelte and Preact, and draw them with GPUI.

"Done" is measured, not felt:

- TodoMVC in vanilla JS, React, Vue, Svelte, Preact and Alpine passes its scripted test.
- About 30 CSS fixture pages match Chrome screenshots within a pixel-diff tolerance.

Out of scope: canvas and WebGL, iframes, workers, `contenteditable`, video and audio,
shadow DOM, floats, real `<table>` layout, and printing.

## Architecture

| Layer | Crate | Role |
|---|---|---|
| HTML, DOM, CSS cascade, layout | `blitz-dom`, `blitz-html` | html5ever + Stylo (Firefox's style engine) + Taffy + parley |
| Drawing, window, input | GPUI (`gpui-pre` 0.3) | Draws the boxes and text that blitz laid out |
| JavaScript | QuickJS (`rquickjs`) | DOM bindings over blitz's `DocumentMutator` |
| Form widgets | `gpui-kit` (`gpui-base`) | Text input, select, checkbox |

GPUI does not run its own layout for page content. Blitz computes every box and every
line of text, and GPUI draws them at those positions. This keeps CSS behavior close to a
browser, because the cascade and layout come from browser-grade code.

## Phase 0: spike — done

`examples/spike.rs` renders `examples/spike.html` (grid, flex, custom properties, `calc()`,
`:nth-child`, absolute positioning, inline text with mixed styles).

Results:

- **Layout matches Chrome.** Card sizes, grid spans, flex rows and the absolutely positioned
  badge land in the same places. The paragraph wraps on the same words.
- **Speed.** Parse, cascade and layout of the page take about 60 ms in a release build.
- **Size.** The release binary is 8.2 MB, compared with 4.6 MB for hui without blitz.
- **GPUI version.** Stylo does not compile next to `gpui` 0.2.2 (a shared dependency
  conflicts). It compiles next to `gpui-pre` 0.3.16, which gpui-kit also uses. hui moves to
  `gpui-pre`.

Gaps found, all in the drawing code (status after phase 1):

- Fixed: `font-style: italic`, text decorations, the border color of one-sided borders, and
  text size on high-DPI screens (parley reports text in physical pixels).
- Open: list markers (`::marker`) are not drawn.
- Open: links with `margin-left` in a line of text overlap (see `examples/showcase` nav).
- Open: GPUI has one border color per box, so boxes with different colors per side use the
  first side's color.
- Open: text is drawn with GPUI's font lookup, not with the exact font that parley
  measured. The fix is to draw parley's glyph runs with the same font.

## Phase 1: DOM in JavaScript — done

Result: `examples/todo` (add, toggle, filter, clear, delete) works in a real window with
real typing and clicks, and the same flow runs headlessly in `cargo test`.

How it was built:

- Blitz's `EventDriver` turns GPUI mouse and keyboard input into DOM events. It also does
  hit testing, `:hover`, focus, click synthesis, checkbox toggling and text editing.
- JS listeners run inside Blitz's event dispatch, so `preventDefault` and
  `stopPropagation` reach Blitz's default actions.
- Node ids cross into JS as numbers. Each node has one JS wrapper, so `===` works.
- `document` is part of every event path, so listeners on `document` and `window` fire.
- `change` is sent after `input` for checkboxes and radios.

Left for later phases: `change` for text inputs, `KeyboardEvent.code`, wheel and scroll
events, and drag and drop.

The original plan for this phase:

- Rust classes bound with `#[rquickjs::class]`, backed by blitz's `DocumentMutator`.
  (Built instead as native functions over node ids with a JS wrapper layer, which was less code.)
- `createElement`, `createTextNode`, `appendChild`, `insertBefore`, `removeChild`,
  `replaceChild`, `cloneNode`, `textContent`, `innerHTML`.
- `classList`, `dataset`, `el.style`, `querySelector`, `querySelectorAll`, tree navigation.
- Events with capture and bubbling, `preventDefault`, `stopPropagation`, using blitz hit
  testing. Mouse, keyboard and focus events. `:hover`, `:active` and `:focus` states.

Exit: vanilla TodoMVC works.

## Phase 2: CSS drawing — done

Result: eight fixture pages in `tests/visual` (boxes, gradients, text, lists, overflow,
positioning, images, layout) match Chrome. `cargo test --features screenshot --test visual`
renders each page offscreen, compares it with Chrome's rendering at the same size, and fails
when more than 0.5% of pixels differ (1.5% for `boxes`). Diff images go to `target/visual/`.

What was added:

- Offscreen rendering with GPUI's headless Metal renderer: `hui::screenshot` and
  `hui shot <page> <out.png>`, behind the `screenshot` feature. No window opens.
- Clipping (`overflow`), group `opacity`, scrolling with the wheel (page and containers),
  `position: fixed`, and `z-index` paint order from Blitz's stacking contexts.
- Linear gradients, `box-shadow` (outer and inset), per-side border colors, `outline`,
  `text-shadow`, `<img>` with `object-fit` and rounded corners, `background-image: url()`
  with `cover` and `contain`, `data:` URLs, and list markers.
- Text is drawn with the exact font that parley measured, read from the font's name table.

Known gaps:

- GPUI has two-stop gradients. Linear gradients with more stops are drawn as bands when
  they run straight up, down, left or right; a diagonal one keeps its first and last stops.
  Radial gradients are drawn as 48 nested ellipses (fixed after phase 5).
- GPUI has no group opacity layers, so nested content in a semi-transparent parent blends
  slightly differently from Chrome.
- GPUI cannot transform a layer. `translate` is drawn exactly. A rotated or scaled box
  draws its background color and borders as transformed paths, but its text, images and
  children are only moved, not rotated or scaled (fixed in part after phase 5). Elliptical
  corners and rounded borders with a color per side are drawn as paths too.
- Filters, `clip-path` and masks are not drawn.
- Blitz's inline layout ignores horizontal margins on inline elements (see the showcase nav).

The original plan for this phase:

Blitz already does the cascade and layout. This phase draws everything it computes:

- Backgrounds (colors, gradients, images), per-side borders, `border-radius`,
  `box-shadow`, `opacity`, `overflow` clipping, scrolling, `z-index`, and transforms.
- Text: exact fonts from parley, italics, decorations, `text-shadow`, list markers.
- Images: `<img>` and inline SVG.

Exit: the CSS fixture pages match Chrome screenshots.

## Phase 3: event loop and web APIs — done

Result: the browser builds of Preact, Vue 3 and React 18 run unchanged. In
`examples/frameworks`, each renders a todo app, takes typed input, adds items on Enter and
toggles checkboxes. `cargo test` drives all three through Blitz's input pipeline.

How it was built:

- Timers live in Rust. The window sleeps until the next one is due. Promise jobs run after
  every script, event, timer and network reply.
- One file source serves `<link>` stylesheets (a Blitz `NetProvider`), ES modules (a
  QuickJS loader) and `fetch`, with `hui://app/` as the base URL.
- Reading layout (`getBoundingClientRect`, `getComputedStyle`) recomputes styles and
  layout first, as browsers do.
- Checkboxes flip before `click` listeners run, without calling JS setters, as in
  browsers. React's change detection depends on this.

Not checked yet: a real Vite build, the official TodoMVC apps and their test suite,
Svelte, and binary `fetch` bodies (text only for now).

The original plan for this phase:

- Drain QuickJS's promise job queue between tasks. `setTimeout`, `setInterval`,
  `requestAnimationFrame`, `queueMicrotask`.
- `fetch` on a background thread, `localStorage` saved to disk, `URL`, `TextEncoder`.
- ES modules from local files, so Vite build output loads.

Exit: the React, Vue, Svelte and Preact TodoMVCs run.

## Phase 4: forms and input — done

Result: `examples/login` (email, password, select, radios, a checkbox inside its label,
textarea, range, submit with validation, reset) works, and `cargo test` drives it: typing,
Tab, Enter to submit, the select popup and arrow keys, label clicks, `:checked` styling,
multi-line textarea, dragging the range, reset, and IME composition.

How it was built:

- Clicks follow the browser's activation order: checkboxes and radios flip first, then
  listeners run, then the default action (submit, reset, label, select) unless prevented.
- A `submit` event, with constraint checks for `required`, is sent on submit-button clicks
  and on Enter in a text field (which clicks the form's default button). Blitz sends none.
  hui does not navigate after a submit that is not prevented.
- `FormData`, `form.elements`, `requestSubmit`, `reset`, `select.options`,
  `selectedIndex`, `new Option`, `defaultValue`, `defaultChecked` and `label.control`.
- `<select>` draws its selected option and opens a GPUI popup list. Range inputs, radios
  and checkboxes are drawn by hui. Password fields are masked.
- IME composition goes through GPUI's input handler into Blitz's preedit and commit events.

Workaround: Blitz's default action for clicks on a `<label>` recurses forever when the
label holds a control Blitz does not handle (such as a range input), so hui does label
activation itself and skips Blitz's.

Not checked: IME with a real input method (the GPUI glue is built, Blitz's side is tested),
`<select multiple>` lists, and the date and color inputs. (File inputs were added after
phase 5: they open GPUI's system file picker, and scripts can read only picked files.)

The original plan for this phase:

- `<input>` (text, checkbox, radio, range), `<textarea>`, `<select>`, `<button>`, forms and
  `submit`. `value` and `checked`. `input` and `change` events. Tab order and IME.

Exit: every TodoMVC passes its full scripted test, and a login form example works.

## Phase 5: polish — done

Result: CSS transitions and `@keyframes` animations run, and `hui dev` reloads the app when
a file changes and has an element inspector.

How it was built:

- Blitz runs transitions and animations through Stylo, given the current time. hui passed
  `0.0`, so nothing moved. Each frame now resolves at the real clock, and the window asks
  for frames (about 60 a second) while Blitz reports that something is animating. Layout
  reads from JS (`getBoundingClientRect`, `getComputedStyle`) see the current frame's values.
- `hui dev [dir]` checks the folder for changes four times a second (no file-watcher
  dependency) and loads the page again, with fresh JS state. A broken page keeps the old
  one running and prints the error.
- The console panel is the existing red error bar; `console.log` goes to the terminal.
- F12 in `hui dev` toggles the inspector: the element under the mouse is outlined with its
  selector and size, and a click prints its box and main computed styles to the terminal.

Not done: `transitionend` and `animationend` events (Blitz keeps its animation list
private), and a tree view in the inspector.

The original plan for this phase:

- CSS transitions and animations.
- `hui dev` with hot reload, a console panel and an element inspector.

## Phase 6: front-end projects — done

Result: a fresh `npm create vite` React app goes `npm i -D hui-rs` → `npx hui dev` →
`npx hui bundle` → a signed `.app`, and CI checks that path on every push. The React, Vue,
Svelte and vanilla TypeScript templates run unchanged (`examples/vite`), and React Router's
`BrowserRouter` works.

What it took, beyond the plan below: SVG images and sprite icons (`resvg`), letter-spacing,
CSS border triangles, Menlo for `monospace`, `innerHTML` (no fragment parser was installed),
real `DocumentFragment` nodes, `template.content`, `importNode`, `CSS.escape`, percent-encoded
`data:` URLs, and reports for unhandled promise rejections.

Not done: CSS 3D transforms (the templates' tilted hero logos stay flat), Vite's dev server
and hot module replacement. npm packages are staged from CI and go live when approved on
npmjs.com with two-factor authentication.

The plan:

Goal: a developer with a Vite project (React, Vue, Svelte or plain TypeScript) adds hui in a
minute, develops with a live window, and ships a Mac app, without touching Rust.

- The official `npm create vite` templates (react-ts, vue-ts, svelte-ts, vanilla-ts) build
  and run in hui unchanged, each with a test that clicks through it.
- An npm package, `hui-rs`, that carries the prebuilt binary the way esbuild does (one
  package per platform), with `npx hui dev` (runs `vite build --watch` and the window
  together), `npx hui run dist`, and TypeScript types for `hui.invoke` and `hui.on`.
- `hui bundle dist`: a double-clickable `MyApp.app` with the prebuilt runtime and the
  built files inside. No Rust toolchain needed.
- `location.pathname` and the history API work as history-based routers expect.
- `App::embed` compiles a whole `dist` folder, hashed file names and all, into a Rust binary
  that also registers commands.

Exit: a fresh `npm create vite` React app goes `npm i -D hui-rs` → `npx hui dev` →
`npx hui bundle` → a double-clickable `MyApp.app`, checked in CI.

Not in scope: Vite's dev server with hot module replacement, which needs modules over HTTP
and WebSockets. Rebuild-on-save with reload covers development for now.

## Phase 7: chat apps — done

Result: `examples/chat` is a Slack-style client against its own local server, and a test
drives it headless. It covers:
- channels with unread counts
- live messages over `WebSocket`
- a 10,000-message history that loads as you scroll up
- a `<textarea>` composer with @mention completion, formatting, and pasted or dropped images
- notifications and a dock badge

Per item:
1. `WebSocket` and `EventSource` work.
2. Scrolling APIs work, plus real `IntersectionObserver` and `ResizeObserver`.
3. Only visible boxes are drawn: one frame of 10,000 messages went from 112 ms to 1 ms, and a
   scroll frame takes about 6 ms.
4. The rich composer was moved to phase 8. The example uses a `<textarea>`, with the new
   `selectionStart`/`setSelectionRange`/`setRangeText`.
5. Input methods send composition events, and `isComposing` is set during a composition.
6. Color emoji already worked.
7. `Notification` and `navigator.setAppBadge` work.
8. The clipboard works (`navigator.clipboard`, `paste` events with images), and so do dropped
   files.

Found on the way:
- Copy and paste did nothing in text fields.
- `getBoundingClientRect` was wrong inside scrolled elements.
- Exceptions in listeners were nearly invisible.
- Inline elements drew no background.
- `replaceChildren` was missing.

Not checked:
- **In a real window:** pasting, dropping files, clicking a notification, and a real Chinese
  or Japanese input method. Each is tested headless, against simulated input.
- **`osascript` limits:** outside a bundle, notifications use `osascript` and report no clicks.
- **The rest of each frame:** Blitz still walks the whole tree on every frame (4-5 ms at
  10,000 messages).

The plan:

Goal: a Slack-style client (channels, a live message stream, a rich composer, notifications)
can be built in hui with ordinary web code, and stays smooth with long histories.

- `WebSocket` (and `EventSource`) with the browser API, run on a Rust thread and delivered
  through the event loop, so chat SDKs and `graphql-ws` work unchanged.
- Real `IntersectionObserver` and `ResizeObserver`, computed from Blitz's layout after each
  frame (they are no-ops today), so infinite scroll, "load older messages", read markers
  and virtual lists (TanStack Virtual, react-virtuoso) work.
- Long lists: a channel with 10,000 messages scrolls at 60 fps, and a new message does not
  restyle and repaint the whole page. Measure first, then fix what the profile shows
  (incremental style and layout, paint only what changed).
- A rich composer: `contenteditable` with the Selection and Range APIs, `beforeinput` and
  `input` events, so text with bold, links, line breaks and inline `@mention` chips can be
  edited. The target is one real editor (Lexical or TipTap) running its basic demo.
- IME: Chinese and Japanese input with the macOS input method, in `<input>`, `<textarea>`
  and the composer, with `compositionstart`/`update`/`end`.
- Emoji: color emoji (Apple Color Emoji) render in text and in the composer.
- `Notification` (macOS notification centre, click focuses the window and fires `click`)
  and a dock badge for unread counts.
- Clipboard and files: `navigator.clipboard` text read and write, pasting an image into the
  composer, and dropping files on the window (`dragover`/`drop` with `DataTransfer.files`).

Exit: `examples/chat`, a Slack-style client against a small local WebSocket server, with
channels, live messages, a 10,000-message history that scrolls smoothly, a composer with
mentions and pasted images, CJK input, and notifications. CI runs it headless and checks
messages arrive, scroll loads history, and the composer sends formatted text.

Not in scope: audio and video (calls, huddles, voice clips), `<canvas>`, and Windows or Linux.

## Phase 8: a message composer — done

Result: `<hui-composer>`, a message composer in the style of Slack's, built into hui. The design is
`design/2026-12-09-composer.md`; the build plan is `design/2026-12-09-composer-plan.md`.
- **What it does:** inline styles, lists, quotes, code blocks, chips with autocomplete, Slack's
  keys and shortcuts, markdown typed as you go, undo, paste that keeps formatting, and input
  methods. Its value is JSON blocks.
- **Where it's used:** the chat example's composer.
- **Speed:** a keystroke takes under 2 ms at 2,000 characters.

Instead of general `contenteditable`, which would have let editors like Lexical and TipTap run,
hui owns one composer scoped to chat. Its model and editing are JavaScript (`src/composer.js`).
Rust adds text geometry, exposed as the standard `Range.getClientRects()` and
`document.caretPositionFromPoint()`, so that work also counts toward phase 12.

Found on the way:
- macOS text services saw an empty text field.
- Paste events carried no HTML.

Not checked in a real window: input methods, the accent menu and dictation. They are tested
headless with simulated events.

## Phase 9: Windows

The design is `design/2026-12-10-windows.md`.

Goal: the same app folder runs on Windows 10 and 11 on x64 as it does on macOS.
GPUI already has a Windows backend; what ties hui to macOS is its native calls and the `.app`
packaging. They move into one `platform` module with a file per OS.

1. Builds and runs: macOS code moves to `platform/macos.rs`, the `objc2` crates become
   macOS-only, Windows gets fonts (`Segoe UI`, `Cascadia Mono`), `open_url` and storage, and a
   `windows-latest` CI job runs the tests.
2. Native parts: toast notifications that focus the window when clicked, the taskbar unread
   badge, rich-text copy and paste, and a check of emoji size under DirectWrite.
3. Shipping: `hui bundle` makes a folder with `<title>.exe`, a release build for x64,
   and a `win32-x64` npm package.

Exit: the chat example's scripted test passes on Windows CI, a mention raises a toast on a
Windows 11 PC, and `npx hui create demo && npx hui run` works there. macOS tests and visual
tests are unchanged.

GPUI 0.3.16 has no offscreen renderer on Windows, so `hui shot` and the Chrome screenshot
tests stay macOS-only; a Windows test compares layout positions with Chrome on Windows instead.

Not in scope: Linux, Windows on arm64, calls on Windows (phase 10 is macOS first), code
signing, installers (MSI, MSIX), the Microsoft Store and auto-update.

## Phase 10: calls

The design is `design/2026-12-10-calls.md`.

Goal: huddles in a Slack-style client. Ordinary web call code runs unchanged: `getUserMedia`,
`getDisplayMedia`, `enumerateDevices`, `RTCPeerConnection` with data channels, and `<audio>`
and `<video>` with `srcObject`. The engine is Google's libwebrtc through LiveKit's `libwebrtc`
crate, with macOS echo cancellation. The camera comes from AVFoundation.

1. Audio huddles: the microphone, peer connections, remote audio, output device choice, and a
   one-to-one voice huddle in `examples/chat`.
2. Video and screen sharing: the camera, `getDisplayMedia` (ScreenCaptureKit, macOS 12.3+), and
   `<video>` drawing with `object-fit`, repainting only its own box for each frame.
3. Voice clips: `MediaRecorder` (`audio/mp4`) and `<audio src>` playback.

Exit: `livekit-client` joins a room on a local `livekit-server --dev` with its default options,
publishes the microphone, camera and screen, and receives other participants. CI runs loopback
calls between two pages with fake devices (`HUI_FAKE_MEDIA=1`).

Media sits behind the `media` Cargo feature: off by default in the crate, on in the prebuilt
`hui` binary and the npm packages.

Not in scope: Web Audio, WebCodecs, end-to-end encryption, `<video src>` files, Windows and
Linux.

## Phase 11: canvas

Goal: `<canvas>` shows content. Rust code draws into it with anyrender, and pages draw into
it with the web's 2D API, so charts, diagrams, signatures and small animations work.

Today Blitz lays out a `<canvas>` as a box, but its pixels come from a renderer that hui does
not use. hui draws Blitz's boxes as GPUI elements (`src/render.rs`), and GPUI renders with
Metal. So a canvas shows its CSS background and border, and nothing inside.

The plan:

- **Canvases drawn from Rust:** an app registers one, for example `App::canvas("chart", |scene,
  width, height| ...)`, where `scene` is an anyrender `PaintScene`. `<canvas src="chart">`
  shows it. The page can ask for a redraw, and so can Rust (through an emitter-like handle).
- **Rasterizing:** hui renders the scene on the CPU with an anyrender backend
  (`anyrender_vello_cpu`, at the anyrender version Blitz uses), at the box's size in device
  pixels. It draws the result as a GPUI image, as it already does for SVG. A canvas is drawn
  again only when it is marked dirty or its size changes.
- **The 2D context in JavaScript:** `canvas.getContext("2d")` records drawing calls as
  anyrender commands, rasterized the same way. The calls are paths, `fillRect`/`strokeRect`,
  `arc`, transforms, `save`/`restore`, colors and gradients, `fillText`/`measureText`,
  `drawImage` and `getImageData`/`putImageData`. `width` and `height` set the bitmap size,
  and `toDataURL`/`toBlob` export it.
- **Speed:** measure what it costs to draw a full-window canvas every frame, and say plainly
  what frame rates CPU rasterizing allows.

Exit:
- **A chart:** Chart.js draws a line chart and a bar chart in a page, and resizes with the
  window.
- **A signature pad:** drawing follows the mouse.
- **A Rust example:** an app draws an animated anyrender scene into a canvas.
- **Comparisons:** a screenshot of each is compared against Chrome's rendering of the same
  2D drawing.

Not in scope:
- **GPU canvases** (wgpu textures, as in Dioxus Native). GPUI does not share a wgpu device, so
  this would mean sharing textures through IOSurface.
- **WebGL and WebGPU.**
- **`OffscreenCanvas` and canvases in workers.**

## Phase 12: contenteditable and web editors (later)

Goal: rich text editors from the web (Lexical, TipTap) run in hui.

- `contenteditable`: a caret and a selection inside editable elements, placing the caret by
  click and drag, typing, deleting, arrows, line breaks and input methods.
- The Selection and Range APIs in full (live ranges, `getSelection`, `selectionchange`), and
  `beforeinput` with `inputType` and `getTargetRanges`.
- `MutationObserver`, which editors use to notice DOM changes. It does nothing today.

Exit: Lexical's (or TipTap's) basic demo runs: type, bold, make a list, undo, paste.

## Related work

- [gpui-kit](https://github.com/longbridge/gpui-kit) `gpui-shell` scripts GPUI from
  QuickJS with a builder API and deliberately has no DOM, HTML or CSS. hui is the
  complement: real HTML, CSS and DOM.
- [Blitz](https://github.com/DioxusLabs/blitz) provides the engine. Its own painter,
  `blitz-paint`, is the reference for how to draw each computed style.
