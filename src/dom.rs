use rquickjs::{CatchResultExt, Context as JsContext, Ctx, Function, Object, Runtime};
use scraper::{Html, Node as HtmlNode};
use std::{cell::RefCell, fs, path::PathBuf, rc::Rc};

const PRELUDE: &str = include_str!("prelude.js");

pub enum Kind {
    Element { tag: String, attrs: Vec<(String, String)> },
    Text(String),
}

pub struct Node {
    pub kind: Kind,
    pub children: Vec<usize>,
    pub listening: bool,
}

#[derive(Clone)]
enum Script {
    Src(String),
    Inline(String),
}

pub struct Dom {
    pub nodes: Vec<Node>,
    pub root: usize,
    pub title: Option<String>,
    scripts: Vec<Script>,
}

type HtmlRef<'a> = ego_tree::NodeRef<'a, HtmlNode>;

fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn raw_text(node: HtmlRef) -> String {
    node.descendants()
        .filter_map(|d| d.value().as_text().map(|t| t.to_string()))
        .collect()
}

impl Dom {
    pub fn parse(html: &str) -> Self {
        let doc = Html::parse_document(html);
        let mut dom = Dom { nodes: vec![], root: 0, title: None, scripts: vec![] };
        dom.walk(doc.tree.root(), None);
        dom
    }

    fn walk(&mut self, node: HtmlRef, parent: Option<usize>) {
        match node.value() {
            HtmlNode::Text(t) => {
                let s = collapse(t);
                if let (Some(p), false) = (parent, s.is_empty()) {
                    self.push(Some(p), Kind::Text(s));
                }
            }
            HtmlNode::Element(e) => match e.name() {
                "title" => self.title = Some(collapse(&raw_text(node))),
                "script" => self.scripts.push(match e.attr("src") {
                    Some(src) => Script::Src(src.to_string()),
                    None => Script::Inline(raw_text(node)),
                }),
                "style" => {}
                tag => {
                    let me = (tag == "body" || parent.is_some()).then(|| {
                        let attrs = e.attrs().map(|(k, v)| (k.to_string(), v.to_string())).collect();
                        self.push(parent, Kind::Element { tag: tag.to_string(), attrs })
                    });
                    if tag == "body" {
                        self.root = me.unwrap();
                    }
                    for c in node.children() {
                        self.walk(c, me);
                    }
                }
            },
            _ => {
                for c in node.children() {
                    self.walk(c, parent);
                }
            }
        }
    }

    fn push(&mut self, parent: Option<usize>, kind: Kind) -> usize {
        let i = self.nodes.len();
        self.nodes.push(Node { kind, children: vec![], listening: false });
        if let Some(p) = parent {
            self.nodes[p].children.push(i);
        }
        i
    }

    pub fn tag(&self, i: usize) -> &str {
        match &self.nodes[i].kind {
            Kind::Element { tag, .. } => tag,
            Kind::Text(_) => "#text",
        }
    }

    pub fn attr(&self, i: usize, name: &str) -> Option<&str> {
        match &self.nodes[i].kind {
            Kind::Element { attrs, .. } => {
                attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
            }
            Kind::Text(_) => None,
        }
    }

    fn set_attr(&mut self, i: usize, name: &str, value: String) {
        if let Kind::Element { attrs, .. } = &mut self.nodes[i].kind {
            match attrs.iter_mut().find(|(k, _)| k == name) {
                Some(a) => a.1 = value,
                None => attrs.push((name.to_string(), value)),
            }
        }
    }

    pub fn text(&self, i: usize) -> String {
        match &self.nodes[i].kind {
            Kind::Text(t) => t.clone(),
            Kind::Element { .. } => self.nodes[i].children.iter().map(|&c| self.text(c)).collect(),
        }
    }

    // ponytail: replaced children stay in the arena; add a free list if pages churn thousands of nodes
    fn set_text(&mut self, i: usize, s: String) {
        if let [only] = self.nodes[i].children[..] {
            if let Kind::Text(t) = &mut self.nodes[only].kind {
                *t = s;
                return;
            }
        }
        self.nodes[i].children.clear();
        self.push(Some(i), Kind::Text(s));
    }

    fn by_id(&self, id: &str) -> Option<usize> {
        let mut stack = vec![self.root];
        while let Some(i) = stack.pop() {
            if self.attr(i, "id") == Some(id) {
                return Some(i);
            }
            stack.extend(self.nodes[i].children.iter().rev());
        }
        None
    }
}

fn bind<'js>(ctx: &Ctx<'js>, dom: &Rc<RefCell<Dom>>) -> rquickjs::Result<()> {
    let o = Object::new(ctx.clone())?;
    let d = dom.clone();
    o.set("byId", Function::new(ctx.clone(), move |id: String| {
        d.borrow().by_id(&id).map_or(-1, |i| i as i32)
    })?)?;
    let d = dom.clone();
    o.set("tag", Function::new(ctx.clone(), move |i: u32| d.borrow().tag(i as usize).to_string())?)?;
    let d = dom.clone();
    o.set("text", Function::new(ctx.clone(), move |i: u32| d.borrow().text(i as usize))?)?;
    let d = dom.clone();
    o.set("setText", Function::new(ctx.clone(), move |i: u32, s: String| {
        d.borrow_mut().set_text(i as usize, s)
    })?)?;
    let d = dom.clone();
    o.set("attr", Function::new(ctx.clone(), move |i: u32, n: String| {
        d.borrow().attr(i as usize, &n).map(str::to_string)
    })?)?;
    let d = dom.clone();
    o.set("setAttr", Function::new(ctx.clone(), move |i: u32, n: String, v: String| {
        d.borrow_mut().set_attr(i as usize, &n, v)
    })?)?;
    let d = dom.clone();
    o.set("listen", Function::new(ctx.clone(), move |i: u32| {
        d.borrow_mut().nodes[i as usize].listening = true
    })?)?;
    o.set("log", Function::new(ctx.clone(), |s: String| println!("{s}"))?)?;
    ctx.globals().set("__dom", o)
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

pub struct Page {
    pub dom: Rc<RefCell<Dom>>,
    pub errors: Vec<String>,
    js: JsContext,
    _rt: Runtime,
}

impl Page {
    pub fn load(html: &str, files: &Files) -> Result<Self, String> {
        let dom = Rc::new(RefCell::new(Dom::parse(html)));
        let rt = Runtime::new().map_err(|e| e.to_string())?;
        let js = JsContext::full(&rt).map_err(|e| e.to_string())?;
        js.with(|ctx| bind(&ctx, &dom)).map_err(|e| e.to_string())?;
        let scripts = dom.borrow().scripts.clone();
        let mut page = Page { dom, errors: vec![], js, _rt: rt };
        page.eval("prelude.js", PRELUDE);
        for s in scripts {
            match s {
                Script::Inline(code) => page.eval("<script>", &code),
                Script::Src(src) => match files.read(&src) {
                    Ok(code) => page.eval(&src, &code),
                    Err(e) => page.errors.push(e),
                },
            }
        }
        Ok(page)
    }

    fn eval(&mut self, name: &str, code: &str) {
        let r = self.js.with(|ctx| ctx.eval::<(), _>(code).catch(&ctx).map_err(|e| e.to_string()));
        if let Err(e) = r {
            self.errors.push(format!("{name}: {e}"));
        }
    }

    pub fn dispatch(&mut self, i: usize, event: &str) {
        let r = self.js.with(|ctx| {
            let f: Function = ctx.globals().get("__dispatch").map_err(|e| e.to_string())?;
            f.call::<_, ()>((i as u32, event)).catch(&ctx).map_err(|e| e.to_string())
        });
        if let Err(e) = r {
            self.errors.push(format!("on{event}: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_counter_round_trip() {
        let dir = std::env::temp_dir().join(format!("hui-test-{}", std::process::id()));
        crate::create(&dir).unwrap();
        let files = Files::Dir(dir.clone());
        let mut page = Page::load(&files.read("index.html").unwrap(), &files).unwrap();
        assert!(page.errors.is_empty(), "{:?}", page.errors);
        assert_eq!(page.dom.borrow().title.as_deref(), Some("Hello hui"));

        let id = |p: &Page, s: &str| p.dom.borrow().by_id(s).unwrap();
        let (inc, count) = (id(&page, "inc"), id(&page, "count"));
        let reset = {
            let d = page.dom.borrow();
            (0..d.nodes.len()).find(|&i| d.attr(i, "onclick").is_some()).unwrap()
        };

        page.dispatch(inc, "click");
        page.dispatch(inc, "click");
        assert_eq!(page.dom.borrow().text(count), "2");
        page.dispatch(reset, "click");
        assert_eq!(page.dom.borrow().text(count), "0");
        assert!(page.errors.is_empty(), "{:?}", page.errors);
        fs::remove_dir_all(dir).ok();
    }
}
