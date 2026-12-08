//! Write desktop apps in HTML + JS, rendered natively by GPUI.
//!
//! Run a project folder:
//!
//! ```no_run
//! hui::run("ui");
//! ```
//!
//! Or embed the UI in your binary:
//!
//! ```no_run
//! hui::App::new("<body><h1 id='t'>hi</h1><script src='main.js'></script></body>")
//!     .file("main.js", "document.getElementById('t').textContent = 'hello';")
//!     .run();
//! ```

mod dom;
mod style;

use dom::{Files, Kind, Page};
use gpui::{prelude::FluentBuilder, *};
use std::{fs, path::Path, process::exit};

const INDEX_HTML: &str = include_str!("template/index.html");
const MAIN_JS: &str = include_str!("template/main.js");

/// Writes the starter `index.html` and `main.js` into `dir`, which must be missing or empty.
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

/// Opens `dir/index.html` in a window. `<script src>` paths resolve against `dir`.
pub fn run(dir: impl AsRef<Path>) {
    let files = Files::Dir(dir.as_ref().to_path_buf());
    let html = files.read("index.html").unwrap_or_else(|e| {
        eprintln!("{e}");
        exit(1);
    });
    open(&html, files);
}

/// An app whose HTML and scripts live in memory, so they can be compiled into the binary.
pub struct App {
    html: String,
    files: Vec<(String, String)>,
}

impl App {
    pub fn new(index_html: impl Into<String>) -> Self {
        App { html: index_html.into(), files: vec![] }
    }

    /// Provides the contents for a `<script src="path">` in the HTML.
    pub fn file(mut self, path: impl Into<String>, contents: impl Into<String>) -> Self {
        self.files.push((path.into(), contents.into()));
        self
    }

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
    Application::new().run(move |cx: &mut gpui::App| {
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions { title: Some(title.into()), ..Default::default() }),
            ..Default::default()
        };
        cx.open_window(options, |_, cx| cx.new(|_| View { page })).unwrap();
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
