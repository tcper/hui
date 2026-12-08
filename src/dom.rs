use blitz_dom::{
    BaseDocument, Document, DocumentConfig, EventDriver, EventHandler, LocalName, Namespace,
    NodeId, QualName,
};
use blitz_html::HtmlDocument;
use blitz_traits::events::{DomEvent, DomEventData, EventState, UiEvent};
use blitz_traits::shell::{ColorScheme, Viewport};
use rquickjs::{CatchResultExt, Context as JsContext, Ctx, Function, Object, Runtime};
use std::{cell::Cell, cell::RefCell, fs, path::PathBuf, ptr, rc::Rc};

const PRELUDE: &str = include_str!("prelude.js");

thread_local! {
    // Points at the document while blitz's EventDriver holds it mutably, so JS listeners
    // called from inside event dispatch can still read and change the DOM.
    static DISPATCH_DOC: Cell<*mut BaseDocument> = const { Cell::new(ptr::null_mut()) };
}

pub type SharedDoc = Rc<RefCell<HtmlDocument>>;

fn with_doc<R>(doc: &SharedDoc, f: impl FnOnce(&mut BaseDocument) -> R) -> R {
    let p = DISPATCH_DOC.get();
    if p.is_null() {
        f(&mut doc.borrow_mut())
    } else {
        // SAFETY: set only for the duration of `JsEvents::handle_event`, from the `&mut`
        // that EventDriver lends to it, on this thread.
        f(unsafe { &mut *p })
    }
}

pub enum Files {
    Dir(PathBuf),
    Embedded(Vec<(String, String)>),
}

impl Files {
    pub fn read(&self, path: &str) -> Result<String, String> {
        match self {
            Files::Dir(dir) => {
                fs::read_to_string(dir.join(path)).map_err(|e| format!("{}: {e}", dir.join(path).display()))
            }
            Files::Embedded(files) => files
                .iter()
                .find(|(name, _)| name == path)
                .map(|(_, code)| code.clone())
                .ok_or_else(|| format!("{path}: not embedded; add it with App::file")),
        }
    }
}

fn qual(name: &str) -> QualName {
    QualName::new(None, Namespace::from("http://www.w3.org/1999/xhtml"), LocalName::from(name))
}

fn attr_qual(name: &str) -> QualName {
    QualName::new(None, Namespace::from(""), LocalName::from(name.to_ascii_lowercase()))
}

// ponytail: ids cross into JS as f64; exact while a slot's generation stays under 2^21
fn nid(id: f64) -> NodeId {
    NodeId::from_u64(id as u64)
}

fn jid(id: NodeId) -> f64 {
    id.as_u64() as f64
}

fn exists(d: &BaseDocument, id: f64) -> bool {
    id >= 0.0 && d.get_node(nid(id)).is_some()
}

fn ids(v: impl IntoIterator<Item = NodeId>) -> Vec<f64> {
    v.into_iter().map(jid).collect()
}

fn detach(d: &mut BaseDocument, id: NodeId) {
    if d.get_node(id).is_some_and(|n| n.parent.is_some()) {
        d.mutate().remove_node(id);
    }
}

fn bind<'js>(ctx: &Ctx<'js>, doc: &SharedDoc) -> rquickjs::Result<()> {
    let o = Object::new(ctx.clone())?;
    macro_rules! native {
        ($name:literal, |$d:ident $(, $a:ident : $t:ty)*| $body:expr) => {{
            let shared = doc.clone();
            o.set($name, Function::new(ctx.clone(), move |$($a: $t),*| with_doc(&shared, |$d| $body))?)?;
        }};
    }

    native!("root", |d| jid(d.root_node().id));
    native!("byId", |d, id: String| d.get_element_by_id(&id).map_or(-1.0, jid));
    native!("qs", |d, scope: f64, sel: String| {
        let r = if nid(scope) == d.root_node().id {
            d.query_selector(&sel)
        } else {
            d.query_selector_in(nid(scope), &sel)
        };
        r.ok().flatten().map_or(-1.0, jid)
    });
    native!("qsa", |d, scope: f64, sel: String| {
        let r = if nid(scope) == d.root_node().id {
            d.query_selector_all(&sel)
        } else {
            d.query_selector_all_in(nid(scope), &sel)
        };
        r.map(ids).unwrap_or_default()
    });
    native!("matches", |d, id: f64, sel: String| d.matches_selector(nid(id), &sel).unwrap_or(false));
    native!("create", |d, tag: String| jid(d.mutate().create_element(qual(&tag.to_ascii_lowercase()), vec![])));
    native!("createText", |d, s: String| jid(d.mutate().create_text_node(&s)));
    native!("createComment", |d, s: String| jid(d.mutate().create_comment_node(&s)));
    native!("type", |d, id: f64| match d.get_node(nid(id)) {
        Some(n) if n.is_element() => 1,
        Some(n) if n.is_text_node() => 3,
        Some(n) if n.id == d.root_node().id => 9,
        Some(_) => 8,
        None => 0,
    });
    native!("tag", |d, id: f64| d
        .get_node(nid(id))
        .and_then(|n| n.element_data())
        .map(|e| e.name.local.to_string())
        .unwrap_or_default());
    native!("parent", |d, id: f64| d
        .get_node(nid(id))
        .and_then(|n| n.parent)
        .map_or(-1.0, jid));
    native!("children", |d, id: f64| d
        .get_node(nid(id))
        .map(|n| ids(n.children.iter().copied()))
        .unwrap_or_default());
    native!("text", |d, id: f64| d.get_node(nid(id)).map(|n| n.text_content()).unwrap_or_default());
    native!("setText", |d, id: f64, s: String| {
        let Some(node) = d.get_node(nid(id)) else { return };
        if node.is_element() {
            let kids: Vec<NodeId> = node.children.to_vec();
            let mut m = d.mutate();
            for k in kids {
                m.remove_node(k);
            }
            if !s.is_empty() {
                let t = m.create_text_node(&s);
                m.append_children(nid(id), &[t]);
            }
        } else {
            d.mutate().set_node_text(nid(id), &s);
        }
    });
    native!("attr", |d, id: f64, name: String| d
        .get_node(nid(id))
        .and_then(|n| n.element_data())
        .and_then(|e| e.attr(LocalName::from(name.to_ascii_lowercase())).map(str::to_string)));
    native!("attrNames", |d, id: f64| d
        .get_node(nid(id))
        .and_then(|n| n.element_data())
        .map(|e| e.attrs().iter().map(|a| a.name.local.to_string()).collect::<Vec<_>>())
        .unwrap_or_default());
    native!("setAttr", |d, id: f64, name: String, value: String| {
        if exists(d, id) {
            d.mutate().set_attribute(nid(id), attr_qual(&name), &value);
        }
    });
    native!("removeAttr", |d, id: f64, name: String| {
        if exists(d, id) {
            d.mutate().clear_attribute(nid(id), attr_qual(&name));
        }
    });
    native!("insert", |d, parent: f64, child: f64, before: f64| {
        if !exists(d, parent) || !exists(d, child) {
            return;
        }
        detach(d, nid(child));
        let mut m = d.mutate();
        if before >= 0.0 {
            m.insert_nodes_before(nid(before), &[nid(child)]);
        } else {
            m.append_children(nid(parent), &[nid(child)]);
        }
    });
    native!("remove", |d, id: f64| {
        if exists(d, id) {
            detach(d, nid(id));
        }
    });
    native!("clone", |d, id: f64| {
        if exists(d, id) { jid(d.mutate().deep_clone_node(nid(id))) } else { -1.0 }
    });
    native!("setInnerHTML", |d, id: f64, html: String| {
        if exists(d, id) {
            d.mutate().set_inner_html(nid(id), &html);
        }
    });
    native!("outerHTML", |d, id: f64| d.get_node(nid(id)).map(|n| n.outer_html()).unwrap_or_default());
    native!("setStyle", |d, id: f64, prop: String, value: String| {
        if exists(d, id) {
            d.mutate().set_style_property(nid(id), &prop, &value);
        }
    });
    native!("removeStyle", |d, id: f64, prop: String| {
        if exists(d, id) {
            d.mutate().remove_style_property(nid(id), &prop);
        }
    });
    native!("computed", |d, id: f64, prop: String| {
        if exists(d, id) { d.resolved_style_value(nid(id), &prop) } else { String::new() }
    });
    native!("rect", |d, id: f64| d
        .get_client_bounding_rect(nid(id))
        .map(|r| vec![r.x as f64, r.y as f64, r.width as f64, r.height as f64])
        .unwrap_or_else(|| vec![0.0; 4]));
    native!("value", |d, id: f64| {
        let el = d.get_node(nid(id)).and_then(|n| n.element_data());
        el.and_then(|e| e.text_input_data().map(|t| t.editor.raw_text().to_string()))
            .or_else(|| el.and_then(|e| e.attr(LocalName::from("value")).map(str::to_string)))
            .unwrap_or_default()
    });
    native!("setValue", |d, id: f64, v: String| {
        if exists(d, id) {
            d.mutate().set_attribute(nid(id), attr_qual("value"), &v);
        }
    });
    native!("checked", |d, id: f64| d
        .get_node(nid(id))
        .and_then(|n| n.element_data())
        .and_then(|e| e.checkbox_input_checked())
        .unwrap_or(false));
    native!("setChecked", |d, id: f64, on: bool| {
        if let Some(c) = d
            .get_node_mut(nid(id))
            .and_then(|n| n.element_data_mut())
            .and_then(|e| e.checkbox_input_checked_mut())
        {
            *c = on;
        }
    });
    native!("focus", |d, id: f64| {
        if exists(d, id) {
            d.set_focus_to(nid(id));
        }
    });
    native!("blur", |d| d.clear_focus());
    native!("focused", |d| d.get_focussed_node_id().map_or(-1.0, jid));
    o.set("log", Function::new(ctx.clone(), |s: String| println!("{s}"))?)?;
    ctx.globals().set("__dom", o)
}

fn event_detail<'js>(ctx: &Ctx<'js>, data: &DomEventData) -> rquickjs::Result<Object<'js>> {
    let o = Object::new(ctx.clone())?;
    match data {
        DomEventData::MouseMove(p)
        | DomEventData::MouseDown(p)
        | DomEventData::MouseUp(p)
        | DomEventData::Click(p)
        | DomEventData::DoubleClick(p)
        | DomEventData::ContextMenu(p)
        | DomEventData::PointerMove(p)
        | DomEventData::PointerDown(p)
        | DomEventData::PointerUp(p)
        | DomEventData::MouseEnter(p)
        | DomEventData::MouseLeave(p)
        | DomEventData::MouseOver(p)
        | DomEventData::MouseOut(p) => {
            o.set("clientX", p.client_x())?;
            o.set("clientY", p.client_y())?;
            o.set("button", p.button as i32)?;
            o.set("shiftKey", p.mods.shift())?;
            o.set("ctrlKey", p.mods.ctrl())?;
            o.set("altKey", p.mods.alt())?;
            o.set("metaKey", p.mods.meta())?;
        }
        DomEventData::KeyDown(k) | DomEventData::KeyUp(k) | DomEventData::KeyPress(k) => {
            o.set("key", k.key.to_string())?;
            o.set("code", k.code.to_string())?;
            o.set("repeat", k.is_auto_repeating)?;
            o.set("shiftKey", k.modifiers.shift())?;
            o.set("ctrlKey", k.modifiers.ctrl())?;
            o.set("altKey", k.modifiers.alt())?;
            o.set("metaKey", k.modifiers.meta())?;
        }
        DomEventData::Input(i) => o.set("value", i.value.clone())?,
        _ => {}
    }
    Ok(o)
}

struct JsEvents<'a> {
    js: &'a JsContext,
    errors: &'a mut Vec<String>,
}

impl EventHandler for JsEvents<'_> {
    fn handle_event(
        &mut self,
        chain: &[NodeId],
        event: &mut DomEvent,
        doc: &mut dyn Document,
        state: &mut EventState,
    ) {
        let mut guard = doc.inner_mut();
        let base: *mut BaseDocument = &mut *guard;
        DISPATCH_DOC.set(base);
        let r = self.js.with(|ctx| -> Result<u32, String> {
            let f: Function = ctx.globals().get("__dispatch").map_err(|e| e.to_string())?;
            let detail = event_detail(&ctx, &event.data).map_err(|e| e.to_string())?;
            f.call((ids(chain.iter().copied()), event.name(), event.bubbles, event.cancelable, detail))
                .catch(&ctx)
                .map_err(|e| e.to_string())
        });
        DISPATCH_DOC.set(ptr::null_mut());
        drop(guard);
        match r {
            Ok(flags) => {
                if flags & 1 != 0 {
                    state.prevent_default();
                }
                if flags & 2 != 0 {
                    state.stop_propagation();
                }
            }
            Err(e) => self.errors.push(format!("on{}: {e}", event.name())),
        }
    }
}

pub struct Page {
    pub doc: SharedDoc,
    pub errors: Vec<String>,
    pub title: Option<String>,
    js: JsContext,
    _rt: Runtime,
}

impl Page {
    pub fn load(html: &str, files: &Files) -> Result<Self, String> {
        let mut html_doc = HtmlDocument::from_html(html, DocumentConfig::default());
        html_doc.set_viewport(Viewport::new(800, 600, 1.0, ColorScheme::Light));
        let title = html_doc
            .query_selector("title")
            .ok()
            .flatten()
            .map(|t| html_doc.get_node(t).unwrap().text_content().trim().to_string());
        let scripts: Vec<(Option<String>, String)> = html_doc
            .query_selector_all("script")
            .unwrap_or_default()
            .into_iter()
            .map(|id| {
                let n = html_doc.get_node(id).unwrap();
                let src = n.element_data().and_then(|e| e.attr(LocalName::from("src"))).map(str::to_string);
                (src, n.text_content())
            })
            .collect();

        let doc = Rc::new(RefCell::new(html_doc));
        let rt = Runtime::new().map_err(|e| e.to_string())?;
        let js = JsContext::full(&rt).map_err(|e| e.to_string())?;
        js.with(|ctx| bind(&ctx, &doc)).map_err(|e| e.to_string())?;
        let mut page = Page { doc, errors: vec![], title, js, _rt: rt };
        page.eval("prelude.js", PRELUDE);
        for (src, inline) in scripts {
            match src {
                None => page.eval("<script>", &inline),
                Some(src) => match files.read(&src) {
                    Ok(code) => page.eval(&src, &code),
                    Err(e) => page.errors.push(e),
                },
            }
        }
        Ok(page)
    }

    pub fn eval(&mut self, name: &str, code: &str) {
        let r = self.js.with(|ctx| ctx.eval::<(), _>(code).catch(&ctx).map_err(|e| e.to_string()));
        if let Err(e) = r {
            self.errors.push(format!("{name}: {e}"));
        }
    }

    pub fn set_viewport(&mut self, width: u32, height: u32, scale: f32) {
        let mut doc = self.doc.borrow_mut();
        let w = (width as f32 * scale) as u32;
        let h = (height as f32 * scale) as u32;
        if doc.viewport().window_size != (w, h) || doc.viewport().hidpi_scale != scale {
            doc.set_viewport(Viewport::new(w, h, scale, ColorScheme::Light));
        }
    }

    pub fn resolve(&mut self) {
        self.doc.borrow_mut().resolve(0.0);
    }

    pub fn handle(&mut self, event: UiEvent) {
        let mut doc = self.doc.borrow_mut();
        let handler = JsEvents { js: &self.js, errors: &mut self.errors };
        EventDriver::new(&mut *doc, handler).handle_ui_event(event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blitz_traits::events::{
        BlitzKeyEvent, BlitzPointerEvent, BlitzPointerId, KeyState, MouseEventButton,
        MouseEventButtons, PointerCoords, PointerDetails,
    };

    fn click_at(page: &mut Page, x: f32, y: f32) {
        let ev = |buttons| BlitzPointerEvent {
            id: BlitzPointerId::MOUSE,
            is_primary: true,
            coords: PointerCoords { page_x: x, page_y: y, screen_x: x, screen_y: y, client_x: x, client_y: y },
            button: MouseEventButton::Main,
            buttons,
            mods: Default::default(),
            details: PointerDetails::default(),
            element: Default::default(),
            active_pointers: Default::default(),
        };
        page.handle(UiEvent::PointerDown(ev(MouseEventButtons::Primary)));
        page.handle(UiEvent::PointerUp(ev(MouseEventButtons::None)));
    }

    fn click(page: &mut Page, sel: &str) {
        page.resolve();
        let (x, y) = center(page, sel);
        click_at(page, x, y);
    }

    fn key(page: &mut Page, k: keyboard_types::Key, text: Option<&str>) {
        for state in [KeyState::Pressed, KeyState::Released] {
            let ev = BlitzKeyEvent {
                key: k.clone(),
                code: keyboard_types::Code::Unidentified,
                modifiers: Default::default(),
                location: keyboard_types::Location::Standard,
                is_auto_repeating: false,
                is_composing: false,
                state,
                text: text.map(Into::into),
            };
            page.handle(if state == KeyState::Pressed { UiEvent::KeyDown(ev) } else { UiEvent::KeyUp(ev) });
        }
    }

    fn type_line(page: &mut Page, s: &str) {
        for c in s.chars() {
            key(page, keyboard_types::Key::Character(c.to_string()), Some(&c.to_string()));
        }
        key(page, keyboard_types::Key::Named(keyboard_types::NamedKey::Enter), None);
    }

    fn all_text(page: &Page, sel: &str) -> Vec<String> {
        let d = page.doc.borrow();
        d.query_selector_all(sel).unwrap().iter().map(|&i| d.get_node(i).unwrap().text_content()).collect()
    }

    fn center(page: &Page, sel: &str) -> (f32, f32) {
        let d = page.doc.borrow();
        let id = d.query_selector(sel).unwrap().unwrap();
        let r = d.get_client_bounding_rect(id).unwrap();
        ((r.x + r.width / 2.0) as f32, (r.y + r.height / 2.0) as f32)
    }

    fn text(page: &Page, sel: &str) -> String {
        let d = page.doc.borrow();
        d.get_node(d.query_selector(sel).unwrap().unwrap()).unwrap().text_content()
    }

    #[test]
    fn script_builds_dom_and_click_bubbles_through_listeners() {
        let html = r#"<body><ul id="list"></ul><button id="add">Add</button>
            <p id="log"></p><script src="main.js"></script></body>"#;
        let js = r#"
            const list = document.getElementById("list");
            const log = document.getElementById("log");
            const seen = [];
            document.body.addEventListener("click", (e) => seen.push("body:" + e.target.id), true);
            document.getElementById("add").addEventListener("click", (e) => {
                const li = document.createElement("li");
                li.textContent = "item " + (list.children.length + 1);
                li.classList.add("item");
                list.appendChild(li);
                seen.push("button");
            });
            document.addEventListener("click", () => {
                seen.push("document");
                log.textContent = seen.join(",") + "|" + document.querySelectorAll("li.item").length;
            });
        "#;
        let files = Files::Embedded(vec![("main.js".into(), js.into())]);
        let mut page = Page::load(html, &files).unwrap();
        assert!(page.errors.is_empty(), "{:?}", page.errors);
        page.resolve();
        for _ in 0..2 {
            page.resolve();
            let (x, y) = center(&page, "#add");
            click_at(&mut page, x, y);
        }
        assert!(page.errors.is_empty(), "{:?}", page.errors);
        assert_eq!(text(&page, "#list"), "item 1item 2");
        assert_eq!(text(&page, "#log"), "body:add,button,document,body:add,button,document|2");
    }

    #[test]
    fn template_counter_round_trip() {
        let dir = std::env::temp_dir().join(format!("hui-test-{}", std::process::id()));
        crate::create(&dir).unwrap();
        let files = Files::Dir(dir.clone());
        let mut page = Page::load(&files.read("index.html").unwrap(), &files).unwrap();
        assert!(page.errors.is_empty(), "{:?}", page.errors);
        assert_eq!(page.title.as_deref(), Some("Hello hui"));
        page.resolve();
        let inc = center(&page, "#inc");
        click_at(&mut page, inc.0, inc.1);
        click_at(&mut page, inc.0, inc.1);
        assert_eq!(text(&page, "#count"), "2");
        page.resolve();
        let reset = center(&page, "#reset");
        click_at(&mut page, reset.0, reset.1);
        assert_eq!(text(&page, "#count"), "0");
        assert!(page.errors.is_empty(), "{:?}", page.errors);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn todo_example_add_toggle_filter_clear_delete() {
        let files = Files::Dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/todo"));
        let mut page = Page::load(&files.read("index.html").unwrap(), &files).unwrap();
        assert!(page.errors.is_empty(), "{:?}", page.errors);

        click(&mut page, "#new");
        type_line(&mut page, "milk");
        type_line(&mut page, "eggs");
        assert_eq!(all_text(&page, "li label"), ["milk", "eggs"]);
        assert_eq!(text(&page, "#count"), "2 items left");

        click(&mut page, "li:first-child .toggle");
        assert_eq!(all_text(&page, "li.done label"), ["milk"]);
        assert_eq!(text(&page, "#count"), "1 item left");

        click(&mut page, "[data-filter=done]");
        assert_eq!(all_text(&page, "li label"), ["milk"]);
        click(&mut page, "[data-filter=all]");
        click(&mut page, "#clear");
        assert_eq!(all_text(&page, "li label"), ["eggs"]);

        click(&mut page, "li .delete");
        assert!(all_text(&page, "li").is_empty());
        assert_eq!(all_text(&page, "footer.hidden").len(), 1);
        assert!(page.errors.is_empty(), "{:?}", page.errors);
    }
}
