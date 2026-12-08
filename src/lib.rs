//! Write desktop apps in HTML + JS, rendered natively by [GPUI](https://www.gpui.rs).
//!
//! hui parses an `index.html` into GPUI elements and runs its scripts in an embedded
//! [QuickJS](https://bellard.org/quickjs/) engine with a small DOM API.
//! There is no WebView and no browser engine.
//!
//! hui is not a browser. It supports a small, deliberate subset of HTML, CSS and the DOM,
//! listed below. Anything not listed is ignored.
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
//!     <body class="p-6 flex flex-col gap-3">
//!       <h1 id="greeting">Hello</h1>
//!       <button id="wave">Wave</button>
//!       <script src="main.js"></script>
//!     </body>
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
//! 1. The HTML is parsed into a DOM that Rust owns.
//! 2. The `<title>` becomes the window title.
//! 3. Scripts run once, in document order: `<script src="...">` and inline `<script>`.
//! 4. GPUI draws the `<body>`. After every event, the page is drawn again from the DOM.
//!
//! A script error does not close the app. It shows in a red bar at the top of the window and
//! is printed to stderr.
//!
//! # HTML
//!
//! | Tags | Behavior |
//! |---|---|
//! | `div`, `p`, `section`, and other block tags | Block layout, children stacked |
//! | `h1`, `h2`, `h3` | Large bold text |
//! | `span` `a` `b` `strong` `i` `em` `code` `label` `small` | Inline. Mixed with text, they flow in a row |
//! | `button` | A styled, clickable button |
//! | `title` | The window title |
//! | `script` | Run once, in order |
//! | `style`, `head`, `meta`, `link` | Ignored |
//!
//! Whitespace in text is collapsed, as in a browser.
//!
//! # JavaScript
//!
//! Scripts run in QuickJS, which supports modern JavaScript (ES2023).
//! Top-level `function` declarations are global, so inline handlers can call them.
//!
//! | API | Notes |
//! |---|---|
//! | `document.getElementById(id)` | Returns an element or `null` |
//! | `el.textContent` | Get, or set to replace the element's children with text |
//! | `el.className` | Get or set the `class` attribute; styles update on the next draw |
//! | `el.getAttribute(name)` / `el.setAttribute(name, value)` | Any attribute |
//! | `el.id`, `el.tagName` | Read only |
//! | `el.addEventListener("click", fn)` | `fn` gets `{ type, target, currentTarget }` |
//! | `onclick="..."` | Inline handler, with `event` and `this` |
//! | `console.log(...)`, `console.error(...)` | Printed to stdout |
//!
//! Only `click` events are sent. There is no `setTimeout`, `fetch`, `createElement` or
//! `<input>` yet.
//!
//! # Styling
//!
//! Elements are styled with Tailwind-style classes, mapped directly to GPUI:
//!
//! | Group | Classes |
//! |---|---|
//! | Layout | `flex` `flex-col` `flex-row` `flex-wrap` `flex-1` `grow` `shrink-0` `hidden` `overflow-hidden` |
//! | Alignment | `items-{start,center,end}` `justify-{start,center,end,between}` |
//! | Spacing | `p-N` `px-N` `py-N` `pt/pb/pl/pr-N` `m-N` `mx/my/mt/mb/ml/mr-N` `gap-N` `gap-x-N` `gap-y-N` |
//! | Size | `w-N` `h-N` `size-N` `w-full` `h-full` `size-full` |
//! | Text | `text-{xs,sm,base,lg,xl,2xl,3xl}` `font-{medium,semibold,bold}` `italic` `underline` `text-{left,center,right}` |
//! | Color | `bg-*` `text-*` `border-*` |
//! | Shape | `rounded` `rounded-{md,lg,xl,full}` `border` `border-2` `cursor-pointer` |
//!
//! `N` is a number of quarter rems, as in Tailwind: `p-4` is 1 rem. `N` can be a decimal
//! (`p-0.5`) or `px` (1 pixel).
//!
//! Colors are `[#rrggbb]` (for example `bg-[#f7f7f8]`) or one of `white` `black` `gray`
//! `red` `green` `blue` `yellow` `purple` `transparent`.
//!
//! Classes apply after the tag's defaults, so `class="bg-[#6b7280]"` on a `<button>`
//! replaces its blue background. Unknown classes are ignored.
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
mod style;

use dom::{Files, Kind, Page};
use gpui::{prelude::FluentBuilder, *};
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
    let files = Files::Dir(dir.as_ref().to_path_buf());
    let html = files.read("index.html").unwrap_or_else(|e| {
        eprintln!("{e}");
        exit(1);
    });
    open(&html, files);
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
        open(&self.html, Files::Embedded(self.files));
    }
}

fn open(html: &str, files: Files) {
    let page = Page::load(html, &files).unwrap_or_else(|e| {
        eprintln!("{e}");
        exit(1);
    });
    for e in &page.errors {
        eprintln!("{e}");
    }
    let title = page.dom.borrow().title.clone().unwrap_or_else(|| "hui".into());
    gpui_platform::application().run(move |cx: &mut gpui::App| {
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions { title: Some(title.into()), ..Default::default() }),
            ..Default::default()
        };
        let window = cx.open_window(options, |_, cx| cx.new(|_| View { page }));
        window.detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}

struct View {
    page: Page,
}

fn build(page: &Page, i: usize, cx: &mut Context<View>) -> AnyElement {
    let dom = page.dom.borrow();
    let node = &dom.nodes[i];
    let tag = match &node.kind {
        Kind::Text(t) => return t.clone().into_any_element(),
        Kind::Element { tag, .. } => tag.as_str(),
    };
    let inline_row = node.children.len() > 1
        && node.children.iter().all(|&c| matches!(&dom.nodes[c].kind, Kind::Text(_)) || style::is_inline(dom.tag(c)))
        && node.children.iter().any(|&c| matches!(&dom.nodes[c].kind, Kind::Element { .. }));
    let el = style::apply(div(), tag, dom.attr(i, "class"), inline_row);
    let clickable = node.listening || dom.attr(i, "onclick").is_some();
    let children: Vec<usize> = node.children.clone();
    drop(dom);
    let el = el.children(children.into_iter().map(|c| build(page, c, cx)));
    if !clickable {
        return el.into_any_element();
    }
    el.id(ElementId::Integer(i as u64))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.page.dispatch(i, "click");
            cx.notify();
        }))
        .into_any_element()
}

impl Render for View {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = self.page.dom.borrow().root;
        let errors = self.page.errors.clone();
        div()
            .size_full()
            .bg(white())
            .text_color(black())
            .flex()
            .flex_col()
            .when(!errors.is_empty(), |d| {
                d.child(
                    div()
                        .p_2()
                        .bg(rgb(0xfee2e2))
                        .text_color(rgb(0x991b1b))
                        .text_sm()
                        .children(errors),
                )
            })
            .child(div().flex_1().child(build(&self.page, root, cx)))
    }
}
