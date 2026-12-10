use blitz_dom::{
    BaseDocument, Document, DocumentConfig, EventDriver, EventHandler, LocalName, Namespace,
    NodeId, QualName,
};
use blitz_html::HtmlDocument;
use blitz_traits::events::{DomEvent, DomEventData, EventState, UiEvent};
use blitz_traits::shell::{ColorScheme, Viewport};
use crate::files::{BASE_URL, FileProvider, Files, ModuleLoader};
use rquickjs::{
    CatchResultExt, CaughtError, Context as JsContext, Ctx, Function, Module, Object, Runtime, TypedArray, Value, qjs,
};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use std::{cell::Cell, cell::RefCell, fs, path::PathBuf, ptr, rc::Rc};

const PRELUDE: &str = include_str!("prelude.js");
const COMPOSER: &str = include_str!("composer.js");

const UA_CSS: &str = r#"
select {
    display: inline-block;
    box-sizing: border-box;
    min-width: 10em;
    min-height: 1.9em;
    padding: 3px 26px 3px 8px;
    border: 1px solid #9ca3af;
    border-radius: 5px;
    background: #fff;
    font: 13px system-ui, sans-serif;
    vertical-align: middle;
}
select:focus { outline: 2px solid #4D90FE; }
input[type="file"] > label { margin-left: 6px; }
input[type="range"] { display: inline-block; width: 130px; height: 18px; vertical-align: middle; border: 0; background: transparent; }
hui-composer {
    display: block;
    position: relative;
    box-sizing: border-box;
    min-height: 2.4em;
    max-height: 40vh;
    overflow-y: auto;
    padding: 8px 10px;
    border: 1px solid #bbb;
    border-radius: 8px;
    background: #fff;
    cursor: text;
    font: 14px/1.45 system-ui, sans-serif;
}
hui-composer:focus { outline: none; border-color: #1164a3; }
hui-composer .hc-block { margin: 0; white-space: pre-wrap; word-wrap: break-word; }
hui-composer .hc-list { margin: 0; padding-left: 1.6em; }
hui-composer .hc-indent-1 { margin-left: 1.6em; }
hui-composer .hc-indent-2 { margin-left: 3.2em; }
hui-composer .hc-indent-3 { margin-left: 4.8em; }
hui-composer .hc-indent-4 { margin-left: 6.4em; }
hui-composer .hc-quote { margin: 0; padding-left: 10px; border-left: 3px solid #ddd; color: #555; }
hui-composer .hc-code { padding: 6px 8px; border: 1px solid #e2e2e2; border-radius: 4px; background: #f6f6f6; font: 12px/1.45 ui-monospace, Menlo, monospace; }
hui-composer code { padding: 0 2px; border: 1px solid #e0e0e0; border-radius: 3px; background: #f1f1f1; color: #c7254e; font: 0.9em ui-monospace, Menlo, monospace; }
hui-composer a { color: #1264a3; text-decoration: underline; }
hui-composer .hc-chip { border-radius: 3px; background: #e8f5fa; color: #1264a3; }
hui-composer .hc-placeholder { position: absolute; top: 8px; left: 10px; color: #999; pointer-events: none; }
hui-composer .hc-preedit { text-decoration: underline; }
hui-composer .hc-caret { position: absolute; width: 2px; background: #1d1c1d; pointer-events: none; }
hui-composer .hc-selection { position: absolute; left: 0; top: 0; pointer-events: none; }
hui-composer .hc-selection > div { position: absolute; background: rgba(17, 100, 163, 0.25); }
"#;

thread_local! {
    // Points at the document while blitz's EventDriver holds it mutably, so JS listeners
    // called from inside event dispatch can still read and change the DOM.
    static DISPATCH_DOC: Cell<*mut BaseDocument> = const { Cell::new(ptr::null_mut()) };
    // The time, in seconds, that CSS transitions and animations are sampled at. It moves
    // only when the page resolves a frame, so layout reads from JS see that frame's values.
    static ANIM_TIME: Cell<f64> = const { Cell::new(0.0) };
    // Links opened in the system browser, so tests can see them without opening one.
    static OPENED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

fn clock() -> f64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

pub type SharedDoc = Rc<RefCell<HtmlDocument>>;

/// System fonts, with the monospace names browsers know on macOS: Chrome draws `monospace`
/// in Menlo, and hui uses Menlo for `ui-monospace` too (SF Mono's family name is hidden).
fn font_context() -> parley::FontContext {
    use parley::fontique::{Blob, FontInfoOverride, GenericFamily};
    let mut ctx = parley::FontContext::new();
    if let Some(menlo) = ctx.collection.family_id("Menlo") {
        ctx.collection.set_generic_families(GenericFamily::Monospace, std::iter::once(menlo));
        if let Ok(bytes) = fs::read("/System/Library/Fonts/Menlo.ttc") {
            let alias = FontInfoOverride { family_name: Some("ui-monospace"), ..Default::default() };
            ctx.collection.register_fonts(Blob::new(Arc::new(bytes)), Some(alias));
        }
    }
    ctx
}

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

fn bind<'js>(ctx: &Ctx<'js>, doc: &SharedDoc, open_select: &Rc<Cell<Option<NodeId>>>) -> rquickjs::Result<()> {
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
    native!("text", |d, id: f64| match d.get_node(nid(id)).map(|n| &n.data) {
        Some(blitz_dom::node::NodeData::Comment { contents }) => contents.clone(),
        _ => d.get_node(nid(id)).map(|n| n.text_content()).unwrap_or_default(),
    });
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
        if !exists(d, id) {
            return String::new();
        }
        d.resolve(ANIM_TIME.get());
        d.resolved_style_value(nid(id), &prop)
    });
    native!("rect", |d, id: f64| {
        d.handle_messages();
        d.resolve(ANIM_TIME.get());
        // Blitz subtracts the element's own scroll offset too, but scrolling an element
        // moves its contents, not its box.
        let own = d.get_node(nid(id)).map_or((0.0, 0.0), |n| (n.scroll_offset().x, n.scroll_offset().y));
        d.get_client_bounding_rect(nid(id))
        .map(|r| vec![r.x + own.0, r.y + own.1, r.width, r.height])
        .unwrap_or_else(|| vec![0.0; 4])
    });
    native!("scrollState", |d, id: f64| {
        d.handle_messages();
        d.resolve(ANIM_TIME.get());
        let root = d.try_root_element().map(|r| r.id);
        let Some(node) = d.get_node(nid(id)) else { return vec![0.0; 6] };
        let layout = *node.final_layout();
        if Some(nid(id)) == root {
            let (scroll, scale) = (d.viewport_scroll(), d.viewport().scale() as f64);
            let (w, h) = d.viewport().window_size;
            let (cw, ch) = (w as f64 / scale, h as f64 / scale);
            let sh = (layout.size.height.max(node.scroll_height()) as f64).max(ch);
            let sw = (layout.size.width.max(node.scroll_width()) as f64).max(cw);
            return vec![scroll.y, scroll.x, sh, sw, ch, cw];
        }
        let offset = *node.scroll_offset();
        let (ch, cw) = (
            (layout.size.height - layout.border.top - layout.border.bottom - layout.scrollbar_size.height) as f64,
            (layout.size.width - layout.border.left - layout.border.right - layout.scrollbar_size.width) as f64,
        );
        vec![offset.y, offset.x, (node.scroll_height() as f64).max(ch), (node.scroll_width() as f64).max(cw), ch, cw]
    });
    native!("scrollTo", |d, id: f64, x: f64, y: f64, smooth: bool| {
        d.handle_messages();
        d.resolve(ANIM_TIME.get());
        let behavior = if smooth { blitz_dom::ScrollBehavior::Smooth } else { blitz_dom::ScrollBehavior::Instant };
        d.scroll_to(nid(id), x, y, behavior);
    });
    native!("scrollIntoView", |d, id: f64, block: String, inline: String, smooth: bool| {
        d.handle_messages();
        d.resolve(ANIM_TIME.get());
        use blitz_dom::ScrollLogicalPosition as P;
        let pos = |s: &str, default| match s {
            "start" => P::Start,
            "center" => P::Center,
            "end" => P::End,
            "nearest" => P::Nearest,
            _ => default,
        };
        let behavior = if smooth { blitz_dom::ScrollBehavior::Smooth } else { blitz_dom::ScrollBehavior::Instant };
        d.scroll_into_view(nid(id), behavior, pos(&block, P::Start), pos(&inline, P::Nearest));
    });
    native!("observeResize", |d, id: f64, on: bool| if on { d.observe_resize(nid(id)) } else { d.unobserve_resize(nid(id)) });
    native!("rangeRects", |d, start: f64, start_offset: f64, end: f64, end_offset: f64, upstream: bool| {
        d.handle_messages();
        d.resolve(ANIM_TIME.get());
        crate::geometry::range_rects(d, (nid(start), start_offset as usize), (nid(end), end_offset as usize), upstream)
    });
    native!("caretAt", |d, x: f64, y: f64| {
        d.handle_messages();
        d.resolve(ANIM_TIME.get());
        crate::geometry::caret_at(d, x as f32, y as f32).map_or(vec![], |(id, offset, upstream)| vec![jid(id), offset as f64, f64::from(u8::from(upstream))])
    });
    native!("value", |d, id: f64| {
        let el = d.get_node(nid(id)).and_then(|n| n.element_data());
        el.and_then(|e| e.text_input_data().map(|t| t.editor.raw_text().to_string()))
            .or_else(|| el.and_then(|e| e.attr(LocalName::from("value")).map(str::to_string)))
            .unwrap_or_default()
    });
    native!("setValue", |d, id: f64, v: String| {
        let Some(node) = d.get_node(nid(id)) else { return };
        let textarea = node.element_data().is_some_and(|e| &*e.name.local == "textarea");
        let has_editor = node.element_data().is_some_and(|e| e.text_input_data().is_some());
        if textarea && !has_editor {
            let kids: Vec<NodeId> = node.children.to_vec();
            let mut m = d.mutate();
            for k in kids {
                m.remove_node(k);
            }
            let t = m.create_text_node(&v);
            m.append_children(nid(id), &[t]);
        }
        d.mutate().set_attribute(nid(id), attr_qual("value"), &v);
    });
    // Text field selections, in UTF-16 code units as JS strings count.
    native!("selection", |d, id: f64| {
        let input = d.get_node(nid(id)).and_then(|n| n.element_data()).and_then(|e| e.text_input_data());
        let Some(editor) = input.map(|i| &i.editor) else { return vec![] };
        let text = editor.raw_text();
        let sel = editor.raw_selection();
        let range = sel.text_range();
        let units = |byte: usize| text.get(..byte).map_or(0, |s| s.encode_utf16().count()) as f64;
        let backward = sel.anchor().index() > sel.focus().index();
        vec![units(range.start), units(range.end), if backward { 1.0 } else { 0.0 }]
    });
    native!("setSelection", |d, id: f64, start: f64, end: f64, backward: bool| {
        let Some(text) = d.get_node(nid(id)).and_then(|n| n.element_data()).and_then(|e| e.text_input_data()).map(|i| i.editor.raw_text().to_string()) else {
            return;
        };
        let byte = |units: f64| {
            let mut count = 0.0;
            for (i, c) in text.char_indices() {
                if count >= units {
                    return i;
                }
                count += c.len_utf16() as f64;
            }
            text.len()
        };
        let (s, e) = (byte(start), byte(end.max(start)));
        d.with_text_input(nid(id), |mut driver| if backward { driver.select_byte_range(e, s) } else { driver.select_byte_range(s, e) });
    });
    native!("checked", |d, id: f64| d
        .get_node(nid(id))
        .and_then(|n| n.element_data())
        .and_then(|e| e.checkbox_input_checked())
        .unwrap_or(false));
    native!("setChecked", |d, id: f64, on: bool| {
        if exists(d, id) {
            d.snapshot_node_and(nid(id), style_dom::ElementState::CHECKED, |node| {
                if let Some(el) = node.element_data_mut() {
                    el.set_checkbox_input_checked(on);
                }
                node.mark_ancestors_dirty();
            });
        }
    });
    let open = open_select.clone();
    o.set("openSelect", Function::new(ctx.clone(), move |id: f64| open.set(Some(nid(id))))?)?;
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
            // Whether the key types text (not a named key like Enter); not a standard field.
            o.set("__typed", matches!(k.key, keyboard_types::Key::Character(_)))?;
            o.set("code", k.code.to_string())?;
            o.set("repeat", k.is_auto_repeating)?;
            o.set("shiftKey", k.modifiers.shift())?;
            o.set("ctrlKey", k.modifiers.ctrl())?;
            o.set("altKey", k.modifiers.alt())?;
            o.set("metaKey", k.modifiers.meta())?;
        }
        DomEventData::Input(i) => o.set("value", i.value.clone())?,
        DomEventData::Ime(ime) => {
            let (kind, data) = match ime {
                blitz_traits::events::BlitzImeEvent::Enabled => ("enabled", ""),
                blitz_traits::events::BlitzImeEvent::Preedit(text, _) => ("preedit", text.as_str()),
                blitz_traits::events::BlitzImeEvent::Commit(text) => ("commit", text.as_str()),
                blitz_traits::events::BlitzImeEvent::Disabled => ("disabled", ""),
                _ => ("other", ""),
            };
            o.set("imeKind", kind)?;
            o.set("imeData", data)?;
        }
        DomEventData::DragEnter(d) | DomEventData::DragOver(d) | DomEventData::DragLeave(d) | DomEventData::Drop(d) => {
            o.set("clientX", d.coords.client_x)?;
            o.set("clientY", d.coords.client_y)?;
            let transfer = d.data_transfer();
            o.set("dragTypes", transfer.types())?;
            let (mut paths, mut names, mut sizes, mut mtimes) = (vec![], vec![], vec![], vec![]);
            for p in transfer.files() {
                names.push(file_name(p));
                let meta = fs::metadata(p).ok();
                let modified = meta.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
                paths.push(p.to_string_lossy().to_string());
                sizes.push(meta.map_or(0.0, |m| m.len() as f64));
                mtimes.push(modified.map_or(0.0, |d| d.as_millis() as f64));
            }
            o.set("dragFiles", paths)?;
            o.set("dragNames", names)?;
            o.set("dragSizes", sizes)?;
            o.set("dragMtimes", mtimes)?;
        }
        DomEventData::Resize(r) => {
            o.set("borderBox", vec![r.border_box_width, r.border_box_height])?;
            o.set("contentBox", vec![r.content_box_width, r.content_box_height])?;
        }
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

struct Timer {
    id: u32,
    due: Instant,
    every: Option<Duration>,
}

/// A Rust function the page can call with `hui.invoke`: JSON arguments in, JSON result or
/// an error message out. It runs on its own thread.
pub type Command = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

/// What Rust sends to the page: the result of a `hui.invoke` call, or an event for `hui.on`.
pub enum Inbound {
    Reply { id: u32, result: Result<String, String> },
    Event { name: String, json: String },
    Socket { id: u32, event: crate::socket::SocketEvent },
    /// A notification was clicked (`click`), or the user answered a permission request
    /// (`granted`, `denied`).
    Notification { id: String, what: &'static str },
}

fn bind_notifications<'js>(ctx: &Ctx<'js>, bridge: &Rc<Bridge>) -> rquickjs::Result<()> {
    use crate::notify;
    let host: Object = ctx.globals().get("__host")?;
    let b = bridge.clone();
    host.set("notify", Function::new(ctx.clone(), move |id: String, title: String, body: String| {
        notify::connect(b.tx.clone(), b.bell.clone());
        notify::post(&id, &title, &body);
    })?)?;
    let (platform, ua) = crate::platform::NAVIGATOR_PLATFORM;
    host.set("platform", vec![platform, ua])?;
    host.set("notifyClose", Function::new(ctx.clone(), |id: String| notify::close(&id))?)?;
    let b = bridge.clone();
    host.set("notifyPermission", Function::new(ctx.clone(), move || {
        notify::connect(b.tx.clone(), b.bell.clone());
        notify::request_permission();
    })?)?;
    host.set("badge", Function::new(ctx.clone(), notify::set_badge)?)
}

/// What text fields and `navigator.clipboard` ask of the system clipboard. Only the window
/// can reach it, so it reads these after each event and does them.
#[derive(Default)]
pub struct Shell(std::sync::Mutex<ShellRequests>);

#[derive(Default)]
struct ShellRequests {
    /// Text to put on the clipboard (a copy or cut in a text field, or `writeText`).
    copy: Option<String>,
    /// A text field asked to paste.
    paste: bool,
    /// `readText` calls waiting for the clipboard's text.
    reads: Vec<u32>,
}

impl Shell {
    /// The text to copy and the `readText` calls waiting, for the window to serve. A paste
    /// request stays for [`Page::paste`].
    pub fn take_requests(&self) -> (Option<String>, Vec<u32>) {
        let mut r = self.0.lock().unwrap();
        (r.copy.take(), std::mem::take(&mut r.reads))
    }
}

impl blitz_traits::shell::ShellProvider for Shell {
    fn set_clipboard_text(&self, text: String) -> Result<(), blitz_traits::shell::ClipboardError> {
        self.0.lock().unwrap().copy = Some(text);
        Ok(())
    }

    fn request_clipboard_text(&self) -> Result<(), blitz_traits::shell::ClipboardError> {
        self.0.lock().unwrap().paste = true;
        Ok(())
    }
}

fn bind_clipboard<'js>(ctx: &Ctx<'js>, shell: &Arc<Shell>) -> rquickjs::Result<()> {
    let host: Object = ctx.globals().get("__host")?;
    let s = shell.clone();
    host.set("clipboardWrite", Function::new(ctx.clone(), move |text: String| s.0.lock().unwrap().copy = Some(text))?)?;
    let s = shell.clone();
    host.set("clipboardRead", Function::new(ctx.clone(), move |id: u32| s.0.lock().unwrap().reads.push(id))?)
}

/// The page's open `WebSocket`s and `EventSource`s. Dropping it closes them all.
#[derive(Default)]
struct Conns {
    sockets: HashMap<u32, mpsc::Sender<crate::socket::Outgoing>>,
    sources: HashMap<u32, StopOnDrop>,
}

struct StopOnDrop(Arc<std::sync::atomic::AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Connection ids are unique across pages, so events from a page that was reloaded away
/// never reach the new one.
static NEXT_CONN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

fn bind_conns<'js>(ctx: &Ctx<'js>, bridge: &Rc<Bridge>, conns: &Rc<RefCell<Conns>>) -> rquickjs::Result<()> {
    use crate::socket::{Outgoing, open_event_source, open_websocket};
    let host: Object = ctx.globals().get("__host")?;
    let (b, c) = (bridge.clone(), conns.clone());
    host.set("wsOpen", Function::new(ctx.clone(), move |url: String, protocols: Vec<String>| {
        let id = NEXT_CONN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        c.borrow_mut().sockets.insert(id, open_websocket(id, url, protocols, b.tx.clone(), b.bell.clone()));
        id
    })?)?;
    let c = conns.clone();
    host.set("wsSend", Function::new(ctx.clone(), move |id: u32, text: Option<String>, bytes: Option<Vec<u8>>| {
        if let Some(out) = c.borrow().sockets.get(&id) {
            let _ = out.send(match (text, bytes) {
                (Some(t), _) => Outgoing::Text(t),
                (None, b) => Outgoing::Binary(b.unwrap_or_default()),
            });
        }
    })?)?;
    let c = conns.clone();
    host.set("wsClose", Function::new(ctx.clone(), move |id: u32, code: u16, reason: String| {
        if let Some(out) = c.borrow().sockets.get(&id) {
            let _ = out.send(Outgoing::Close(code, reason));
        }
    })?)?;
    let (b, c) = (bridge.clone(), conns.clone());
    host.set("sseOpen", Function::new(ctx.clone(), move |url: String| {
        let id = NEXT_CONN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        open_event_source(id, url, stop.clone(), b.tx.clone(), b.bell.clone());
        c.borrow_mut().sources.insert(id, StopOnDrop(stop));
        id
    })?)?;
    let c = conns.clone();
    host.set("sseClose", Function::new(ctx.clone(), move |id: u32| {
        c.borrow_mut().sources.remove(&id);
    })?)
}

/// The app's commands and the channel from Rust to the page. It outlives any one page, so
/// `hui dev` reloads keep working with an emitter made at startup.
pub struct Bridge {
    pub commands: HashMap<String, Command>,
    pub tx: mpsc::Sender<Inbound>,
    rx: RefCell<mpsc::Receiver<Inbound>>,
    /// Rung after every message, so the window wakes up to deliver it.
    pub bell: Option<futures::channel::mpsc::UnboundedSender<()>>,
    pub bell_rx: RefCell<Option<futures::channel::mpsc::UnboundedReceiver<()>>>,
    pub pending: Cell<usize>,
}

impl Bridge {
    pub fn new(with_bell: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let (bell, bell_rx) = if with_bell {
            let (t, r) = futures::channel::mpsc::unbounded();
            (Some(t), Some(r))
        } else {
            (None, None)
        };
        Bridge { commands: HashMap::new(), tx, rx: RefCell::new(rx), bell, bell_rx: RefCell::new(bell_rx), pending: Cell::new(0) }
    }
}

pub fn ring(bell: &Option<futures::channel::mpsc::UnboundedSender<()>>) {
    if let Some(bell) = bell {
        let _ = bell.unbounded_send(());
    }
}

fn bind_bridge<'js>(ctx: &Ctx<'js>, bridge: &Rc<Bridge>) -> rquickjs::Result<()> {
    let host: Object = ctx.globals().get("__host")?;
    let b = bridge.clone();
    host.set("invoke", Function::new(ctx.clone(), move |id: u32, name: String, args: String| {
        b.pending.set(b.pending.get() + 1);
        let (tx, bell) = (b.tx.clone(), b.bell.clone());
        let Some(command) = b.commands.get(&name).cloned() else {
            let _ = tx.send(Inbound::Reply { id, result: Err(format!("unknown command: {name}")) });
            return ring(&bell);
        };
        // ponytail: one thread per call; a pool if apps invoke thousands of times a second
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| command(&args)))
                .unwrap_or_else(|_| Err(format!("command {name} panicked")));
            let _ = tx.send(Inbound::Reply { id, result });
            ring(&bell);
        });
    })?)
}

struct FetchDone {
    id: u32,
    status: u16,
    url: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    error: Option<String>,
}

enum FetchMsg {
    Progress { id: u32, sent: u64, total: u64 },
    Done(FetchDone),
}

/// A piece of a request body: bytes from the page, or a file the user picked, read from disk.
enum BodyPart {
    Bytes(Vec<u8>),
    File(PathBuf),
}

/// Reads the request body and reports how much has been sent, every 64 KB and at the end.
struct Counting<R> {
    inner: R,
    id: u32,
    sent: u64,
    reported: u64,
    total: u64,
    tx: mpsc::Sender<FetchMsg>,
}

impl<R: std::io::Read> std::io::Read for Counting<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.sent += n as u64;
        if self.sent - self.reported >= 64 * 1024 || (n > 0 && self.sent == self.total) {
            self.reported = self.sent;
            let _ = self.tx.send(FetchMsg::Progress { id: self.id, sent: self.sent, total: self.total });
        }
        Ok(n)
    }
}

fn http_fetch(id: u32, url: &str, method: &str, headers: &[(String, String)], body: Vec<BodyPart>, tx: &mpsc::Sender<FetchMsg>) -> Result<FetchDone, String> {
    use std::io::Read;
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
    let mut req = ureq::http::Request::builder().method(method).uri(url);
    for (k, v) in headers {
        req = req.header(k, v);
    }
    let mut res = if body.is_empty() {
        agent.run(req.body(()).map_err(|e| e.to_string())?)
    } else {
        let mut total = 0;
        let mut reader: Box<dyn Read + Send> = Box::new(std::io::empty());
        for part in body {
            reader = match part {
                BodyPart::Bytes(b) => {
                    total += b.len() as u64;
                    Box::new(reader.chain(std::io::Cursor::new(b)))
                }
                BodyPart::File(p) => {
                    let f = fs::File::open(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                    total += f.metadata().map_err(|e| e.to_string())?.len();
                    Box::new(reader.chain(f))
                }
            };
        }
        if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("content-length")) {
            req = req.header("content-length", total.to_string());
        }
        let counting = Counting { inner: reader, id, sent: 0, reported: 0, total, tx: tx.clone() };
        agent.run(req.body(ureq::SendBody::from_owned_reader(counting)).map_err(|e| e.to_string())?)
    }
    .map_err(|e| e.to_string())?;
    let headers = res
        .headers()
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("").to_string()))
        .collect();
    let status = res.status().as_u16();
    let body = res.body_mut().with_config().limit(u64::MAX).read_to_vec().map_err(|e| e.to_string())?;
    Ok(FetchDone { id, status, url: url.to_string(), headers, body, error: None })
}

/// A file's name without its folder, split the way this OS splits paths.
fn file_name(path: &std::path::Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().to_string()
}

fn storage_path(key: &str) -> Option<PathBuf> {
    let safe: String = key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    Some(crate::platform::storage_dir()?.join(format!("{safe}.json")))
}

fn describe(e: CaughtError) -> String {
    match e {
        CaughtError::Exception(ex) => match ex.stack() {
            Some(stack) if !stack.is_empty() => format!("{}\n{stack}", ex.message().unwrap_or_default()),
            _ => ex.message().unwrap_or_default(),
        },
        other => other.to_string(),
    }
}

pub struct Page {
    pub doc: SharedDoc,
    /// Names the app's saved data, and its identity for the OS.
    pub storage_key: String,
    pub errors: Vec<String>,
    pub title: Option<String>,
    timers: Rc<RefCell<Vec<Timer>>>,
    fetch_rx: mpsc::Receiver<FetchMsg>,
    fetches: Rc<Cell<usize>>,
    conns: Rc<RefCell<Conns>>,
    /// The `<select>` whose option list should be shown, set when JS opens one.
    pub open_select: Rc<Cell<Option<NodeId>>>,
    /// A file `<input>` waiting for the user to pick files, and whether it takes several.
    pub pick_files: Rc<Cell<Option<(NodeId, bool)>>>,
    /// The files the user picked. Page scripts can read these and no others.
    picked: Rc<RefCell<HashSet<PathBuf>>>,
    pub bridge: Rc<Bridge>,
    pub files: Arc<Files>,
    pub shell: Arc<Shell>,
    /// Whether the window is the active one, for `document.hasFocus()`.
    pub window_active: Rc<Cell<bool>>,
    /// Promises rejected with no handler yet, by promise, reported once jobs have run.
    unhandled: Rc<RefCell<Vec<(usize, String)>>>,
    /// Exceptions that listeners and callbacks threw, passed to `reportError`.
    thrown: Rc<RefCell<Vec<String>>>,
    js: JsContext,
    _rt: Runtime,
}

fn bind_files<'js>(ctx: &Ctx<'js>, pick: &Rc<Cell<Option<(NodeId, bool)>>>, picked: &Rc<RefCell<HashSet<PathBuf>>>) -> rquickjs::Result<()> {
    let host: Object = ctx.globals().get("__host")?;
    let pick = pick.clone();
    host.set("pickFiles", Function::new(ctx.clone(), move |id: f64, multiple: bool| pick.set(Some((nid(id), multiple))))?)?;
    let picked = picked.clone();
    host.set(
        "readFile",
        Function::new(ctx.clone(), move |ctx: Ctx<'js>, path: String| -> rquickjs::Result<Option<TypedArray<'js, u8>>> {
            if !picked.borrow().contains(Path::new(&path)) {
                return Ok(None);
            }
            fs::read(&path).ok().map(|bytes| TypedArray::new(ctx, bytes)).transpose()
        })?,
    )?;
    Ok(())
}

fn bind_host<'js>(
    ctx: &Ctx<'js>,
    files: &Arc<Files>,
    timers: &Rc<RefCell<Vec<Timer>>>,
    fetch_tx: &mpsc::Sender<FetchMsg>,
    fetches: &Rc<Cell<usize>>,
    picked: &Rc<RefCell<HashSet<PathBuf>>>,
    storage_key: &str,
) -> rquickjs::Result<()> {
    let o = Object::new(ctx.clone())?;
    let start = Instant::now();
    o.set("now", Function::new(ctx.clone(), move || start.elapsed().as_secs_f64() * 1000.0)?)?;

    let t = timers.clone();
    o.set("setTimer", Function::new(ctx.clone(), move |id: u32, ms: f64, repeat: bool| {
        let d = Duration::from_secs_f64(ms.max(0.0) / 1000.0);
        t.borrow_mut().push(Timer { id, due: Instant::now() + d, every: repeat.then_some(d.max(Duration::from_millis(1))) });
    })?)?;
    let t = timers.clone();
    o.set("clearTimer", Function::new(ctx.clone(), move |id: u32| t.borrow_mut().retain(|x| x.id != id))?)?;

    let path = storage_path(storage_key);
    let p = path.clone();
    o.set("storageLoad", Function::new(ctx.clone(), move || {
        p.as_ref().and_then(|p| fs::read_to_string(p).ok()).unwrap_or_else(|| "{}".into())
    })?)?;
    o.set("openExternal", Function::new(ctx.clone(), |url: String| {
        let safe = ["http://", "https://", "mailto:"].iter().any(|s| url.starts_with(s));
        if safe && !cfg!(test) {
            crate::platform::open_url(&url);
        }
        OPENED.with(|o| o.borrow_mut().push(url));
    })?)?;
    o.set("storageSave", Function::new(ctx.clone(), move |json: String| {
        if let Some(p) = &path {
            let _ = fs::create_dir_all(p.parent().unwrap());
            let _ = fs::write(p, json);
        }
    })?)?;

    let (files, tx, n, picked) = (files.clone(), fetch_tx.clone(), fetches.clone(), picked.clone());
    o.set("fetch", Function::new(ctx.clone(), move |id: u32, url: String, method: String, headers: Vec<Vec<String>>, body: Vec<Value<'js>>| {
        n.set(n.get() + 1);
        let headers: Vec<(String, String)> = headers.into_iter().filter_map(|h| Some((h.first()?.clone(), h.get(1)?.clone()))).collect();
        let fail = move |url: String, e: String| FetchDone { id, status: 0, url, headers: vec![], body: vec![], error: Some(e) };
        let mut parts = vec![];
        for v in body {
            if let Some(path) = v.as_string().and_then(|s| s.to_string().ok()) {
                if !picked.borrow().contains(Path::new(&path)) {
                    let _ = tx.send(FetchMsg::Done(fail(url, format!("{path} was not picked by the user"))));
                    return;
                }
                parts.push(BodyPart::File(path.into()));
            } else if let Ok(bytes) = TypedArray::<u8>::from_value(v) {
                // SAFETY: the bytes are copied at once, on the JS thread, before any script can detach the buffer.
                parts.push(BodyPart::Bytes(unsafe { bytes.as_bytes() }.map(<[u8]>::to_vec).unwrap_or_default()));
            }
        }
        if url.starts_with("http://") || url.starts_with("https://") {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let done = http_fetch(id, &url, &method, &headers, parts, &tx).unwrap_or_else(|e| fail(url.clone(), e));
                let _ = tx.send(FetchMsg::Done(done));
            });
        } else {
            let done = match files.read_bytes(&url) {
                Ok(body) => FetchDone { id, status: 200, url: format!("{BASE_URL}{}", crate::files::normalize("", &url)), headers: vec![], body, error: None },
                Err(_) => FetchDone { id, status: 404, url, headers: vec![], body: vec![], error: None },
            };
            let _ = tx.send(FetchMsg::Done(done));
        }
    })?)?;
    ctx.globals().set("__host", o)
}

impl Page {
    #[cfg(any(test, feature = "screenshot"))]
    pub fn load(html: &str, files: Files, storage_key: &str) -> Result<Self, String> {
        Self::load_with(html, files, storage_key, Rc::new(Bridge::new(false)))
    }

    pub fn load_with(html: &str, files: Files, storage_key: &str, bridge: Rc<Bridge>) -> Result<Self, String> {
        let files = Arc::new(files);
        let shell = Arc::new(Shell::default());
        let config = DocumentConfig {
            ua_stylesheets: vec![
                blitz_dom::UserAgentStylesheet::default_sheet(),
                blitz_dom::UserAgentStylesheet::parse(UA_CSS),
            ],
            base_url: Some(BASE_URL.into()),
            net_provider: Some(Arc::new(FileProvider(files.clone(), bridge.bell.clone()))),
            html_parser_provider: Some(Arc::new(blitz_html::HtmlProvider)),
            font_ctx: Some(font_context()),
            shell_provider: Some(shell.clone()),
            ..Default::default()
        };
        let mut html_doc = HtmlDocument::from_html(html, config);
        html_doc.set_viewport(Viewport::new(800, 600, 1.0, ColorScheme::Light));
        html_doc.handle_messages();
        let title = html_doc
            .query_selector("title")
            .ok()
            .flatten()
            .map(|t| html_doc.get_node(t).unwrap().text_content().trim().to_string());
        let mut classic = vec![];
        let mut deferred = vec![];
        for id in html_doc.query_selector_all("script").unwrap_or_default() {
            let n = html_doc.get_node(id).unwrap();
            let Some(e) = n.element_data() else { continue };
            let attr = |name: &str| e.attr(LocalName::from(name)).map(str::to_string);
            let module = attr("type").is_some_and(|t| t == "module");
            if attr("type").is_some_and(|t| !t.is_empty() && t != "module" && !t.contains("javascript")) {
                continue;
            }
            let script = (attr("src"), n.text_content(), module);
            if module || (attr("defer").is_some() && script.0.is_some()) {
                deferred.push(script);
            } else {
                classic.push(script);
            }
        }

        let doc = Rc::new(RefCell::new(html_doc));
        let rt = Runtime::new().map_err(|e| e.to_string())?;
        let unhandled: Rc<RefCell<Vec<(usize, String)>>> = Rc::default();
        let track = unhandled.clone();
        rt.set_host_promise_rejection_tracker(Some(Box::new(move |_, promise, reason, handled| {
            // SAFETY: a promise is an object, so its JSValue holds an object pointer.
            let key = unsafe { qjs::JS_VALUE_GET_PTR(promise.as_raw()) } as usize;
            let mut track = track.borrow_mut();
            if handled {
                track.retain(|(k, _)| *k != key);
                return;
            }
            let mut message = reason.get::<rquickjs::Coerced<String>>().map(|s| s.0).unwrap_or_default();
            if let Some(stack) = reason.as_object().and_then(|o| o.get::<_, String>("stack").ok()).filter(|s| !s.trim().is_empty()) {
                message = format!("{message}\n{}", stack.trim_end());
            }
            track.push((key, message));
        })));
        rt.set_loader(ModuleLoader(files.clone()), ModuleLoader(files.clone()));
        let js = JsContext::full(&rt).map_err(|e| e.to_string())?;
        let timers = Rc::new(RefCell::new(vec![]));
        let (fetch_tx, fetch_rx) = mpsc::channel();
        let fetches = Rc::new(Cell::new(0));
        let conns = Rc::new(RefCell::new(Conns::default()));
        let window_active = Rc::new(Cell::new(true));
        let thrown = Rc::new(RefCell::new(vec![]));
        let open_select = Rc::new(Cell::new(None));
        let (pick_files, picked) = (Rc::new(Cell::new(None)), Rc::new(RefCell::new(HashSet::new())));
        js.with(|ctx| {
            bind(&ctx, &doc, &open_select)?;
            bind_host(&ctx, &files, &timers, &fetch_tx, &fetches, &picked, storage_key)?;
            bind_files(&ctx, &pick_files, &picked)?;
            bind_bridge(&ctx, &bridge)?;
            bind_conns(&ctx, &bridge, &conns)?;
            bind_clipboard(&ctx, &shell)?;
            bind_notifications(&ctx, &bridge)?;
            let active = window_active.clone();
            let host: Object = ctx.globals().get("__host")?;
            host.set("hasFocus", Function::new(ctx.clone(), move || active.get())?)?;
            let t = thrown.clone();
            host.set("reportError", Function::new(ctx.clone(), move |message: String| t.borrow_mut().push(message))?)
        })
        .map_err(|e| e.to_string())?;
        let mut page = Page { doc, storage_key: storage_key.to_string(), errors: vec![], title, timers, fetch_rx, fetches, conns, open_select, pick_files, picked, bridge, files: files.clone(), shell, window_active, unhandled, thrown, js, _rt: rt };
        page.eval("prelude.js", PRELUDE);
        page.eval("composer.js", COMPOSER);
        for (src, inline, module) in classic.into_iter().chain(deferred) {
            let (name, code) = match src {
                None => ("<script>".to_string(), inline),
                Some(src) => match files.read(&src) {
                    Ok(code) => (crate::files::normalize("", &src), code),
                    Err(e) => {
                        page.errors.push(e);
                        continue;
                    }
                },
            };
            if module { page.eval_module(&name, code) } else { page.eval(&name, &code) }
        }
        page.call("__ready", ());
        Ok(page)
    }

    pub fn eval(&mut self, name: &str, code: &str) {
        let r = self.js.with(|ctx| ctx.eval::<(), _>(code).catch(&ctx).map_err(describe));
        if let Err(e) = r {
            self.errors.push(format!("{name}: {e}"));
        }
        self.run_jobs();
    }

    fn eval_module(&mut self, name: &str, code: String) {
        let r = self.js.with(|ctx| {
            let promise = Module::evaluate(ctx.clone(), name, code).catch(&ctx).map_err(describe)?;
            match promise.finish::<Value>().catch(&ctx) {
                Ok(_) => Ok(()),
                Err(CaughtError::Error(rquickjs::Error::WouldBlock)) => Ok(()),
                Err(e) => Err(describe(e)),
            }
        });
        if let Err(e) = r {
            self.errors.push(format!("{name}: {e}"));
        }
        self.run_jobs();
    }

    fn call<A: for<'js> rquickjs::function::IntoArgs<'js>>(&mut self, name: &str, args: A) {
        let r = self.js.with(|ctx| -> Result<(), String> {
            let f: Function = ctx.globals().get(name).map_err(|e| e.to_string())?;
            f.call::<_, ()>(args).catch(&ctx).map_err(describe)
        });
        if let Err(e) = r {
            self.errors.push(e);
        }
        self.run_jobs();
    }

    fn run_jobs(&mut self) {
        let errors = &mut self.errors;
        self.js.with(|ctx| {
            // SAFETY: `ctx` is live for this closure; QuickJS runs jobs on this runtime only.
            let rt = unsafe { qjs::JS_GetRuntime(ctx.as_raw().as_ptr()) };
            for _ in 0..100_000 {
                let mut job_ctx = ptr::null_mut();
                match unsafe { qjs::JS_ExecutePendingJob(rt, &mut job_ctx) } {
                    0 => break,
                    r if r < 0 => {
                        let e: rquickjs::Result<()> = Err(rquickjs::Error::Exception);
                        if let Err(e) = e.catch(&ctx) {
                            errors.push(describe(e));
                        }
                    }
                    _ => {}
                }
            }
        });
        for message in self.thrown.borrow_mut().drain(..) {
            self.errors.push(format!("Uncaught {message}"));
        }
        for (_, message) in self.unhandled.borrow_mut().drain(..) {
            self.errors.push(format!("Uncaught (in promise) {message}"));
        }
    }

    /// Selects option `index` of `select`, sending `input` and `change` when it changes.
    pub fn choose_option(&mut self, select: NodeId, index: usize) {
        self.call("__chooseOption", (jid(select), index as u32));
    }

    /// Gives a file `<input>` the files the user picked, sending `input` and `change`.
    pub fn choose_files(&mut self, input: NodeId, paths: Vec<PathBuf>) {
        let label = match paths.as_slice() {
            [] => "No Files Selected".to_string(),
            [one] => file_name(one),
            many => format!("{} Files Selected", many.len()),
        };
        {
            let mut doc = self.doc.borrow_mut();
            let text = doc.get_node(input).and_then(|n| doc.get_node(*n.children.get(1)?)?.children.first().copied());
            if let Some(text) = text {
                doc.mutate().set_node_text(text, &label);
            }
            if let Some(el) = doc.get_node_mut(input).and_then(|n| n.element_data_mut()) {
                el.special_data = blitz_dom::node::SpecialElementData::FileInput(paths.clone().into());
            }
        }
        self.picked.borrow_mut().extend(paths.iter().cloned());
        let meta: Vec<fs::Metadata> = paths.iter().filter_map(|p| fs::metadata(p).ok()).collect();
        let sizes: Vec<f64> = meta.iter().map(|m| m.len() as f64).collect();
        let mtimes: Vec<f64> = meta
            .iter()
            .map(|m| m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_millis() as f64))
            .collect();
        let names: Vec<String> = paths.iter().map(|p| file_name(p)).collect();
        let paths: Vec<String> = paths.iter().map(|p| p.to_string_lossy().to_string()).collect();
        self.call("__filesChosen", (jid(input), paths, names, sizes, mtimes));
    }

    /// The user pasted: fires `paste` at the focused element with the clipboard's text, its
    /// HTML if it has any, and images (as MIME type and bytes). Unless a handler cancels it,
    /// the text goes into the focused text field.
    pub fn paste(&mut self, text: String, html: Option<String>, images: Vec<(String, Vec<u8>)>) {
        let into_field = std::mem::take(&mut self.shell.0.lock().unwrap().paste);
        let r = self.js.with(|ctx| {
            let types: Vec<String> = images.iter().map(|(t, _)| t.clone()).collect();
            let datas: rquickjs::Result<Vec<TypedArray<u8>>> = images.into_iter().map(|(_, b)| TypedArray::new(ctx.clone(), b)).collect();
            let f: rquickjs::Result<Function> = ctx.globals().get("__paste");
            f.and_then(|f| f.call::<_, bool>((text.clone(), html, types, datas?))).catch(&ctx).map_err(describe)
        });
        self.run_jobs();
        match r {
            Ok(false) if into_field && !text.is_empty() => self.handle(UiEvent::Paste(text)),
            Ok(_) => {}
            Err(e) => self.errors.push(e),
        }
    }

    /// Evaluates a script expression to a string, for tests.
    #[cfg(test)]
    pub fn eval_string(&self, expr: &str) -> String {
        self.js.with(|ctx| ctx.eval::<rquickjs::Coerced<String>, _>(expr).map(|s| s.0).unwrap_or_else(|e| format!("error: {e}")))
    }

    /// Whether a `<hui-composer>` has focus: the window then sends it typing and input
    /// methods as it does for text fields.
    pub fn focused_is_composer(&self) -> bool {
        let doc = self.doc.borrow();
        doc.get_focussed_node_id()
            .and_then(|id| doc.get_node(id))
            .and_then(|n| n.element_data())
            .is_some_and(|e| &*e.name.local == "hui-composer")
    }

    /// The focused field's text and selection, in UTF-16 units, for macOS text services
    /// (the accent menu, dictation, reconversion, text replacement): a composer's blocks are
    /// joined by line breaks and a chip counts as one unit.
    pub fn text_state(&self) -> Option<(String, usize, usize)> {
        self.js.with(|ctx| {
            let f: Function = ctx.globals().get("__textState").ok()?;
            let state: Option<Object> = f.call(()).ok()?;
            let state = state?;
            Some((state.get::<_, String>("text").ok()?, state.get::<_, f64>("start").ok()? as usize, state.get::<_, f64>("end").ok()? as usize))
        })
    }

    /// Replaces a range of the focused field's text (UTF-16 units), as one edit.
    pub fn replace_text(&mut self, start: usize, end: usize, text: &str) {
        self.call("__replaceText", (start as f64, end as f64, text.to_string()));
    }

    /// Answers a `navigator.clipboard.readText()` call.
    pub fn clipboard_text(&mut self, id: u32, text: String) {
        self.call("__clipboardRead", (id, text));
    }

    /// Lets page scripts read files the user dropped on the window.
    pub fn allow_files(&mut self, paths: &[PathBuf]) {
        self.picked.borrow_mut().extend(paths.iter().cloned());
    }

    fn socket_event(&mut self, id: u32, event: crate::socket::SocketEvent) {
        use crate::socket::SocketEvent::*;
        match event {
            Open(protocol) => self.call("__sock", (id, "open", protocol)),
            Text(text) => self.call("__sock", (id, "text", text)),
            Binary(bytes) => self.call("__sock", (id, "binary", bytes)),
            Sse { kind, data, id: last } => self.call("__sock", (id, "sse", kind, data, last)),
            Error(why) => self.call("__sock", (id, "error", why)),
            Closed { code, reason, clean } => {
                let mut conns = self.conns.borrow_mut();
                conns.sockets.remove(&id);
                conns.sources.remove(&id);
                drop(conns);
                self.call("__sock", (id, "close", code, reason, clean));
            }
        }
    }

    /// When the page next needs to run without user input, if ever.
    pub fn next_wake(&self) -> Option<Instant> {
        let timer = self.timers.borrow().iter().map(|t| t.due).min();
        let conns = self.conns.borrow();
        let waiting = self.bridge.pending.get() > 0 || !conns.sockets.is_empty() || !conns.sources.is_empty();
        let busy = self.fetches.get() > 0 || (waiting && self.bridge.bell.is_none());
        let frame = (busy || self.doc.borrow().is_animating()).then(|| Instant::now() + Duration::from_millis(16));
        timer.into_iter().chain(frame).min()
    }

    /// Runs due timers and delivers finished network requests, command results and events.
    pub fn tick(&mut self) {
        let inbox: Vec<Inbound> = self.bridge.rx.borrow().try_iter().collect();
        for message in inbox {
            match message {
                Inbound::Reply { id, result } => {
                    self.bridge.pending.set(self.bridge.pending.get().saturating_sub(1));
                    let (ok, payload) = match result {
                        Ok(json) => (true, json),
                        Err(e) => (false, e),
                    };
                    self.call("__invokeDone", (id, ok, payload));
                }
                Inbound::Event { name, json } => self.call("__emit", (name, json)),
                Inbound::Socket { id, event } => self.socket_event(id, event),
                Inbound::Notification { id, what } => self.call("__notification", (id, what)),
            }
        }
        while let Ok(msg) = self.fetch_rx.try_recv() {
            let done = match msg {
                FetchMsg::Progress { id, sent, total } => {
                    self.call("__fetchProgress", (id, sent as f64, total as f64));
                    continue;
                }
                FetchMsg::Done(done) => done,
            };
            self.fetches.set(self.fetches.get().saturating_sub(1));
            let headers: Vec<Vec<String>> = done.headers.into_iter().map(|(k, v)| vec![k, v]).collect();
            let r = self.js.with(|ctx| -> Result<(), String> {
                let f: Function = ctx.globals().get("__fetchDone").map_err(|e| e.to_string())?;
                let body = TypedArray::new(ctx.clone(), done.body).map_err(|e| e.to_string())?;
                f.call::<_, ()>((done.id, done.status, done.url, headers, body, done.error)).catch(&ctx).map_err(describe)
            });
            if let Err(e) = r {
                self.errors.push(e);
            }
            self.run_jobs();
        }
        let now = Instant::now();
        let mut due: Vec<(Instant, u32)> = vec![];
        self.timers.borrow_mut().retain_mut(|t| {
            if t.due > now {
                return true;
            }
            due.push((t.due, t.id));
            match t.every {
                Some(every) => {
                    t.due = (t.due + every).max(now);
                    true
                }
                None => false,
            }
        });
        due.sort();
        for (_, id) in due {
            self.call("__fireTimer", (id,));
        }
    }

    /// Runs timers and network replies until the page is idle, at most `rounds` times.
    #[cfg(any(test, feature = "screenshot"))]
    pub fn settle(&mut self, rounds: usize) {
        for _ in 0..rounds {
            self.resolve();
            let Some(at) = self.next_wake() else { return };
            if at > Instant::now() + Duration::from_secs(1) {
                return;
            }
            std::thread::sleep(at.saturating_duration_since(Instant::now()));
            self.tick();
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
        self.resolve_at(clock());
    }

    /// Resolves style and layout, then delivers what that queued (`scroll` events, resize
    /// observations) and intersection changes to the page, resolving again after each round
    /// so their changes are drawn in the same frame, as Blitz's `resolve_and_settle` does.
    fn resolve_at(&mut self, seconds: f64) {
        ANIM_TIME.set(seconds);
        for _ in 0..3 {
            let pending = {
                let mut doc = self.doc.borrow_mut();
                doc.handle_messages();
                doc.resolve(seconds);
                // hui has no accessibility tree, so this flag is free to mean "the DOM changed
                // since this layout".
                doc.clear_changes();
                doc.has_pending_events()
            };
            if pending {
                let mut doc = self.doc.borrow_mut();
                let handler = JsEvents { js: &self.js, errors: &mut self.errors };
                EventDriver::new(&mut *doc, handler).flush_pending_events();
                drop(doc);
                self.run_jobs();
            }
            self.call("__afterLayout", ());
            let doc = self.doc.borrow();
            if !doc.has_changes() && !doc.has_pending_events() {
                break;
            }
        }
    }

    pub fn handle(&mut self, event: UiEvent) {
        {
            let mut doc = self.doc.borrow_mut();
            let handler = JsEvents { js: &self.js, errors: &mut self.errors };
            EventDriver::new(&mut *doc, handler).handle_ui_event(event);
        }
        self.run_jobs();
    }
}

#[cfg(test)]
mod composer_tests;

#[cfg(test)]
mod upload_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use blitz_traits::events::{
        BlitzKeyEvent, BlitzPointerEvent, BlitzPointerId, KeyState, MouseEventButton,
        MouseEventButtons, PointerCoords, PointerDetails,
    };

    pub(super) fn click_at(page: &mut Page, x: f32, y: f32) {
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

    pub(super) fn click(page: &mut Page, sel: &str) {
        page.resolve();
        let (x, y) = center(page, sel);
        click_at(page, x, y);
    }

    pub(super) fn key(page: &mut Page, k: keyboard_types::Key, text: Option<&str>) {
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

    pub(super) fn center(page: &Page, sel: &str) -> (f32, f32) {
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
        let mut page = Page::load(html, files, "test").unwrap();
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
        let html = fs::read_to_string(dir.join("index.html")).unwrap();
        let mut page = Page::load(&html, Files::Dir(dir.clone()), "test").unwrap();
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
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/todo");
        let html = fs::read_to_string(dir.join("index.html")).unwrap();
        let mut page = Page::load(&html, Files::Dir(dir), "test").unwrap();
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

    #[test]
    fn event_loop_modules_stylesheets_fetch_storage_and_hash() {
        let html = r#"<head><link rel="stylesheet" href="/assets/app.css"></head>
            <body><p id="out"></p><div id="box"></div>
            <script>window.order = ["classic"]; document.addEventListener("DOMContentLoaded", () => order.push("ready"));</script>
            <script type="module" src="./src/main.js"></script></body>"#;
        let files = Files::Embedded(vec![
            ("assets/app.css".into(), "#box { width: 123px; height: 10px; }".into()),
            ("src/util.js".into(), "export const twice = (n) => n * 2;".into()),
            ("data/n.json".into(), r#"{"n": 21}"#.into()),
            ("src/main.js".into(), r#"
                import { twice } from "./util.js";
                order.push("module");
                const log = (s) => order.push(s);
                setTimeout(() => log("timeout"), 0);
                Promise.resolve().then(() => log("microtask"));
                let ticks = 0;
                const iv = setInterval(() => { if (++ticks === 2) { clearInterval(iv); log("interval x2"); } }, 0);
                requestAnimationFrame((t) => log(typeof t === "number" ? "raf" : "raf?"));
                fetch("../data/n.json").then((r) => r.json()).then((j) => log("fetch " + twice(j.n)));
                fetch("missing.json").then((r) => log("status " + r.status));
                localStorage.setItem("k", "v");
                addEventListener("hashchange", () => log("hash " + location.hash));
                location.hash = "active";
                log("width " + document.getElementById("box").getBoundingClientRect().width);
            "#.into()),
        ]);
        let mut page = Page::load(html, files, "hui-test-event-loop").unwrap();
        page.resolve();
        for _ in 0..20 {
            let Some(at) = page.next_wake() else { break };
            std::thread::sleep(at.saturating_duration_since(Instant::now()));
            page.tick();
        }
        page.eval("check", r#"document.getElementById("out").textContent = order.join(",") + "|" + localStorage.getItem("k");"#);
        let out = text(&page, "#out");
        assert!(page.errors.is_empty(), "{:?}", page.errors);
        for want in ["classic,module,width 123", "microtask", "ready", "timeout", "interval x2", "raf", "fetch 42", "status 404", "hash #active", "|v"] {
            assert!(out.contains(want), "missing {want:?} in {out}");
        }
        assert!(out.find("microtask") < out.find("timeout"), "{out}");
        if let Some(p) = storage_path("hui-test-event-loop") {
            fs::remove_file(p).ok();
        }
    }

    fn settle(page: &mut Page) {
        page.settle(50);
    }

    #[test]
    fn preact_vue_and_react_todo_examples_render_type_and_toggle() {
        for fw in ["preact", "vue", "react"] {
            let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/frameworks").join(fw);
            let html = fs::read_to_string(dir.join("index.html")).unwrap();
            let mut page = Page::load(&html, Files::Dir(dir), "test").unwrap();
            settle(&mut page);
            assert!(page.errors.is_empty(), "{fw}: {:?}", page.errors);
            assert_eq!(text(&page, "#left"), "0 left", "{fw}");

            click(&mut page, "#new");
            type_line(&mut page, "milk");
            settle(&mut page);
            type_line(&mut page, "eggs");
            settle(&mut page);
            assert_eq!(all_text(&page, "li label"), ["milk", "eggs"], "{fw}");
            assert_eq!(text(&page, "#left"), "2 left", "{fw}");

            click(&mut page, "li:first-child .toggle");
            settle(&mut page);
            assert_eq!(all_text(&page, "li.done label"), ["milk"], "{fw}");
            assert_eq!(text(&page, "#left"), "1 left", "{fw}");
            assert!(page.errors.is_empty(), "{fw}: {:?}", page.errors);
        }
    }

    #[test]
    fn wheel_scrolls_the_page_and_scroll_containers() {
        let html = r#"<body style="margin:0">
            <div id="box" style="height:100px; overflow:auto"><div style="height:400px">tall</div></div>
            <div style="height:2000px">page</div></body>"#;
        let mut page = Page::load(html, Files::Embedded(vec![]), "test").unwrap();
        page.resolve();
        let wheel = |page: &mut Page, x: f32, y: f32, dy: f64| {
            let coords = PointerCoords { page_x: x, page_y: y, screen_x: x, screen_y: y, client_x: x, client_y: y };
            page.handle(UiEvent::PointerMove(BlitzPointerEvent {
                id: BlitzPointerId::MOUSE,
                is_primary: true,
                coords,
                button: MouseEventButton::Main,
                buttons: MouseEventButtons::None,
                mods: Default::default(),
                details: PointerDetails::default(),
                element: Default::default(),
                active_pointers: Default::default(),
            }));
            page.handle(UiEvent::Wheel(blitz_traits::events::BlitzWheelEvent {
                delta: blitz_traits::events::BlitzWheelDelta::Pixels(0.0, dy),
                phase: Default::default(),
                source: Default::default(),
                coords,
                buttons: MouseEventButtons::None,
                mods: Default::default(),
                element: Default::default(),
            }));
            page.resolve();
        };
        wheel(&mut page, 50.0, 50.0, -60.0);
        let boxed = {
            let d = page.doc.borrow();
            d.get_node(d.get_element_by_id("box").unwrap()).unwrap().scroll_offset().y
        };
        assert_eq!(boxed, 60.0);
        wheel(&mut page, 50.0, 300.0, -250.0);
        assert_eq!(page.doc.borrow().viewport_scroll().y, 250.0);
    }

    #[test]
    fn dragging_a_scrollbar_thumb_scrolls_its_container() {
        let html = r#"<body style="margin:0">
            <div id="box" style="width:200px; height:100px; overflow:auto"><div style="height:400px">tall</div></div></body>"#;
        let mut page = Page::load(html, Files::Embedded(vec![]), "test").unwrap();
        page.resolve();
        let ev = |y: f32, buttons| BlitzPointerEvent {
            id: BlitzPointerId::MOUSE,
            is_primary: true,
            coords: PointerCoords { page_x: 193.0, page_y: y, screen_x: 193.0, screen_y: y, client_x: 193.0, client_y: y },
            button: MouseEventButton::Main,
            buttons,
            mods: Default::default(),
            details: PointerDetails::default(),
            element: Default::default(),
            active_pointers: Default::default(),
        };
        let wheel = |page: &mut Page, dy| {
            page.handle(UiEvent::Wheel(blitz_traits::events::BlitzWheelEvent {
                delta: blitz_traits::events::BlitzWheelDelta::Pixels(0.0, dy),
                phase: Default::default(),
                source: Default::default(),
                coords: ev(50.0, MouseEventButtons::None).coords,
                buttons: MouseEventButtons::None,
                mods: Default::default(),
                element: Default::default(),
            }))
        };
        page.handle(UiEvent::PointerMove(ev(50.0, MouseEventButtons::None)));
        page.handle(UiEvent::PointerDown(ev(10.0, MouseEventButtons::Primary)));
        page.handle(UiEvent::PointerUp(ev(10.0, MouseEventButtons::None)));
        page.resolve();
        assert_eq!(page.doc.borrow().get_node(page.doc.borrow().get_element_by_id("box").unwrap()).unwrap().scroll_offset().y, 0.0, "a hidden thumb is not grabbed");
        wheel(&mut page, -10.0);
        wheel(&mut page, 10.0);
        page.resolve();
        page.handle(UiEvent::PointerMove(ev(10.0, MouseEventButtons::None)));
        page.handle(UiEvent::PointerDown(ev(10.0, MouseEventButtons::Primary)));
        page.handle(UiEvent::PointerMove(ev(27.0, MouseEventButtons::Primary)));
        page.handle(UiEvent::PointerUp(ev(27.0, MouseEventButtons::None)));
        page.resolve();
        let d = page.doc.borrow();
        let id = d.get_element_by_id("box").unwrap();
        assert_eq!(d.get_node(id).unwrap().scroll_offset().y, 75.0, "17px of the 68px a 32px thumb travels is a quarter of 300px");
        assert_eq!(d.scrollbar_opacity(id), 1.0, "the thumb shows while the pointer rests on it");
    }

    #[test]
    fn css_transitions_and_keyframe_animations_follow_the_clock() {
        let html = r#"<style>
            div { height: 10px; }
            #t { width: 100px; transition: width 1s linear; }
            .go #t { width: 300px; }
            @keyframes grow { from { width: 0px } to { width: 400px } }
            .go #a { animation: grow 2s linear forwards; }
            </style><div id="t"></div><div id="a"></div>"#;
        let mut page = Page::load(html, Files::Embedded(vec![]), "test").unwrap();
        let width = |page: &Page, id: &str| {
            let d = page.doc.borrow();
            d.get_node(d.get_element_by_id(id).unwrap()).unwrap().final_layout().size.width
        };
        page.resolve_at(10.0);
        page.eval("test", "document.body.className = 'go'");
        page.resolve_at(10.0);
        assert_eq!(width(&page, "t"), 100.0);
        assert!(page.next_wake().is_some(), "an animating page asks for frames");
        page.resolve_at(10.5);
        assert_eq!((width(&page, "t"), width(&page, "a")), (200.0, 100.0));
        assert_eq!(js(&page, "document.getElementById('t').getBoundingClientRect().width"), "200");
        page.resolve_at(13.0);
        assert_eq!((width(&page, "t"), width(&page, "a")), (300.0, 400.0));
    }

    #[test]
    fn file_input_opens_the_picker_and_reads_only_picked_files() {
        let dir = std::env::temp_dir().join(format!("hui-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (notes, other) = (dir.join("notes.txt"), dir.join("secret.txt"));
        std::fs::write(&notes, "héllo hui").unwrap();
        std::fs::write(&other, "no").unwrap();
        let html = r#"<form><input type="file" id="f" name="doc" multiple></form><p id="out"></p>
            <script>
              const f = document.getElementById("f");
              f.addEventListener("change", async () => {
                const file = f.files[0];
                const data = new FormData(f.form);
                document.getElementById("out").textContent =
                  [file.name, file.size, file.type, await file.text(), data.get("doc") === file].join("|");
              });
            </script>"#;
        let mut page = Page::load(html, Files::Embedded(vec![]), "test").unwrap();
        click(&mut page, "#f");
        let input = page.doc.borrow().get_element_by_id("f").unwrap();
        assert_eq!(page.pick_files.take(), Some((input, true)));
        page.choose_files(input, vec![notes.clone()]);
        settle(&mut page);
        assert_eq!(text(&page, "#out"), "notes.txt|10|text/plain|héllo hui|true");
        assert_eq!(js(&page, "new TextDecoder().decode(new TextEncoder().encode('你好 ü'))"), "你好 ü");
        assert_eq!(js(&page, "document.getElementById('f').value"), "C:\\fakepath\\notes.txt");
        assert!(text(&page, "#f").contains("notes.txt"), "the input shows the file name");
        let read = |p: &std::path::Path| js(&page, &format!("String(__host.readFile({:?}))", p.to_str().unwrap()));
        assert_eq!(read(&other), "undefined", "scripts cannot read files the user did not pick");
        assert_eq!(read(&notes), "104,195,169,108,108,111,32,104,117,105");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn inner_html_parses_fragments_and_serializes_back_to_valid_html() {
        let html = r#"<dl id="list"></dl><script>
            const tmp = document.createElement("div");
            tmp.innerHTML = '<dt class="k">a &amp; b</dt><dd></dd><br><!--note-->';
            document.getElementById("list").insertAdjacentHTML("beforeend", "<dt>x</dt><dd>1</dd>");
            </script>"#;
        let mut page = Page::load(html, Files::Embedded(vec![]), "test").unwrap();
        assert_eq!(js(&page, "tmp.childNodes.length"), "4");
        assert_eq!(js(&page, "tmp.innerHTML"), r#"<dt class="k">a &amp; b</dt><dd></dd><br><!--note-->"#);
        assert_eq!(js(&page, "document.getElementById('list').outerHTML"), r#"<dl id="list"><dt>x</dt><dd>1</dd></dl>"#);
        page.resolve();
        assert_eq!(text(&page, "#list"), "x1");
    }

    #[test]
    fn unhandled_promise_rejections_are_reported() {
        let html = r#"<button id="b">go</button>
            <script type="module">await new Promise((r) => setTimeout(r, 1)); throw new Error("after await");</script>
            <script>
              document.getElementById("b").addEventListener("click", async () => { throw new Error("in async listener"); });
              Promise.reject(new Error("handled later")).catch(() => {});
            </script>"#;
        let mut page = Page::load(html, Files::Embedded(vec![]), "test").unwrap();
        settle(&mut page);
        click(&mut page, "#b");
        let first_lines: Vec<&str> = page.errors.iter().map(|e| e.lines().next().unwrap()).collect();
        assert_eq!(first_lines, ["Uncaught (in promise) Error: after await", "Uncaught (in promise) Error: in async listener"]);
    }

    #[test]
    fn vite_templates_build_run_and_count_clicks() {
        for name in ["react", "vue", "svelte", "vanilla"] {
            let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/vite").join(name).join("dist");
            let files = Files::Dir(dir);
            let html = files.read("index.html").unwrap();
            let mut page = Page::load(&html, files, "test").unwrap();
            settle(&mut page);
            assert_eq!(text(&page, ".counter").trim(), "Count is 0", "{name}");
            click(&mut page, ".counter");
            click(&mut page, ".counter");
            settle(&mut page);
            assert_eq!(text(&page, ".counter").trim(), "Count is 2", "{name}");
            assert!(page.errors.is_empty(), "{name}: {:?}", page.errors);
        }
    }

    #[test]
    fn history_routing_links_and_external_urls() {
        let html = r##"<a id="about" href="/about?tab=2">About</a> <a id="site" href="https://example.com/x">Site</a>
            <a id="top" href="#top">Top</a> <p id="out"></p>
            <script>
              const log = [];
              const show = () => (document.getElementById("out").textContent = log.join(" "));
              addEventListener("popstate", () => { log.push("pop:" + location.pathname + location.search); show(); });
              log.push("start:" + location.pathname); show();
            </script>"##;
        let mut page = Page::load(html, Files::Embedded(vec![]), "test").unwrap();
        click(&mut page, "#about");
        settle(&mut page);
        assert_eq!(js(&page, "location.href"), "hui://app/about?tab=2");
        page.eval("t", "history.pushState({ n: 2 }, '', '/settings'); history.back()");
        settle(&mut page);
        assert_eq!(js(&page, "location.pathname + ' ' + JSON.stringify(history.state)"), "/about null");
        page.eval("t", "history.forward()");
        settle(&mut page);
        assert_eq!(js(&page, "location.pathname + ' ' + history.state.n"), "/settings 2");
        click(&mut page, "#top");
        settle(&mut page);
        assert_eq!(js(&page, "location.pathname + location.hash"), "/settings#top");
        click(&mut page, "#site");
        assert_eq!(text(&page, "#out"), "start:/ pop:/about?tab=2 pop:/about?tab=2 pop:/settings");
        assert_eq!(super::OPENED.with(|o| o.borrow().clone()), ["https://example.com/x"]);
    }

    #[test]
    fn scrolling_apis_and_observers_drive_a_chat_style_list() {
        let html = r#"<style>
            body { margin: 0; height: 3000px; }
            #list { height: 200px; overflow-y: auto; }
            .m { height: 40px; }
        </style>
        <div id="list"><div id="top" style="height: 1px"></div></div>
        <script>
            window.log = [];
            const list = document.getElementById("list");
            const add = (n, before) => { for (let i = 0; i < n; i++) { const m = document.createElement("div"); m.className = "m"; m.id = "m" + (window.made = (window.made ?? 0) + 1); before ? list.insertBefore(m, before) : list.append(m); } };
            add(50);
            list.scrollTop = list.scrollHeight;
            log.push(`end ${list.scrollTop} of ${list.scrollHeight} in ${list.clientHeight}`);
            list.addEventListener("scroll", () => log.push("scroll " + list.scrollTop));
            new IntersectionObserver((entries) => {
                for (const e of entries) {
                    log.push("top " + e.isIntersecting);
                    if (e.isIntersecting && made === 50) add(10, document.getElementById("top").nextSibling);
                }
            }, { root: list }).observe(document.getElementById("top"));
            new IntersectionObserver((es) => es.forEach((e) => log.push("last visible " + e.isIntersecting))).observe(document.getElementById("m50"));
            new ResizeObserver((es) => log.push("size " + es.map((e) => e.contentRect.height))).observe(list);
            document.addEventListener("scroll", () => log.push("page " + scrollY));
        </script>"#;
        let mut page = Page::load(html, Files::Embedded(vec![]), "hui-test-scroll").unwrap();
        page.settle(20);
        page.eval("step", "list.scrollTop = 0;");
        page.settle(20);
        page.eval("step", r#"log.push("after load " + list.scrollHeight); list.style.height = "300px";"#);
        page.settle(20);
        page.eval("step", r#"document.getElementById("m25").scrollIntoView(); log.push("into view " + list.scrollTop); scrollTo(0, 500);"#);
        page.settle(20);
        assert!(page.errors.is_empty(), "{:?}", page.errors);
        assert_eq!(
            js(&page, "log.join(' | ')"),
            "end 1801 of 2001 in 200 | scroll 1801 | size 200 | top false | last visible true | scroll 0 | top true \
             | last visible false | after load 2401 | size 300 | into view 1361 | scroll 1361 | page 500 | top false"
        );
    }

    #[test]
    fn painting_skips_boxes_outside_the_window_but_draws_the_visible_ones() {
        let html = r#"<style>body { margin: 0 } div { height: 40px; background: #4a8; margin-bottom: 10px }</style>
            <script>for (let i = 0; i < 2000; i++) document.body.append(document.createElement("div")); scrollTo(0, 50000);</script>"#;
        let mut page = Page::load(html, Files::Embedded(vec![]), "hui-test-cull").unwrap();
        page.set_viewport(800, 600, 1.0);
        page.resolve();
        let doc = page.doc.borrow();
        assert_eq!(doc.viewport_scroll().y, 50000.0);
        let mut caches = crate::render::Caches::default();
        let mut drawn = vec![];
        let scroll = doc.viewport_scroll();
        crate::render::Painter::new(&doc, &mut caches, &page.files).paint(doc.root_element().id, -scroll.x as f32, -scroll.y as f32, &mut drawn);
        // 600px shows 12 boxes of 50px; the slack around the window adds a few more.
        assert!((12..=20).contains(&drawn.len()), "drew {} boxes", drawn.len());
    }

    #[test]
    fn navigator_names_the_platform() {
        let page = Page::load("<p></p>", Files::Embedded(vec![]), "test").unwrap();
        let (platform, ua) = crate::platform::NAVIGATOR_PLATFORM;
        assert_eq!(js(&page, "navigator.platform"), platform);
        assert_eq!(js(&page, "navigator.userAgentData.platform"), ua);
        assert_eq!(js(&page, "navigator.userAgentData.mobile"), "false");
    }

    #[test]
    fn an_inline_background_covers_the_text_not_the_whole_line() {
        let html = r#"<p style="margin:0; font:16px/40px sans-serif">a <span id="s" style="background:red; padding:2px 0; border:1px solid">code</span> b</p>"#;
        let mut page = Page::load(html, Files::Embedded(vec![]), "test").unwrap();
        page.resolve();
        let doc = page.doc.borrow();
        let span = doc.get_node(doc.get_element_by_id("s").unwrap()).unwrap();
        let boxes = crate::render::inline_paint_boxes(span);
        assert_eq!(boxes.len(), 1);
        let [_, top, _, bottom] = boxes[0];
        let height = bottom - top;
        assert!((20.0..=28.0).contains(&height), "16px text, 2px padding and 1px border each side: {height}px tall, not the 40px line");
        assert!((5.0..=11.0).contains(&top), "centred in the 40px line: top at {top}");
    }

    #[test]
    fn selected_page_text_is_highlighted() {
        let mut page = Page::load(r#"<p id="p" style="margin:0">hello world</p>"#, Files::Embedded(vec![]), "test").unwrap();
        page.resolve();
        let drawn = |page: &Page| {
            let doc = page.doc.borrow();
            let mut caches = crate::render::Caches::default();
            let mut out = vec![];
            crate::render::Painter::new(&doc, &mut caches, &page.files).paint(doc.root_element().id, 0.0, 0.0, &mut out);
            out.len()
        };
        let before = drawn(&page);
        {
            let mut doc = page.doc.borrow_mut();
            let p = doc.get_element_by_id("p").unwrap();
            doc.set_text_selection(p, 0, p, 5);
        }
        assert_eq!(drawn(&page), before + 1, "one highlight behind \"hello\"");
    }

    #[test]
    fn a_text_field_draws_its_selection() {
        let mut page = Page::load(r#"<input id="a" value="hello">"#, Files::Embedded(vec![]), "test").unwrap();
        page.resolve();
        page.eval("focus", "document.getElementById('a').focus();");
        page.resolve();
        let drawn = |page: &Page| {
            let doc = page.doc.borrow();
            let mut caches = crate::render::Caches::default();
            let mut out = vec![];
            let mut painter = crate::render::Painter::new(&doc, &mut caches, &page.files);
            painter.caret_on = false;
            painter.paint(doc.root_element().id, 0.0, 0.0, &mut out);
            out.len()
        };
        let before = drawn(&page);
        shortcut(&mut page, "a");
        page.resolve();
        assert_eq!(drawn(&page), before + 1, "Cmd+A highlights the text");
    }

    pub(super) fn shortcut(page: &mut Page, c: &str) {
        let ev = BlitzKeyEvent {
            key: keyboard_types::Key::Character(c.into()),
            code: keyboard_types::Code::Unidentified,
            modifiers: crate::platform::ACTION_KEY,
            location: keyboard_types::Location::Standard,
            is_auto_repeating: false,
            is_composing: false,
            state: KeyState::Pressed,
            text: None,
        };
        page.handle(UiEvent::KeyDown(ev));
    }

    #[test]
    fn text_fields_copy_cut_and_paste_and_pages_get_paste_events_with_images() {
        let html = r#"<input id="a" value="hello"><div id="box" tabindex="0"></div><p id="out"></p><script>
            window.log = [];
            document.addEventListener("paste", (e) => {
                const d = e.clipboardData;
                log.push(`paste on ${e.target.id} ${JSON.stringify(d.getData("text"))} ${d.types.join("+")} ${[...d.files].map((f) => f.name + ":" + f.type + ":" + f.size)}`);
                if (e.target.id === "box") e.preventDefault();
            });
        </script>"#;
        let mut page = Page::load(html, Files::Embedded(vec![]), "hui-test-clipboard").unwrap();
        page.resolve();
        page.eval("focus", "document.getElementById('a').focus();");
        shortcut(&mut page, "a");
        shortcut(&mut page, "c");
        assert_eq!(page.shell.take_requests().0.as_deref(), Some("hello"), "copy puts the selection on the clipboard");
        shortcut(&mut page, "x");
        assert_eq!(page.shell.take_requests().0.as_deref(), Some("hello"));
        assert_eq!(js(&page, "document.getElementById('a').value"), "", "cut removes the selection");
        shortcut(&mut page, "v");
        page.paste("pasted".into(), None, vec![]);
        assert_eq!(js(&page, "document.getElementById('a').value"), "pasted");
        page.eval("focus", "document.getElementById('box').focus();");
        shortcut(&mut page, "v");
        page.paste("x".into(), None, vec![("image/png".into(), vec![137, 80, 78, 71])]);
        assert_eq!(js(&page, "document.getElementById('a').value"), "pasted", "a cancelled paste changes nothing");
        assert_eq!(js(&page, "log.join(' | ')"), r#"paste on a "pasted" text/plain  | paste on box "x" text/plain+Files image.png:image/png:4"#);
        assert!(page.errors.is_empty(), "{:?}", page.errors);
    }

    #[test]
    fn navigator_clipboard_reads_and_writes_text_through_the_window() {
        let html = r#"<script>window.got = "";
            navigator.clipboard.writeText("out");
            navigator.clipboard.readText().then((t) => (got = t));
        </script>"#;
        let mut page = Page::load(html, Files::Embedded(vec![]), "hui-test-clip-api").unwrap();
        let (copy, reads) = page.shell.take_requests();
        assert_eq!(copy.as_deref(), Some("out"));
        assert_eq!(reads.len(), 1);
        page.clipboard_text(reads[0], "in".into());
        assert_eq!(js(&page, "got"), "in");
    }

    #[test]
    fn files_dropped_on_the_page_arrive_in_data_transfer_and_can_be_read() {
        use blitz_traits::events::{BlitzDataTransfer, BlitzDragEvent, PointerCoords};
        let dir = std::env::temp_dir().join(format!("hui-drop-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("notes.txt");
        fs::write(&file, "dropped text").unwrap();
        let html = r#"<style>#zone { width: 300px; height: 300px }</style><div id="zone"></div><script>
            window.log = [];
            const zone = document.getElementById("zone");
            zone.addEventListener("dragover", (e) => { e.preventDefault(); log.push("over " + e.dataTransfer.types + " " + e.dataTransfer.files.length); });
            zone.addEventListener("drop", async (e) => {
                const f = e.dataTransfer.files[0];
                log.push(`drop ${f.name} ${f.size} ${await f.text()}`);
            });
        </script>"#;
        let mut page = Page::load(html, Files::Embedded(vec![]), "hui-test-drop").unwrap();
        page.resolve();
        let mut transfer = BlitzDataTransfer::new();
        transfer.add_file(file.clone());
        let at = PointerCoords { page_x: 50.0, page_y: 50.0, screen_x: 50.0, screen_y: 50.0, client_x: 50.0, client_y: 50.0 };
        let event = BlitzDragEvent::new(at, transfer);
        page.handle(UiEvent::DragOver(event.clone()));
        page.allow_files(std::slice::from_ref(&file));
        page.handle(UiEvent::Drop(event));
        page.settle(5);
        assert_eq!(js(&page, "log.join(' | ')"), "over Files 0 | drop notes.txt 12 dropped text");
        assert!(page.errors.is_empty(), "{:?}", page.errors);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn notifications_ask_permission_post_replace_by_tag_and_report_clicks() {
        let _sink = crate::notify::TEST_SINK.lock().unwrap_or_else(|e| e.into_inner());
        let html = r#"<script>
            window.log = [];
            new Notification("too early").onerror = () => log.push("error before permission");
            Notification.requestPermission().then((p) => {
                log.push("permission " + p + " " + Notification.permission);
                const a = new Notification("Ana", { body: "hi", tag: "dm" });
                const b = new Notification("Ana", { body: "hi again", tag: "dm" });
                b.onshow = () => log.push("shown");
                b.onclick = () => log.push("clicked " + b.body);
                navigator.setAppBadge(3);
            });
        </script>"#;
        let mut page = Page::load(html, Files::Embedded(vec![]), "hui-test-notify").unwrap();
        run_until(&mut page, "log.includes('shown')");
        let posted = crate::notify::POSTED.with(|p| p.borrow().clone());
        assert_eq!(posted, [("tag:dm".into(), "Ana".into(), "hi".into()), ("tag:dm".into(), "Ana".into(), "hi again".into())]);
        assert_eq!(crate::notify::BADGE.with(|b| b.borrow().clone()).as_deref(), Some("3"));
        page.bridge.tx.send(Inbound::Notification { id: "tag:dm".into(), what: "click" }).unwrap();
        page.tick();
        assert_eq!(js(&page, "log.join(' | ')"), "permission granted granted | error before permission | shown | clicked hi again");
        page.eval("clear", "navigator.setAppBadge(0)");
        assert_eq!(crate::notify::BADGE.with(|b| b.borrow().clone()), None);
        assert!(page.errors.is_empty(), "{:?}", page.errors);
    }

    #[test]
    fn input_method_text_sends_composition_events_and_marks_the_confirming_key() {
        use blitz_traits::events::BlitzImeEvent;
        let html = r#"<input id="a"><script>
            window.log = [];
            const a = document.getElementById("a");
            for (const t of ["compositionstart", "compositionupdate", "compositionend"]) a.addEventListener(t, (e) => log.push(`${t}(${e.data})`));
            a.addEventListener("input", (e) => log.push(`input ${a.value} ${e.isComposing}`));
            a.addEventListener("keydown", (e) => log.push(`keydown ${e.key} ${e.isComposing}`));
        </script>"#;
        let mut page = Page::load(html, Files::Embedded(vec![]), "hui-test-ime").unwrap();
        page.resolve();
        page.eval("focus", "a.focus()");
        page.handle(UiEvent::Ime(BlitzImeEvent::Preedit("n".into(), None)));
        page.handle(UiEvent::Ime(BlitzImeEvent::Preedit("ni".into(), None)));
        page.handle(UiEvent::Ime(BlitzImeEvent::Commit("你".into())));
        key(&mut page, keyboard_types::Key::Named(keyboard_types::NamedKey::Enter), None);
        page.settle(5);
        key(&mut page, keyboard_types::Key::Named(keyboard_types::NamedKey::Enter), None);
        assert_eq!(
            js(&page, "log.join(' | ')"),
            "compositionstart() | compositionupdate(n) | compositionupdate(ni) | input 你 true | compositionend(你) \
             | keydown Enter true | keydown Enter false"
        );
        assert!(page.errors.is_empty(), "{:?}", page.errors);
    }

    #[test]
    fn text_fields_read_and_set_their_selection_and_replace_ranges() {
        let html = r#"<textarea id="t">héllo 🙂 world</textarea><script>window.t = document.getElementById("t");</script>"#;
        let mut page = Page::load(html, Files::Embedded(vec![]), "hui-test-selection").unwrap();
        page.resolve();
        page.eval("focus", "t.focus(); t.setSelectionRange(6, 8);");
        assert_eq!(js(&page, "[t.selectionStart, t.selectionEnd, t.selectionDirection, t.value.slice(t.selectionStart, t.selectionEnd)].join()"), "6,8,forward,🙂");
        page.eval("mention", "t.setSelectionRange(1, 3, 'backward');");
        assert_eq!(js(&page, "[t.selectionStart, t.selectionEnd, t.selectionDirection].join()"), "1,3,backward");
        page.eval("replace", "t.setRangeText('@ana ', 9, 14, 'end');");
        assert_eq!(js(&page, "[t.value, t.selectionStart, t.selectionEnd].join('|')"), "héllo 🙂 @ana |14|14");
        key(&mut page, keyboard_types::Key::Character("!".into()), Some("!"));
        assert_eq!(js(&page, "t.value"), "héllo 🙂 @ana !", "typing continues at the new caret");
        page.eval("select", "t.select();");
        assert_eq!(js(&page, "t.selectionEnd"), "15");
        assert!(page.errors.is_empty(), "{:?}", page.errors);
    }

    const WRAPPING_P: &str = r#"<style>body { margin: 0 } p { margin: 8px; width: 120px; padding-left: 20px; font: 16px/20px sans-serif; white-space: pre-wrap }</style>
        <div id="box" style="height: 60px; overflow: auto"><p id="p">hello <b>bold</b> world and more words to wrap</p><div style="height: 400px"></div></div>
        <script>
            window.p = document.getElementById("p");
            window.first = p.firstChild;
            window.boldText = p.querySelector("b").firstChild;
            window.last = p.lastChild;
            window.rect = (r) => [r.x, r.y, r.width, r.height].map(Math.round).join(",");
            window.range = (a, ao, b, bo) => { const r = document.createRange(); r.setStart(a, ao); r.setEnd(b, bo); return r; };
        </script>"#;

    #[test]
    fn range_rects_cover_each_line_and_a_collapsed_range_is_a_caret() {
        let mut page = Page::load(WRAPPING_P, Files::Embedded(vec![]), "hui-test-range").unwrap();
        page.resolve();
        let lines = js(&page, "range(first, 0, last, last.length).getClientRects().length");
        assert!(lines.parse::<usize>().unwrap() >= 2, "{lines}");
        assert_eq!(js(&page, "range(first, 0, last, last.length).getClientRects().every((r) => Math.round(r.height) === 20)"), "true");
        assert_eq!(js(&page, "Math.round(range(first, 0, last, last.length).getClientRects()[0].y) === Math.round(p.getBoundingClientRect().top)"), "true");
        let caret = js(&page, "JSON.stringify((() => { const r = range(first, 2, first, 2); const rs = r.getClientRects(); return { n: rs.length, w: rs[0].width, right: rs[0].x > p.getBoundingClientRect().left, collapsed: r.collapsed }; })())");
        assert_eq!(caret, r#"{"n":1,"w":0,"right":true,"collapsed":true}"#);
        assert!(page.errors.is_empty(), "{:?}", page.errors);
    }

    #[test]
    fn caret_position_from_point_finds_the_text_node_and_offset() {
        let mut page = Page::load(WRAPPING_P, Files::Embedded(vec![]), "hui-test-caret-point").unwrap();
        page.resolve();
        let hit = js(&page, "(() => { const r = range(boldText, 1, boldText, 1).getBoundingClientRect(); const c = document.caretPositionFromPoint(r.x + 1, r.y + 10); return (c.offsetNode === boldText) + ' ' + c.offset; })()");
        assert_eq!(hit, "true 1");
        let line2 = js(&page, "(() => { const rs = range(first, 0, last, last.length).getClientRects(); const c = document.caretPositionFromPoint(rs[1].x - 10, rs[1].y + 10); const r = range(c.offsetNode, c.offset, c.offsetNode, c.offset).getBoundingClientRect(); return (r.y === rs[1].y) + ' ' + (Math.abs(r.x - rs[1].x) < 1); })()");
        assert_eq!(line2, "true true", "a point in the padding left of line 2 gives the start of line 2");
        assert!(page.errors.is_empty(), "{:?}", page.errors);
    }

    #[test]
    fn range_rects_work_inside_a_scrolled_container() {
        let mut page = Page::load(WRAPPING_P, Files::Embedded(vec![]), "hui-test-range-scroll").unwrap();
        page.resolve();
        let before = js(&page, "range(first, 0, first, 0).getBoundingClientRect().y");
        page.eval("scroll", "document.getElementById('box').scrollTop = 20;");
        page.resolve();
        let after = js(&page, "range(first, 0, first, 0).getBoundingClientRect().y");
        assert_eq!(before.parse::<f64>().unwrap() - after.parse::<f64>().unwrap(), 20.0);
    }

    fn run_until(page: &mut Page, expr: &str) {
        let end = Instant::now() + Duration::from_secs(10);
        while js(page, expr) != "true" && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
            page.tick();
        }
        assert_eq!(js(page, expr), "true", "timed out waiting for {expr}; log: {}", js(page, "log.join(' | ')"));
    }

    #[test]
    fn websockets_send_and_receive_text_and_bytes_and_close_with_a_code() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (stream, _) = server.accept().unwrap();
            let mut ws = tungstenite::accept_hdr(stream, |req: &tungstenite::handshake::server::Request, mut res: tungstenite::handshake::server::Response| {
                if req.headers().get("Sec-WebSocket-Protocol").is_some_and(|p| p.to_str().unwrap().contains("chat")) {
                    res.headers_mut().insert("Sec-WebSocket-Protocol", "chat".parse().unwrap());
                }
                Ok(res)
            })
            .unwrap();
            ws.send(tungstenite::Message::text("welcome")).unwrap();
            loop {
                match ws.read() {
                    Ok(tungstenite::Message::Text(t)) if t.as_str() == "bye" => {
                        ws.close(Some(tungstenite::protocol::CloseFrame { code: 4000.into(), reason: "done".into() })).unwrap();
                    }
                    Ok(tungstenite::Message::Text(t)) => ws.send(tungstenite::Message::text(format!("echo:{t}"))).unwrap(),
                    Ok(tungstenite::Message::Binary(b)) => ws.send(tungstenite::Message::binary(b.iter().rev().copied().collect::<Vec<u8>>())).unwrap(),
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        });
        let html = format!(r#"<script>
            window.log = [];
            const ws = new WebSocket("ws://127.0.0.1:{port}/chat", ["chat"]);
            ws.binaryType = "arraybuffer";
            ws.onopen = () => {{ log.push("open " + ws.protocol + " " + ws.readyState); ws.send("hi"); ws.send(new Uint8Array([1, 2, 3])); }};
            ws.addEventListener("message", (e) => {{
                log.push(typeof e.data === "string" ? e.data : "bytes " + [...new Uint8Array(e.data)]);
                if (log.length === 4) ws.send("bye");
            }});
            ws.onclose = (e) => log.push(`close ${{e.code}} ${{e.reason}} ${{e.wasClean}} ${{ws.readyState}}`);
            try {{ ws.send("too early"); }} catch (e) {{ log.push(e.name); }}
        </script>"#);
        let mut page = Page::load(&html, Files::Embedded(vec![]), "hui-test-ws").unwrap();
        run_until(&mut page, "log.some((l) => l.startsWith('close'))");
        assert_eq!(js(&page, "log.join(' | ')"), "InvalidStateError | open chat 1 | welcome | echo:hi | bytes 3,2,1 | close 4000 done true 3");
        assert!(page.errors.is_empty(), "{:?}", page.errors);
        assert!(page.next_wake().is_none(), "a closed socket keeps the page awake");
    }

    #[test]
    fn event_sources_get_typed_events_and_resume_from_the_last_id() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
            let (mut first, _) = server.accept().unwrap();
            let _ = first.read(&mut [0; 1024]).unwrap();
            write!(first, "{head}: comment\nretry: 20\nid: 7\nevent: hello\ndata: a\ndata: b\n\n").unwrap();
            drop(first);
            let (mut second, _) = server.accept().unwrap();
            let mut req = [0; 1024];
            let n = second.read(&mut req).unwrap();
            let req = String::from_utf8_lossy(&req[..n]).to_lowercase();
            let last = req.lines().find_map(|l| l.strip_prefix("last-event-id: ")).unwrap_or("none").to_string();
            write!(second, "{head}data: resumed after {last}\n\n").unwrap();
            std::thread::sleep(Duration::from_secs(5));
        });
        let html = format!(r#"<script>
            window.log = [];
            const es = new EventSource("http://127.0.0.1:{port}/events");
            es.onopen = () => log.push("open " + es.readyState);
            es.addEventListener("hello", (e) => log.push(`hello ${{JSON.stringify(e.data)}} id ${{e.lastEventId}}`));
            es.onmessage = (e) => {{ log.push(e.data); es.close(); log.push("closed " + es.readyState); }};
            es.onerror = () => log.push("error " + es.readyState);
        </script>"#);
        let mut page = Page::load(&html, Files::Embedded(vec![]), "hui-test-sse").unwrap();
        run_until(&mut page, "log.includes('closed 2')");
        assert_eq!(js(&page, "log.join(' | ')"), r#"open 1 | hello "a\nb" id 7 | error 0 | open 1 | resumed after 7 | closed 2"#);
        assert!(page.errors.is_empty(), "{:?}", page.errors);
        assert!(page.next_wake().is_none(), "a closed event source keeps the page awake");
    }

    pub(super) fn js(page: &Page, expr: &str) -> String {
        page.js.with(|ctx| ctx.eval::<rquickjs::Coerced<String>, _>(expr).map(|s| s.0).unwrap_or_else(|e| format!("error: {e}")))
    }

    fn type_text(page: &mut Page, s: &str) {
        for c in s.chars() {
            key(page, keyboard_types::Key::Character(c.to_string()), Some(&c.to_string()));
        }
    }

    fn login() -> Page {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/login");
        let html = fs::read_to_string(dir.join("index.html")).unwrap();
        let mut page = Page::load(&html, Files::Dir(dir), "test").unwrap();
        page.set_viewport(900, 900, 1.0);
        page.resolve();
        page
    }

    #[test]
    fn login_form_tab_enter_submit_and_validation() {
        let mut page = login();
        click(&mut page, "#submit");
        assert_eq!(text(&page, "#errors"), "email is required");
        assert_eq!(js(&page, "document.activeElement.id"), "email");

        type_text(&mut page, "ada@example.com");
        key(&mut page, keyboard_types::Key::Named(keyboard_types::NamedKey::Tab), None);
        assert_eq!(js(&page, "document.activeElement.id"), "password");
        type_text(&mut page, "short");
        key(&mut page, keyboard_types::Key::Named(keyboard_types::NamedKey::Enter), None);
        assert_eq!(text(&page, "#errors"), "Password must be at least 8 characters");

        type_text(&mut page, "-enough");
        key(&mut page, keyboard_types::Key::Named(keyboard_types::NamedKey::Enter), None);
        assert_eq!(text(&page, "#errors"), "");
        let result = js(&page, "JSON.stringify(JSON.parse(document.getElementById('result').textContent))");
        assert_eq!(result, r#"{"email":"ada@example.com","password":"short-enough","role":"student","plan":"free","bio":"","years":"2"}"#);
        assert!(page.errors.is_empty(), "{:?}", page.errors);
    }

    #[test]
    fn login_form_select_label_radio_textarea_range_reset() {
        let mut page = login();
        click(&mut page, "#role");
        let role = page.doc.borrow().get_element_by_id("role").unwrap();
        assert_eq!(page.open_select.get(), Some(role));
        page.open_select.set(None);
        page.choose_option(role, 2);
        assert_eq!(js(&page, "document.getElementById('role').value"), "admin");
        key(&mut page, keyboard_types::Key::Named(keyboard_types::NamedKey::ArrowUp), None);
        assert_eq!(js(&page, "document.getElementById('role').value"), "teacher");

        click(&mut page, "label.row span");
        assert_eq!(js(&page, "document.getElementById('remember').checked"), "true");
        page.resolve();
        assert_eq!(js(&page, "getComputedStyle(document.querySelector('label.row span')).color"), "rgb(0, 128, 0)");

        click(&mut page, "#pro");
        assert_eq!(js(&page, "new FormData(document.forms ? document.forms[0] : document.getElementById('login')).get('plan')"), "pro");

        click(&mut page, "#bio");
        type_text(&mut page, "line1");
        key(&mut page, keyboard_types::Key::Named(keyboard_types::NamedKey::Enter), None);
        type_text(&mut page, "line2");
        assert_eq!(js(&page, "document.getElementById('bio').value"), "line1\nline2");
        assert_eq!(text(&page, "#result"), "Not submitted yet.");

        page.resolve();
        let (x, y, w) = {
            let d = page.doc.borrow();
            let r = d.get_client_bounding_rect(d.get_element_by_id("years").unwrap()).unwrap();
            (r.x as f32, (r.y + r.height / 2.0) as f32, r.width as f32)
        };
        click_at(&mut page, x + w * 0.75, y);
        assert_eq!(js(&page, "document.getElementById('years').value"), "15");

        click(&mut page, "button[type=reset]");
        assert_eq!(js(&page, "[document.getElementById('remember').checked, document.querySelector('[value=free]').checked, document.getElementById('role').value, document.getElementById('bio').value].join()"), "false,true,student,");
        assert!(page.errors.is_empty(), "{:?}", page.errors);
    }

    #[test]
    fn ime_composition_commits_into_the_focused_input() {
        let mut page = login();
        click(&mut page, "#email");
        type_text(&mut page, "a");
        page.handle(UiEvent::Ime(blitz_traits::events::BlitzImeEvent::Preedit("ni".into(), Some((2, 2)))));
        page.handle(UiEvent::Ime(blitz_traits::events::BlitzImeEvent::Commit("你".into())));
        type_text(&mut page, "b");
        assert_eq!(js(&page, "document.getElementById('email').value"), "a你b");
    }
}
