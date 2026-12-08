mod dom;
mod style;

use dom::{Kind, Page};
use gpui::{prelude::FluentBuilder, *};
use std::{fs, path::Path, process::exit};

const INDEX_HTML: &str = include_str!("template/index.html");
const MAIN_JS: &str = include_str!("template/main.js");

pub fn create(dir: &Path) -> Result<(), String> {
    if dir.exists() && fs::read_dir(dir).map_err(|e| e.to_string())?.next().is_some() {
        return Err(format!("{} already exists and is not empty", dir.display()));
    }
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    fs::write(dir.join("index.html"), INDEX_HTML).map_err(|e| e.to_string())?;
    fs::write(dir.join("main.js"), MAIN_JS).map_err(|e| e.to_string())?;
    Ok(())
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

fn run(dir: &Path) {
    let page = Page::load(dir).unwrap_or_else(|e| {
        eprintln!("{e}");
        exit(1);
    });
    for e in &page.errors {
        eprintln!("{e}");
    }
    let title = page.dom.borrow().title.clone().unwrap_or_else(|| "hui".into());
    Application::new().run(move |cx: &mut App| {
        let options = WindowOptions {
            titlebar: Some(TitlebarOptions { title: Some(title.into()), ..Default::default() }),
            ..Default::default()
        };
        cx.open_window(options, |_, cx| cx.new(|_| View { page })).unwrap();
        cx.activate(true);
    });
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[1..] {
        ["create", name] => match create(Path::new(name)) {
            Ok(()) => println!("Created {name}\n\n  cd {name}\n  hui run"),
            Err(e) => {
                eprintln!("{e}");
                exit(1);
            }
        },
        ["run"] => run(Path::new(".")),
        ["run", dir] => run(Path::new(dir)),
        _ => {
            eprintln!("usage:\n  hui create <name>\n  hui run [dir]");
            exit(2);
        }
    }
}
