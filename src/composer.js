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
  const sameStyle = (a, b) => INLINE.every((k) => !!a[k] === !!b[k]) && (a.link ?? null) === (b.link ?? null) && !!a.preedit === !!b.preedit;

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
    const text = typeof item.text === "number" ? String(item.text) : item.text;
    return typeof text === "string" ? { text, ...styles(item) } : null;
  }

  function normalize(value) {
    if (typeof value === "string") value = [{ type: "paragraph", content: [{ text: value }] }];
    if (value && typeof value === "object" && !Array.isArray(value)) value = [value];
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
      const items = Array.isArray(b.content) ? b.content : typeof b.content === "string" ? [b.content] : typeof b.text === "string" ? [b.text] : [];
      const block = { type, content: merge(items.map(normalizeInline).filter(Boolean)) };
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
  // Blocks are never changed in place, so an edit shares the blocks it did not touch and
  // rendering can tell them apart by identity.
  const copy = (doc) => doc.slice();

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
    d[p.b] = { ...block, content: merge([...l, ...inserted, ...r]) };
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
      return on ? { text: item.text, ...styles({ ...rest, [style]: true }) } : rest;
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

  // The selected part of the document, as a document.
  function fragment(doc, sel) {
    const [s, e] = order(sel);
    const out = [];
    for (let b = s.b; b <= e.b; b++) {
      const from = b === s.b ? s.o : 0;
      const to = b === e.b ? e.o : blockLen(doc[b]);
      const [, rest] = split(doc[b].content, from);
      out.push({ ...doc[b], content: merge(split(rest, to - from)[0]) });
    }
    return out;
  }

  // Inserts a document (pasted content) at the selection: its first block joins the text
  // before the caret, its last the text after.
  function insertDoc(doc, sel, frag) {
    ({ doc, sel } = deleteRange(doc, sel));
    const p = sel.focus;
    const block = doc[p.b];
    if (block.type === "code") return insertContent(doc, sel, [{ text: textOf(frag) }]);
    if (frag.length === 1 && (frag[0].type === "paragraph" || frag[0].type === block.type)) return insertContent(doc, sel, frag[0].content);
    const [l, r] = split(block.content, p.o);
    const fit = (into, content) => (into.type === "code" ? plain(content) : content);
    const first = !l.length && block.type === "paragraph" ? frag[0] : { ...block, content: merge([...l, ...fit(block, frag[0].content)]) };
    const lastFrag = frag[frag.length - 1];
    const last = { ...lastFrag, content: merge([...lastFrag.content, ...fit(lastFrag, r)]) };
    const blocks = frag.length === 1 ? [{ ...first, content: merge([...first.content, ...fit(first, r)]) }] : [first, ...frag.slice(1, -1), last];
    const d = copy(doc);
    d.splice(p.b, 1, ...blocks);
    return { doc: d, sel: at({ b: p.b + frag.length - 1, o: blockLen(lastFrag) + (frag.length === 1 ? l.reduce((n, i) => n + len(i), 0) : 0) }) };
  }

  // Pasted HTML as a document: inline styles, links, lists (nesting as indent), quotes and
  // code blocks; everything else is plain text. The HTML goes into a detached <template>,
  // so nothing in it runs or loads.
  // The text of preformatted HTML: block elements are lines, <br> breaks a line.
  function preText(node) {
    let out = "";
    for (const child of node.childNodes) {
      if (child.nodeType === 3) out += child.data;
      else if (child.nodeType === 1 && child.localName === "br") out += "\n";
      else if (child.nodeType === 1) {
        const block = /^(div|p|li|pre|tr|h[1-6])$/.test(child.localName);
        if (block && out && !out.endsWith("\n")) out += "\n";
        out += preText(child);
        if (block && !out.endsWith("\n")) out += "\n";
      }
    }
    return out;
  }

  function fromHtml(html) {
    const template = document.createElement("template");
    template.innerHTML = html;
    const blocks = [];
    let current = null;
    const open = (type, extra = {}) => {
      current = { type, content: [], ...extra };
      blocks.push(current);
      return current;
    };
    const SKIP = /^(script|style|head|title|meta|link|template|noscript)$/;
    const BLOCK = /^(p|div|h[1-6]|section|article|header|footer|main|aside|nav|tr|table|dl|dt|dd|figure)$/;
    const walk = (node, st, ctx) => {
      if (node.nodeType === 3) {
        const text = ctx.pre ? node.data : node.data.replace(/\s+/g, " ");
        if (!text || (!ctx.pre && text === " " && !current)) return;
        (current ?? open(ctx.quote ? "quote" : "paragraph")).content.push({ text, ...styles(st) });
        return;
      }
      if (node.nodeType !== 1) return;
      const tag = node.localName;
      if (SKIP.test(tag)) return;
      if (tag === "br") {
        (current ?? open(ctx.quote ? "quote" : "paragraph")).content.push({ text: "\n" });
        return;
      }
      if (tag === "pre") {
        open("code").content.push({ text: node.textContent.replace(/\n$/, "") });
        current = null;
        return;
      }
      const css = node.getAttribute?.("style") ?? "";
      // Code editors (VS Code) copy lines as divs under white-space: pre: a code block.
      if (/white-space\s*:\s*pre/.test(css)) {
        open("code").content.push({ text: preText(node).replace(/\n$/, "") });
        current = null;
        return;
      }
      const next = { ...st };
      if (/^(b|strong)$/.test(tag)) next.bold = true;
      if (/^(i|em)$/.test(tag)) next.italic = true;
      // Inline styles win over the tag (Google Docs wraps everything in <b style="font-weight:normal">).
      const weight = /font-weight\s*:\s*(\w+)/.exec(css)?.[1];
      if (weight) next.bold = weight === "bold" || weight === "bolder" || +weight >= 600;
      const fontStyle = /font-style\s*:\s*(\w+)/.exec(css)?.[1];
      if (fontStyle) next.italic = fontStyle === "italic" || fontStyle === "oblique";
      if (/^(s|del|strike)$/.test(tag) || /line-through/.test(css)) next.strike = true;
      if (tag === "code") next.code = true;
      if (tag === "a" && node.getAttribute("href")) next.link = node.getAttribute("href");
      let inner = ctx;
      if (tag === "ul" || tag === "ol") inner = { ...ctx, list: tag === "ol" ? "number" : "bullet", depth: (ctx.depth ?? -1) + 1 };
      if (tag === "blockquote") inner = { ...ctx, quote: true };
      if (tag === "li") open(ctx.list ?? "bullet", { indent: Math.min(4, ctx.depth ?? 0) });
      else if (BLOCK.test(tag) || tag === "blockquote" || tag === "ul" || tag === "ol") current = null;
      for (const child of node.childNodes) walk(child, next, inner);
      if (tag === "li" || BLOCK.test(tag) || tag === "blockquote") current = null;
    };
    for (const child of template.content.childNodes) walk(child, {}, {});
    for (const b of blocks) {
      if (b.type === "code") continue;
      b.content = merge(b.content);
      const first = b.content[0], last = b.content[b.content.length - 1];
      if (first && !isChip(first)) b.content[0] = { ...first, text: first.text.replace(/^ /, "") };
      if (last && !isChip(last)) b.content[b.content.length - 1] = { ...b.content[b.content.length - 1], text: b.content[b.content.length - 1].text.replace(/ $/, "") };
      b.content = merge(b.content);
    }
    const doc = normalize(blocks.filter((b) => b.type === "code" || b.content.length));
    return doc;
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
    if (item.preedit) {
      const preedit = make("span", "hc-preedit");
      preedit.append(item.text);
      return preedit;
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

  let lastCopy = null;
  const isOverlay = (el) => el.classList.contains("hc-caret") || el.classList.contains("hc-selection");

  class Composer extends globalThis.Element {
    __init() {
      if (this.__doc) return;
      this.__doc = normalize([]);
      this.__sel = at({ b: 0, o: 0 });
      this.__cache = new WeakMap();
      if (!this.hasAttribute("tabindex")) this.setAttribute("tabindex", "0");
      this.__caret = make("div", "hc-caret");
      this.__highlight = make("div", "hc-selection");
      this.append(this.__highlight, this.__caret);
      this.__render();
      this.__listen();
      this.__select(this.__sel);
    }
    get value() { return toValue(this.__doc); }
    set value(v) {
      // A composition in progress no longer has anywhere to go.
      if (this.__composing) this.__dropComposition = true;
      this.__preedit = null;
      this.__undo = [];
      this.__redo = [];
      this.__lastKind = null;
      this.__doc = normalize(v);
      const last = this.__doc.length - 1;
      this.__render();
      this.__select(at({ b: last, o: blockLen(this.__doc[last]) }));
    }
    get text() { return textOf(this.__doc); }
    __wantsPlaceholder() {
      const doc = this.__doc;
      return doc.length === 1 && doc[0].type === "paragraph" && !doc[0].content.length && !this.__preedit && !!this.placeholder;
    }
    // Called by the prelude when an attribute changes.
    __attributeChanged(name) {
      if (name === "placeholder") {
        this.__shown = null;
        this.__render();
      }
    }
    get markdown() { return toMarkdown(this.__doc); }
    get isEmpty() { return !this.text.trim() && !this.__doc.some((b) => b.content.some(isChip)); }
    get placeholder() { return this.getAttribute("placeholder") ?? ""; }
    set placeholder(v) { this.setAttribute("placeholder", String(v)); }
    get disabled() { return this.hasAttribute("disabled"); }
    set disabled(v) { if (v) this.setAttribute("disabled", ""); else this.removeAttribute("disabled"); }
    get tabIndex() { return +(this.getAttribute("tabindex") ?? 0); }
    get formats() {
      const f = this.__pending ?? stylesAt(this.__doc, this.__sel.focus);
      const block = this.__doc[this.__sel.focus.b].type;
      return { bold: !!f.bold, italic: !!f.italic, strike: !!f.strike, code: !!f.code, link: f.link ?? null, block };
    }
    __selectedText() { return textOf(fragment(this.__doc, this.__sel)); }

    // A model position as [text node, offset] in the rendered DOM.
    __toDom(pos) {
      const el = this.__blocks[pos.b];
      const items = this.__shown[pos.b].content;
      const kids = [...el.childNodes];
      const deep = (n) => { while (n && n.nodeType !== 3) n = n.firstChild; return n; };
      let acc = 0;
      for (let i = 0; i < kids.length; i++) {
        const item = items[i];
        const t = deep(kids[i]);
        if (!item) return [t, 0];
        const n = len(item);
        // At the end of a run ending in a line break, the caret is on the next line.
        const endsLine = !isChip(item) && item.text.endsWith("\n") && i + 1 < kids.length;
        if (pos.o < acc + n || (pos.o === acc + n && !endsLine)) {
          if (isChip(item)) return [t, pos.o === acc ? 0 : t.length];
          return [t, pos.o - acc];
        }
        acc += n;
      }
      const t = deep(kids[kids.length - 1]);
      return [t, t.length];
    }

    // A DOM position (from caretPositionFromPoint) as a model position, or null.
    __fromDom(node, offset) {
      let child = node, el = node.parentNode;
      while (el && !this.__blocks.includes(el)) {
        child = el;
        el = el.parentNode;
      }
      if (!el) return null;
      const b = this.__blocks.indexOf(el);
      const items = this.__shown[b].content;
      const k = [...el.childNodes].indexOf(child);
      let acc = 0;
      for (let i = 0; i < k && i < items.length; i++) acc += len(items[i]);
      const item = items[k];
      if (!item) return { b, o: acc };
      if (isChip(item)) return { b, o: acc + (offset > node.length / 2 ? 1 : 0) };
      return { b, o: acc + Math.min(offset, item.text.length) };
    }

    // A position at a line wrap can show at the end of the upper line (`up`) or the start
    // of the lower one.
    __hitAt(x, y) {
      const hit = document.caretPositionFromPoint(x, y);
      const pos = hit && this.contains(hit.offsetNode) && this.__fromDom(hit.offsetNode, hit.offset);
      return pos ? (hit.__upstream ? { ...pos, up: true } : pos) : null;
    }

    // The model position nearest a client point: the text under it, or else the nearest
    // block, with the point moved inside it.
    __posAt(x, y) {
      const pos = this.__hitAt(x, y);
      if (pos) return pos;
      let best = 0, distance = Infinity;
      this.__blocks.forEach((el, b) => {
        const r = el.getBoundingClientRect();
        const d = y < r.top ? r.top - y : y > r.bottom ? y - r.bottom : 0;
        if (d < distance) { distance = d; best = b; }
      });
      const r = this.__blocks[best].getBoundingClientRect();
      return this.__hitAt(Math.min(Math.max(x, r.left + 1), r.right - 1), Math.min(Math.max(y, r.top + 1), r.bottom - 1)) || { b: best, o: y > r.bottom ? blockLen(this.__doc[best]) : 0 };
    }

    __rangeRects(from, to) {
      const [a, ao] = this.__toDom(from);
      const [b, bo] = this.__toDom(to);
      const r = document.createRange();
      r.setStart(a, ao);
      r.setEnd(b, bo);
      r.__upstream = !!from.up && cmp(from, to) === 0;
      return r.getClientRects();
    }

    // Sets the selection, draws the caret and highlight, keeps the caret in view.
    __select(sel) {
      this.__sel = sel;
      this.__draw();
      this.__checkTrigger();
      const key = JSON.stringify(this.formats);
      if (key !== this.__formatsKey) {
        this.__formatsKey = key;
        this.dispatchEvent(new Event("formatchange"));
      }
    }

    __draw() {
      const host = this.getBoundingClientRect();
      const cs = getComputedStyle(this);
      const left = host.left + (parseFloat(cs.borderLeftWidth) || 0) - this.scrollLeft;
      const top = host.top + (parseFloat(cs.borderTopWidth) || 0) - this.scrollTop;
      const place = (el, r, width) => {
        el.style.left = r.left - left + "px";
        el.style.top = r.top - top + "px";
        el.style.width = (width ?? r.width) + "px";
        el.style.height = r.height + "px";
      };
      const sel = this.__sel;
      // While composing, the caret sits after the input method's text, so the window can
      // place the candidate list there. Hiding it keeps its rectangle (visibility, not
      // display), which the window reads.
      const end = this.__preedit ? { b: sel.focus.b, o: sel.focus.o + this.__preedit.length } : sel.focus;
      const caret = this.__rangeRects(end, end)[0];
      const focused = document.activeElement === this;
      this.__caret.style.display = caret && focused && collapsed(sel) ? "block" : "none";
      this.__caret.style.visibility = this.__caretOn !== false && !this.__preedit ? "visible" : "hidden";
      if (caret) place(this.__caret, caret, 2);
      const [s, e] = order(sel);
      const rects = [];
      for (let b = s.b; b <= e.b && !collapsed(sel); b++) {
        const from = { b, o: b === s.b ? s.o : 0 };
        const to = { b, o: b === e.b ? e.o : blockLen(this.__doc[b]) };
        rects.push(...(from.o === to.o ? this.__rangeRects(from, from).map((r) => ({ ...r, width: 4 })) : this.__rangeRects(from, to)));
      }
      this.__highlight.replaceChildren(...rects.map((r) => { const d = make("div"); place(d, r); return d; }));
      if (caret) {
        const y = caret.top - top, view = this.clientHeight;
        if (y < this.scrollTop) this.scrollTop = y;
        else if (y + caret.height > this.scrollTop + view) this.scrollTop = y + caret.height - view;
      }
    }

    // Applies an edit's result: remember the old state for undo, re-render, place the
    // caret, tell the page. Typing merges into one undo step until a pause of a second, a
    // caret move or another kind of change.
    __change({ doc, sel }, kind = "edit") {
      const now = performance.now();
      const merge = kind === "typing" && this.__lastKind === "typing" && now - this.__lastAt < 1000 && !this.__moved_;
      if (!merge) (this.__undo ??= []).push({ doc: this.__doc, sel: this.__sel });
      this.__redo = [];
      [this.__lastKind, this.__lastAt, this.__moved_] = [kind, now, false];
      this.__apply(doc, sel);
    }

    __apply(doc, sel) {
      this.__doc = doc;
      this.__pending = null;
      this.__render();
      this.__goalX = null;
      this.__select(sel);
      this.__moved_ = false;
      this.__blink();
      this.__inputs = (this.__inputs ?? 0) + 1;
      this.dispatchEvent(new Event("input", { bubbles: true }));
    }

    undo() {
      const last = this.__undo?.pop();
      if (!last) return;
      (this.__redo ??= []).push({ doc: this.__doc, sel: this.__sel });
      this.__lastKind = "undo";
      this.__apply(last.doc, last.sel);
    }

    redo() {
      const next = this.__redo?.pop();
      if (!next) return;
      this.__undo.push({ doc: this.__doc, sel: this.__sel });
      this.__lastKind = "undo";
      this.__apply(next.doc, next.sel);
    }

    // An autocomplete trigger: the caret is in a word that starts with one of `triggers` at a
    // block start or after whitespace. The page hears `trigger` when it starts, changes or
    // ends, and answers with complete().
    __trigger() {
      const sel = this.__sel;
      if (!collapsed(sel)) return null;
      const chars = this.getAttribute("triggers") ?? "@#:";
      const before = blockText(this.__doc[sel.focus.b]).slice(0, sel.focus.o);
      const m = /(^|\s)(\S)([^\s\uFFFC]*)$/u.exec(before);
      if (!m || !chars.includes(m[2]) || m[3].includes(m[2])) return null;
      return { char: m[2], query: m[3], start: { b: sel.focus.b, o: sel.focus.o - m[3].length - m[2].length } };
    }

    __checkTrigger() {
      const t = this.__trigger();
      const key = t ? t.char + t.query : "";
      if (key === (this.__triggerKey ?? "")) return;
      this.__triggerKey = key;
      const rect = t ? this.__caretRect() ?? null : null;
      this.dispatchEvent(new CustomEvent("trigger", { detail: t ? { char: t.char, query: t.query, rect } : { char: null, query: "", rect: null } }));
    }

    // Replaces the trigger word (or inserts at the caret) with a chip and a space, or text.
    complete(chipOrText) {
      const t = this.__trigger();
      const sel = t ? { anchor: t.start, focus: this.__sel.focus } : this.__sel;
      if (typeof chipOrText === "string") return this.__change(insertText(this.__doc, sel, chipOrText));
      const chipped = insertChip(this.__doc, sel, chipOrText);
      this.__change(insertText(chipped.doc, chipped.sel, " ", {}));
    }

    insertChip(chip) { this.__change(insertChip(this.__doc, this.__sel, chip)); }

    // macOS text services see the text as blocks joined by line breaks, a chip as one unit.
    __offsetOf(pos) {
      let n = 0;
      for (let b = 0; b < pos.b; b++) n += blockLen(this.__doc[b]) + 1;
      return n + pos.o;
    }
    __posOf(offset) {
      for (let b = 0; b < this.__doc.length; b++) {
        const n = blockLen(this.__doc[b]);
        if (offset <= n) return { b, o: offset };
        offset -= n + 1;
      }
      const last = this.__doc.length - 1;
      return { b: last, o: blockLen(this.__doc[last]) };
    }
    __textState() {
      if (this.disabled) return null;
      const [s, e] = order(this.__sel);
      return { text: this.__doc.map(blockText).join("\n"), start: this.__offsetOf(s), end: this.__offsetOf(e) };
    }
    __replaceText(start, end, text) {
      if (this.disabled) return;
      this.__change(insertText(this.__doc, { anchor: this.__posOf(start), focus: this.__posOf(end) }, text));
    }

    // Copy and cut put markdown text on the clipboard and keep the rich fragment here, so
    // pasting that text back into a composer keeps its formatting.
    __copy(cut) {
      if (collapsed(this.__sel)) return;
      const frag = fragment(this.__doc, this.__sel);
      lastCopy = { text: toMarkdown(frag), doc: frag };
      navigator.clipboard.writeText(lastCopy.text);
      if (cut) this.__change(deleteRange(this.__doc, this.__sel));
    }

    __paste(e) {
      if (e.defaultPrevented || this.disabled) return;
      e.preventDefault();
      const data = e.clipboardData;
      const text = data.getData("text/plain");
      const html = data.getData("text/html");
      const doc = this.__doc, sel = this.__sel;
      const block = doc[sel.focus.b];
      if (block.type === "code") return text && this.__change(insertText(doc, sel, text.replace(/\r\n?/g, "\n")));
      if (lastCopy && text === lastCopy.text) return this.__change(insertDoc(doc, sel, lastCopy.doc));
      if (/^https?:\/\/\S+$/.test(text.trim()) && !collapsed(sel)) return this.__change(setLink(doc, sel, text.trim()));
      if (html && block.type !== "code") {
        const frag = fromHtml(html);
        if (textOf(frag)) return this.__change(insertDoc(doc, sel, frag));
      }
      if (!text) return;
      if (isList(block.type) && text.includes("\n")) {
        const lines = text.replace(/\r/g, "").split("\n");
        return this.__change(insertDoc(doc, sel, lines.map((line) => ({ type: block.type, indent: block.indent ?? 0, content: line ? [{ text: line }] : [] }))));
      }
      this.__change(insertText(doc, sel, text.replace(/\r\n?/g, "\n")));
    }

    // Commands for the app's toolbar.
    toggle(style) {
      if (!INLINE.includes(style)) return;
      if (collapsed(this.__sel)) {
        const now = { ...this.formats };
        delete now.block;
        delete now.link;
        now[style] = !now[style];
        this.__pending = styles(now);
        this.__select(this.__sel);
        return;
      }
      this.__change(toggleStyle(this.__doc, this.__sel, style));
    }
    setBlock(type) { this.__change(setBlock(this.__doc, this.__sel, type)); }
    indent() { this.__change(indent(this.__doc, this.__sel, 1)); }
    outdent() { this.__change(indent(this.__doc, this.__sel, -1)); }
    link(url) { if (!collapsed(this.__sel)) this.__change(setLink(this.__doc, this.__sel, url)); }
    insertText(text) { this.__change(insertText(this.__doc, this.__sel, String(text), this.__pending ?? undefined)); }
    clear() {
      this.__undo = [];
      this.__redo = [];
      this.value = [];
    }

    // Markdown typed as you go: a closing *, _, ~ or ` styles the span it closes; "- ",
    // "* ", "1. " and "> " at a block start, and ``` , change the block. The literal text
    // stays one undo step back.
    __markdown(typed) {
      if (this.getAttribute("markdown") === "off") return;
      const doc = this.__doc, p = this.__sel.focus, block = doc[p.b];
      if (block.type === "code") return;
      const text = blockText(block).slice(0, p.o);
      const marks = { "*": "bold", _: "italic", "~": "strike", "`": "code" };
      const prefix = { "- ": "bullet", "* ": "bullet", "1. ": "number", "> ": "quote", "```": "code" };
      let result = null;
      if (prefix[text] && block.type === "paragraph" && text.endsWith(typed)) {
        const removed = deleteRange(doc, { anchor: { b: p.b, o: 0 }, focus: p });
        result = setBlock(removed.doc, at({ b: p.b, o: 0 }), prefix[text]);
      } else if (marks[typed] && stylesAt(doc, { b: p.b, o: p.o - 1 }).code !== true) {
        const close = p.o - 1;
        const open = text.lastIndexOf(typed, close - 1);
        const inner = text.slice(open + 1, close);
        const before = open > 0 ? text[open - 1] : " ";
        if (open >= 0 && inner && !/^\s|\s$/.test(inner) && !/[\p{L}\p{N}]/u.test(before) && !inner.includes(CHIP)) {
          let d = deleteRange(doc, { anchor: { b: p.b, o: close }, focus: p }).doc;
          d = deleteRange(d, { anchor: { b: p.b, o: open }, focus: { b: p.b, o: open + 1 } }).doc;
          const span = { anchor: { b: p.b, o: open }, focus: { b: p.b, o: close - 1 } };
          const styled = runsIn(d, span).every((r) => r[marks[typed]]) ? d : toggleStyle(d, span, marks[typed]).doc;
          result = { doc: styled, sel: at({ b: p.b, o: close - 1 }) };
          this.__change(result);
          const { [marks[typed]]: _, ...plainNext } = typingStyles(styled, { b: p.b, o: close - 1 });
          this.__pending = styles(plainNext);
          return;
        }
      }
      if (result) this.__change(result);
    }

    __submit() {
      this.dispatchEvent(new Event("submit", { cancelable: true }));
    }

    // The caret's rectangle, on its own line at a wrap.
    __caretRect(pos = this.__sel.focus) {
      return this.__rangeRects(pos, pos)[0];
    }

    // Where a key moves the caret: one of "char", "word", "line", "doc" in a direction.
    __moved(pos, dir, unit) {
      const doc = this.__doc;
      const text = blockText(doc[pos.b]);
      if (unit === "doc") return dir < 0 ? { b: 0, o: 0 } : { b: doc.length - 1, o: blockLen(doc[doc.length - 1]) };
      if (unit === "line") {
        const r = this.__caretRect(pos);
        const block = this.__blocks[pos.b].getBoundingClientRect();
        if (!r) return pos;
        const hit = this.__hitAt(dir < 0 ? block.left + 0.5 : block.right - 0.5, r.top + r.height / 2);
        return hit && hit.b === pos.b ? hit : { b: pos.b, o: dir < 0 ? 0 : text.length };
      }
      if (dir < 0 && pos.o === 0) return pos.b > 0 ? { b: pos.b - 1, o: blockLen(doc[pos.b - 1]) } : pos;
      if (dir > 0 && pos.o >= text.length) return pos.b + 1 < doc.length ? { b: pos.b + 1, o: 0 } : pos;
      if (unit === "word") return { b: pos.b, o: dir < 0 ? wordStart(text, pos.o) : wordEnd(text, pos.o) };
      return { b: pos.b, o: dir < 0 ? graphemeStart(text, pos.o) : graphemeEnd(text, pos.o) };
    }

    // Up and Down: the same x on the line above or below, or the start or end.
    __vertical(pos, dir) {
      const r = this.__caretRect(pos);
      if (!r) return pos;
      this.__goalX ??= r.left;
      const y = dir < 0 ? r.top - r.height / 2 : r.bottom + r.height / 2;
      const host = this.getBoundingClientRect();
      const blocks = this.__blocks;
      const first = blocks[0].getBoundingClientRect(), last = blocks[blocks.length - 1].getBoundingClientRect();
      if (y < first.top) return this.__moved(pos, -1, "doc");
      if (y > last.bottom) return this.__moved(pos, 1, "doc");
      return this.__posAt(Math.max(this.__goalX, host.left + 1), y) ?? pos;
    }

    __keydown(e) {
      // Keys that belong to an input method's composition, including the one confirming it.
      if (e.defaultPrevented || this.disabled || e.isComposing) return;
      const doc = this.__doc, sel = this.__sel, focus = sel.focus;
      const block = doc[focus.b];
      const meta = e.metaKey || e.ctrlKey;
      const handled = () => e.preventDefault();
      const select = (to, extend) => {
        const goal = this.__goalX;
        this.__pending = null;
        this.__select(extend ? { anchor: sel.anchor, focus: to } : at(to));
        this.__goalX = goal;
        this.__moved_ = true;
        this.__blink();
        handled();
      };
      const unit = meta ? "line" : e.altKey ? "word" : "char";
      switch (e.key) {
        case "ArrowLeft":
        case "ArrowRight": {
          const dir = e.key === "ArrowLeft" ? -1 : 1;
          this.__goalX = null;
          if (!e.shiftKey && !collapsed(sel) && unit === "char") return select(order(sel)[dir < 0 ? 0 : 1], false);
          return select(this.__moved(focus, dir, unit), e.shiftKey);
        }
        case "ArrowUp":
        case "ArrowDown": {
          const dir = e.key === "ArrowUp" ? -1 : 1;
          return select(meta ? this.__moved(focus, dir, "doc") : this.__vertical(focus, dir), e.shiftKey);
        }
        case "Home":
        case "End":
          this.__goalX = null;
          return select(this.__moved(focus, e.key === "Home" ? -1 : 1, "line"), e.shiftKey);
        case "Backspace":
        case "Delete": {
          handled();
          if (meta && collapsed(sel)) {
            const to = this.__moved(focus, e.key === "Backspace" ? -1 : 1, "line");
            return this.__change(deleteRange(doc, { anchor: focus, focus: to }));
          }
          const word = e.altKey ? "word" : "char";
          return this.__change(e.key === "Backspace" ? deleteBackward(doc, sel, word) : deleteForward(doc, sel, word));
        }
        case "Enter": {
          handled();
          if (meta) return this.__submit();
          if (e.shiftKey) {
            // Shift+Enter on an empty last line of a quote leaves the quote.
            const text = blockText(block);
            if (block.type === "quote" && collapsed(sel) && focus.o === text.length && text.endsWith("\n")) {
              const trimmed = deleteRange(doc, { anchor: { b: focus.b, o: focus.o - 1 }, focus });
              const d = trimmed.doc.slice();
              d.splice(focus.b + 1, 0, { type: "paragraph", content: [] });
              return this.__change({ doc: d, sel: at({ b: focus.b + 1, o: 0 }) });
            }
            return this.__change(insertLineBreak(doc, sel));
          }
          if (isList(block.type) || block.type === "code") return this.__change(splitBlock(doc, sel));
          return this.__submit();
        }
        case "Tab":
          if (!isList(block.type)) return;
          handled();
          return this.__change(indent(doc, sel, e.shiftKey ? -1 : 1));
      }
      // Shortcuts. Shifted digits may arrive as their symbols.
      const key = ({ "&": "7", "*": "8", "(": "9" })[e.key] ?? e.key.toLowerCase();
      if (meta) {
        const inline = !e.altKey && ({ b: !e.shiftKey && "bold", i: !e.shiftKey && "italic", x: e.shiftKey && "strike", c: e.shiftKey && "code" })[key];
        const blockType = e.shiftKey && (e.altKey ? key === "c" && "code" : ({ 7: "number", 8: "bullet", 9: "quote" })[key]);
        if (inline) return handled(), this.toggle(inline);
        if (blockType) return handled(), this.setBlock(blockType);
        if (key === "z") return handled(), e.shiftKey ? this.redo() : this.undo();
        if (key === "c" || key === "x") return handled(), this.__copy(key === "x");
      }
      if (meta && e.key === "a") {
        handled();
        const last = doc.length - 1;
        this.__goalX = null;
        return this.__select({ anchor: { b: 0, o: 0 }, focus: { b: last, o: blockLen(doc[last]) } });
      }
      if (!meta && e.__typed && e.key) {
        handled();
        this.__change(insertText(doc, sel, e.key, this.__pending ?? undefined), "typing");
        return this.__markdown(e.key);
      }
    }
    __blink() {
      clearTimeout(this.__blinkTimer);
      this.__caretOn = true;
      this.__draw();
      const tick = () => {
        if (document.activeElement !== this) return;
        this.__caretOn = !this.__caretOn;
        this.__caret.style.visibility = this.__caretOn && !this.__preedit ? "visible" : "hidden";
        this.__blinkTimer = setTimeout(tick, 530);
      };
      this.__blinkTimer = setTimeout(tick, 530);
    }

    __listen() {
      // After the page's own keydown listeners on the composer, which may take a key first.
      document.addEventListener("keydown", (e) => {
        if (e.target === this) this.__keydown(e);
      });
      document.addEventListener("paste", (e) => {
        if (e.target === this) this.__paste(e);
      });
      this.addEventListener("compositionstart", () => {
        this.__composing = true;
        this.__dropComposition = false;
      });
      this.addEventListener("compositionupdate", (e) => {
        if (this.disabled) return;
        // Still composing after value was set: this composition goes into the new value.
        this.__dropComposition = false;
        this.__preedit = e.data || null;
        this.__render();
        this.__draw();
      });
      this.addEventListener("compositionend", (e) => {
        const drop = this.__dropComposition || this.disabled;
        this.__composing = this.__dropComposition = false;
        this.__preedit = null;
        if (drop || !e.data) {
          this.__render();
          this.__draw();
        } else this.__change(insertText(this.__doc, this.__sel, e.data));
      });
      this.addEventListener("focus", () => this.__blink());
      this.addEventListener("blur", () => { clearTimeout(this.__blinkTimer); this.__draw(); });
      let lastDown = 0, lastX = 0, lastY = 0, clicks = 0, dragging = false;
      const move = (e) => {
        if (dragging) this.__select({ anchor: this.__sel.anchor, focus: this.__posAt(e.clientX, e.clientY) });
      };
      const up = () => {
        dragging = false;
        document.removeEventListener("pointermove", move);
        document.removeEventListener("pointerup", up);
      };
      // Blitz's default click handling would move focus off the composer.
      for (const type of ["pointerup", "mouseup", "click"]) this.addEventListener(type, (e) => e.preventDefault());
      this.addEventListener("pointerdown", (e) => {
        if (this.disabled) return;
        // The composer places the caret and keeps focus itself.
        e.preventDefault();
        const now = Date.now();
        clicks = now - lastDown < 400 && Math.abs(e.clientX - lastX) < 5 && Math.abs(e.clientY - lastY) < 5 ? clicks + 1 : 1;
        [lastDown, lastX, lastY] = [now, e.clientX, e.clientY];
        if (document.activeElement !== this) this.focus();
        const pos = this.__posAt(e.clientX, e.clientY);
        const text = blockText(this.__doc[pos.b]);
        const hit = document.caretPositionFromPoint(e.clientX, e.clientY);
        const chip = hit && hit.offsetNode.parentNode?.classList?.contains("hc-chip");
        if (clicks >= 3) this.__select({ anchor: { b: pos.b, o: 0 }, focus: { b: pos.b, o: text.length } });
        else if (clicks === 2) {
          const start = wordStart(text, wordEnd(text, pos.o));
          this.__select({ anchor: { b: pos.b, o: start }, focus: { b: pos.b, o: wordEnd(text, start) } });
        } else if (chip) {
          const start = this.__fromDom(hit.offsetNode, 0);
          this.__select({ anchor: start, focus: { b: start.b, o: start.o + 1 } });
        } else if (e.shiftKey) this.__select({ anchor: this.__sel.anchor, focus: pos });
        else this.__select(at(pos));
        this.__pending = null;
        this.__moved_ = true;
        this.__blink();
        if (clicks === 1 && !chip) {
          dragging = true;
          document.addEventListener("pointermove", move);
          document.addEventListener("pointerup", up);
        }
      });
    }
    set tabIndex(v) { this.setAttribute("tabindex", String(v)); }

    // Rebuilds the children from the document. A block whose content is unchanged keeps
    // its element, so only edited blocks are laid out again.
    __render() {
      const previous = this.__shown;
      const previousEls = this.__blocks ?? [];
      const nodes = [];
      this.__blocks = [];
      let group = null;
      // While an input method composes, its text shows at the caret without being part of
      // the document.
      this.__shown = this.__preedit ? insertContent(this.__doc, this.__sel, [{ text: this.__preedit, preedit: true }]).doc : this.__doc;
      const shown = this.__shown;
      // The same blocks in the same arrangement, some edited: swap only those elements.
      const sameShape = previous && previous.length === shown.length && this.__placeholderShown === this.__wantsPlaceholder() &&
        shown.every((b, i) => b.type === previous[i].type);
      if (sameShape) {
        shown.forEach((block, i) => {
          let el = previousEls[i];
          if (block !== previous[i]) {
            const fresh = this.__cache.get(block) ?? blockElement(block);
            el.replaceWith(fresh);
            el = fresh;
          }
          this.__cache.set(block, el);
          this.__blocks.push(el);
        });
        return;
      }
      for (const block of shown) {
        const el = this.__cache.get(block) ?? blockElement(block);
        this.__cache.set(block, el);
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
      this.__placeholderShown = this.__wantsPlaceholder();
      if (this.__placeholderShown) {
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
    splitBlock, toggleStyle, setLink, setBlock, indent, fragment, insertDoc, fromHtml,
  };
})();
