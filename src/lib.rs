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
//! Or load a project folder at runtime with [`run`], and scaffold one with [`create`].
//! The `hui` command does both: `cargo install hui-rs`, then `hui create myapp` and
//! `hui run myapp`.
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
//! Drawn: backgrounds, linear gradients (first and last stop), borders, `border-radius`,
//! `box-shadow`, `outline`, `opacity`, `overflow` clipping and scrolling, `z-index`,
//! `position: fixed`, `<img>` with `object-fit`, `background-image: url()`, list markers,
//! and text with its font, weight, style, decorations and shadow. Not drawn yet: radial
//! gradients, transforms, filters, `clip-path` and masks.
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
//! | Layout | `getBoundingClientRect`, `offsetWidth`, `offsetHeight` |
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
//! | Network | `fetch` for app files (`fetch("data.json")`) and `http(s)` URLs, `Response`, `Headers` |
//! | Storage | `localStorage` (saved under `~/.hui/storage`), `sessionStorage` |
//! | Navigation | `location.hash` with `hashchange`, `history.pushState`, `popstate`, `URL`, `URLSearchParams` |
//! | Other | `performance.now`, `TextEncoder`, `TextDecoder`, `atob`, `btoa`, `structuredClone`, `matchMedia`, `navigator` |
//!
//! Files are served from the app root as `hui://app/`, so `/assets/x.js` and `./x.js` both
//! work. Imports must be relative or root paths; bare imports such as `import "react"`
//! need a bundler, as in a browser. Builds from Vite and similar tools load as they are.
//!
//! The browser builds of Preact, Vue 3 and React 18 run unchanged: see `examples/frameworks`
//! in the repository.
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
mod render;

use blitz_traits::events::{
    BlitzImeEvent, BlitzKeyEvent, BlitzPointerEvent, BlitzPointerId, BlitzWheelDelta, BlitzWheelEvent, KeyState,
    MouseEventButton, MouseEventButtons,
    PointerCoords, PointerDetails, UiEvent,
};
use dom::Page;
use files::Files;
use std::time::Instant;
use gpui::{prelude::FluentBuilder, *};
use keyboard_types::{Code, Key, Location};
use std::{fs, path::Path, process::exit};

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
    let dir = dir.as_ref();
    let files = Files::Dir(dir.to_path_buf());
    let html = files.read("index.html").unwrap_or_else(|e| {
        eprintln!("{e}");
        exit(1);
    });
    let key = fs::canonicalize(dir).map(|p| p.display().to_string()).unwrap_or_default();
    open(&html, files, &key);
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

/// An app whose HTML and scripts live in memory, so they can be compiled into the binary.
///
/// Use it with `include_str!` to ship a single executable with no files next to it.
///
/// ```ignore
/// hui::App::new(include_str!("ui/index.html"))
///     .file("main.js", include_str!("ui/main.js"))
///     .run();
/// ```
pub struct App {
    html: String,
    files: Vec<(String, String)>,
}

impl App {
    /// Creates an app from the contents of an `index.html`.
    pub fn new(index_html: impl Into<String>) -> Self {
        App { html: index_html.into(), files: vec![] }
    }

    /// Provides the contents for `<script src="path">` in the HTML.
    ///
    /// `path` must match the `src` attribute exactly. A `src` with no matching file
    /// shows an error in the window.
    pub fn file(mut self, path: impl Into<String>, contents: impl Into<String>) -> Self {
        self.files.push((path.into(), contents.into()));
        self
    }

    /// Opens the window and runs until it closes.
    pub fn run(self) {
        open(&self.html, Files::Embedded(self.files), "embedded");
    }
}

fn open(html: &str, files: Files, storage_key: &str) {
    let page = Page::load(html, files, storage_key).unwrap_or_else(|e| {
        eprintln!("{e}");
        exit(1);
    });
    for e in &page.errors {
        eprintln!("{e}");
    }
    let title = page.title.clone().unwrap_or_else(|| "hui".into());
    gpui_platform::application().run(move |cx: &mut gpui::App| {
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions { title: Some(title.into()), ..Default::default() }),
            ..Default::default()
        };
        let window = cx.open_window(options, |window, cx| cx.new(|cx| View::new(page, window, cx)));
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
    caches: render::Caches,
    marked: Option<std::ops::Range<usize>>,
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
        View { page, focus, reported: 0, wake: None, caches: Default::default(), marked: None }
    }

    fn editing_text(&self) -> bool {
        let doc = self.page.doc.borrow();
        doc.get_focussed_node_id()
            .and_then(|id| doc.get_node(id))
            .and_then(|n| n.element_data())
            .is_some_and(|e| e.text_input_data().is_some())
    }

    fn caret_bounds(&self) -> Option<Bounds<Pixels>> {
        let doc = self.page.doc.borrow();
        let id = doc.get_focussed_node_id()?;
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
    fn text_for_range(&mut self, _: std::ops::Range<usize>, _: &mut Option<std::ops::Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        None
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: 0..0, reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<std::ops::Range<usize>> {
        self.marked.clone()
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.marked.take().is_some() {
            self.send(UiEvent::Ime(BlitzImeEvent::Preedit(String::new(), None)), cx);
        }
    }

    fn replace_text_in_range(&mut self, _: Option<std::ops::Range<usize>>, text: &str, _: &mut Window, cx: &mut Context<Self>) {
        if self.marked.take().is_some() {
            self.send(UiEvent::Ime(BlitzImeEvent::Commit(text.to_string())), cx);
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
        self.page.resolve();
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

        let doc = self.page.doc.borrow();
        let mut boxes = vec![];
        let scroll = doc.viewport_scroll();
        render::Painter { doc: &doc, caches: &mut self.caches }.paint(
            doc.root_element().id,
            -scroll.x as f32,
            -scroll.y as f32,
            &mut boxes,
        );
        let page_bg = render::canvas_color(&doc);
        drop(doc);

        let errors = self.page.errors.clone();
        let popup = self.select_popup(cx);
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
                let pressed = e.pressed_button.is_some();
                this.send(UiEvent::PointerMove(pointer(e.position, e.pressed_button, pressed, &e.modifiers)), cx);
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &MouseDownEvent, window, cx| {
                window.focus(&this.focus, cx);
                if this.page.open_select.take().is_some() {
                    cx.notify();
                    return;
                }
                this.send(UiEvent::PointerDown(pointer(e.position, Some(e.button), true, &e.modifiers)), cx);
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, e: &MouseUpEvent, _, cx| {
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
                if k.key == "escape" && this.page.open_select.take().is_some() {
                    cx.notify();
                    return;
                }
                let printable = k.key_char.is_some() && !k.modifiers.control && !k.modifiers.platform && key_name(&k.key).is_none();
                if this.marked.is_some() || (printable && this.editing_text()) {
                    return;
                }
                this.send(UiEvent::KeyDown(key_event(k, KeyState::Pressed)), cx);
            }))
            .on_key_up(cx.listener(|this, e: &KeyUpEvent, _, cx| {
                this.send(UiEvent::KeyUp(key_event(&e.keystroke, KeyState::Released)), cx);
            }))
    }
}
