(() => {
  const D = __dom;
  const wrappers = new Map();
  // Elements with behavior of their own (`<hui-composer>`): tag -> setup, run when first wrapped.
  const upgrades = (globalThis.__upgrades = new Map());
  const listeners = new Map();

  const wrap = (id) => {
    if (id < 0) return null;
    let w = wrappers.get(id);
    if (!w) {
      const t = D.type(id);
      w = t === 1 ? new Element(id) : t === 3 ? new Text(id) : t === 9 ? document : new Comment(id);
      if (t === 1) {
        const tag = D.tag(id);
        if (tag === "hui-fragment") Object.setPrototypeOf(w, DocumentFragment.prototype);
        else if (tag === "select") Object.setPrototypeOf(w, selectProto);
        else if (tag === "option") Object.setPrototypeOf(w, optionProto);
        wrappers.set(id, w);
        upgrades.get(tag)?.(w);
      }
      wrappers.set(id, w);
    }
    return w;
  };
  const kebab = (s) => s.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());
  const camel = (s) => s.replace(/-([a-z])/g, (_, c) => c.toUpperCase());

  class Node {
    constructor(id) { this.__id = id; }
    get nodeType() { return D.type(this.__id); }
    get ownerDocument() { return document; }
    get namespaceURI() { return this.nodeType === 1 ? "http://www.w3.org/1999/xhtml" : null; }
    isSameNode(other) { return other === this; }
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
      if (child.nodeType === 11) {
        for (const c of child.childNodes) this.insertBefore(c, ref);
        return child;
      }
      D.insert(this.__id, child.__id, ref ? ref.__id : -1);
      return child;
    }
    removeChild(child) { D.remove(child.__id); return child; }
    replaceChild(next, old) { this.insertBefore(next, old); D.remove(old.__id); return old; }
    remove() { D.remove(this.__id); }
    append(...nodes) { for (const n of nodes) this.appendChild(typeof n === "string" ? document.createTextNode(n) : n); }
    replaceChildren(...nodes) { while (this.firstChild) this.removeChild(this.firstChild); this.append(...nodes); }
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

  const EVENT_NAMES = "click dblclick contextmenu mousedown mouseup mousemove mouseover mouseout mouseenter mouseleave pointerdown pointerup pointermove pointerover pointerout pointerenter pointerleave pointercancel touchstart touchmove touchend touchcancel keydown keyup keypress input change submit reset focus blur focusin focusout scroll wheel resize load error select drag dragstart dragend dragenter dragleave dragover drop animationstart animationend transitionend".split(" ");
  for (const t of EVENT_NAMES) {
    Object.defineProperty(Node.prototype, "on" + t, {
      configurable: true,
      get() { return this.__on?.[t] ?? null; },
      set(fn) {
        this.__on ??= {};
        if (this.__on[t]) this.removeEventListener(t, this.__onWrap[t]);
        this.__on[t] = typeof fn === "function" ? fn : null;
        if (this.__on[t]) {
          this.__onWrap ??= {};
          this.__onWrap[t] = (e) => this.__on[t]?.call(this, e);
          this.addEventListener(t, this.__onWrap[t]);
        }
      },
    });
  }

  class Text extends Node {
    get length() { return this.data.length; }
  }
  class Comment extends Node {}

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

  const BOOLEAN = ["disabled", "hidden", "readOnly", "required", "autofocus", "multiple", "noValidate"];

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
    setAttribute(n, v) { D.setAttr(this.__id, n, String(v)); this.__attributeChanged?.(String(n).toLowerCase()); }
    removeAttribute(n) { D.removeAttr(this.__id, n); this.__attributeChanged?.(String(n).toLowerCase()); }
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
    get innerHTML() {
      return this.childNodes.map((n) => (n.nodeType === 1 ? n.outerHTML : n.nodeType === 8 ? `<!--${n.data}-->` : escape(n.textContent))).join("");
    }
    set innerHTML(html) { D.setInnerHTML(this.__id, String(html)); }
    get outerHTML() {
      const tag = this.localName;
      const attrs = D.attrNames(this.__id).map((k) => ` ${k}="${D.attr(this.__id, k).replace(/&/g, "&amp;").replace(/"/g, "&quot;")}"`).join("");
      return VOID.has(tag) ? `<${tag}${attrs}>` : `<${tag}${attrs}>${this.innerHTML}</${tag}>`;
    }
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
    get scrollTop() { return D.scrollState(this.__id)[0]; }
    set scrollTop(v) { D.scrollTo(this.__id, this.scrollLeft, +v || 0, false); }
    get scrollLeft() { return D.scrollState(this.__id)[1]; }
    set scrollLeft(v) { D.scrollTo(this.__id, +v || 0, this.scrollTop, false); }
    get scrollHeight() { return D.scrollState(this.__id)[2]; }
    get scrollWidth() { return D.scrollState(this.__id)[3]; }
    get clientHeight() { return D.scrollState(this.__id)[4]; }
    get clientWidth() { return D.scrollState(this.__id)[5]; }
    scrollTo(x, y) {
      const o = typeof x === "object" && x ? x : { left: x, top: y };
      D.scrollTo(this.__id, o.left ?? this.scrollLeft, o.top ?? this.scrollTop, o.behavior === "smooth");
    }
    scroll(x, y) { this.scrollTo(x, y); }
    scrollBy(x, y) {
      const o = typeof x === "object" && x ? x : { left: x, top: y };
      this.scrollTo({ left: this.scrollLeft + (+o.left || 0), top: this.scrollTop + (+o.top || 0), behavior: o.behavior });
    }
    scrollIntoView(arg = true) {
      const o = typeof arg === "object" && arg ? arg : { block: arg === false ? "end" : "start" };
      const [block, inline] = [o.block ?? "start", o.inline ?? "nearest"];
      const shift = (pos, start, size, view, how) =>
        how === "start" ? start - view
        : how === "end" ? start + size - (view + pos)
        : how === "center" ? start + size / 2 - (view + pos / 2)
        : start < view || size > pos ? start - view
        : start + size > view + pos ? start + size - (view + pos) : 0;
      // Blitz scrolls only the page, so scroll each scrollable ancestor first.
      for (let p = this.parentElement; p && p !== document.body && p !== document.documentElement; p = p.parentElement) {
        if (!clips(p) || (p.scrollHeight <= p.clientHeight && p.scrollWidth <= p.clientWidth)) continue;
        const r = this.getBoundingClientRect(), c = p.getBoundingClientRect(), cs = getComputedStyle(p);
        const top = c.top + (parseFloat(cs.borderTopWidth) || 0), left = c.left + (parseFloat(cs.borderLeftWidth) || 0);
        p.scrollTo({
          top: p.scrollTop + shift(p.clientHeight, r.top, r.height, top, block),
          left: p.scrollLeft + shift(p.clientWidth, r.left, r.width, left, inline),
          behavior: o.behavior,
        });
      }
      D.scrollIntoView(this.__id, block, inline, o.behavior === "smooth");
    }
    get value() {
      if (this.localName === "select") { const o = this.options[this.selectedIndex]; return o ? o.value : ""; }
      if (this.localName === "option") return this.getAttribute("value") ?? this.textContent.trim();
      if (this.localName === "input" && this.type === "range" && !this.hasAttribute("value")) {
        const min = Number(this.min || 0), max = Number(this.max || 100);
        return String(max < min ? min : min + (max - min) / 2);
      }
      if (this.localName === "input" && isToggle(this)) return this.getAttribute("value") ?? "on";
      if (this.localName === "input" && this.type === "file") return this.__files?.length ? "C:\\fakepath\\" + this.__files[0].name : "";
      return D.value(this.__id);
    }
    set value(v) {
      v = v == null ? "" : String(v);
      if (this.localName === "select") { this.selectedIndex = this.options.findIndex((o) => o.value === v); return; }
      if (this.localName === "option" || isToggle(this)) { this.setAttribute("value", v); return; }
      D.setValue(this.__id, v);
    }
    get files() { return this.localName === "input" && this.type === "file" ? this.__files ?? fileList([]) : undefined; }
    get selectionStart() { return isTextField(this) ? (D.selection(this.__id)[0] ?? this.value.length) : null; }
    set selectionStart(v) { this.setSelectionRange(v, Math.max(v, this.selectionEnd)); }
    get selectionEnd() { return isTextField(this) ? (D.selection(this.__id)[1] ?? this.value.length) : null; }
    set selectionEnd(v) { this.setSelectionRange(Math.min(this.selectionStart, v), v); }
    get selectionDirection() { return isTextField(this) ? (D.selection(this.__id)[2] ? "backward" : "forward") : null; }
    setSelectionRange(start, end, direction) {
      if (!isTextField(this)) return;
      const n = this.value.length;
      const s = Math.min(Math.max(+start || 0, 0), n);
      D.setSelection(this.__id, s, Math.min(Math.max(+end || 0, s), n), direction === "backward");
    }
    select() { this.setSelectionRange(0, this.value.length); }
    setRangeText(text, start = this.selectionStart, end = this.selectionEnd, mode = "preserve") {
      const [s0, e0] = [this.selectionStart, this.selectionEnd];
      const v = this.value;
      start = Math.min(start, v.length);
      end = Math.min(Math.max(end, start), v.length);
      text = String(text);
      this.value = v.slice(0, start) + text + v.slice(end);
      const after = start + text.length, delta = text.length - (end - start);
      const keep = (i) => (i > end ? i + delta : i > start ? (mode === "preserve" ? start : i) : i);
      if (mode === "select") this.setSelectionRange(start, after);
      else if (mode === "start") this.setSelectionRange(start, start);
      else if (mode === "end") this.setSelectionRange(after, after);
      else this.setSelectionRange(keep(s0), keep(e0));
    }
    get defaultValue() { return this.localName === "textarea" ? this.textContent : this.getAttribute("value") ?? ""; }
    set defaultValue(v) { this.localName === "textarea" ? (this.textContent = v) : this.setAttribute("value", v); }
    get defaultChecked() { return this.hasAttribute("checked"); }
    set defaultChecked(v) { this.toggleAttribute("checked", !!v); }
    get form() {
      const id = this.getAttribute("form");
      return id ? document.getElementById(id) : this.closest("form");
    }
    get control() {
      if (this.localName !== "label") return undefined;
      const id = this.getAttribute("for");
      return id ? document.getElementById(id) : this.querySelector("input, select, textarea, button");
    }
    get labels() { return this.id ? document.querySelectorAll(`label[for="${this.id}"]`) : []; }
    get elements() { return this.querySelectorAll("input, select, textarea, button, fieldset, output"); }
    submit() { console.log(`[hui] form.submit(): hui does not navigate`); }
    requestSubmit(submitter) { submitForm(this, submitter ?? null); }
    reset() {
      if (!fireOn(this, "reset", { bubbles: true, cancelable: true })) return;
      for (const el of this.elements) {
        if (isToggle(el)) D.setChecked(el.__id, el.hasAttribute("checked"));
        else if (el.localName === "select") el.selectedIndex = 0;
        else if (isTextField(el)) D.setValue(el.__id, "");
      }
    }
    checkValidity() { return !this.required || (isToggle(this) ? this.checked : !!this.value); }
    reportValidity() { return this.checkValidity(); }
    setCustomValidity() {}
    get checked() { return D.checked(this.__id); }
    set checked(v) { D.setChecked(this.__id, !!v); }
    focus() { D.focus(this.__id); }
    blur() { if (D.focused() === this.__id) D.blur(); }
    click() { activate(pathOf(this), new Event("click", { bubbles: true, cancelable: true })); }
    get content() {
      if (this.localName !== "template") return undefined;
      const fragment = (this.__content ??= document.createDocumentFragment());
      if (this.firstChild) {
        while (fragment.firstChild) fragment.firstChild.remove();
        fragment.append(...this.childNodes);
      }
      return fragment;
    }
    insertAdjacentHTML(where, html) {
      const tmp = document.createElement("div");
      tmp.innerHTML = html;
      const nodes = tmp.childNodes;
      const at = { beforebegin: () => this.before(...nodes), afterbegin: () => this.prepend(...nodes), beforeend: () => this.append(...nodes), afterend: () => this.after(...nodes) }[where.toLowerCase()];
      at?.();
    }
  }
  for (const name of BOOLEAN) {
    const attr = name.toLowerCase();
    Object.defineProperty(Element.prototype, name, {
      get() { return this.hasAttribute(attr); },
      set(v) { this.toggleAttribute(attr, !!v); },
    });
  }
  Object.defineProperty(Element.prototype, "type", {
    get() {
      const t = this.getAttribute("type");
      if (t) return t.toLowerCase();
      return this.localName === "input" ? "text" : this.localName === "button" ? "submit" : "";
    },
    set(v) { this.setAttribute("type", v); },
  });
  for (const name of ["href", "src", "name", "placeholder", "title", "alt", "htmlFor", "tabIndex", "min", "max", "step", "action", "method", "autocomplete", "pattern"]) {
    const attr = name === "htmlFor" ? "for" : name.toLowerCase();
    Object.defineProperty(Element.prototype, name, {
      get() { return this.getAttribute(attr) ?? ""; },
      set(v) { this.setAttribute(attr, v); },
    });
  }

  const VOID = new Set(["area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"]);
  const escape = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

  // A fragment is a detached <hui-fragment> element, so cloning, sibling walks and queries
  // work natively; inserting one moves its children instead.
  class DocumentFragment extends Node {
    constructor(id) {
      super(id ?? D.create("hui-fragment"));
      wrappers.set(this.__id, this);
    }
    get nodeType() { return 11; }
    get nodeName() { return "#document-fragment"; }
    get children() { return this.childNodes.filter((n) => n.nodeType === 1); }
    get firstElementChild() { return this.children[0] ?? null; }
    getElementById(id) { return this.querySelector(`#${CSS.escape(id)}`); }
    querySelector(sel) { return wrap(D.qs(this.__id, sel)); }
    querySelectorAll(sel) { return D.qsa(this.__id, sel).map(wrap); }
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
        reportError(e);
      }
      if (event.__stopNow) return;
    }
    const inline = !capture && event.currentTarget?.nodeType === 1 && event.currentTarget.getAttribute("on" + event.type);
    if (inline) {
      try {
        new Function("event", inline).call(event.currentTarget, event);
      } catch (e) {
        reportError(e);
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

  const isToggle = (el) => el?.localName === "input" && (el.type === "checkbox" || el.type === "radio");
  const isTextField = (el) => (el?.localName === "input" && !isToggle(el) && !/^(submit|reset|button|image|file|range|color|hidden)$/.test(el.type)) || el?.localName === "textarea";
  const isSubmitter = (el) => (el?.localName === "button" && el.type === "submit") || (el?.localName === "input" && /^(submit|image)$/.test(el.type));
  const control = (el) => el?.closest?.("button, input, select, textarea") ?? null;
  const pathOf = (el) => { const p = []; for (let n = el; n; n = n.parentNode) p.push(n.__id); return p; };
  const fireOn = (el, type, init = { bubbles: true }) => el.dispatchEvent(new Event(type, init));

  const submitForm = (form, submitter) => {
    if (!form.hasAttribute("novalidate") && !submitter?.hasAttribute("formnovalidate")) {
      const bad = form.elements.find((el) => !el.disabled && el.required && !(isToggle(el) ? el.checked : el.value));
      if (bad) {
        if (fireOn(bad, "invalid", { cancelable: true })) bad.focus();
        return;
      }
    }
    const ev = new Event("submit", { bubbles: true, cancelable: true });
    ev.submitter = submitter ?? null;
    if (form.dispatchEvent(ev)) console.log(`[hui] form submitted with no handler; hui does not navigate (action: ${form.getAttribute("action") ?? ""})`);
  };

  const activate = (path, event) => {
    const target = wrap(path[0]);
    const ctl = control(target);
    if (ctl?.disabled) return 1;
    const fileInput = target.closest('input[type="file"]');
    if (fileInput) {
      const flags = run(path, event);
      if (!event.defaultPrevented && !fileInput.disabled) H.pickFiles(fileInput.__id, fileInput.hasAttribute("multiple"));
      return flags | 1;
    }
    const toggle = isToggle(ctl) ? ctl : null;
    let group = [], before = [];
    if (toggle) {
      const radio = toggle.type === "radio";
      group = radio && toggle.name ? document.querySelectorAll(`input[type=radio][name="${toggle.name}"]`) : [toggle];
      before = group.map((el) => D.checked(el.__id));
      if (radio) for (const el of group) D.setChecked(el.__id, el === toggle);
      else D.setChecked(toggle.__id, !before[0]);
    }
    const flags = run(path, event);
    if (event.defaultPrevented) {
      group.forEach((el, i) => D.setChecked(el.__id, before[i]));
      return flags | 1;
    }
    if (toggle) {
      if (toggle.type === "checkbox" || !before[group.indexOf(toggle)]) {
        fireOn(toggle, "input");
        fireOn(toggle, "change");
      }
      return flags | 1;
    }
    if (isSubmitter(ctl) && ctl.form) {
      submitForm(ctl.form, ctl);
      return flags | 1;
    }
    if (ctl?.type === "reset" && ctl.form) {
      ctl.form.reset();
      return flags | 1;
    }
    const link = target.closest("a[href]");
    if (link) {
      navigate(link.getAttribute("href"));
      return flags | 1;
    }
    const label = target.closest("label");
    if (label && !ctl) {
      const c = label.control;
      if (c && !c.disabled) {
        if (isToggle(c) || c.localName === "button") activate(pathOf(c), new Event("click", { bubbles: true, cancelable: true }));
        else c.focus();
      }
      return flags | 1;
    }
    const select = target.closest("select");
    if (select) {
      select.focus();
      D.openSelect(select.__id);
      return flags | 1;
    }
    // Blitz's own label activation recurses forever for controls it does not handle (e.g. a
    // range input inside its <label>), and labels are activated above, so skip it.
    return label ? flags | 1 : flags;
  };

  const rangeValue = (el, clientX) => {
    const r = el.getBoundingClientRect();
    const min = Number(el.min || 0), max = Number(el.max || 100), step = Number(el.step || 1) || 1;
    const t = Math.min(1, Math.max(0, (clientX - r.x) / (r.width || 1)));
    return String(Math.min(max, Math.max(min, Math.round((min + t * (max - min)) / step) * step)));
  };
  let dragging = null;

  const keyDefault = (target, event) => {
    if (event.key === "Enter" && target.localName === "input" && isTextField(target) && target.form) {
      const form = target.form;
      const button = form.elements.find((el) => isSubmitter(el));
      if (button) {
        if (!button.disabled) activate(pathOf(button), new Event("click", { bubbles: true, cancelable: true }));
      } else {
        submitForm(form, null);
      }
      return true;
    }
    if (target.localName === "select" && /^(ArrowUp|ArrowDown)$/.test(event.key)) {
      const i = target.selectedIndex + (event.key === "ArrowDown" ? 1 : -1);
      if (i >= 0 && i < target.options.length) globalThis.__chooseOption(target.__id, i);
      return true;
    }
    if (target.localName === "select" && /^( |Enter)$/.test(event.key)) {
      D.openSelect(target.__id);
      return true;
    }
    return false;
  };

  globalThis.__chooseOption = (selectId, index) => {
    const select = wrap(selectId);
    if (!select || select.selectedIndex === index) return;
    select.selectedIndex = index;
    fireOn(select, "input");
    fireOn(select, "change");
  };

  // Blitz sends input-method text as one "composition" event; pages expect the browser's
  // compositionstart / compositionupdate / compositionend, and isComposing on the keys and
  // input events in between.
  let composing = false;
  let justComposed = false;
  const compose = (target, type, data) => {
    const e = new Event(type, { bubbles: true, cancelable: type === "compositionstart" });
    e.data = data;
    target.dispatchEvent(e);
  };
  const composition = (target, { imeKind, imeData }) => {
    if (imeKind === "preedit" && imeData) {
      if (!composing) { composing = true; compose(target, "compositionstart", ""); }
      compose(target, "compositionupdate", imeData);
    } else if ((imeKind === "preedit" || imeKind === "commit") && composing) {
      // After the input event that inserts the text, as browsers order them.
      queueMicrotask(() => {
        composing = false;
        compose(target, "compositionend", imeData);
        // The key that confirmed the word (often Enter) may arrive just after; it still
        // belongs to the composition.
        justComposed = true;
        setTimeout(() => (justComposed = false), 0);
      });
    }
  };

  globalThis.__dispatch = (chain, type, bubbles, cancelable, detail) => {
    const event = new Event(type, { bubbles, cancelable });
    const { dragTypes, dragFiles, dragNames, dragSizes, dragMtimes, imeKind, imeData, ...rest } = detail;
    Object.assign(event, rest);
    if (type === "composition") return composition(wrap(chain[0]), detail), 0;
    if (/^(input|keydown|keyup|beforeinput)$/.test(type)) event.isComposing = composing || (type !== "input" && justComposed);
    if (dragTypes) {
      event.dataTransfer = new DataTransfer();
      event.dataTransfer.__types = dragTypes;
      event.dataTransfer.files = fileList(dragFiles.map((p, i) => pickedFile(p, dragNames[i], dragSizes[i], dragMtimes[i])));
    }
    const root = D.root();
    const path = chain[chain.length - 1] === root ? chain : [...chain, root];
    const target = wrap(path[0]);
    const ctl = control(target);
    if (type === "input" && isToggle(target)) return 0;
    if (type === "resize") return resized(target, detail), 0;
    if (type === "scroll" && target.__id === document.documentElement?.__id) return run([root], event);
    if (type === "click") return activate(path, event);
    if (ctl?.disabled && /^(mouse|pointer)(down|up)$|^dblclick$/.test(type)) return 1;
    if (type === "pointerdown" && ctl?.type === "range") {
      dragging = { el: ctl, start: ctl.value };
      ctl.value = rangeValue(ctl, event.clientX);
      fireOn(ctl, "input");
    } else if (type === "pointermove" && dragging && event.buttons) {
      const v = rangeValue(dragging.el, event.clientX);
      if (v !== dragging.el.value) { dragging.el.value = v; fireOn(dragging.el, "input"); }
    } else if (type === "pointerup" && dragging) {
      if (dragging.el.value !== dragging.start) fireOn(dragging.el, "change");
      dragging = null;
    }
    const flags = run(path, event);
    if (type === "keydown" && !event.defaultPrevented && keyDefault(target, event)) return flags | 1;
    return flags;
  };

  const optionsOf = (select) => select.querySelectorAll("option");
  const selectProps = {
    options: { get() { return optionsOf(this); } },
    length: { get() { return optionsOf(this).length; } },
    selectedIndex: {
      get() {
        const o = optionsOf(this);
        const i = o.findIndex((x) => x.hasAttribute("selected"));
        return i >= 0 ? i : this.multiple || !o.length ? -1 : 0;
      },
      set(i) { optionsOf(this).forEach((x, j) => x.toggleAttribute("selected", j === Number(i))); },
    },
    selectedOptions: {
      get() {
        const o = optionsOf(this);
        return this.multiple ? o.filter((x) => x.hasAttribute("selected")) : [o[this.selectedIndex]].filter(Boolean);
      },
    },
  };
  const optionProps = {
    text: { get() { return this.textContent.trim(); }, set(v) { this.textContent = v; } },
    label: { get() { return this.getAttribute("label") ?? this.text; } },
    index: { get() { const s = this.closest("select"); return s ? optionsOf(s).indexOf(this) : 0; } },
    defaultSelected: { get() { return this.hasAttribute("selected"); } },
    selected: {
      get() {
        const s = this.closest("select");
        return s && !s.multiple ? s.selectedIndex === this.index : this.hasAttribute("selected");
      },
      set(v) {
        const s = this.closest("select");
        if (v && s && !s.multiple) s.selectedIndex = this.index;
        else this.toggleAttribute("selected", !!v);
      },
    },
  };

  const selectProto = Object.create(Element.prototype, selectProps);
  const optionProto = Object.create(Element.prototype, optionProps);

  class Document extends Node {
    importNode(node, deep = false) { return node.cloneNode(deep); }
    adoptNode(node) { node.remove?.(); return node; }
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
    createElementNS(_ns, tag) { return wrap(D.create(String(tag))); }
    createDocumentFragment() { return new DocumentFragment(); }
    createEvent() { return new Event(""); }
  }
  const document = new Document(D.root());
  wrappers.set(D.root(), document);

  const print = (...a) => D.log(a.map((x) => (typeof x === "object" && x !== null ? JSON.stringify(x) : String(x))).join(" "));
  globalThis.console = { log: print, info: print, warn: print, error: print, debug: print };
  // An exception in a listener or callback: shown like any uncaught error, and the other
  // listeners still run.
  globalThis.reportError = (e) => H.reportError(e && e.stack ? `${e}\n${e.stack}`.trimEnd() : String(e));
  globalThis.window = globalThis;
  globalThis.self = globalThis;
  globalThis.document = document;
  Object.assign(globalThis, { Node, Element, HTMLElement: Element, Text, Event, CustomEvent, DocumentFragment, Document });
  globalThis.addEventListener = (...a) => document.addEventListener(...a);
  globalThis.removeEventListener = (...a) => document.removeEventListener(...a);
  const H = __host;
  const timers = new Map();
  let timerId = 0;
  const addTimer = (fn, ms, args, repeat) => {
    const id = ++timerId;
    timers.set(id, { fn, args, repeat });
    H.setTimer(id, Number(ms) || 0, repeat);
    return id;
  };
  const clearTimer = (id) => { if (timers.delete(id)) H.clearTimer(id); };
  globalThis.__fireTimer = (id) => {
    const t = timers.get(id);
    if (!t) return;
    if (!t.repeat) timers.delete(id);
    typeof t.fn === "function" ? t.fn(...t.args) : (0, eval)(String(t.fn));
  };
  globalThis.setTimeout = (fn, ms, ...args) => addTimer(fn, ms, args, false);
  globalThis.setInterval = (fn, ms, ...args) => addTimer(fn, ms, args, true);
  globalThis.clearTimeout = clearTimer;
  globalThis.clearInterval = clearTimer;
  globalThis.requestAnimationFrame = (fn) => addTimer(() => fn(H.now()), 16, [], false);
  globalThis.cancelAnimationFrame = clearTimer;
  globalThis.requestIdleCallback = (fn) => addTimer(() => fn({ didTimeout: false, timeRemaining: () => 10 }), 1, [], false);
  globalThis.cancelIdleCallback = clearTimer;
  globalThis.queueMicrotask = (fn) => { Promise.resolve().then(fn); };
  globalThis.performance = { now: () => H.now(), mark() {}, measure() {}, timeOrigin: Date.now() - H.now() };
  globalThis.setImmediate = (fn, ...args) => addTimer(fn, 0, args, false);
  globalThis.clearImmediate = clearTimer;
  globalThis.MessageChannel = class MessageChannel {
    constructor() {
      const make = () => ({ onmessage: null, postMessage(data) { setTimeout(() => this.__peer.onmessage?.({ data }), 0); }, start() {}, close() {}, addEventListener(t, fn) { if (t === "message") this.__peer.onmessage = fn; } });
      this.port1 = make();
      this.port2 = make();
      this.port1.__peer = this.port2;
      this.port2.__peer = this.port1;
    }
  };

  class Storage {
    constructor(load, save) {
      this.__data = new Map(Object.entries(load()));
      this.__save = save;
    }
    get length() { return this.__data.size; }
    key(i) { return [...this.__data.keys()][i] ?? null; }
    getItem(k) { return this.__data.has(String(k)) ? this.__data.get(String(k)) : null; }
    setItem(k, v) { this.__data.set(String(k), String(v)); this.__save(this.__data); }
    removeItem(k) { this.__data.delete(String(k)); this.__save(this.__data); }
    clear() { this.__data.clear(); this.__save(this.__data); }
  }
  globalThis.localStorage = new Storage(
    () => { try { return JSON.parse(H.storageLoad()); } catch { return {}; } },
    (m) => H.storageSave(JSON.stringify(Object.fromEntries(m))),
  );
  globalThis.sessionStorage = new Storage(() => ({}), () => {});
  globalThis.Storage = Storage;

  const loc = { path: "/", search: "", hash: "" };
  const setHash = (h) => {
    const next = h ? (h.startsWith("#") ? h : "#" + h) : "";
    if (next === loc.hash) return;
    const oldURL = location.href;
    loc.hash = next;
    const ev = new Event("hashchange");
    ev.oldURL = oldURL;
    ev.newURL = location.href;
    setTimeout(() => { globalThis.onhashchange?.(ev); document.dispatchEvent(ev); }, 0);
  };
  globalThis.location = {
    get href() { return "hui://app" + loc.path + loc.search + loc.hash; },
    set href(v) { navigate(v); },
    get protocol() { return "hui:"; },
    get host() { return "app"; },
    get hostname() { return "app"; },
    get port() { return ""; },
    get origin() { return "hui://app"; },
    get pathname() { return loc.path; },
    get search() { return loc.search; },
    get hash() { return loc.hash; },
    set hash(v) { setHash(String(v)); },
    assign(v) { navigate(v); },
    replace(v) { navigate(v, true); },
    reload() {},
    toString() { return this.href; },
  };
  const parsePath = (url) => {
    const u = new URL(String(url), location.href);
    loc.path = u.pathname;
    loc.search = u.search;
    loc.hash = u.hash;
  };
  const stack = [{ state: null, url: "hui://app/" }];
  let at = 0;
  const popstate = () => {
    const ev = new Event("popstate");
    ev.state = stack[at].state;
    setTimeout(() => { globalThis.onpopstate?.(ev); document.dispatchEvent(ev); }, 0);
  };
  // A link or a `location` change inside the app updates the history the way a server with
  // an index.html fallback would, then tells routers with `popstate`. Other schemes open in
  // the system browser.
  const navigate = (href, replace = false) => {
    const u = new URL(String(href), location.href);
    if (u.protocol !== "hui:") {
      if (/^(https?|mailto):$/.test(u.protocol)) H.openExternal(u.href);
      return;
    }
    if (u.pathname === loc.path && u.search === loc.search && u.hash !== loc.hash) return setHash(u.hash);
    replace ? history.replaceState(null, "", u.href) : history.pushState(null, "", u.href);
    popstate();
  };
  globalThis.history = {
    get length() { return stack.length; },
    get state() { return stack[at].state; },
    pushState(state, _t, url) {
      if (url != null) parsePath(url);
      stack.splice(at + 1);
      stack.push({ state, url: location.href });
      at++;
    },
    replaceState(state, _t, url) {
      if (url != null) parsePath(url);
      stack[at] = { state, url: location.href };
    },
    go(n) {
      const next = at + (n || 0);
      if (next < 0 || next >= stack.length || next === at) return;
      at = next;
      parsePath(stack[at].url);
      popstate();
    },
    back() { this.go(-1); },
    forward() { this.go(1); },
  };

  class URLSearchParams {
    constructor(init = "") {
      this.__list = [];
      if (typeof init === "string") {
        for (const part of init.replace(/^\?/, "").split("&")) {
          if (!part) continue;
          const [k, v = ""] = part.split("=");
          this.__list.push([decodeURIComponent(k.replace(/\+/g, " ")), decodeURIComponent(v.replace(/\+/g, " "))]);
        }
      } else if (init) {
        for (const [k, v] of Array.isArray(init) ? init : Object.entries(init)) this.__list.push([String(k), String(v)]);
      }
    }
    get(k) { return this.__list.find((e) => e[0] === k)?.[1] ?? null; }
    getAll(k) { return this.__list.filter((e) => e[0] === k).map((e) => e[1]); }
    has(k) { return this.__list.some((e) => e[0] === k); }
    set(k, v, name) { this.delete(k); this.append(k, v, name); }
    append(k, v) { this.__list.push([String(k), String(v)]); }
    delete(k) { this.__list = this.__list.filter((e) => e[0] !== k); }
    forEach(fn) { this.__list.forEach(([k, v]) => fn(v, k, this)); }
    entries() { return this.__list[Symbol.iterator](); }
    keys() { return this.__list.map((e) => e[0])[Symbol.iterator](); }
    values() { return this.__list.map((e) => e[1])[Symbol.iterator](); }
    [Symbol.iterator]() { return this.entries(); }
    toString() {
      const form = (s) => encodeURIComponent(s).replace(/[!'()~]/g, (c) => "%" + c.charCodeAt(0).toString(16).toUpperCase()).replace(/%20/g, "+");
      return this.__list.map(([k, v]) => form(k) + "=" + form(v)).join("&");
    }
  }
  class URL {
    constructor(url, base) {
      url = String(url);
      const abs = /^[a-z][a-z0-9+.-]*:/i.test(url);
      if (!abs) {
        if (base == null) throw new TypeError("Invalid URL: " + url);
        const b = new URL(base);
        if (url.startsWith("//")) url = b.protocol + url;
        else if (url.startsWith("/")) url = b.origin + url;
        else if (url.startsWith("?")) url = b.origin + b.pathname + url;
        else if (url.startsWith("#")) url = b.origin + b.pathname + b.search + url;
        else url = b.origin + b.pathname.replace(/[^/]*$/, "") + url;
      }
      const m = /^([a-z][a-z0-9+.-]*:)(?:\/\/([^/?#]*))?([^?#]*)(\?[^#]*)?(#.*)?$/i.exec(url);
      if (!m) throw new TypeError("Invalid URL: " + url);
      this.protocol = m[1].toLowerCase();
      this.host = m[2] ?? "";
      const segs = [];
      for (const s of (m[3] || "/").split("/")) { if (s === "..") segs.pop(); else if (s !== ".") segs.push(s); }
      this.pathname = segs.join("/") || "/";
      if (!this.pathname.startsWith("/")) this.pathname = "/" + this.pathname;
      this.searchParams = new URLSearchParams(m[4] ?? "");
      this.hash = m[5] ?? "";
    }
    get hostname() { return this.host.replace(/:\d+$/, ""); }
    get port() { return (/:(\d+)$/.exec(this.host) ?? [])[1] ?? ""; }
    get origin() { return this.protocol + "//" + this.host; }
    get search() { const s = this.searchParams.toString(); return s ? "?" + s : ""; }
    set search(v) { this.searchParams = new URLSearchParams(v); }
    get href() { return this.origin + this.pathname + this.search + this.hash; }
    toString() { return this.href; }
    toJSON() { return this.href; }
  }
  globalThis.URL = URL;

  // FormData keeps files as File: a Blob gets the name "blob", and a name given to append renames
  // a copy that still reads the same bytes (a picked file stays on disk).
  const named = (v, name) => {
    if (v instanceof File && name === undefined) return v;
    const f = new File([], name === undefined ? "blob" : String(name), { type: v.type, lastModified: v.lastModified });
    f.__data = () => v.__data();
    f.__path = v.__path;
    Object.defineProperty(f, "size", { value: v.size });
    return f;
  };
  class FormData {
    constructor(form, submitter) {
      this.__l = [];
      if (!form) return;
      for (const el of form.elements) {
        if (!el.name || el.disabled || el.localName === "fieldset" || el.localName === "output") continue;
        if ((el.localName === "button" || /^(submit|button|reset|image)$/.test(el.type)) && el !== submitter) continue;
        if (el.type === "file") { for (const f of el.files) this.append(el.name, f); continue; }
        if (isToggle(el) && !el.checked) continue;
        if (el.localName === "select") { for (const o of el.selectedOptions) this.append(el.name, o.value); continue; }
        this.append(el.name, el.value);
      }
    }
    append(k, v, name) { this.__l.push([String(k), v instanceof Blob ? named(v, name) : String(v)]); }
    get(k) { return this.__l.find((e) => e[0] === k)?.[1] ?? null; }
    getAll(k) { return this.__l.filter((e) => e[0] === k).map((e) => e[1]); }
    has(k) { return this.__l.some((e) => e[0] === k); }
    set(k, v, name) { this.delete(k); this.append(k, v, name); }
    delete(k) { this.__l = this.__l.filter((e) => e[0] !== k); }
    entries() { return this.__l[Symbol.iterator](); }
    keys() { return this.__l.map((e) => e[0])[Symbol.iterator](); }
    values() { return this.__l.map((e) => e[1])[Symbol.iterator](); }
    forEach(fn) { this.__l.forEach(([k, v]) => fn(v, k, this)); }
    [Symbol.iterator]() { return this.entries(); }
  }
  globalThis.FormData = FormData;
  globalThis.Option = function Option(text = "", value, defaultSelected = false, selected = false) {
    const o = document.createElement("option");
    o.textContent = text;
    if (value !== undefined) o.setAttribute("value", value);
    if (defaultSelected || selected) o.setAttribute("selected", "");
    return o;
  };
  globalThis.URLSearchParams = URLSearchParams;

  class Headers {
    constructor(init) {
      this.__m = new Map();
      if (init instanceof Headers) init.forEach((v, k) => this.set(k, v));
      else if (init) for (const [k, v] of Array.isArray(init) ? init : Object.entries(init)) this.set(k, v);
    }
    get(k) { return this.__m.get(String(k).toLowerCase()) ?? null; }
    set(k, v) { this.__m.set(String(k).toLowerCase(), String(v)); }
    append(k, v) { const o = this.get(k); this.set(k, o == null ? v : o + ", " + v); }
    has(k) { return this.__m.has(String(k).toLowerCase()); }
    delete(k) { this.__m.delete(String(k).toLowerCase()); }
    forEach(fn) { this.__m.forEach((v, k) => fn(v, k, this)); }
    entries() { return this.__m.entries(); }
    [Symbol.iterator]() { return this.__m.entries(); }
  }
  class Response {
    constructor(body = null, init = {}) {
      this.__body = body == null ? "" : typeof body === "string" || body instanceof Uint8Array ? body : body instanceof URLSearchParams ? body.toString() : bytesOf(body);
      this.status = init.status ?? 200;
      this.statusText = init.statusText ?? "";
      this.headers = new Headers(init.headers);
      this.url = init.url ?? "";
      this.ok = this.status >= 200 && this.status < 300;
      this.bodyUsed = false;
    }
    __bytes() { this.bodyUsed = true; return typeof this.__body === "string" ? new TextEncoder().encode(this.__body) : this.__body; }
    async text() { this.bodyUsed = true; return typeof this.__body === "string" ? this.__body : new TextDecoder().decode(this.__body); }
    async json() { return JSON.parse(await this.text()); }
    async arrayBuffer() { return this.__bytes().slice().buffer; }
    async bytes() { return this.__bytes().slice(); }
    async blob() { return new Blob([this.__bytes()], { type: this.headers.get("content-type") ?? "" }); }
    clone() { return new Response(this.__body, this); }
  }
  const quoted = (s) => String(s).replace(/"/g, "%22").replace(/\r/g, "%0D").replace(/\n/g, "%0A");
  // A request body as the parts Rust sends in order: bytes, or the path of a file the user picked
  // (Rust streams it from disk), plus the content type the body implies.
  const bodyParts = (body) => {
    const enc = (s) => new TextEncoder().encode(s);
    const blob = (b) => b.__path ?? b.__data();
    if (body == null) return [[], null];
    if (typeof body === "string") return [[enc(body)], "text/plain;charset=UTF-8"];
    if (body instanceof URLSearchParams) return [[enc(body.toString())], "application/x-www-form-urlencoded;charset=UTF-8"];
    if (body instanceof Blob) return [[blob(body)], body.type || null];
    if (body instanceof ArrayBuffer || ArrayBuffer.isView(body)) return [[bytesOf(body).slice()], null];
    if (body instanceof FormData) {
      const boundary = "----huiFormBoundary" + Math.random().toString(36).slice(2) + Date.now().toString(36);
      const parts = [];
      for (const [k, v] of body) {
        let head = `--${boundary}\r\nContent-Disposition: form-data; name="${quoted(k)}"`;
        if (v instanceof Blob) head += `; filename="${quoted(v.name)}"\r\nContent-Type: ${v.type || "application/octet-stream"}`;
        parts.push(enc(head + "\r\n\r\n"), v instanceof Blob ? blob(v) : enc(v), enc("\r\n"));
      }
      parts.push(enc(`--${boundary}--\r\n`));
      return [parts, "multipart/form-data; boundary=" + boundary];
    }
    return [[enc(JSON.stringify(body))], "text/plain;charset=UTF-8"];
  };
  const pending = new Map();
  let fetchId = 0;
  const request = (url, method, headers, body, progress) => new Promise((resolve, reject) => {
    const id = ++fetchId;
    const [parts, type] = bodyParts(body);
    headers = new Headers(headers);
    if (type && !headers.has("content-type")) headers.set("content-type", type);
    pending.set(id, { resolve, reject, progress });
    H.fetch(id, url, String(method ?? "GET").toUpperCase(), [...headers], parts);
  });
  globalThis.fetch = (input, init = {}) =>
    request(typeof input === "string" ? input : String(input.url ?? input), init.method, init.headers, init.body).then(
      (r) => new Response(r.body, r),
    );
  globalThis.__fetchProgress = (id, sent, total) => pending.get(id)?.progress?.(sent, total);
  globalThis.__fetchDone = (id, status, url, headers, body, error) => {
    const p = pending.get(id);
    if (!p) return;
    pending.delete(id);
    if (error) p.reject(new TypeError("fetch failed: " + error));
    else p.resolve({ status, url, headers, body });
  };
  Object.assign(globalThis, { Headers, Response });

  const invokes = new Map();
  const rustListeners = new Map();
  let invokeId = 0;
  globalThis.hui = {
    invoke(name, ...args) {
      return new Promise((resolve, reject) => {
        const id = ++invokeId;
        invokes.set(id, { resolve, reject });
        H.invoke(id, String(name), JSON.stringify(args.length > 1 ? args : args[0] ?? null));
      });
    },
    on(name, fn) {
      if (!rustListeners.has(name)) rustListeners.set(name, new Set());
      rustListeners.get(name).add(fn);
      return () => this.off(name, fn);
    },
    off(name, fn) { rustListeners.get(name)?.delete(fn); },
  };
  globalThis.__invokeDone = (id, ok, payload) => {
    const p = invokes.get(id);
    if (!p) return;
    invokes.delete(id);
    if (ok) p.resolve(JSON.parse(payload));
    else p.reject(new Error(payload));
  };
  globalThis.__emit = (name, json) => {
    const data = JSON.parse(json);
    for (const fn of [...(rustListeners.get(name) ?? [])]) fn(data);
  };

  // A range for measuring text: start and end positions, and the rectangles between them
  // from layout. Not live: it does not follow changes to the document.
  const domRect = (x, y, width, height) => ({ x, y, width, height, left: x, top: y, right: x + width, bottom: y + height });
  class Range {
    constructor() { this.startContainer = this.endContainer = document; this.startOffset = this.endOffset = 0; }
    setStart(node, offset) { this.startContainer = node; this.startOffset = offset; }
    setEnd(node, offset) { this.endContainer = node; this.endOffset = offset; }
    collapse(toStart = false) {
      if (toStart) this.setEnd(this.startContainer, this.startOffset);
      else this.setStart(this.endContainer, this.endOffset);
    }
    get collapsed() { return this.startContainer === this.endContainer && this.startOffset === this.endOffset; }
    getClientRects() {
      const n = D.rangeRects(this.startContainer.__id, this.startOffset, this.endContainer.__id, this.endOffset, !!this.__upstream);
      const rects = [];
      for (let i = 0; i < n.length; i += 4) rects.push(domRect(n[i], n[i + 1], n[i + 2], n[i + 3]));
      return rects;
    }
    getBoundingClientRect() {
      const rs = this.getClientRects();
      if (!rs.length) return domRect(0, 0, 0, 0);
      const x = Math.min(...rs.map((r) => r.left)), y = Math.min(...rs.map((r) => r.top));
      return domRect(x, y, Math.max(...rs.map((r) => r.right)) - x, Math.max(...rs.map((r) => r.bottom)) - y);
    }
  }
  class DOMException extends Error {
    constructor(message = "", name = "Error") { super(message); this.name = name; }
  }
  // An event target that is not a node, with `on<type>` handlers: sockets and event sources.
  class Target {
    addEventListener(type, fn, opts) {
      if (!fn) return;
      this.__l ??= {};
      (this.__l[type] ??= []).push({ fn, once: !!opts?.once });
    }
    removeEventListener(type, fn) {
      const list = this.__l?.[type];
      const i = list ? list.findIndex((l) => l.fn === fn) : -1;
      if (i >= 0) list.splice(i, 1);
    }
    dispatchEvent(event) {
      event.target = event.currentTarget = this;
      const call = (fn) => {
        try { typeof fn === "function" ? fn.call(this, event) : fn.handleEvent(event); }
        catch (e) { reportError(e); }
      };
      if (this["on" + event.type]) call(this["on" + event.type]);
      for (const l of (this.__l?.[event.type] ?? []).slice()) {
        if (l.once) this.removeEventListener(event.type, l.fn);
        call(l.fn);
        if (event.__stopNow) break;
      }
      return !event.defaultPrevented;
    }
  }
  class ProgressEvent extends Event {
    constructor(type, init = {}) { super(type, init); this.loaded = init.loaded ?? 0; this.total = init.total ?? 0; this.lengthComputable = !!init.lengthComputable; }
  }
  class XMLHttpRequestUpload extends Target {}
  class XMLHttpRequest extends Target {
    constructor() {
      super();
      Object.assign(this, { readyState: 0, status: 0, statusText: "", responseType: "", response: "", responseText: "", responseURL: "", timeout: 0, withCredentials: false });
      this.upload = new XMLHttpRequestUpload();
      this.__run = 0;
    }
    __state(n) { this.readyState = n; this.dispatchEvent(new Event("readystatechange")); }
    __fire(target, type, loaded = 0, total = 0) { target.dispatchEvent(new ProgressEvent(type, { loaded, total, lengthComputable: total > 0 })); }
    open(method, url) {
      this.__run++;
      Object.assign(this, { __m: String(method).toUpperCase(), __u: String(url), __h: new Headers(), __rh: new Headers(), status: 0, statusText: "", response: "", responseText: "", __busy: false });
      this.__state(1);
    }
    setRequestHeader(k, v) { this.__h.append(k, v); }
    getResponseHeader(k) { return this.readyState >= 2 ? this.__rh.get(k) : null; }
    getAllResponseHeaders() { let s = ""; if (this.readyState >= 2) this.__rh.forEach((v, k) => (s += `${k}: ${v}\r\n`)); return s; }
    overrideMimeType() {}
    send(body = null) {
      if (this.readyState !== 1 || this.__busy) throw new DOMException("send() needs open() first", "InvalidStateError");
      if (this.__m === "GET" || this.__m === "HEAD") body = null;
      const run = this.__run, up = body != null;
      this.__busy = true;
      this.__fire(this, "loadstart");
      if (up) this.__fire(this.upload, "loadstart");
      request(this.__u, this.__m, this.__h, body, (sent, total) => run === this.__run && up && this.__fire(this.upload, "progress", sent, total)).then(
        (r) => {
          if (run !== this.__run) return;
          if (up) { this.__fire(this.upload, "load"); this.__fire(this.upload, "loadend"); }
          Object.assign(this, { status: r.status, statusText: "", responseURL: r.url, __rh: new Headers(r.headers) });
          this.__state(2);
          this.__state(3);
          const bytes = r.body, type = this.responseType;
          const text = () => new TextDecoder().decode(bytes);
          if (type === "" || type === "text") this.response = this.responseText = text();
          else if (type === "json") { try { this.response = JSON.parse(text()); } catch { this.response = null; } }
          else if (type === "arraybuffer") this.response = bytes.slice().buffer;
          else if (type === "blob") this.response = new Blob([bytes], { type: this.__rh.get("content-type") ?? "" });
          else this.response = null;
          this.__busy = false;
          this.__state(4);
          this.__fire(this, "progress", bytes.length, bytes.length);
          this.__fire(this, "load", bytes.length, bytes.length);
          this.__fire(this, "loadend", bytes.length, bytes.length);
        },
        () => {
          if (run !== this.__run) return;
          this.__busy = false;
          this.__state(4);
          if (up) { this.__fire(this.upload, "error"); this.__fire(this.upload, "loadend"); }
          this.__fire(this, "error");
          this.__fire(this, "loadend");
        },
      );
    }
    // ponytail: abort() stops the events; the request itself finishes on its thread.
    abort() {
      const sending = this.__busy;
      this.__run++;
      this.__busy = false;
      if (sending) {
        this.__state(4);
        this.__fire(this, "abort");
        this.__fire(this, "loadend");
      }
      this.readyState = 0;
    }
  }
  Object.assign(XMLHttpRequest, { UNSENT: 0, OPENED: 1, HEADERS_RECEIVED: 2, LOADING: 3, DONE: 4 });
  Object.assign(globalThis, { XMLHttpRequest, XMLHttpRequestUpload, ProgressEvent });
  class MessageEvent extends Event {
    constructor(type, init = {}) { super(type, init); this.data = init.data ?? null; this.origin = init.origin ?? ""; this.lastEventId = init.lastEventId ?? ""; }
  }
  class CloseEvent extends Event {
    constructor(type, init = {}) { super(type, init); this.code = init.code ?? 0; this.reason = init.reason ?? ""; this.wasClean = !!init.wasClean; }
  }
  const conns = new Map();
  const originOf = (url) => { const m = /^\w+:\/\/[^/?#]+/.exec(url); return m ? m[0] : ""; };
  class WebSocket extends Target {
    constructor(url, protocols = []) {
      super();
      url = new URL(String(url), location.href).href.replace(/^http/, "ws");
      if (!/^wss?:/.test(url)) throw new DOMException(`WebSocket URL must use ws or wss: ${url}`, "SyntaxError");
      Object.assign(this, { url, readyState: 0, protocol: "", extensions: "", binaryType: "blob", bufferedAmount: 0 });
      this.__id = H.wsOpen(url, (Array.isArray(protocols) ? protocols : [protocols]).map(String));
      conns.set(this.__id, this);
    }
    send(data) {
      if (this.readyState === 0) throw new DOMException("WebSocket is still connecting", "InvalidStateError");
      if (this.readyState !== 1) return;
      if (typeof data === "string") H.wsSend(this.__id, data, null);
      else H.wsSend(this.__id, null, Array.from(bytesOf(data)));
    }
    close(code = 1000, reason = "") {
      if (this.readyState >= 2) return;
      this.readyState = 2;
      H.wsClose(this.__id, code, String(reason));
    }
  }
  class EventSource extends Target {
    constructor(url, init = {}) {
      super();
      Object.assign(this, { url: new URL(String(url), location.href).href, readyState: 0, withCredentials: !!init.withCredentials });
      this.__id = H.sseOpen(this.url);
      conns.set(this.__id, this);
    }
    close() {
      if (this.readyState === 2) return;
      this.readyState = 2;
      H.sseClose(this.__id);
      conns.delete(this.__id);
    }
  }
  for (const [C, states] of [[WebSocket, ["CONNECTING", "OPEN", "CLOSING", "CLOSED"]], [EventSource, ["CONNECTING", "OPEN", "CLOSED"]]])
    states.forEach((name, i) => { C[name] = C.prototype[name] = i; });
  globalThis.__sock = (id, kind, a, b, c) => {
    const t = conns.get(id);
    if (!t) return;
    const sse = t instanceof EventSource;
    if (kind === "open") {
      t.readyState = 1;
      if (!sse) t.protocol = a;
      t.dispatchEvent(new Event("open"));
    } else if (kind === "text" || kind === "binary") {
      const bytes = kind === "binary" && new Uint8Array(a);
      const data = !bytes ? a : t.binaryType === "arraybuffer" ? bytes.buffer : new Blob([bytes]);
      t.dispatchEvent(new MessageEvent("message", { data, origin: originOf(t.url) }));
    } else if (kind === "sse") {
      if (t.readyState !== 2) t.dispatchEvent(new MessageEvent(a, { data: b, lastEventId: c, origin: originOf(t.url) }));
    } else if (kind === "error") {
      if (sse && t.readyState !== 2) t.readyState = 0;
      t.dispatchEvent(new Event("error"));
    } else if (kind === "close") {
      conns.delete(id);
      t.readyState = sse ? 2 : 3;
      if (sse) t.dispatchEvent(new Event("error"));
      else t.dispatchEvent(new CloseEvent("close", { code: a, reason: b, wasClean: c }));
    }
  };
  Object.assign(globalThis, { WebSocket, EventSource, MessageEvent, CloseEvent, DOMException, Range });

  const b64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  globalThis.btoa = (s) => {
    s = String(s);
    let out = "";
    for (let i = 0; i < s.length; i += 3) {
      const n = (s.charCodeAt(i) << 16) | ((s.charCodeAt(i + 1) || 0) << 8) | (s.charCodeAt(i + 2) || 0);
      out += b64[(n >> 18) & 63] + b64[(n >> 12) & 63] + (i + 1 < s.length ? b64[(n >> 6) & 63] : "=") + (i + 2 < s.length ? b64[n & 63] : "=");
    }
    return out;
  };
  globalThis.atob = (s) => {
    s = String(s).replace(/[^A-Za-z0-9+/]/g, "");
    let out = "";
    for (let i = 0; i < s.length; i += 4) {
      const n = (b64.indexOf(s[i]) << 18) | (b64.indexOf(s[i + 1]) << 12) | ((b64.indexOf(s[i + 2]) & 63) << 6) | (b64.indexOf(s[i + 3]) & 63);
      out += String.fromCharCode((n >> 16) & 255);
      if (s[i + 2]) out += String.fromCharCode((n >> 8) & 255);
      if (s[i + 3]) out += String.fromCharCode(n & 255);
    }
    return out;
  };
  globalThis.TextEncoder = class TextEncoder {
    get encoding() { return "utf-8"; }
    encode(s = "") { return new Uint8Array([...unescape(encodeURIComponent(String(s)))].map((c) => c.charCodeAt(0))); }
  };
  globalThis.TextDecoder = class TextDecoder {
    get encoding() { return "utf-8"; }
    decode(b) {
      if (!b) return "";
      const u = b instanceof ArrayBuffer ? new Uint8Array(b) : new Uint8Array(b.buffer, b.byteOffset, b.byteLength);
      let s = "";
      for (let i = 0; i < u.length; i += 8192) s += String.fromCharCode.apply(null, u.subarray(i, i + 8192));
      try { return decodeURIComponent(globalThis.escape(s)); } catch { return s; }
    }
  };

  const bytesOf = (p) =>
    p instanceof Blob ? p.__data()
    : p instanceof ArrayBuffer ? new Uint8Array(p)
    : ArrayBuffer.isView(p) ? new Uint8Array(p.buffer, p.byteOffset, p.byteLength)
    : new TextEncoder().encode(String(p));
  class Blob {
    constructor(parts = [], opts = {}) {
      const chunks = parts.map(bytesOf);
      this.__bytes = new Uint8Array(chunks.reduce((n, c) => n + c.length, 0));
      let at = 0;
      for (const c of chunks) { this.__bytes.set(c, at); at += c.length; }
      this.type = opts.type ? String(opts.type).toLowerCase() : "";
    }
    __data() { return this.__bytes; }
    get size() { return this.__data().length; }
    async arrayBuffer() { return this.__data().slice().buffer; }
    async bytes() { return this.__data().slice(); }
    async text() { return new TextDecoder().decode(this.__data()); }
    slice(start, end, type) { return new Blob([this.__data().slice(start, end)], { type }); }
  }
  class File extends Blob {
    constructor(parts, name, opts = {}) {
      super(parts, opts);
      this.name = String(name);
      this.lastModified = opts.lastModified ?? Date.now();
    }
  }
  const mimeTypes = { txt: "text/plain", md: "text/markdown", csv: "text/csv", json: "application/json", html: "text/html", css: "text/css", js: "text/javascript", png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", svg: "image/svg+xml", pdf: "application/pdf", zip: "application/zip" };
  const fileList = (files) => Object.assign(files, { item: (i) => files[i] ?? null });
  const pickedFile = (path, name, size, lastModified) => {
    const file = new File([], name, { type: mimeTypes[name.split(".").pop().toLowerCase()] ?? "", lastModified });
    let bytes = null;
    file.__data = () => (bytes ??= H.readFile(path) ?? new Uint8Array());
    file.__path = path;
    Object.defineProperty(file, "size", { value: size });
    return file;
  };
  globalThis.__filesChosen = (id, paths, names, sizes, mtimes) => {
    const input = wrap(id);
    input.__files = fileList(paths.map((p, i) => pickedFile(p, names[i], sizes[i], mtimes[i])));
    fireOn(input, "input");
    fireOn(input, "change");
  };
  Object.assign(globalThis, { Blob, File });
  globalThis.CSS = {
    escape: (s) => String(s).replace(/^\d|[^\w-]/gu, (c) => (/\d/.test(c) ? `\\3${c} ` : `\\${c}`)),
    supports: () => false,
  };
  globalThis.structuredClone ??= (v) => (v === undefined ? v : JSON.parse(JSON.stringify(v)));

  class DataTransfer {
    constructor() {
      this.__data = new Map();
      this.files = fileList([]);
      this.dropEffect = "none";
      this.effectAllowed = "all";
    }
    get types() {
      return this.__types ?? [...this.__data.keys(), ...(this.files.length ? ["Files"] : [])];
    }
    get items() {
      const strings = [...this.__data].map(([type, value]) => ({ kind: "string", type, getAsFile: () => null, getAsString: (cb) => setTimeout(() => cb(value), 0) }));
      const files = [...this.files].map((f) => ({ kind: "file", type: f.type, getAsFile: () => f, getAsString() {} }));
      return [...strings, ...files];
    }
    getData(format) {
      const f = String(format).toLowerCase();
      return this.__data.get(f === "text" ? "text/plain" : f) ?? "";
    }
    setData(format, value) { this.__data.set(String(format).toLowerCase(), String(value)); }
    clearData(format) { format ? this.__data.delete(String(format).toLowerCase()) : this.__data.clear(); }
    setDragImage() {}
  }
  globalThis.__paste = (text, html, types, datas) => {
    const clipboardData = new DataTransfer();
    if (text) clipboardData.setData("text/plain", text);
    if (html) clipboardData.setData("text/html", html);
    clipboardData.files = fileList(datas.map((bytes, i) => new File([bytes], `image.${types[i].split("/")[1]}`, { type: types[i] })));
    const event = new Event("paste", { bubbles: true, cancelable: true });
    event.clipboardData = clipboardData;
    document.activeElement.dispatchEvent(event);
    return event.defaultPrevented;
  };
  // macOS text services (accent menu, dictation, reconversion): the focused field's text and
  // selection, and replacing a range of it.
  globalThis.__textState = () => {
    const el = document.activeElement;
    if (el?.__textState) return el.__textState();
    // Never a password: native secure fields hide their text from input methods.
    return isTextField(el) && el.type !== "password" ? { text: el.value, start: el.selectionStart, end: el.selectionEnd } : null;
  };
  globalThis.__replaceText = (start, end, text) => {
    const el = document.activeElement;
    if (el?.__replaceText) return el.__replaceText(start, end, text);
    if (!isTextField(el)) return;
    el.setRangeText(text, start, end, "end");
    el.dispatchEvent(new Event("input", { bubbles: true }));
  };
  const clipboardReads = new Map();
  let clipboardId = 0;
  globalThis.__clipboardRead = (id, text) => { clipboardReads.get(id)?.(text); clipboardReads.delete(id); };
  const clipboard = {
    async writeText(text) { H.clipboardWrite(String(text)); },
    readText() { return new Promise((resolve) => { const id = ++clipboardId; clipboardReads.set(id, resolve); H.clipboardRead(id); }); },
  };
  const notes = new Map();
  const permissionWaiters = [];
  let noteId = 0;
  class Notification extends Target {
    static permission = "default";
    static maxActions = 0;
    static requestPermission(callback) {
      return new Promise((resolve) => {
        permissionWaiters.push((p) => { callback?.(p); resolve(p); });
        H.notifyPermission();
      });
    }
    constructor(title, opts = {}) {
      super();
      Object.assign(this, { title: String(title), body: String(opts.body ?? ""), tag: String(opts.tag ?? ""), icon: opts.icon ?? "", data: opts.data ?? null, silent: !!opts.silent });
      // A notification with the tag of an earlier one replaces it.
      this.__id = this.tag ? "tag:" + this.tag : "hui:" + ++noteId;
      notes.set(this.__id, this);
      const ok = Notification.permission === "granted";
      if (ok) H.notify(this.__id, this.title, this.body);
      setTimeout(() => this.dispatchEvent(new Event(ok ? "show" : "error")), 0);
    }
    close() {
      if (notes.get(this.__id) !== this) return;
      notes.delete(this.__id);
      H.notifyClose(this.__id);
      this.dispatchEvent(new Event("close"));
    }
  }
  globalThis.__notification = (id, what) => {
    if (what === "click") return notes.get(id)?.dispatchEvent(new Event("click", { cancelable: true }));
    Notification.permission = what;
    for (const resolve of permissionWaiters.splice(0)) resolve(what);
  };
  globalThis.Notification = Notification;
  globalThis.navigator = {
    userAgent: "hui", language: "en-US", languages: ["en-US"], platform: H.platform[0], onLine: true, hardwareConcurrency: 4, clipboard,
    userAgentData: { platform: H.platform[1], mobile: false, brands: [] },
    // The Badging API: a count on the dock icon, a dot with no count, nothing for 0.
    async setAppBadge(n) { H.badge(n === undefined ? "•" : +n ? String(Math.floor(+n)) : null); },
    async clearAppBadge() { H.badge(null); },
  };
  globalThis.DataTransfer = DataTransfer;
  globalThis.matchMedia = (query) => ({ matches: false, media: query, onchange: null, addListener() {}, removeListener() {}, addEventListener() {}, removeEventListener() {} });
  class NoopObserver { constructor(cb) { this.cb = cb; } observe() {} unobserve() {} disconnect() {} takeRecords() { return []; } }

  // Blitz watches sizes during layout and queues a `resize` event per changed element;
  // __dispatch hands those here, and each observer gets its entries in one callback.
  const sizeWatchers = new Map();
  let sizeQueue = null;
  const resized = (el, { borderBox: [bw, bh], contentBox: [cw, ch] }) => {
    const box = (w, h) => [{ inlineSize: w, blockSize: h }];
    const entry = {
      target: el,
      contentRect: { x: 0, y: 0, top: 0, left: 0, width: cw, height: ch, right: cw, bottom: ch },
      contentBoxSize: box(cw, ch), borderBoxSize: box(bw, bh), devicePixelContentBoxSize: box(cw, ch),
    };
    for (const ro of sizeWatchers.get(el.__id) ?? []) {
      if (!sizeQueue) { sizeQueue = new Map(); queueMicrotask(() => { const q = sizeQueue; sizeQueue = null; q.forEach((list, ro) => ro.__cb(list, ro)); }); }
      if (!sizeQueue.has(ro)) sizeQueue.set(ro, []);
      sizeQueue.get(ro).push(entry);
    }
  };
  class ResizeObserver {
    constructor(cb) { this.__cb = cb; this.__targets = new Set(); }
    observe(el) {
      if (this.__targets.has(el.__id)) return;
      this.__targets.add(el.__id);
      if (!sizeWatchers.has(el.__id)) sizeWatchers.set(el.__id, new Set());
      sizeWatchers.get(el.__id).add(this);
      D.observeResize(el.__id, true);
    }
    unobserve(el) {
      if (!this.__targets.delete(el.__id)) return;
      sizeWatchers.get(el.__id)?.delete(this);
      D.observeResize(el.__id, false);
    }
    disconnect() { for (const id of [...this.__targets]) this.unobserve(wrap(id)); }
  }

  // Intersections are computed from layout after every frame: the target's box, clipped by
  // each ancestor that clips its overflow, against the root (or the viewport) grown by
  // rootMargin. ponytail: walks ancestors per target per frame; cache if pages watch thousands.
  const watching = new Set();
  const rectOf = (x, y, w, h) => ({ x, y, left: x, top: y, width: w, height: h, right: x + w, bottom: y + h });
  const clip = (a, b) => {
    const x = Math.max(a.left, b.left), y = Math.max(a.top, b.top);
    const r = Math.min(a.right, b.right), btm = Math.min(a.bottom, b.bottom);
    return r >= x && btm >= y ? rectOf(x, y, r - x, btm - y) : null;
  };
  const clips = (el) => { const cs = getComputedStyle(el); return cs.overflowX !== "visible" || cs.overflowY !== "visible"; };
  const viewport = () => rectOf(0, 0, innerWidth, innerHeight);
  class IntersectionObserver {
    constructor(cb, opts = {}) {
      this.__cb = cb;
      this.root = opts.root ?? null;
      this.rootMargin = opts.rootMargin ?? "0px";
      const t = opts.threshold ?? 0;
      this.thresholds = (Array.isArray(t) ? t : [t]).map(Number).sort((a, b) => a - b);
      this.__targets = new Map();
      this.__records = [];
    }
    observe(el) { if (!this.__targets.has(el)) this.__targets.set(el, null); watching.add(this); }
    unobserve(el) { this.__targets.delete(el); if (!this.__targets.size) watching.delete(this); }
    disconnect() { this.__targets.clear(); watching.delete(this); }
    takeRecords() { const r = this.__records; this.__records = []; return r; }
    __margins(root) {
      const parts = String(this.rootMargin).trim().split(/\s+/);
      const [t, r = t, b = t, l = r] = parts;
      const px = (v, size) => (v.endsWith("%") ? (parseFloat(v) / 100) * size : parseFloat(v) || 0);
      return { top: px(t, root.height), right: px(r, root.width), bottom: px(b, root.height), left: px(l, root.width) };
    }
    __check(time) {
      const base = this.root ? this.root.getBoundingClientRect() : viewport();
      const m = this.__margins(base);
      const rootBounds = rectOf(base.left - m.left, base.top - m.top, base.width + m.left + m.right, base.height + m.top + m.bottom);
      for (const [el, last] of this.__targets) {
        const box = el.getBoundingClientRect();
        let seen = el.isConnected && (!this.root || this.root.contains(el)) ? rectOf(box.x, box.y, box.width, box.height) : null;
        for (let p = el.parentElement; seen && p && p !== this.root && p !== document.documentElement; p = p.parentElement)
          if (clips(p)) { const r = p.getBoundingClientRect(); seen = clip(seen, rectOf(r.x, r.y, p.clientWidth, p.clientHeight)); }
        const hit = seen && clip(seen, rootBounds);
        const area = box.width * box.height;
        const ratio = !hit ? 0 : area > 0 ? (hit.width * hit.height) / area : 1;
        const step = hit ? this.thresholds.filter((t) => ratio >= t).length : -1;
        const state = `${!!hit}:${step}`;
        if (state === last) continue;
        this.__targets.set(el, state);
        this.__records.push({
          target: el, time, isIntersecting: !!hit, intersectionRatio: ratio, rootBounds,
          boundingClientRect: rectOf(box.x, box.y, box.width, box.height), intersectionRect: hit ?? rectOf(0, 0, 0, 0),
        });
      }
    }
  }
  globalThis.__afterLayout = () => {
    if (!watching.size) return;
    const time = performance.now();
    for (const io of [...watching]) {
      io.__check(time);
      const records = io.takeRecords();
      if (!records.length) continue;
      try { io.__cb(records, io); } catch (e) { reportError(e); }
    }
  };
  Object.assign(globalThis, { MutationObserver: NoopObserver, ResizeObserver, IntersectionObserver });
  const page = () => D.scrollState(document.documentElement.__id);
  Object.defineProperty(globalThis, "innerWidth", { get: () => (document.documentElement ? page()[5] : 0) });
  Object.defineProperty(globalThis, "innerHeight", { get: () => (document.documentElement ? page()[4] : 0) });
  for (const [name, i] of [["scrollY", 0], ["pageYOffset", 0], ["scrollX", 1], ["pageXOffset", 1]])
    Object.defineProperty(globalThis, name, { get: () => (document.documentElement ? page()[i] : 0) });
  globalThis.devicePixelRatio = 1;
  globalThis.scrollTo = (x, y) => document.documentElement.scrollTo(x, y);
  globalThis.scroll = globalThis.scrollTo;
  globalThis.scrollBy = (x, y) => document.documentElement.scrollBy(x, y);
  Object.defineProperty(document, "scrollingElement", { get: () => document.documentElement });
  document.hasFocus = () => H.hasFocus();
  document.createRange = () => new Range();
  document.caretPositionFromPoint = (x, y) => {
    const [id, offset, upstream] = D.caretAt(x, y);
    // __upstream (not standard): the point is at the end of a line that wraps at `offset`.
    return id === undefined ? null : { offsetNode: wrap(id), offset, __upstream: !!upstream };
  };
  globalThis.alert = (m) => console.log("[alert] " + m);
  globalThis.confirm = () => true;
  globalThis.prompt = () => null;
  globalThis.getSelection = () => ({ rangeCount: 0, removeAllRanges() {}, addRange() {} });
  class HTMLIFrameElement extends Element {}
  Object.assign(selectProto, {
    add(option, before) { this.insertBefore(option, typeof before === "number" ? this.options[before] ?? null : before ?? null); },
    remove(i) { if (typeof i === "number") this.options[i]?.remove(); else Element.prototype.remove.call(this); },
    item(i) { return this.options[i] ?? null; },
  });
  for (const name of ["HTMLInputElement", "HTMLButtonElement", "HTMLDivElement", "HTMLSpanElement", "HTMLFormElement", "HTMLAnchorElement", "HTMLTextAreaElement", "HTMLSelectElement", "HTMLOptionElement", "HTMLLabelElement", "HTMLImageElement", "HTMLUListElement", "HTMLLIElement", "SVGElement"]) globalThis[name] = Element;
  Object.assign(globalThis, { HTMLIFrameElement, Comment, Window: Object, EventTarget: Node });
  document.defaultView = globalThis;

  globalThis.__ready = () => {
    document.dispatchEvent(new Event("DOMContentLoaded", { bubbles: true }));
    const load = new Event("load");
    globalThis.onload?.(load);
    document.dispatchEvent(load);
  };
  globalThis.getComputedStyle = (el) => new Proxy({}, {
    get(_, prop) {
      if (prop === "getPropertyValue") return (p) => D.computed(el.__id, p);
      return typeof prop === "string" ? D.computed(el.__id, kebab(prop)) : undefined;
    },
  });
})();
