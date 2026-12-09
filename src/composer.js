// <hui-composer>: a message composer in the style of Slack's. See design/2026-12-09-composer.md.
//
// The document is a list of blocks. A block is { type, content, indent? }: `content` is a list
// of text runs ({ text, bold, italic, strike, code, link }) and chips ({ chip: { kind, id,
// label } }). Code blocks keep plain runs inside and read out as { type: "code", text }.
// A position is { b: block index, o: offset }, where offsets count UTF-16 units and a chip
// counts as one. Every edit is a pure function returning { doc, sel }.
(() => {
  const BLOCKS = ["paragraph", "bullet", "number", "quote", "code"];
  const INLINE = ["bold", "italic", "strike", "code"];
  const CHIP = "￼";
  const isList = (type) => type === "bullet" || type === "number";
  const isChip = (item) => item.chip !== undefined;
  const len = (item) => (isChip(item) ? 1 : item.text.length);
  const blockLen = (block) => block.content.reduce((n, item) => n + len(item), 0);
  const blockText = (block) => block.content.map((item) => (isChip(item) ? CHIP : item.text)).join("");
  const sameStyle = (a, b) => INLINE.every((k) => !!a[k] === !!b[k]) && (a.link ?? null) === (b.link ?? null);

  // The styles a run may carry: code excludes the others.
  function styles(source) {
    const out = {};
    if (source.code) out.code = true;
    else for (const k of ["bold", "italic", "strike"]) if (source[k]) out[k] = true;
    if (typeof source.link === "string" && source.link) out.link = source.link;
    return out;
  }

  function merge(content) {
    const out = [];
    for (const item of content) {
      if (!isChip(item) && !item.text) continue;
      const last = out[out.length - 1];
      if (last && !isChip(last) && !isChip(item) && sameStyle(last, item)) out[out.length - 1] = { ...last, text: last.text + item.text };
      else out.push(item);
    }
    return out;
  }

  // Content before and after an offset.
  function split(content, offset) {
    const before = [], after = [];
    let at = 0;
    for (const item of content) {
      const n = len(item);
      if (at + n <= offset) before.push(item);
      else if (at >= offset) after.push(item);
      else {
        before.push({ ...item, text: item.text.slice(0, offset - at) });
        after.push({ ...item, text: item.text.slice(offset - at) });
      }
      at += n;
    }
    return [before, after];
  }

  const plain = (content) => content.map((item) => ({ text: isChip(item) ? item.chip.label : item.text }));

  function normalizeInline(item) {
    if (typeof item === "string") return { text: item };
    if (!item || typeof item !== "object") return null;
    if (item.chip && typeof item.chip === "object") {
      const c = item.chip;
      return { chip: { kind: String(c.kind ?? ""), id: String(c.id ?? ""), label: String(c.label ?? "") } };
    }
    return typeof item.text === "string" ? { text: item.text, ...styles(item) } : null;
  }

  function normalize(value) {
    if (typeof value === "string") value = [{ type: "paragraph", content: [{ text: value }] }];
    if (!Array.isArray(value)) value = [];
    const doc = [];
    for (const b of value) {
      if (!b || typeof b !== "object") continue;
      const type = BLOCKS.includes(b.type) ? b.type : "paragraph";
      if (type === "code") {
        const text = typeof b.text === "string" ? b.text : plain((Array.isArray(b.content) ? b.content : []).map(normalizeInline).filter(Boolean)).map((i) => i.text).join("");
        doc.push({ type, content: merge([{ text }]) });
        continue;
      }
      const block = { type, content: merge((Array.isArray(b.content) ? b.content : []).map(normalizeInline).filter(Boolean)) };
      if (isList(type)) block.indent = Math.max(0, Math.min(4, Math.floor(+b.indent || 0)));
      doc.push(block);
    }
    return doc.length ? doc : [{ type: "paragraph", content: [] }];
  }

  const toValue = (doc) =>
    doc.map((b) => (b.type === "code" ? { type: "code", text: blockText(b) } : JSON.parse(JSON.stringify(b))));

  // Positions and selections
  const cmp = (p, q) => p.b - q.b || p.o - q.o;
  const order = (sel) => (cmp(sel.anchor, sel.focus) <= 0 ? [sel.anchor, sel.focus] : [sel.focus, sel.anchor]);
  const collapsed = (sel) => cmp(sel.anchor, sel.focus) === 0;
  const at = (pos) => ({ anchor: pos, focus: pos });
  const copy = (doc) => doc.map((b) => ({ ...b, content: b.content.slice() }));

  // Grapheme boundaries, enough for emoji: QuickJS has no Intl.Segmenter.
  const code = (s, i) => s.codePointAt(i);
  const width = (c) => (c > 0xffff ? 2 : 1);
  const extends_ = (c) =>
    c === 0x200d || c === 0x20e3 || (c >= 0xfe00 && c <= 0xfe0f) || (c >= 0x1f3fb && c <= 0x1f3ff) ||
    (c >= 0x300 && c <= 0x36f) || (c >= 0xe0020 && c <= 0xe007f);
  const regional = (c) => c >= 0x1f1e6 && c <= 0x1f1ff;
  function graphemeEnd(s, i) {
    if (i >= s.length) return s.length;
    const c = code(s, i);
    let j = i + width(c);
    if (regional(c)) return j < s.length && regional(code(s, j)) ? j + 2 : j;
    while (j < s.length) {
      const n = code(s, j);
      if (extends_(n) || s.charCodeAt(j - 1) === 0x200d) j += width(n);
      else break;
    }
    return j;
  }
  function graphemeStart(s, i) {
    let start = 0;
    for (let j = 0; j < i; ) {
      start = j;
      j = graphemeEnd(s, j);
    }
    return Math.min(start, i);
  }
  const wordChar = (ch) => /[\p{L}\p{N}_]/u.test(ch);
  function wordStart(s, i) {
    let j = i;
    while (j > 0 && /\s/.test(s[j - 1])) j--;
    const inWord = j > 0 && wordChar(s[j - 1]);
    while (j > 0 && !/\s/.test(s[j - 1]) && wordChar(s[j - 1]) === inWord) j--;
    return j;
  }
  function wordEnd(s, i) {
    let j = i;
    while (j < s.length && /\s/.test(s[j])) j++;
    const inWord = j < s.length && wordChar(s[j]);
    while (j < s.length && !/\s/.test(s[j]) && wordChar(s[j]) === inWord) j++;
    return j;
  }

  // The styles at a position: of the run before it, or the first run at a block start.
  function stylesAt(doc, pos) {
    const block = doc[pos.b];
    if (!block || block.type === "code") return {};
    let atOffset = 0;
    for (const item of block.content) {
      const n = len(item);
      if (pos.o === 0 || (atOffset < pos.o && pos.o <= atOffset + n)) return isChip(item) ? {} : styles(item);
      atOffset += n;
    }
    return {};
  }
  const typingStyles = (doc, pos) => {
    const { link, ...rest } = stylesAt(doc, pos);
    return rest;
  };

  function deleteRange(doc, sel) {
    const [s, e] = order(sel);
    if (collapsed(sel)) return { doc, sel: at(s) };
    const d = copy(doc);
    const first = d[s.b];
    const left = split(first.content, s.o)[0];
    const right = split(d[e.b].content, e.o)[1];
    d.splice(s.b, e.b - s.b + 1, { ...first, content: merge([...left, ...(first.type === "code" ? plain(right) : right)]) });
    return { doc: d, sel: at(s) };
  }

  function insertContent(doc, sel, items, caretAfter) {
    ({ doc, sel } = deleteRange(doc, sel));
    const p = sel.focus;
    const d = copy(doc);
    const block = d[p.b];
    const [l, r] = split(block.content, p.o);
    const inserted = block.type === "code" ? plain(items) : items;
    block.content = merge([...l, ...inserted, ...r]);
    return { doc: d, sel: at({ b: p.b, o: p.o + (caretAfter ?? inserted.reduce((n, i) => n + len(i), 0)) }) };
  }

  const insertText = (doc, sel, text, style) =>
    insertContent(doc, sel, [{ text, ...styles(style ?? typingStyles(doc, order(sel)[0])) }]);
  const insertLineBreak = (doc, sel) => insertText(doc, sel, "\n");
  const insertChip = (doc, sel, chip) => insertContent(doc, sel, [{ chip: normalizeInline({ chip }).chip }]);

  function setType(doc, b, type) {
    const d = copy(doc);
    const block = { type, content: type === "code" ? merge(plain(d[b].content)) : d[b].content };
    if (isList(type)) block.indent = d[b].indent ?? 0;
    d[b] = block;
    return d;
  }

  function join(doc, b) {
    const d = copy(doc);
    const prev = d[b - 1], next = d[b];
    d.splice(b - 1, 2, { ...prev, content: merge([...prev.content, ...(prev.type === "code" ? plain(next.content) : next.content)]) });
    return d;
  }

  function deleteBackward(doc, sel, unit = "char") {
    if (!collapsed(sel)) return deleteRange(doc, sel);
    const p = sel.focus;
    const block = doc[p.b];
    if (p.o === 0) {
      if (block.type !== "paragraph") return { doc: setType(doc, p.b, "paragraph"), sel };
      if (p.b === 0) return { doc, sel };
      const o = blockLen(doc[p.b - 1]);
      return { doc: join(doc, p.b), sel: at({ b: p.b - 1, o }) };
    }
    const text = blockText(block);
    const from = unit === "word" ? wordStart(text, p.o) : graphemeStart(text, p.o);
    return deleteRange(doc, { anchor: { b: p.b, o: from }, focus: p });
  }

  function deleteForward(doc, sel, unit = "char") {
    if (!collapsed(sel)) return deleteRange(doc, sel);
    const p = sel.focus;
    const block = doc[p.b];
    const text = blockText(block);
    if (p.o >= text.length) return p.b + 1 < doc.length ? { doc: join(doc, p.b + 1), sel } : { doc, sel };
    const to = unit === "word" ? wordEnd(text, p.o) : graphemeEnd(text, p.o);
    return deleteRange(doc, { anchor: p, focus: { b: p.b, o: to } });
  }

  function splitBlock(doc, sel) {
    ({ doc, sel } = deleteRange(doc, sel));
    const p = sel.focus;
    const block = doc[p.b];
    if (block.type === "code") return insertLineBreak(doc, sel);
    if (isList(block.type) && blockLen(block) === 0) return { doc: setType(doc, p.b, "paragraph"), sel };
    const d = copy(doc);
    const [l, r] = split(block.content, p.o);
    d.splice(p.b, 1, { ...block, content: merge(l) }, { ...block, content: merge(r) });
    return { doc: d, sel: at({ b: p.b + 1, o: 0 }) };
  }

  // Applies `fn` to each run inside the selection, outside code blocks.
  function mapRuns(doc, sel, fn) {
    const [s, e] = order(sel);
    const d = copy(doc);
    for (let b = s.b; b <= e.b; b++) {
      if (d[b].type === "code") continue;
      const from = b === s.b ? s.o : 0;
      const to = b === e.b ? e.o : blockLen(d[b]);
      const [before, rest] = split(d[b].content, from);
      const [mid, after] = split(rest, to - from);
      d[b] = { ...d[b], content: merge([...before, ...mid.map((item) => (isChip(item) ? item : fn(item))), ...after]) };
    }
    return d;
  }

  function runsIn(doc, sel) {
    const runs = [];
    mapRuns(doc, sel, (item) => (runs.push(item), item));
    return runs;
  }

  function toggleStyle(doc, sel, style) {
    if (collapsed(sel)) return { doc, sel };
    const runs = runsIn(doc, sel).filter((r) => style === "code" || !r.code);
    const on = !(runs.length && runs.every((r) => r[style]));
    const d = mapRuns(doc, sel, (item) => {
      if (style !== "code" && item.code) return item;
      const { [style]: _, ...rest } = item;
      return on ? { ...styles({ ...rest, [style]: true }), text: item.text } : rest;
    });
    return { doc: d, sel };
  }

  function setLink(doc, sel, url) {
    if (collapsed(sel)) return { doc, sel };
    const d = mapRuns(doc, sel, (item) => {
      if (item.code) return item;
      const { link, ...rest } = item;
      return url ? { ...rest, link: String(url) } : rest;
    });
    return { doc: d, sel };
  }

  function setBlock(doc, sel, type) {
    if (!BLOCKS.includes(type)) return { doc, sel };
    const [s, e] = order(sel);
    const target = doc.slice(s.b, e.b + 1).every((b) => b.type === type) ? "paragraph" : type;
    if (target === "code" && e.b > s.b) {
      const text = doc.slice(s.b, e.b + 1).map((b) => plain(b.content).map((i) => i.text).join("")).join("\n");
      const d = copy(doc);
      d.splice(s.b, e.b - s.b + 1, { type: "code", content: merge([{ text }]) });
      return { doc: d, sel: { anchor: { b: s.b, o: 0 }, focus: { b: s.b, o: text.length } } };
    }
    let d = doc;
    for (let b = s.b; b <= e.b; b++) d = setType(d, b, target);
    const clamp = (p) => ({ b: p.b, o: Math.min(p.o, blockLen(d[p.b])) });
    return { doc: d, sel: { anchor: clamp(sel.anchor), focus: clamp(sel.focus) } };
  }

  function indent(doc, sel, delta) {
    const [s, e] = order(sel);
    const d = copy(doc);
    for (let b = s.b; b <= e.b; b++) {
      if (isList(d[b].type)) d[b] = { ...d[b], indent: Math.max(0, Math.min(4, (d[b].indent ?? 0) + delta)) };
    }
    return { doc: d, sel };
  }

  const textOf = (doc) => doc.map((b) => b.content.map((i) => (isChip(i) ? i.chip.label : i.text)).join("")).join("\n");

  // Slack's mrkdwn: *bold*, _italic_, ~strike~, `code`, <url|text>, quotes, lists, code blocks.
  function toMarkdown(doc) {
    const inline = (content) =>
      content
        .map((item) => {
          if (isChip(item)) return item.chip.label;
          let t = item.text;
          if (item.code) t = "`" + t + "`";
          else {
            if (item.strike) t = "~" + t + "~";
            if (item.italic) t = "_" + t + "_";
            if (item.bold) t = "*" + t + "*";
          }
          return item.link ? `<${item.link}|${t}>` : t;
        })
        .join("");
    const lines = [];
    const counters = [];
    doc.forEach((b, i) => {
      if (b.type !== "number" || doc[i - 1]?.type !== "number") counters.length = 0;
      if (b.type === "code") lines.push("```\n" + blockText(b) + "\n```");
      else if (b.type === "quote") lines.push(inline(b.content).split("\n").map((l) => "> " + l).join("\n"));
      else if (isList(b.type)) {
        const pad = "  ".repeat(b.indent ?? 0);
        if (b.type === "number") {
          counters.length = (b.indent ?? 0) + 1;
          counters[b.indent ?? 0] = (counters[b.indent ?? 0] ?? 0) + 1;
        }
        lines.push(pad + (b.type === "number" ? counters[b.indent ?? 0] + ". " : "- ") + inline(b.content));
      } else lines.push(inline(b.content));
    });
    return lines.join("\n");
  }

  // The element.
  const make = (tag, className) => {
    const el = document.createElement(tag);
    if (className) el.className = className;
    return el;
  };

  function inlineNode(item) {
    if (isChip(item)) {
      const chip = make("span", `hc-chip hc-chip-${item.chip.kind}`);
      chip.setAttribute("data-id", item.chip.id);
      chip.setAttribute("contenteditable", "false");
      chip.append(item.chip.label);
      return chip;
    }
    let node = document.createTextNode(item.text);
    const wrapIn = (tag) => {
      const el = make(tag);
      el.append(node);
      node = el;
    };
    if (item.code) wrapIn("code");
    else {
      if (item.strike) wrapIn("s");
      if (item.italic) wrapIn("i");
      if (item.bold) wrapIn("b");
    }
    if (item.link) {
      wrapIn("a");
      node.setAttribute("href", item.link);
    }
    return node;
  }

  function blockElement(block) {
    const tag = block.type === "code" ? "pre" : isList(block.type) ? "li" : "div";
    const kind = block.type === "paragraph" ? " hc-paragraph" : block.type === "code" ? " hc-code" : isList(block.type) ? ` hc-indent-${block.indent ?? 0}` : "";
    const el = make(tag, "hc-block" + kind);
    for (const item of block.content) el.append(inlineNode(item));
    // An empty block, or a last line after a line break, still needs a line box.
    const text = blockText(block);
    if (!text || text.endsWith("\n")) el.append("\u200B");
    return el;
  }

  const isOverlay = (el) => el.classList.contains("hc-caret") || el.classList.contains("hc-selection");

  class Composer extends globalThis.Element {
    __init() {
      if (this.__doc) return;
      this.__doc = normalize([]);
      this.__sel = at({ b: 0, o: 0 });
      this.__cache = new Map();
      if (!this.hasAttribute("tabindex")) this.setAttribute("tabindex", "0");
      this.__render();
    }
    get value() { return toValue(this.__doc); }
    set value(v) {
      this.__doc = normalize(v);
      const last = this.__doc.length - 1;
      this.__sel = at({ b: last, o: blockLen(this.__doc[last]) });
      this.__render();
    }
    get text() { return textOf(this.__doc); }
    get markdown() { return toMarkdown(this.__doc); }
    get isEmpty() { return !this.text.trim() && !this.__doc.some((b) => b.content.some(isChip)); }
    get placeholder() { return this.getAttribute("placeholder") ?? ""; }
    set placeholder(v) {
      this.setAttribute("placeholder", String(v));
      this.__render();
    }
    get disabled() { return this.hasAttribute("disabled"); }
    set disabled(v) { if (v) this.setAttribute("disabled", ""); else this.removeAttribute("disabled"); }
    get tabIndex() { return +(this.getAttribute("tabindex") ?? 0); }
    set tabIndex(v) { this.setAttribute("tabindex", String(v)); }

    // Rebuilds the children from the document. A block whose content is unchanged keeps
    // its element, so only edited blocks are laid out again.
    __render() {
      const old = this.__cache;
      const fresh = new Map();
      const nodes = [];
      this.__blocks = [];
      let group = null;
      for (const block of this.__doc) {
        const key = JSON.stringify(block);
        const reuse = old.get(key);
        const el = reuse?.length ? reuse.pop() : blockElement(block);
        if (!fresh.has(key)) fresh.set(key, []);
        fresh.get(key).push(el);
        this.__blocks.push(el);
        const tag = block.type === "bullet" ? "ul" : block.type === "number" ? "ol" : block.type === "quote" ? "blockquote" : null;
        if (!tag) {
          group = null;
          nodes.push(el);
          continue;
        }
        if (group?.tag !== tag) {
          group = { tag, el: make(tag, tag === "blockquote" ? "hc-quote" : "hc-list") };
          nodes.push(group.el);
        }
        group.el.append(el);
      }
      this.__cache = fresh;
      const doc = this.__doc;
      if (doc.length === 1 && doc[0].type === "paragraph" && !doc[0].content.length && this.placeholder) {
        const p = make("div", "hc-placeholder");
        p.append(this.placeholder);
        nodes.push(p);
      }
      this.replaceChildren(...nodes, ...[...this.children].filter(isOverlay));
    }
  }

  globalThis.__upgrades.set("hui-composer", (el) => {
    Object.setPrototypeOf(el, Composer.prototype);
    el.__init();
  });
  // Composers written in the page's HTML are set up before its DOMContentLoaded listeners run.
  const ready = globalThis.__ready;
  globalThis.__ready = () => {
    document.querySelectorAll("hui-composer");
    ready();
  };

  globalThis.__hc = {
    normalize, toValue, blockLen, blockText, stylesAt, typingStyles, textOf, toMarkdown,
    graphemeStart, graphemeEnd, wordStart, wordEnd, order, collapsed, cmp,
    deleteRange, insertText, insertLineBreak, insertChip, deleteBackward, deleteForward,
    splitBlock, toggleStyle, setLink, setBlock, indent,
  };
})();
