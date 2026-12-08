(() => {
  const D = __dom;
  const wrappers = new Map();
  const listeners = new Map();

  const wrap = (id) => {
    if (id < 0) return null;
    let w = wrappers.get(id);
    if (!w) {
      const t = D.type(id);
      w = t === 1 ? new Element(id) : t === 3 ? new Text(id) : t === 9 ? document : new Node(id);
      wrappers.set(id, w);
    }
    return w;
  };
  const kebab = (s) => s.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());
  const camel = (s) => s.replace(/-([a-z])/g, (_, c) => c.toUpperCase());

  class Node {
    constructor(id) { this.__id = id; }
    get nodeType() { return D.type(this.__id); }
    get nodeName() { return this.nodeType === 1 ? this.tagName : this.nodeType === 3 ? "#text" : "#comment"; }
    get parentNode() { return wrap(D.parent(this.__id)); }
    get parentElement() { const p = this.parentNode; return p && p.nodeType === 1 ? p : null; }
    get childNodes() { return D.children(this.__id).map(wrap); }
    get firstChild() { return this.childNodes[0] ?? null; }
    get lastChild() { const c = this.childNodes; return c[c.length - 1] ?? null; }
    get nextSibling() { return this.__sibling(1); }
    get previousSibling() { return this.__sibling(-1); }
    __sibling(step) {
      const p = D.parent(this.__id);
      if (p < 0) return null;
      const kids = D.children(p);
      return wrap(kids[kids.indexOf(this.__id) + step] ?? -1);
    }
    get isConnected() {
      let n = this.__id;
      while (n >= 0) { if (D.type(n) === 9) return true; n = D.parent(n); }
      return false;
    }
    get textContent() { return D.text(this.__id); }
    set textContent(v) { D.setText(this.__id, v == null ? "" : String(v)); }
    get nodeValue() { return this.nodeType === 1 ? null : this.textContent; }
    set nodeValue(v) { if (this.nodeType !== 1) this.textContent = v; }
    get data() { return this.textContent; }
    set data(v) { this.textContent = v; }
    hasChildNodes() { return D.children(this.__id).length > 0; }
    contains(other) {
      for (let n = other; n; n = n.parentNode) if (n === this) return true;
      return false;
    }
    appendChild(child) { return this.insertBefore(child, null); }
    insertBefore(child, ref) {
      if (child instanceof DocumentFragment) {
        for (const c of child.__take()) this.insertBefore(c, ref);
        return child;
      }
      D.insert(this.__id, child.__id, ref ? ref.__id : -1);
      return child;
    }
    removeChild(child) { D.remove(child.__id); return child; }
    replaceChild(next, old) { this.insertBefore(next, old); D.remove(old.__id); return old; }
    remove() { D.remove(this.__id); }
    append(...nodes) { for (const n of nodes) this.appendChild(typeof n === "string" ? document.createTextNode(n) : n); }
    prepend(...nodes) { const first = this.firstChild; for (const n of nodes) this.insertBefore(typeof n === "string" ? document.createTextNode(n) : n, first); }
    before(...nodes) { const p = this.parentNode; for (const n of nodes) p.insertBefore(typeof n === "string" ? document.createTextNode(n) : n, this); }
    after(...nodes) { const p = this.parentNode, next = this.nextSibling; for (const n of nodes) p.insertBefore(typeof n === "string" ? document.createTextNode(n) : n, next); }
    replaceWith(...nodes) { this.before(...nodes); this.remove(); }
    cloneNode(deep) {
      if (!deep && this.nodeType === 1) {
        const el = document.createElement(this.tagName);
        for (const n of D.attrNames(this.__id)) el.setAttribute(n, this.getAttribute(n));
        return el;
      }
      return wrap(D.clone(this.__id));
    }
    addEventListener(type, fn, opts) {
      if (!fn) return;
      const capture = typeof opts === "boolean" ? opts : !!opts?.capture;
      const once = !!opts?.once;
      const byType = listeners.get(this.__id) ?? new Map();
      listeners.set(this.__id, byType);
      const list = byType.get(type) ?? [];
      byType.set(type, list);
      if (!list.some((l) => l.fn === fn && l.capture === capture)) list.push({ fn, capture, once });
    }
    removeEventListener(type, fn, opts) {
      const capture = typeof opts === "boolean" ? opts : !!opts?.capture;
      const list = listeners.get(this.__id)?.get(type);
      if (list) {
        const i = list.findIndex((l) => l.fn === fn && l.capture === capture);
        if (i >= 0) list.splice(i, 1);
      }
    }
    dispatchEvent(event) {
      const path = [];
      for (let n = this; n; n = n.parentNode) path.push(n.__id);
      return !(run(path, event) & 1);
    }
  }

  class Text extends Node {}

  class ClassList {
    constructor(el) { this.el = el; }
    get __list() { return (this.el.getAttribute("class") ?? "").split(/\s+/).filter(Boolean); }
    __set(list) { this.el.setAttribute("class", list.join(" ")); }
    get length() { return this.__list.length; }
    get value() { return this.el.getAttribute("class") ?? ""; }
    item(i) { return this.__list[i] ?? null; }
    contains(c) { return this.__list.includes(c); }
    add(...cs) { const l = this.__list; for (const c of cs) if (!l.includes(c)) l.push(c); this.__set(l); }
    remove(...cs) { this.__set(this.__list.filter((c) => !cs.includes(c))); }
    toggle(c, force) {
      const on = force ?? !this.contains(c);
      on ? this.add(c) : this.remove(c);
      return on;
    }
    replace(a, b) { if (!this.contains(a)) return false; this.__set(this.__list.map((c) => (c === a ? b : c))); return true; }
    forEach(fn) { this.__list.forEach(fn); }
    [Symbol.iterator]() { return this.__list[Symbol.iterator](); }
    toString() { return this.value; }
  }

  const styleFor = (el) => new Proxy({}, {
    get(_, prop) {
      if (prop === "setProperty") return (p, v) => D.setStyle(el.__id, p, String(v));
      if (prop === "removeProperty") return (p) => D.removeStyle(el.__id, p);
      if (prop === "getPropertyValue") return (p) => readStyle(el, p);
      if (prop === "cssText") return el.getAttribute("style") ?? "";
      if (typeof prop !== "string") return undefined;
      return readStyle(el, kebab(prop));
    },
    set(_, prop, value) {
      if (prop === "cssText") { el.setAttribute("style", value); return true; }
      const name = prop.startsWith("--") ? prop : kebab(prop);
      value === "" || value == null ? D.removeStyle(el.__id, name) : D.setStyle(el.__id, name, String(value));
      return true;
    },
  });
  const readStyle = (el, name) => {
    for (const decl of (el.getAttribute("style") ?? "").split(";")) {
      const i = decl.indexOf(":");
      if (i > 0 && decl.slice(0, i).trim() === name) return decl.slice(i + 1).trim();
    }
    return "";
  };

  const datasetFor = (el) => new Proxy({}, {
    get(_, prop) { return typeof prop === "string" ? el.getAttribute("data-" + kebab(prop)) ?? undefined : undefined; },
    set(_, prop, value) { el.setAttribute("data-" + kebab(prop), String(value)); return true; },
    deleteProperty(_, prop) { el.removeAttribute("data-" + kebab(prop)); return true; },
    has(_, prop) { return el.hasAttribute("data-" + kebab(prop)); },
    ownKeys() { return D.attrNames(el.__id).filter((n) => n.startsWith("data-")).map((n) => camel(n.slice(5))); },
    getOwnPropertyDescriptor(_, prop) { return { enumerable: true, configurable: true, value: this.get(_, prop) }; },
  });

  const BOOLEAN = ["disabled", "hidden", "readonly", "required", "selected", "autofocus", "multiple"];

  class Element extends Node {
    get tagName() { return D.tag(this.__id).toUpperCase(); }
    get localName() { return D.tag(this.__id); }
    get id() { return this.getAttribute("id") ?? ""; }
    set id(v) { this.setAttribute("id", v); }
    get className() { return this.getAttribute("class") ?? ""; }
    set className(v) { this.setAttribute("class", v); }
    get classList() { return (this.__classList ??= new ClassList(this)); }
    get style() { return (this.__style ??= styleFor(this)); }
    get dataset() { return (this.__dataset ??= datasetFor(this)); }
    get attributes() { return D.attrNames(this.__id).map((name) => ({ name, value: this.getAttribute(name) })); }
    getAttribute(n) { return D.attr(this.__id, n) ?? null; }
    setAttribute(n, v) { D.setAttr(this.__id, n, String(v)); }
    removeAttribute(n) { D.removeAttr(this.__id, n); }
    hasAttribute(n) { return D.attr(this.__id, n) != null; }
    toggleAttribute(n, force) {
      const on = force ?? !this.hasAttribute(n);
      on ? this.setAttribute(n, "") : this.removeAttribute(n);
      return on;
    }
    get children() { return this.childNodes.filter((n) => n.nodeType === 1); }
    get childElementCount() { return this.children.length; }
    get firstElementChild() { return this.children[0] ?? null; }
    get lastElementChild() { const c = this.children; return c[c.length - 1] ?? null; }
    get nextElementSibling() { let n = this.nextSibling; while (n && n.nodeType !== 1) n = n.nextSibling; return n; }
    get previousElementSibling() { let n = this.previousSibling; while (n && n.nodeType !== 1) n = n.previousSibling; return n; }
    get innerHTML() { return this.childNodes.map((n) => (n.nodeType === 1 ? n.outerHTML : escape(n.textContent))).join(""); }
    set innerHTML(html) { D.setInnerHTML(this.__id, String(html)); }
    get outerHTML() { return D.outerHTML(this.__id); }
    get innerText() { return this.textContent; }
    set innerText(v) { this.textContent = v; }
    querySelector(sel) { return wrap(D.qs(this.__id, sel)); }
    querySelectorAll(sel) { return D.qsa(this.__id, sel).map(wrap); }
    getElementsByTagName(tag) { return this.querySelectorAll(tag); }
    getElementsByClassName(c) { return this.querySelectorAll(c.split(/\s+/).filter(Boolean).map((x) => "." + x).join("")); }
    matches(sel) { return D.matches(this.__id, sel); }
    closest(sel) { for (let n = this; n && n.nodeType === 1; n = n.parentNode) if (n.matches(sel)) return n; return null; }
    getBoundingClientRect() {
      const [x, y, width, height] = D.rect(this.__id);
      return { x, y, width, height, left: x, top: y, right: x + width, bottom: y + height };
    }
    get offsetWidth() { return this.getBoundingClientRect().width; }
    get offsetHeight() { return this.getBoundingClientRect().height; }
    get clientWidth() { return this.offsetWidth; }
    get clientHeight() { return this.offsetHeight; }
    get value() { return D.value(this.__id); }
    set value(v) { D.setValue(this.__id, v == null ? "" : String(v)); }
    get checked() { return D.checked(this.__id); }
    set checked(v) { D.setChecked(this.__id, !!v); }
    focus() { D.focus(this.__id); }
    blur() { if (D.focused() === this.__id) D.blur(); }
    click() { this.dispatchEvent(new Event("click", { bubbles: true, cancelable: true })); }
    insertAdjacentHTML(where, html) {
      const tmp = document.createElement("div");
      tmp.innerHTML = html;
      const nodes = tmp.childNodes;
      const at = { beforebegin: () => this.before(...nodes), afterbegin: () => this.prepend(...nodes), beforeend: () => this.append(...nodes), afterend: () => this.after(...nodes) }[where.toLowerCase()];
      at?.();
    }
  }
  for (const name of BOOLEAN) {
    Object.defineProperty(Element.prototype, name, {
      get() { return this.hasAttribute(name); },
      set(v) { this.toggleAttribute(name, !!v); },
    });
  }
  for (const name of ["href", "src", "type", "name", "placeholder", "title", "alt", "htmlFor", "tabIndex"]) {
    const attr = name === "htmlFor" ? "for" : name.toLowerCase();
    Object.defineProperty(Element.prototype, name, {
      get() { return this.getAttribute(attr) ?? ""; },
      set(v) { this.setAttribute(attr, v); },
    });
  }

  const escape = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

  class DocumentFragment {
    constructor() { this.__nodes = []; }
    appendChild(n) { this.__nodes.push(n); return n; }
    append(...ns) { for (const n of ns) this.appendChild(typeof n === "string" ? document.createTextNode(n) : n); }
    get childNodes() { return this.__nodes.slice(); }
    get children() { return this.__nodes.filter((n) => n.nodeType === 1); }
    get firstChild() { return this.__nodes[0] ?? null; }
    querySelector(sel) { for (const n of this.children) { if (n.matches(sel)) return n; const f = n.querySelector(sel); if (f) return f; } return null; }
    __take() { const ns = this.__nodes; this.__nodes = []; return ns; }
  }

  class Event {
    constructor(type, init = {}) {
      this.type = type;
      this.bubbles = !!init.bubbles;
      this.cancelable = !!init.cancelable;
      this.defaultPrevented = false;
      this.target = null;
      this.currentTarget = null;
      this.eventPhase = 0;
      this.timeStamp = Date.now();
      this.__stop = false;
      this.__stopNow = false;
      this.detail = init.detail ?? null;
    }
    preventDefault() { if (this.cancelable) this.defaultPrevented = true; }
    stopPropagation() { this.__stop = true; }
    stopImmediatePropagation() { this.__stop = this.__stopNow = true; }
    composedPath() { return this.__path ?? []; }
  }
  class CustomEvent extends Event {}

  const fire = (id, event, capture) => {
    event.currentTarget = wrap(id);
    const list = listeners.get(id)?.get(event.type) ?? [];
    for (const l of list.slice()) {
      if (l.capture !== capture) continue;
      if (l.once) list.splice(list.indexOf(l), 1);
      try {
        l.fn.call(event.currentTarget, event);
      } catch (e) {
        console.error(e && e.stack ? e.stack : String(e));
      }
      if (event.__stopNow) return;
    }
    const inline = !capture && event.currentTarget?.nodeType === 1 && event.currentTarget.getAttribute("on" + event.type);
    if (inline) {
      try {
        new Function("event", inline).call(event.currentTarget, event);
      } catch (e) {
        console.error(e && e.stack ? e.stack : String(e));
      }
    }
  };

  const run = (path, event) => {
    event.target = wrap(path[0]);
    event.__path = path.map(wrap);
    for (let i = path.length - 1; i > 0 && !event.__stop; i--) { event.eventPhase = 1; fire(path[i], event, true); }
    if (!event.__stop) {
      event.eventPhase = 2;
      fire(path[0], event, true);
      if (!event.__stop) fire(path[0], event, false);
    }
    if (event.bubbles) for (let i = 1; i < path.length && !event.__stop; i++) { event.eventPhase = 3; fire(path[i], event, false); }
    event.currentTarget = null;
    event.eventPhase = 0;
    return (event.defaultPrevented ? 1 : 0) | (event.__stop ? 2 : 0);
  };

  globalThis.__dispatch = (chain, type, bubbles, cancelable, detail) => {
    const event = new Event(type, { bubbles, cancelable });
    Object.assign(event, detail);
    const root = D.root();
    const path = chain[chain.length - 1] === root ? chain : [...chain, root];
    const flags = run(path, event);
    const t = wrap(path[0]);
    if (type === "input" && t?.localName === "input" && /^(checkbox|radio)$/i.test(t.getAttribute("type") ?? "")) {
      run(path, new Event("change", { bubbles: true }));
    }
    return flags;
  };

  class Document extends Node {
    get documentElement() { return this.querySelector("html"); }
    get body() { return this.querySelector("body"); }
    get head() { return this.querySelector("head"); }
    get title() { return this.querySelector("title")?.textContent ?? ""; }
    get activeElement() { return wrap(D.focused()) ?? this.body; }
    get readyState() { return "complete"; }
    getElementById(id) { return wrap(D.byId(String(id))); }
    querySelector(sel) { return wrap(D.qs(this.__id, sel)); }
    querySelectorAll(sel) { return D.qsa(this.__id, sel).map(wrap); }
    getElementsByTagName(tag) { return this.querySelectorAll(tag); }
    getElementsByClassName(c) { return this.querySelectorAll(c.split(/\s+/).filter(Boolean).map((x) => "." + x).join("")); }
    createElement(tag) { return wrap(D.create(String(tag))); }
    createTextNode(s) { return wrap(D.createText(String(s))); }
    createComment(s) { return wrap(D.createComment(String(s))); }
    createDocumentFragment() { return new DocumentFragment(); }
    createEvent() { return new Event(""); }
  }
  const document = new Document(D.root());
  wrappers.set(D.root(), document);

  const print = (...a) => D.log(a.map((x) => (typeof x === "object" && x !== null ? JSON.stringify(x) : String(x))).join(" "));
  globalThis.console = { log: print, info: print, warn: print, error: print, debug: print };
  globalThis.window = globalThis;
  globalThis.self = globalThis;
  globalThis.document = document;
  Object.assign(globalThis, { Node, Element, HTMLElement: Element, Text, Event, CustomEvent, DocumentFragment, Document });
  globalThis.addEventListener = (...a) => document.addEventListener(...a);
  globalThis.removeEventListener = (...a) => document.removeEventListener(...a);
  globalThis.getComputedStyle = (el) => new Proxy({}, {
    get(_, prop) {
      if (prop === "getPropertyValue") return (p) => D.computed(el.__id, p);
      return typeof prop === "string" ? D.computed(el.__id, kebab(prop)) : undefined;
    },
  });
})();
