const __listeners = {};

class Element {
  constructor(i) { this.__i = i; }
  get id() { return this.getAttribute("id"); }
  get tagName() { return __dom.tag(this.__i).toUpperCase(); }
  get textContent() { return __dom.text(this.__i); }
  set textContent(v) { __dom.setText(this.__i, String(v)); }
  get className() { return this.getAttribute("class") ?? ""; }
  set className(v) { this.setAttribute("class", v); }
  getAttribute(n) { return __dom.attr(this.__i, n) ?? null; }
  setAttribute(n, v) { __dom.setAttr(this.__i, n, String(v)); }
  addEventListener(type, fn) {
    ((__listeners[this.__i] ??= {})[type] ??= []).push(fn);
    __dom.listen(this.__i);
  }
}

globalThis.document = {
  getElementById(id) {
    const i = __dom.byId(String(id));
    return i < 0 ? null : new Element(i);
  },
};

globalThis.console = {
  log: (...a) => __dom.log(a.map(String).join(" ")),
  error: (...a) => __dom.log(a.map(String).join(" ")),
};

globalThis.__dispatch = (i, type) => {
  const el = new Element(i);
  const event = { type, target: el, currentTarget: el };
  const inline = el.getAttribute("on" + type);
  if (inline) new Function("event", inline).call(el, event);
  for (const fn of __listeners[i]?.[type] ?? []) fn.call(el, event);
};
