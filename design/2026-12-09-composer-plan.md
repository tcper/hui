# `<hui-composer>` Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Slack-style message composer element, `<hui-composer>`, built into hui.

**Architecture:** The document model, editing and rendering are JavaScript in a new
`src/composer.js`, evaluated after `src/prelude.js`. The composer renders its document as
ordinary DOM children and draws the caret and selection as DOM elements. Rust adds only
geometry (range rectangles, hit testing) as `Range.getClientRects()` and
`document.caretPositionFromPoint()`, plus window plumbing: key and input-method routing,
macOS text services, and pasteboard HTML.

**Tech Stack:** Rust (Blitz 0.3.0-beta.6, parley 0.13, GPUI 0.3.16, objc2 0.6), QuickJS
(rquickjs 0.15), JS in the prelude style (no modules, no build step).

**Spec:** `design/2026-12-09-composer.md`. Read it before any task. Section names below
refer to it.

## Global Constraints

- macOS only. JS runs in QuickJS (no JIT, no `Intl.Segmenter`).
- No new crates. `objc2-app-kit` may gain the `NSPasteboard` feature.
- Default `triggers` is `"@#:"`; list `indent` is 0 to 4; Code excludes other inline
  styles.
- Generated DOM uses classes prefixed `hc-` (`hc-block`, `hc-paragraph`, `hc-list`,
  `hc-chip`, `hc-chip-<kind>`, `hc-indent-<n>`, `hc-caret`, `hc-selection`); blocks use
  `white-space: pre-wrap`.
- A keystroke is handled and laid out under 16 ms for a 2,000-character message (release
  build, page with only the composer).
- Offsets exposed to JS are UTF-16 code units; a chip counts as one.
- Commits: author `Loki <tcper@163.com>`, message ends with
  `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`; run `cargo test` and
  `cargo clippy --all-targets` before each commit. Cargo is at
  `~/.rustup/toolchains/stable-aarch64-apple-darwin/bin`.

## Review Focus

1. Emoji made of several code points (👍🏽, 👨‍👩‍👧, flags): one arrow press, Backspace or
   Delete moves over or removes the whole emoji, never half of it. (Test in Task 5.)
2. Malformed `value` (missing `content`, unknown block type, `null`, a string): it is
   normalized to valid blocks and never throws or loses the text it can read. (Test in
   Task 3.)
3. A long word with no spaces that wraps: clicking at and arrowing across the wrap point
   puts the caret on the line the user aimed at. (Test in Task 4.)
4. Setting `value` or calling `clear()` while an input-method composition is in progress:
   the composition ends, and no preedit text leaks into the new value. (Test in Task 9.)
5. Pasting 5,000 lines of text, or HTML containing `<script>`, `<style>` and
   `onerror=`: it finishes within a second and nothing in it runs. (Test in Task 8.)

## File Structure

- Create `src/composer.js`: the model, edit functions, element, rendering, input. Exposes
  the pure functions as `globalThis.__hc` for tests.
- Create `src/dom/composer_tests.rs`: composer tests, a child module of `dom.rs`'s tests.
- Modify `src/dom.rs`: the geometry natives, loading `composer.js`, UA CSS for `hc-*`,
  `Page::paste` taking HTML, `Page::text_state` / `Page::replace_text` for text services.
- Modify `src/prelude.js`: minimal `Range` geometry, `caretPositionFromPoint`,
  `__textState`/`__replaceText` for `<input>`/`<textarea>`, `paste` with `text/html`.
- Modify `src/lib.rs`: route keys and input methods to a focused composer, answer text
  services, read pasteboard HTML.
- Modify `npm/hui-rs/client.d.ts`, `examples/chat/ui/*`, `src/lib.rs` (chat test),
  `.github/workflows/ci.yml`, `README.md`, `ROADMAP.md`, `docs/chat.png`.

---

### Task 1: Geometry: `Range.getClientRects()` and `caretPositionFromPoint`

**Files:**
- Modify: `src/dom.rs` (natives next to `"rect"`), `src/prelude.js`
- Test: `src/dom.rs` tests

**Interfaces:**
- Produces native `D.rangeRects(startNode: f64, startOffset: f64, endNode: f64, endOffset: f64) -> Vec<f64>`:
  flat `[x, y, w, h, ...]`, client coordinates, one rect per line covered; a collapsed
  range gives one caret rect of width 0 and the line's height. Offsets are UTF-16 within
  the text node. Nodes must share an inline root, otherwise `[]`.
- Produces native `D.caretAt(x: f64, y: f64) -> Vec<f64>`: `[textNodeId, offset]` nearest
  the point, or `[]`.
- Produces JS `document.createRange()` returning a `Range` with `setStart(node, offset)`,
  `setEnd(node, offset)`, `collapsed`, `startContainer`, `startOffset`, `endContainer`,
  `endOffset`, `getClientRects()` (array of DOMRect-like objects) and
  `getBoundingClientRect()`. Not live.
- Produces JS `document.caretPositionFromPoint(x, y)` → `{ offsetNode, offset }` or `null`.

- [ ] **Step 1: Write the failing tests**

`range_rects_cover_each_line_and_a_collapsed_range_is_a_caret`: a `<p style="width:120px;
font:16px/20px sans-serif;white-space:pre-wrap">` holding `hello <b>bold</b> world and
more words to wrap</p>`. Assert: `createRange` from text "hello " offset 0 to the last
text node's end gives 2 or more rects, each with height 20; the first rect's `y` equals
the `<p>`'s `top`; a collapsed range at offset 2 of "hello " gives one rect with `width`
0 and `x` greater than the `<p>`'s `left`.

`caret_position_from_point_finds_the_text_node_and_offset`: same `<p>`. Taking the rect of
the range (`bold` 1 to 1) and calling `caretPositionFromPoint(rect.x + 1, rect.y + 10)`
returns `offsetNode` equal to the text node inside `<b>` and `offset` 1. A point left of
the `<p>` on line 2 returns offset 0 of the first text node on line 2.

`range_rects_work_inside_a_scrolled_container`: the `<p>` inside a 60px-tall
`overflow:auto` div scrolled by 20; the collapsed rect's `y` is 20 less than unscrolled.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --lib -- range_rects caret_position`
Expected: FAIL (`createRange` is not a function).

- [ ] **Step 3: Implement the natives in `src/dom.rs`**

Map a text node offset to the inline root's layout text by walking the inline root's DOM
descendants in tree order, summing each text node's UTF-8 length, the way Blitz builds
the inline text (`<br>` counts as one `\n`). Debug-assert that the total equals
`TextLayout.text.len()`. Use parley's `Cursor::from_byte_index` and `Selection::geometry`
for rects and `Cursor::from_point` for hit testing. Convert from the inline root's
content box to client coordinates as `View::caret_bounds` does (`src/lib.rs:806`), including
`block_offset` and scroll offsets. Resolve layout first, as `"rect"` does.

- [ ] **Step 4: Implement `Range` and `caretPositionFromPoint` in `src/prelude.js`**

- [ ] **Step 5: Run the tests to see them pass**

Run: `cargo test --lib -- range_rects caret_position`
Expected: PASS. Then `cargo test` passes in full.

- [ ] **Step 6: Commit** ("Range.getClientRects and caretPositionFromPoint from layout")

---

### Task 2: The document model, edit functions and markdown

**Files:**
- Create: `src/composer.js` (model part)
- Modify: `src/dom.rs` (evaluate `composer.js` after the prelude with `include_str!`; add
  `#[cfg(test)] mod composer_tests;` inside the tests module)
- Create: `src/dom/composer_tests.rs`

**Interfaces:**
- Produces, on `globalThis.__hc` (pure, no DOM):
  - `normalize(value) -> Doc`. A `Doc` is an array of blocks, as in the spec's Value
    section. Adjacent text runs with the same styles are merged. Empty text runs are
    dropped. Every non-code block has `content` (possibly `[]`).
  - Position `{ b: blockIndex, o: offset }`; `Sel` `{ anchor: Pos, focus: Pos }`.
  - `insertText(doc, sel, text, styles) -> { doc, sel }`; `deleteRange(doc, sel)`;
    `deleteBackward(doc, sel, unit)` and `deleteForward(doc, sel, unit)` with
    `unit` = `"char" | "word"`; `splitBlock(doc, sel)`; `insertLineBreak(doc, sel)`;
    `toggleStyle(doc, sel, style)`; `setBlock(doc, sel, type)`;
    `indent(doc, sel, delta)`; `setLink(doc, sel, url)`; `insertChip(doc, sel, chip)`.
    Each returns `{ doc, sel }` and never mutates its inputs.
  - `stylesAt(doc, pos) -> { bold, italic, strike, code, link }`, `textOf(doc) -> string`,
    `toMarkdown(doc) -> string`.
  - `graphemeEnd(text, i) -> number` and `graphemeStart(text, i) -> number`: skip
    surrogate pairs, ZWJ sequences, variation selectors, skin-tone modifiers and
    regional-indicator pairs (enough for emoji; QuickJS has no `Intl.Segmenter`).
- Produces Rust test helpers in `composer_tests.rs`: `fn hc(page: &Page, call: &str) -> serde_json::Value`
  (evaluates `JSON.stringify(<call>)`), `fn page() -> Page` (empty page).

- [ ] **Step 1: Write the failing table tests**

One test per edit function family, each a table of `(doc, sel, args) -> (doc, sel)` written
as JSON literals. Cases the spec pins:
- `toggleStyle` bold over a whole run removes bold, over a mixed range sets it; `code`
  clears bold, italic and strike in its range.
- `splitBlock` in a bullet makes a new bullet with the same indent; on an empty bullet it
  turns that item into a paragraph.
- `deleteBackward` at the start of a bullet, quote or code block turns it into a paragraph;
  at the start of a paragraph it joins with the previous block.
- `deleteBackward` and `deleteForward` next to a chip remove the whole chip.
- `insertLineBreak` inserts `"\n"` into the text, in every block type.
- `deleteBackward` over `"a👨‍👩‍👧"` at offset 9 leaves `"a"`.
- `indent` clamps to 0 to 4.
- `toMarkdown`: bold `*x*`, italic `_x_`, strike `~x~`, code `` `x` ``, a code block in
  ```` ``` ````, quote lines prefixed `> ` (every line of a multi-line quote), bullets
  `- ` with two spaces per indent level, numbered `1. `, links `<url|text>`, chips as
  their `label`.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test --lib -- composer_tests::model`
Expected: FAIL (`__hc` undefined).

- [ ] **Step 3: Implement the model in `src/composer.js` and load it**

- [ ] **Step 4: Run the tests to see them pass**

- [ ] **Step 5: Commit** ("Composer: document model and edits")

---

### Task 3: The element: upgrade, rendering, `value`, `text`, `isEmpty`, `markdown`, placeholder

**Files:**
- Modify: `src/composer.js`, `src/prelude.js` (`wrap` upgrades `hui-composer` tags),
  `src/dom.rs` (UA CSS for `hui-composer` and `hc-*`)
- Test: `src/dom/composer_tests.rs`

**Interfaces:**
- Consumes `__hc.normalize`, `textOf` and `toMarkdown` (Task 2).
- Produces `class Composer extends Element` (an internal prototype swap in `wrap`, as
  `<select>` uses). Elements parsed from HTML are upgraded when the page is ready.
  `document.createElement("hui-composer")` is upgraded at once. It gets `tabindex="0"`
  unless it has one. Properties: `value` (get/set), `text`, `markdown`, `isEmpty`,
  `placeholder` (reflects the attribute), `disabled`. Internal state: `this.__doc`,
  `this.__sel`, and `this.__render(changedBlocks?)`, which rebuilds only those blocks'
  DOM.
- Rendering: each block becomes `<div class="hc-block hc-paragraph">`, and so on. A list
  is one `<ul class="hc-block hc-list">` or `<ol ...>` per run of consecutive items, with
  `<li class="hc-indent-N">` items. Consecutive quote blocks share one `<blockquote>`, and
  code is `<pre>`. Inline content uses `b`, `i`, `s`, `code`, `a`, and
  `span.hc-chip.hc-chip-<kind>[data-id]` (with `contenteditable="false"` for semantics
  only). An empty block holds a `​` so it has a line box. A placeholder shows through
  `:empty`-like CSS on `[data-empty]`.

- [ ] **Step 1: Write the failing tests**

`composer_renders_its_value_as_styled_dom`: set the spec's example value, then assert the
`innerHTML` of each block (exact strings) and that `value` reads back equal to the input.
`composer_normalizes_bad_values` (Review Focus 2): setting `null`, `"hi"`,
`[{type:"nope",content:[{text:"x"}]}]`, `[{type:"paragraph"}]` gives values
`[{type:"paragraph",content:[]}]`, `[...{text:"hi"}]`, `[...{text:"x"}]` (as a
paragraph), and `[{type:"paragraph",content:[]}]`. None of them throws or reports an error.
`composer_text_markdown_and_is_empty`: `text`, `markdown`, `isEmpty` for the example value
and for `[]`.
`composer_shows_its_placeholder_when_empty`: the placeholder text is drawn (a pseudo or
attribute-driven element is visible) only while `isEmpty`.
`composer_is_upgraded_when_created_from_script`: `document.createElement("hui-composer")`
appended to the body has a `value` property and `tabIndex` 0.

- [ ] **Step 2: Run them to see them fail**

- [ ] **Step 3: Implement**

- [ ] **Step 4: Run them to see them pass**

- [ ] **Step 5: Commit** ("Composer: the element and its rendering")

---

### Task 4: Caret, selection and the mouse

**Files:**
- Modify: `src/composer.js`, `src/dom.rs` (UA CSS for `.hc-caret`, `.hc-selection`)
- Test: `src/dom/composer_tests.rs`

**Interfaces:**
- Consumes `document.createRange`, `getClientRects` and `caretPositionFromPoint` (Task 1).
- Produces `this.__toDom(pos) -> [textNode, offset]` and
  `this.__fromDom(textNode, offset) -> pos`, the model–DOM mapping that later tasks use.
  Also `this.__select(sel)`, which sets the selection, redraws the caret and selection
  elements, fires `formatchange` when `formats` changes, and scrolls the caret into view
  inside the composer. And `composer.formats`, a getter returning
  `{ bold, italic, strike, code, link, block }`.
- The caret is a child `div.hc-caret` positioned from the collapsed range rect, toggled
  every 530 ms by `setTimeout` while focused. It is shown solid right after any input.
  The selection is `div.hc-selection > div` rects behind the text.

- [ ] **Step 1: Write the failing tests** (use `click_at`, a `double_click_at` helper, and
  pointer-drag events from `dom.rs` tests, made `pub(super)`)

`click_places_the_caret_and_draws_it`: click in the middle of "hello" → the `__sel` focus
is `{b:0,o:2}` or `{b:0,o:3}` (the nearer side). `.hc-caret`'s left is within 1px of the
collapsed range rect.
`drag_shift_click_double_and_triple_click_select`: assert the selected text for each.
`clicking_a_chip_selects_it_whole`.
`click_at_a_wrap_point_lands_on_the_aimed_line` (Review Focus 3): a 300-character word in
a 200px-wide composer. Clicking at the right end of line 1 gives an offset whose caret rect
is on line 1. Clicking at the left start of line 2 gives one on line 2.
`the_caret_scrolls_into_view_in_a_composer_at_max_height`.

- [ ] **Step 2: Run them to see them fail**

- [ ] **Step 3: Implement**

- [ ] **Step 4: Run them to see them pass**

- [ ] **Step 5: Commit** ("Composer: caret, selection and the mouse")

---

### Task 5: Keyboard: typing, deleting, moving, Enter, Tab; routing keys from the window

**Files:**
- Modify: `src/composer.js`, `src/lib.rs` (`editing_text` and `caret_bounds` treat a focused
  `hui-composer` as a text field; its caret bounds come from the `.hc-caret` element)
- Test: `src/dom/composer_tests.rs`

**Interfaces:**
- Consumes the edits (Task 2), `__select`, `__toDom` and `__fromDom` (Task 4).
- Produces the composer's `keydown` handling (`preventDefault` on keys it handles),
  `submit` (a cancelable `Event`), and `input` events.
- Movement: by grapheme (`graphemeStart/End`); by word (Option); by line end/start
  (Cmd+Left/Right, Home/End), found by stepping `caretPositionFromPoint` along the caret's
  line; by document (Cmd+Up/Down). Up/Down go by visual line, keeping a remembered x, via
  `caretPositionFromPoint(x, y ± lineHeight)`, moving to the previous or next block at the
  edges. Shift extends with any of these.

- [ ] **Step 1: Write the failing tests** (one per row of the spec's keys table, using a
  `shortcut(page, key, modifiers)` helper)

Pinned cases:
- Typing "héllo" gives the text "héllo".
- Enter in a paragraph fires `submit` and leaves the content unchanged. Cancelling `submit`
  does nothing else.
- Enter in a bullet adds an item. Enter on an empty bullet ends the list. Enter in a code
  block adds `\n`. Cmd+Enter in a bullet fires `submit`.
- Shift+Enter inserts `\n`. In a quote, Shift+Enter on an empty last line leaves the quote.
- Backspace at a bullet's start makes a paragraph, then a second Backspace joins.
- Tab and Shift+Tab in a bullet change its indent. Outside a list, Tab moves focus.
- Option+Left and Cmd+Left/Right move by word and by line; Shift extends.
- Up/Down across a wrapped paragraph keep the x within half a character.
- `emoji_are_one_character_for_arrows_and_deletion` (Review Focus 1): for `"a👍🏽b"`,
  `"a👨‍👩‍👧b"` and `"a🇯🇵b"`, Right from offset 1 lands after the emoji; Backspace there
  leaves `"ab"`; Delete at offset 1 leaves `"ab"`.
- With `disabled` set, typing, Backspace and paste change nothing, and the composer is not
  focusable by click or Tab.
- A Rust test that a focused composer makes `View::editing_text` true. Add a small
  `Page::focused_is_composer() -> bool` for this, and test through it.

- [ ] **Step 2: Run them to see them fail**

- [ ] **Step 3: Implement**

- [ ] **Step 4: Run them to see them pass**

- [ ] **Step 5: Commit** ("Composer: keyboard editing and movement")

---

### Task 6: Formatting commands, shortcuts, markdown typing and undo

**Files:**
- Modify: `src/composer.js`
- Test: `src/dom/composer_tests.rs`

**Interfaces:**
- Produces methods `toggle(style)`, `setBlock(type)`, `indent()`, `outdent()`, `link(url)`,
  `insertText(text)`, `clear()`, `undo()`, `redo()`. All fire `input`, and fire
  `formatchange` when formats change.
- The undo stack holds `{ doc, sel }` snapshots. Typing merges into one step until 1000 ms
  pass without typing (`performance.now()`), the caret jumps, or a format changes. A
  markdown conversion is its own step right after the typed character.

- [ ] **Step 1: Write the failing tests**

- Cmd+B, Cmd+I, Cmd+Shift+X and Cmd+Shift+C toggle the matching style on a selection; with
  a collapsed caret, the next typed text gets the style.
- Cmd+Shift+7, 8 and 9 and Cmd+Alt+Shift+C set the block type.
- Markdown: typing `*bold*` gives bold "bold" with no asterisks; `_it_`, `~s~` and `` `c` ``
  likewise. `- ` and `* ` at a block start make a bullet, `1. ` a numbered item, `> ` a
  quote, and ```` ``` ```` a code block. With `markdown="off"` nothing converts. Cmd+Z right
  after a conversion restores the literal `*bold*`.
- Undo: typing "abc", then Cmd+Z, gives empty. Typing "ab", a click elsewhere, then "c":
  Cmd+Z removes only "c". Cmd+Shift+Z redoes.
- `formats` and `formatchange` follow the caret into and out of bold text and a list.
- `link("https://x.dev")` on a selection makes it a link; `link(null)` removes it.

- [ ] **Step 2: Run them to see them fail**

- [ ] **Step 3: Implement**

- [ ] **Step 4: Run them to see them pass**

- [ ] **Step 5: Commit** ("Composer: formatting, markdown shortcuts and undo")

---

### Task 7: Chips and autocomplete triggers

**Files:**
- Modify: `src/composer.js`
- Test: `src/dom/composer_tests.rs`

**Interfaces:**
- Produces `insertChip(chip)` and `complete(chipOrText)`, plus the `trigger` event as a
  `CustomEvent` with `detail: { char, query, rect }`. `rect` is the caret rect in client
  coordinates. `detail.char` is `null` when the trigger ends.
- A trigger is active while the caret is collapsed inside a word that starts with one of
  the `triggers` characters, and that character is at a block start or after whitespace.
  The query is the text between the trigger character and the caret.

- [ ] **Step 1: Write the failing tests**

- Typing `hi @an` fires `trigger` with char `@` and query `an`. Typing a space ends it
  (`char: null`). Typing `a@b` (mid-word) fires nothing.
- A `keydown` listener the app adds for Enter can cancel it while a trigger is active; the
  composer then neither submits nor splits.
- `complete({kind:"user",id:"U1",label:"@ana"})` replaces `@an` with a chip followed by a
  space. `complete("😀")` replaces `:smi` with the text.
- Left/Right step over a chip in one press. Backspace after a chip removes it.
- The `value` round trip keeps the chip's `kind`, `id` and `label`.

- [ ] **Step 2: Run them to see them fail**

- [ ] **Step 3: Implement**

- [ ] **Step 4: Run them to see them pass**

- [ ] **Step 5: Commit** ("Composer: chips and autocomplete triggers")

---

### Task 8: Clipboard: copy, cut, paste of text and HTML, links

**Files:**
- Modify: `src/composer.js`; `src/prelude.js` (`__paste(text, html, types, datas)`, with
  `clipboardData.getData("text/html")`); `src/dom.rs` (`Page::paste(text, html: Option<String>, images)`);
  `src/lib.rs` (`View::paste` reads `public.html` from `NSPasteboard.generalPasteboard`;
  copy and cut write the composer's plain text); `Cargo.toml` (`objc2-app-kit` feature
  `NSPasteboard`)
- Test: `src/dom/composer_tests.rs`, and the existing clipboard test in `src/dom.rs`

**Interfaces:**
- Consumes `navigator.clipboard.writeText` (phase 7) for copy and cut. The composer handles
  Cmd+C and Cmd+X itself on `keydown`.
- Produces an internal last-copied fragment `{ text, doc }`. A paste whose plain text
  equals `text` inserts `doc`.
- HTML is parsed with a detached `<template>` (`innerHTML`), never inserted into the page,
  and mapped as the spec's Clipboard section lists. Everything else becomes plain text.

- [ ] **Step 1: Write the failing tests**

- Copying a bold word and a bullet puts `*word*\n- item` on the clipboard as plain text
  (checked through the shell's copy request), and pasting into another composer keeps bold
  and the bullet (the internal fragment).
- Pasting `<p>a <b>b</b> <a href="https://x.dev">c</a></p><ul><li>d<ul><li>e</li></ul></li></ul>`
  gives a paragraph with bold "b" and a link, then bullets "d" (indent 0) and "e"
  (indent 1).
- Pasting plain `"one\ntwo"` in a paragraph gives one block with `"one\ntwo"`; in a
  bullet, two bullets.
- Pasting `https://x.dev` with "c" selected makes "c" a link.
- A `paste` event the app cancels inserts nothing. A paste with files still inserts the
  text, and the files reach the app's listener.
- `pasting_huge_or_hostile_content_is_quick_and_inert` (Review Focus 5): 5,000 lines paste
  in under 1000 ms (release build only: use `#[cfg_attr(debug_assertions, ignore)]`).
  HTML with `<script>window.ran=1</script><img src=x onerror="window.ran=2"><style>*{color:red}</style>x`
  leaves `window.ran` undefined and inserts the text "x".

- [ ] **Step 2: Run them to see them fail**

- [ ] **Step 3: Implement**

- [ ] **Step 4: Run them to see them pass**

- [ ] **Step 5: Commit** ("Composer: clipboard with formatting")

---

### Task 9: Input methods and macOS text services

**Files:**
- Modify: `src/composer.js`; `src/prelude.js` (`__textState()` and
  `__replaceText(start, end, text)` for the focused `<input>`, `<textarea>` or composer);
  `src/dom.rs` (`Page::text_state() -> Option<(String, usize, usize)>`,
  `Page::replace_text(start: usize, end: usize, text: &str)`, both in UTF-16 units);
  `src/lib.rs` (`text_for_range`, `selected_text_range` and `replace_text_in_range` use
  them when a range is given)
- Test: `src/dom/composer_tests.rs`, `src/dom.rs` tests for inputs

**Interfaces:**
- Consumes the composition events from the prelude (phase 7).
- Produces the composer's preedit display: a `span.hc-preedit` (underlined) at the caret,
  outside `value`. A commit inserts the text as one undo step.

- [ ] **Step 1: Write the failing tests**

- Preedit "ni" shows "ni" underlined at the caret while `value` stays unchanged. Commit
  "你" inserts "你". Enter right after the commit does not submit.
- `ime_state_resets_when_value_is_set_mid_composition` (Review Focus 4): during a preedit,
  set `value`, then commit. The value equals the one that was set, plus nothing, and no
  `hc-preedit` remains.
- `text_services_read_and_replace_committed_text`, for a composer, an `<input>` and a
  `<textarea>`: `page.text_state()` gives the text and the selection. Calling
  `page.replace_text(1, 2, "é")` on "hello" gives "héllo", with the caret after "é",
  and Cmd+Z restores it (composer only).

- [ ] **Step 2: Run them to see them fail**

- [ ] **Step 3: Implement**

- [ ] **Step 4: Run them to see them pass**

- [ ] **Step 5: Commit** ("Composer: input methods and text services")

---

### Task 10: Frameworks, types and speed

**Files:**
- Modify: `npm/hui-rs/client.d.ts` (`HuiComposerElement`, the `HTMLElementTagNameMap` entry,
  and value types `ComposerBlock` and `ComposerInline`), `.github/workflows/ci.yml` (a
  release-mode step: `cargo test --release --lib -- composer_speed pasting_huge`)
- Test: `src/dom/composer_tests.rs`

- [ ] **Step 1: Write the failing tests**

- `composer_works_from_react_through_a_ref`: a page loading the React 18 UMD builds from
  `examples/frameworks/react`. It renders `<hui-composer ref=...>`, adds `submit` and
  `input` listeners in `useEffect`, and sets `value` through the ref. Typing, then Enter,
  updates React state with the submitted text.
- `composer_speed_keystroke_under_16ms` (`#[cfg_attr(debug_assertions, ignore)]`): a
  2,000-character value across 20 paragraphs. Average and max time of `page.handle(KeyDown)`
  plus `page.resolve()` over 50 keystrokes at the end: max under 16 ms.

- [ ] **Step 2: Run them to see them fail, then implement any fixes the speed test needs**

- [ ] **Step 3: Run them to see them pass**: `cargo test --release --lib -- composer_speed`

- [ ] **Step 4: Check the types**: `npx -y -p typescript tsc --noEmit -p npm/hui-rs` (add a
  minimal `tsconfig.json` there if none exists)

- [ ] **Step 5: Commit** ("Composer: TypeScript types, React test, speed test in CI")

---

### Task 11: The chat example moves to `<hui-composer>`; docs

**Files:**
- Modify: `examples/chat/ui/index.html`, `app.js` and `style.css`; `examples/chat/server.rs`
  (messages carry an optional `blocks` field, passed through); the chat test in
  `src/lib.rs`; `README.md` (changelog "Unreleased", web API list, example text);
  `ROADMAP.md` (phase 8 becomes the composer and is marked done with its result; a phase 9
  "contenteditable and web editors" gets the postponed items); `docs/chat.png` (re-render as
  before, with a formatted message and the mention list)

- [ ] **Step 1: Update the chat test**: the composer gets `hello *world* @ana` by typing
  (`*world*` converts; `@an` plus `complete` makes a chip), then Enter. The sent message
  renders `<b>world</b>` and a mention chip. The existing history, scroll, reply,
  unread and notification asserts stay.

- [ ] **Step 2: Run it to see it fail**

- [ ] **Step 3: Implement**: the composer with a toolbar (bold, italic, strike, code,
  link, bullet, number, quote, code block) whose pressed state follows `formatchange`; a
  mention list driven by `trigger` and `complete`; messages rendered from `blocks` (a
  `render(blocks)` function in `app.js`) with `text` as a fallback; image attachments as
  before.

- [ ] **Step 4: Run the full suite, clippy and the visual tests**

Run: `cargo test`, `cargo clippy --all-targets`, `cargo test --features screenshot --test visual`
Expected: all pass, visual numbers unchanged.

- [ ] **Step 5: Commit and push** ("Phase 8: <hui-composer>, and the chat example uses it"),
  then watch CI with `GH_CONFIG_DIR=~/.config/gh-tcper gh run watch`.
