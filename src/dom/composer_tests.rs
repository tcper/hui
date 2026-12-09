//! Tests for `<hui-composer>` (src/composer.js).

use super::tests::js;
use super::*;
use serde_json::{Value, json};

fn page() -> Page {
    Page::load("<body></body>", Files::Embedded(vec![]), "hui-test-composer").unwrap()
}

/// Evaluates a script expression and parses its JSON.
fn hc(page: &Page, expr: &str) -> Value {
    let out = js(page, &format!("JSON.stringify({expr})"));
    serde_json::from_str(&out).unwrap_or_else(|_| panic!("{expr} gave {out}"))
}

/// Runs an edit and returns `[doc, selection]` with the selection as `[[b, o], [b, o]]`.
fn edit(page: &Page, call: &str) -> Value {
    hc(page, &format!("(() => {{ const r = __hc.{call}; return [r.doc, [[r.sel.anchor.b, r.sel.anchor.o], [r.sel.focus.b, r.sel.focus.o]]]; }})()"))
}

fn p(content: Value) -> Value {
    json!({ "type": "paragraph", "content": content })
}

#[test]
fn model_normalizes_merges_runs_and_drops_empty_ones() {
    let page = page();
    assert_eq!(
        hc(&page, r#"__hc.normalize([{type:"paragraph",content:[{text:"a",bold:true},{text:"b",bold:true},{text:""},{text:"c",code:true,bold:true}]}])"#),
        json!([p(json!([{ "text": "ab", "bold": true }, { "text": "c", "code": true }]))])
    );
}

#[test]
fn model_toggle_style_sets_clears_and_code_excludes_others() {
    let page = page();
    let doc = r#"[{type:"paragraph",content:[{text:"ab",bold:true},{text:"cd"}]}]"#;
    let sel = |a: u32, b: u32| format!("{{anchor:{{b:0,o:{a}}},focus:{{b:0,o:{b}}}}}");
    assert_eq!(edit(&page, &format!("toggleStyle({doc}, {}, 'bold')", sel(0, 2)))[0], json!([p(json!([{ "text": "abcd" }]))]), "all bold: unbold");
    assert_eq!(edit(&page, &format!("toggleStyle({doc}, {}, 'bold')", sel(1, 3)))[0], json!([p(json!([{ "text": "abc", "bold": true }, { "text": "d" }]))]), "mixed: bold");
    assert_eq!(edit(&page, &format!("toggleStyle({doc}, {}, 'code')", sel(0, 4)))[0], json!([p(json!([{ "text": "abcd", "code": true }]))]), "code clears bold");
}

#[test]
fn model_splits_lists_and_backspace_unwraps_then_joins() {
    let page = page();
    let list = r#"[{type:"bullet",indent:1,content:[{text:"ab"}]}]"#;
    assert_eq!(
        edit(&page, &format!("splitBlock({list}, {{anchor:{{b:0,o:1}},focus:{{b:0,o:1}}}})")),
        json!([[{ "type": "bullet", "indent": 1, "content": [{ "text": "a" }] }, { "type": "bullet", "indent": 1, "content": [{ "text": "b" }] }], [[1, 0], [1, 0]]])
    );
    let empty = r#"[{type:"bullet",indent:0,content:[{text:"a"}]},{type:"bullet",indent:0,content:[]}]"#;
    assert_eq!(
        edit(&page, &format!("splitBlock({empty}, {{anchor:{{b:1,o:0}},focus:{{b:1,o:0}}}})"))[0],
        json!([{ "type": "bullet", "indent": 0, "content": [{ "text": "a" }] }, p(json!([]))]),
        "Enter on an empty item ends the list"
    );
    let two = r#"[{type:"paragraph",content:[{text:"a"}]},{type:"quote",content:[{text:"b"}]}]"#;
    let start = "{anchor:{b:1,o:0},focus:{b:1,o:0}}";
    let once = edit(&page, &format!("deleteBackward({two}, {start}, 'char')"));
    assert_eq!(once[0], json!([p(json!([{ "text": "a" }])), p(json!([{ "text": "b" }]))]), "first Backspace unwraps the quote");
    let twice = edit(&page, &format!("deleteBackward({}, {start}, 'char')", once[0]));
    assert_eq!(twice, json!([[p(json!([{ "text": "ab" }]))], [[0, 1], [0, 1]]]), "second Backspace joins");
}

#[test]
fn model_deletes_chips_and_emoji_whole() {
    let page = page();
    let chip = r#"[{type:"paragraph",content:[{text:"a"},{chip:{kind:"user",id:"U1",label:"@ana"}},{text:"b"}]}]"#;
    assert_eq!(edit(&page, &format!("deleteBackward({chip}, {{anchor:{{b:0,o:2}},focus:{{b:0,o:2}}}}, 'char')"))[0], json!([p(json!([{ "text": "ab" }]))]));
    assert_eq!(edit(&page, &format!("deleteForward({chip}, {{anchor:{{b:0,o:1}},focus:{{b:0,o:1}}}}, 'char')"))[0], json!([p(json!([{ "text": "ab" }]))]));
    for emoji in ["👨‍👩‍👧", "👍🏽", "🇯🇵", "❤️"] {
        let end = hc(&page, &format!("'a{emoji}'.length"));
        let out = edit(&page, &format!("deleteBackward([{{type:'paragraph',content:[{{text:'a{emoji}'}}]}}], {{anchor:{{b:0,o:{end}}},focus:{{b:0,o:{end}}}}}, 'char')"));
        assert_eq!(out[0], json!([p(json!([{ "text": "a" }]))]), "{emoji}");
        assert_eq!(hc(&page, &format!("__hc.graphemeEnd('a{emoji}b', 1) === 'a{emoji}'.length")), json!(true), "{emoji}");
    }
}

#[test]
fn model_line_breaks_indent_links_and_chips() {
    let page = page();
    let caret = "{anchor:{b:0,o:1},focus:{b:0,o:1}}";
    for block in ["paragraph", "quote", "code"] {
        let doc = format!("[{{type:'{block}',content:[{{text:'ab'}}]}}]");
        assert_eq!(edit(&page, &format!("insertLineBreak({doc}, {caret})"))[0][0]["content"], json!([{ "text": "a\nb" }]), "{block}");
    }
    let list = r#"[{type:"number",indent:4,content:[{text:"x"}]}]"#;
    assert_eq!(edit(&page, &format!("indent({list}, {caret}, 1)"))[0][0]["indent"], json!(4));
    assert_eq!(edit(&page, &format!("indent({list}, {caret}, -9)"))[0][0]["indent"], json!(0));
    let doc = r#"[{type:"paragraph",content:[{text:"abc"}]}]"#;
    assert_eq!(
        edit(&page, &format!("setLink({doc}, {{anchor:{{b:0,o:1}},focus:{{b:0,o:2}}}}, 'https://x.dev')"))[0],
        json!([p(json!([{ "text": "a" }, { "text": "b", "link": "https://x.dev" }, { "text": "c" }]))])
    );
    assert_eq!(
        edit(&page, &format!("insertChip({doc}, {caret}, {{kind:'user',id:'U1',label:'@ana'}})")),
        json!([[p(json!([{ "text": "a" }, { "chip": { "kind": "user", "id": "U1", "label": "@ana" } }, { "text": "bc" }]))], [[0, 2], [0, 2]]])
    );
}

#[test]
fn model_writes_slack_markdown() {
    let page = page();
    let doc = r#"[
        {type:"paragraph",content:[{text:"a",bold:true},{text:" "},{text:"b",italic:true},{text:" "},{text:"c",strike:true},{text:" "},{text:"d",code:true},{text:" "},{text:"e",link:"https://x.dev"},{text:" "},{chip:{kind:"user",id:"U1",label:"@ana"}}]},
        {type:"quote",content:[{text:"q1\nq2"}]},
        {type:"bullet",indent:0,content:[{text:"one"}]},
        {type:"bullet",indent:1,content:[{text:"two"}]},
        {type:"number",indent:0,content:[{text:"first"}]},
        {type:"number",indent:0,content:[{text:"second"}]},
        {type:"code",text:"let x = 1;"}
    ]"#;
    assert_eq!(
        hc(&page, &format!("__hc.toMarkdown(__hc.normalize({doc}))")),
        json!("*a* _b_ ~c~ `d` <https://x.dev|e> @ana\n> q1\n> q2\n- one\n  - two\n1. first\n2. second\n```\nlet x = 1;\n```")
    );
    assert_eq!(hc(&page, &format!("__hc.textOf(__hc.normalize({doc})).split('\\n')[0]")), json!("a b c d e @ana"));
}

fn composer_page(attrs: &str) -> Page {
    let html = format!(r#"<style>body {{ margin: 0 }} hui-composer {{ width: 400px }}</style><hui-composer id="c" {attrs}></hui-composer><script>window.c = document.getElementById("c");</script>"#);
    let mut page = Page::load(&html, Files::Embedded(vec![]), "hui-test-composer").unwrap();
    page.resolve();
    page
}

const EXAMPLE: &str = r#"[
    { type: "paragraph", content: [
        { text: "Pushed the " }, { text: "scroll fix", bold: true }, { text: " to " }, { text: "main", code: true }, { text: ", " },
        { chip: { kind: "user", id: "U12", label: "@ana" } }, { text: " docs", link: "https://example.com/docs" } ] },
    { type: "bullet", indent: 0, content: [{ text: "first" }] },
    { type: "number", indent: 1, content: [{ text: "nested" }] },
    { type: "quote", content: [{ text: "said" }] },
    { type: "code", text: "let x = 1;" }
]"#;

#[test]
fn composer_renders_its_value_as_styled_dom() {
    let mut page = composer_page("");
    page.eval("set", &format!("c.value = {EXAMPLE};"));
    assert_eq!(
        hc(&page, "[...c.querySelectorAll('.hc-block')].map((e) => e.outerHTML)"),
        json!([
            r#"<div class="hc-block hc-paragraph">Pushed the <b>scroll fix</b> to <code>main</code>, <span class="hc-chip hc-chip-user" data-id="U12" contenteditable="false">@ana</span><a href="https://example.com/docs"> docs</a></div>"#,
            r#"<li class="hc-block hc-indent-0">first</li>"#,
            r#"<li class="hc-block hc-indent-1">nested</li>"#,
            r#"<div class="hc-block">said</div>"#,
            r#"<pre class="hc-block hc-code">let x = 1;</pre>"#,
        ])
    );
    assert_eq!(hc(&page, "[...c.children].map((e) => e.localName + '.' + e.className).filter((s) => !s.includes('hc-caret') && !s.includes('hc-selection'))"),
        json!(["div.hc-block hc-paragraph", "ul.hc-list", "ol.hc-list", "blockquote.hc-quote", "pre.hc-block hc-code"]));
    let expected: Value = hc(&page, &format!("__hc.toValue(__hc.normalize({EXAMPLE}))"));
    assert_eq!(hc(&page, "c.value"), expected, "value reads back what was set");
    assert!(page.errors.is_empty(), "{:?}", page.errors);
}

#[test]
fn composer_normalizes_bad_values() {
    let mut page = composer_page("");
    let empty = json!([p(json!([]))]);
    for (input, want) in [
        ("null", empty.clone()),
        ("'hi'", json!([p(json!([{ "text": "hi" }]))])),
        (r#"[{type:"nope",content:[{text:"x"}]}]"#, json!([p(json!([{ "text": "x" }]))])),
        (r#"[{type:"paragraph"}]"#, empty.clone()),
        ("[{type:'bullet',indent:9,content:[{text:'x'},{bad:1},null]}]", json!([{ "type": "bullet", "indent": 4, "content": [{ "text": "x" }] }])),
    ] {
        page.eval("set", &format!("c.value = {input};"));
        assert_eq!(hc(&page, "c.value"), want, "{input}");
    }
    assert!(page.errors.is_empty(), "{:?}", page.errors);
}

#[test]
fn composer_text_markdown_and_is_empty() {
    let mut page = composer_page("");
    assert_eq!(hc(&page, "[c.isEmpty, c.text, c.markdown]"), json!([true, "", ""]));
    page.eval("set", &format!("c.value = {EXAMPLE};"));
    assert_eq!(hc(&page, "c.isEmpty"), json!(false));
    assert_eq!(hc(&page, "c.text.split('\\n')[0]"), json!("Pushed the scroll fix to main, @ana docs"));
    assert_eq!(hc(&page, "c.markdown.split('\\n')[0]"), json!("Pushed the *scroll fix* to `main`, @ana<https://example.com/docs| docs>"));
    page.eval("set", "c.value = [{type:'paragraph',content:[{text:'  \\n '}]}];");
    assert_eq!(hc(&page, "c.isEmpty"), json!(true), "whitespace alone is empty");
}

#[test]
fn composer_shows_its_placeholder_when_empty() {
    let mut page = composer_page(r#"placeholder="Message #general""#);
    let shown = "(() => { const p = c.querySelector('.hc-placeholder'); return p ? p.textContent : null; })()";
    assert_eq!(hc(&page, shown), json!("Message #general"));
    assert_eq!(hc(&page, "c.placeholder"), json!("Message #general"));
    page.eval("set", "c.value = 'x';");
    assert_eq!(hc(&page, shown), Value::Null);
    page.eval("set", "c.value = []; c.placeholder = 'Reply';");
    assert_eq!(hc(&page, shown), json!("Reply"));
}

#[test]
fn composer_is_upgraded_when_created_from_script() {
    let mut page = page();
    page.eval("make", "window.made = document.createElement('hui-composer'); document.body.append(made);");
    assert_eq!(hc(&page, "[Array.isArray(made.value), made.tabIndex, made.getAttribute('tabindex')]"), json!([true, 0, "0"]));
    let mut parsed = composer_page(r#"tabindex="3""#);
    parsed.resolve();
    assert_eq!(hc(&parsed, "[Array.isArray(c.value), c.getAttribute('tabindex')]"), json!([true, "3"]), "keeps its own tabindex");
}

fn pointer(page: &mut Page, x: f32, y: f32, kind: &str, shift: bool) {
    use blitz_traits::events::{BlitzPointerEvent, BlitzPointerId, MouseEventButton, MouseEventButtons, PointerCoords, PointerDetails};
    let buttons = if kind == "up" { MouseEventButtons::None } else { MouseEventButtons::Primary };
    let mut mods = keyboard_types::Modifiers::empty();
    if shift {
        mods |= keyboard_types::Modifiers::SHIFT;
    }
    let ev = BlitzPointerEvent {
        id: BlitzPointerId::MOUSE,
        is_primary: true,
        coords: PointerCoords { page_x: x, page_y: y, screen_x: x, screen_y: y, client_x: x, client_y: y },
        button: MouseEventButton::Main,
        buttons,
        mods,
        details: PointerDetails::default(),
        element: Default::default(),
        active_pointers: Default::default(),
    };
    page.handle(match kind {
        "down" => UiEvent::PointerDown(ev),
        "move" => UiEvent::PointerMove(ev),
        _ => UiEvent::PointerUp(ev),
    });
    page.resolve();
}

fn click(page: &mut Page, x: f32, y: f32, shift: bool) {
    pointer(page, x, y, "down", shift);
    pointer(page, x, y, "up", shift);
}

/// The client point of the caret position `o` in block `b`: [x, y in the middle of the line].
fn point(page: &Page, b: u32, o: u32) -> (f32, f32) {
    let r = hc(page, &format!("(() => {{ const [n, off] = c.__toDom({{b:{b},o:{o}}}); const r = document.createRange(); r.setStart(n, off); r.setEnd(n, off); const x = r.getBoundingClientRect(); return [x.x, x.y + x.height / 2]; }})()"));
    (r[0].as_f64().unwrap() as f32, r[1].as_f64().unwrap() as f32)
}

fn sel(page: &Page) -> Value {
    hc(page, "[[c.__sel.anchor.b, c.__sel.anchor.o], [c.__sel.focus.b, c.__sel.focus.o]]")
}

#[test]
fn click_places_the_caret_and_draws_it() {
    let mut page = composer_page("");
    page.eval("set", "c.value = 'hello world';");
    page.resolve();
    let (x, y) = point(&page, 0, 2);
    click(&mut page, x + 0.5, y, false);
    assert_eq!(sel(&page), json!([[0, 2], [0, 2]]));
    assert_eq!(hc(&page, "document.activeElement === c"), json!(true));
    let caret = hc(&page, "(() => { const k = c.querySelector('.hc-caret').getBoundingClientRect(); return [k.left, k.height > 10]; })()");
    assert!((caret[0].as_f64().unwrap() as f32 - x).abs() <= 1.0, "{caret} vs {x}");
    assert_eq!(caret[1], json!(true));
}

#[test]
fn drag_shift_click_double_and_triple_click_select() {
    let mut page = composer_page("");
    page.eval("set", "c.value = [{type:'paragraph',content:[{text:'one two three'}]},{type:'paragraph',content:[{text:'four'}]}];");
    page.resolve();
    let (x0, y0) = point(&page, 0, 0);
    let (x7, _) = point(&page, 0, 7);
    pointer(&mut page, x0 + 0.5, y0, "down", false);
    pointer(&mut page, x7 + 0.5, y0, "move", false);
    pointer(&mut page, x7 + 0.5, y0, "up", false);
    assert_eq!(hc(&page, "c.__selectedText()"), json!("one two"), "drag");
    let (x3, _) = point(&page, 0, 3);
    click(&mut page, x0 + 0.5, y0, false);
    click(&mut page, x3 + 0.5, y0, true);
    assert_eq!(hc(&page, "c.__selectedText()"), json!("one"), "shift-click");
    let (x5, _) = point(&page, 0, 5);
    click(&mut page, x5, y0, false);
    click(&mut page, x5, y0, false);
    assert_eq!(hc(&page, "c.__selectedText()"), json!("two"), "double-click");
    click(&mut page, x5, y0, false);
    assert_eq!(hc(&page, "c.__selectedText()"), json!("one two three"), "triple-click");
    let (_, y1) = point(&page, 1, 0);
    pointer(&mut page, x0 + 0.5, y0, "down", false);
    pointer(&mut page, x0 + 200.0, y1, "move", false);
    pointer(&mut page, x0 + 200.0, y1, "up", false);
    assert_eq!(hc(&page, "c.__selectedText()"), json!("one two three\nfour"), "drag across blocks");
    assert!(hc(&page, "c.querySelectorAll('.hc-selection > div').length").as_u64().unwrap() >= 2);
}

#[test]
fn clicking_a_chip_selects_it_whole() {
    let mut page = composer_page("");
    page.eval("set", "c.value = [{type:'paragraph',content:[{text:'a '},{chip:{kind:'user',id:'U1',label:'@ana'}},{text:' b'}]}];");
    page.resolve();
    let (x, y) = hc(&page, "(() => { const r = c.querySelector('.hc-chip').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()")
        .as_array()
        .map(|a| (a[0].as_f64().unwrap() as f32, a[1].as_f64().unwrap() as f32))
        .unwrap();
    click(&mut page, x, y, false);
    assert_eq!(sel(&page), json!([[0, 2], [0, 3]]));
}

#[test]
fn click_at_a_wrap_point_lands_on_the_aimed_line() {
    let mut page = composer_page(r#"style="width: 200px""#);
    page.eval("set", "c.value = 'x'.repeat(300); c.scrollTop = 0;");
    page.resolve();
    let lines = hc(&page, "(() => { const [n] = c.__toDom({b:0,o:0}); const r = document.createRange(); r.setStart(n, 0); r.setEnd(n, 300); return r.getClientRects().map((q) => [q.x, q.y, q.width, q.height]); })()");
    let line = |i: usize| lines[i].as_array().unwrap().iter().map(|v| v.as_f64().unwrap() as f32).collect::<Vec<_>>();
    let (l1, l2) = (line(0), line(1));
    let caret_y = |page: &Page| hc(page, "c.querySelector('.hc-caret').getBoundingClientRect().y").as_f64().unwrap() as f32;
    click(&mut page, l1[0] + l1[2] - 1.0, l1[1] + l1[3] / 2.0, false);
    assert_eq!(caret_y(&page), l1[1], "the end of line 1");
    click(&mut page, l2[0] + 1.0, l2[1] + l2[3] / 2.0, false);
    assert_eq!(caret_y(&page), l2[1], "the start of line 2");
}

#[test]
fn the_caret_scrolls_into_view_in_a_composer_at_max_height() {
    let mut page = composer_page(r#"style="max-height: 60px""#);
    page.eval("focus", "c.focus(); c.value = Array.from({ length: 20 }, (_, i) => ({ type: 'paragraph', content: [{ text: 'line ' + i }] }));");
    page.resolve();
    assert!(hc(&page, "c.scrollTop").as_f64().unwrap() > 0.0);
    assert_eq!(hc(&page, "(() => { const k = c.querySelector('.hc-caret').getBoundingClientRect(), r = c.getBoundingClientRect(); return k.top >= r.top && k.bottom <= r.bottom; })()"), json!(true));
}

fn press(page: &mut Page, key: keyboard_types::Key, mods: keyboard_types::Modifiers) {
    use blitz_traits::events::{BlitzKeyEvent, KeyState};
    let text = match &key {
        keyboard_types::Key::Character(c) if !mods.intersects(keyboard_types::Modifiers::META | keyboard_types::Modifiers::CONTROL) => Some(c.clone()),
        _ => None,
    };
    for state in [KeyState::Pressed, KeyState::Released] {
        let ev = BlitzKeyEvent {
            key: key.clone(),
            code: keyboard_types::Code::Unidentified,
            modifiers: mods,
            location: keyboard_types::Location::Standard,
            is_auto_repeating: false,
            is_composing: false,
            state,
            text: text.clone().map(Into::into),
        };
        page.handle(if state == KeyState::Pressed { UiEvent::KeyDown(ev) } else { UiEvent::KeyUp(ev) });
    }
    page.resolve();
}

fn named(page: &mut Page, key: keyboard_types::NamedKey, mods: keyboard_types::Modifiers) {
    press(page, keyboard_types::Key::Named(key), mods);
}

fn type_text(page: &mut Page, text: &str) {
    for c in text.chars() {
        press(page, keyboard_types::Key::Character(c.to_string()), keyboard_types::Modifiers::empty());
    }
}

/// A focused composer holding `value`, with the caret at block `b`, offset `o`.
fn focused(value: &str, b: u32, o: u32) -> Page {
    let mut page = composer_page("");
    page.eval("set", &format!("c.value = {value}; c.focus(); c.__select({{anchor:{{b:{b},o:{o}}},focus:{{b:{b},o:{o}}}}});"));
    page.resolve();
    page
}

use keyboard_types::{Modifiers as M, NamedKey as K};

#[test]
fn typing_inserts_text_at_the_caret() {
    let mut page = focused("'hd'", 0, 1);
    type_text(&mut page, "éllo worl");
    assert_eq!(hc(&page, "c.text"), json!("héllo world"));
    assert_eq!(sel(&page), json!([[0, 10], [0, 10]]));
    assert_eq!(hc(&page, "c.__inputs"), json!(9), "one input event per keystroke");
}

#[test]
fn enter_submits_in_a_paragraph_and_the_app_can_cancel_it() {
    let mut page = focused("'hi'", 0, 2);
    page.eval("listen", "window.sent = []; c.addEventListener('submit', (e) => { sent.push(c.text); if (sent.length === 2) e.preventDefault(); });");
    named(&mut page, K::Enter, M::empty());
    assert_eq!(hc(&page, "[sent, c.text]"), json!([["hi"], "hi"]), "Enter submits and leaves the content to the app");
    named(&mut page, K::Enter, M::empty());
    assert_eq!(hc(&page, "[sent.length, c.value.length]"), json!([2, 1]), "a cancelled submit does nothing else");
}

#[test]
fn enter_in_lists_and_code_blocks_and_cmd_enter_anywhere() {
    let mut page = focused("[{type:'bullet',indent:0,content:[{text:'a'}]}]", 0, 1);
    page.eval("listen", "window.sent = 0; c.addEventListener('submit', () => sent++);");
    named(&mut page, K::Enter, M::empty());
    assert_eq!(hc(&page, "c.value.map((b) => b.type)"), json!(["bullet", "bullet"]), "a new item");
    named(&mut page, K::Enter, M::empty());
    assert_eq!(hc(&page, "c.value.map((b) => b.type)"), json!(["bullet", "paragraph"]), "Enter on an empty item ends the list");
    named(&mut page, K::Enter, M::META);
    assert_eq!(hc(&page, "sent"), json!(1), "Cmd+Enter submits");
    let mut code = focused("[{type:'code',text:'x'}]", 0, 1);
    named(&mut code, K::Enter, M::empty());
    assert_eq!(hc(&code, "c.value"), json!([{ "type": "code", "text": "x\n" }]));
    named(&mut code, K::Enter, M::META);
    assert_eq!(hc(&code, "c.value[0].text"), json!("x\n"), "Cmd+Enter in code submits instead of adding a line");
}

#[test]
fn shift_enter_adds_a_line_and_leaves_a_quote_from_an_empty_last_line() {
    let mut page = focused("'ab'", 0, 1);
    named(&mut page, K::Enter, M::SHIFT);
    assert_eq!(hc(&page, "c.text"), json!("a\nb"));
    let mut quote = focused("[{type:'quote',content:[{text:'q'}]}]", 0, 1);
    named(&mut quote, K::Enter, M::SHIFT);
    named(&mut quote, K::Enter, M::SHIFT);
    assert_eq!(hc(&quote, "c.value"), json!([{ "type": "quote", "content": [{ "text": "q" }] }, p(json!([]))]));
    assert_eq!(sel(&quote), json!([[1, 0], [1, 0]]));
}

#[test]
fn backspace_at_a_list_start_unwraps_then_joins() {
    let mut page = focused("[{type:'paragraph',content:[{text:'a'}]},{type:'bullet',indent:0,content:[{text:'b'}]}]", 1, 0);
    named(&mut page, K::Backspace, M::empty());
    assert_eq!(hc(&page, "c.value.map((b) => b.type)"), json!(["paragraph", "paragraph"]));
    named(&mut page, K::Backspace, M::empty());
    assert_eq!(hc(&page, "c.value"), json!([p(json!([{ "text": "ab" }]))]));
    named(&mut page, K::Backspace, M::ALT);
    assert_eq!(hc(&page, "c.text"), json!("b"), "Option+Backspace deletes a word");
}

#[test]
fn tab_indents_list_items_and_otherwise_moves_focus() {
    let mut page = focused("[{type:'bullet',indent:0,content:[{text:'a'}]}]", 0, 1);
    named(&mut page, K::Tab, M::empty());
    named(&mut page, K::Tab, M::empty());
    assert_eq!(hc(&page, "c.value[0].indent"), json!(2));
    named(&mut page, K::Tab, M::SHIFT);
    assert_eq!(hc(&page, "c.value[0].indent"), json!(1));
    let mut para = composer_page("");
    para.eval("add", "document.body.append(Object.assign(document.createElement('input'), { id: 'next' })); c.focus();");
    para.resolve();
    named(&mut para, K::Tab, M::empty());
    assert_eq!(hc(&para, "document.activeElement.id"), json!("next"));
}

#[test]
fn option_and_cmd_arrows_move_by_word_and_line_and_shift_extends() {
    let mut page = focused("'one two three'", 0, 13);
    named(&mut page, K::ArrowLeft, M::ALT);
    assert_eq!(sel(&page), json!([[0, 8], [0, 8]]));
    named(&mut page, K::ArrowLeft, M::ALT | M::SHIFT);
    assert_eq!(sel(&page), json!([[0, 8], [0, 4]]));
    named(&mut page, K::ArrowRight, M::empty());
    assert_eq!(sel(&page), json!([[0, 8], [0, 8]]), "an arrow collapses a selection to its end");
    named(&mut page, K::ArrowLeft, M::META);
    assert_eq!(sel(&page), json!([[0, 0], [0, 0]]));
    named(&mut page, K::ArrowRight, M::META | M::SHIFT);
    assert_eq!(hc(&page, "c.__selectedText()"), json!("one two three"));
    named(&mut page, K::ArrowDown, M::META);
    named(&mut page, K::ArrowLeft, M::empty());
    assert_eq!(sel(&page), json!([[0, 12], [0, 12]]));
    press(&mut page, keyboard_types::Key::Character("a".into()), M::META);
    assert_eq!(hc(&page, "c.__selectedText()"), json!("one two three"), "Cmd+A");
}

#[test]
fn up_and_down_move_by_visual_line_keeping_the_column() {
    let mut page = composer_page(r#"style="width: 200px""#);
    page.eval("set", "c.value = [{type:'paragraph',content:[{text:'abcdefghij '.repeat(8)}]},{type:'paragraph',content:[{text:'last'}]}]; c.scrollTop = 0; c.focus();");
    page.resolve();
    let (x, y) = point(&page, 0, 3);
    click(&mut page, x + 0.5, y, false);
    named(&mut page, K::ArrowDown, M::empty());
    let caret = |page: &Page| hc(page, "(() => { const k = c.querySelector('.hc-caret').getBoundingClientRect(); return [k.x, k.y]; })()");
    let down = caret(&page);
    assert!((down[0].as_f64().unwrap() as f32 - x).abs() < 5.0, "{down} keeps x {x}");
    assert!(down[1].as_f64().unwrap() as f32 > y, "moved down");
    named(&mut page, K::ArrowUp, M::empty());
    assert_eq!(sel(&page), json!([[0, 3], [0, 3]]), "back to the same column");
    named(&mut page, K::ArrowUp, M::empty());
    assert_eq!(sel(&page), json!([[0, 0], [0, 0]]), "Up on the first line goes to the start");
    named(&mut page, K::ArrowDown, M::META);
    assert_eq!(sel(&page), json!([[1, 4], [1, 4]]), "Cmd+Down goes to the end");
}

#[test]
fn emoji_are_one_character_for_arrows_and_deletion() {
    for emoji in ["👍🏽", "👨‍👩‍👧", "🇯🇵"] {
        let mut page = focused(&format!("'a{emoji}b'"), 0, 1);
        named(&mut page, K::ArrowRight, M::empty());
        let after = hc(&page, &format!("'a{emoji}'.length"));
        assert_eq!(sel(&page), json!([[0, after], [0, after]]), "{emoji}");
        named(&mut page, K::Backspace, M::empty());
        assert_eq!(hc(&page, "c.text"), json!("ab"), "{emoji}");
        let mut forward = focused(&format!("'a{emoji}b'"), 0, 1);
        named(&mut forward, K::Delete, M::empty());
        assert_eq!(hc(&forward, "c.text"), json!("ab"), "{emoji}");
    }
}

#[test]
fn a_disabled_composer_ignores_typing_and_clicks() {
    let mut page = focused("'x'", 0, 1);
    page.eval("disable", "c.disabled = true;");
    type_text(&mut page, "yz");
    named(&mut page, K::Backspace, M::empty());
    assert_eq!(hc(&page, "c.text"), json!("x"));
    page.eval("blur", "c.blur();");
    let (x, y) = point(&page, 0, 0);
    click(&mut page, x, y, false);
    assert_eq!(hc(&page, "document.activeElement === c"), json!(false));
}

#[test]
fn a_focused_composer_counts_as_a_text_field_for_the_window() {
    let mut page = focused("'x'", 0, 1);
    assert!(page.focused_is_composer());
    page.eval("blur", "c.blur();");
    assert!(!page.focused_is_composer());
}

fn cmd(page: &mut Page, key: &str, mods: M) {
    press(page, keyboard_types::Key::Character(key.into()), M::META | mods);
}

fn select(page: &mut Page, a: (u32, u32), f: (u32, u32)) {
    page.eval("select", &format!("c.__select({{anchor:{{b:{},o:{}}},focus:{{b:{},o:{}}}}});", a.0, a.1, f.0, f.1));
}

#[test]
fn shortcuts_toggle_inline_styles_on_a_selection_and_for_the_next_typing() {
    for (key, mods, style) in [("b", M::empty(), "bold"), ("i", M::empty(), "italic"), ("x", M::SHIFT, "strike"), ("c", M::SHIFT, "code")] {
        let mut page = focused("'abc'", 0, 0);
        select(&mut page, (0, 1), (0, 2));
        cmd(&mut page, key, mods);
        assert_eq!(hc(&page, "c.value[0].content"), json!([{ "text": "a" }, { "text": "b", style: true }, { "text": "c" }]), "{style}");
        let mut caret = focused("'ab'", 0, 2);
        cmd(&mut caret, key, mods);
        assert_eq!(hc(&caret, &format!("c.formats.{style}")), json!(true), "{style} pending");
        type_text(&mut caret, "c");
        assert_eq!(hc(&caret, "c.value[0].content"), json!([{ "text": "ab" }, { "text": "c", style: true }]), "{style} typed");
    }
}

#[test]
fn shortcuts_set_the_block_type() {
    for (key, mods, block) in [("7", M::SHIFT, "number"), ("8", M::SHIFT, "bullet"), ("9", M::SHIFT, "quote"), ("c", M::SHIFT | M::ALT, "code")] {
        let mut page = focused("'x'", 0, 1);
        cmd(&mut page, key, mods);
        assert_eq!(hc(&page, "[c.value[0].type, c.formats.block]"), json!([block, block]), "{key}");
    }
    let mut amp = focused("'x'", 0, 1);
    cmd(&mut amp, "&", M::SHIFT);
    assert_eq!(hc(&amp, "c.value[0].type"), json!("number"), "Cmd+Shift+7 arriving as &");
}

#[test]
fn markdown_shortcuts_convert_as_you_type_and_undo_restores_the_literal() {
    for (typed, want) in [
        ("*bold*", json!([{ "text": "bold", "bold": true }])),
        ("_it_", json!([{ "text": "it", "italic": true }])),
        ("~s~", json!([{ "text": "s", "strike": true }])),
        ("`c`", json!([{ "text": "c", "code": true }])),
        ("a *b* c", json!([{ "text": "a " }, { "text": "b", "bold": true }, { "text": " c" }])),
    ] {
        let mut page = focused("''", 0, 0);
        type_text(&mut page, typed);
        assert_eq!(hc(&page, "c.value[0].content"), want, "{typed}");
    }
    let mut page = focused("''", 0, 0);
    type_text(&mut page, "2*3*4");
    assert_eq!(hc(&page, "c.value[0].content"), json!([{ "text": "2*3*4" }]), "no conversion inside a word");
    for (typed, block) in [("- x", "bullet"), ("* x", "bullet"), ("1. x", "number"), ("> x", "quote"), ("```x", "code")] {
        let mut page = focused("''", 0, 0);
        type_text(&mut page, typed);
        assert_eq!(hc(&page, "[c.value[0].type, c.text]"), json!([block, "x"]), "{typed}");
    }
    let mut off = composer_page(r#"markdown="off""#);
    off.eval("focus", "c.focus();");
    type_text(&mut off, "*b* - ");
    assert_eq!(hc(&off, "c.value"), json!([p(json!([{ "text": "*b* - " }]))]));
    let mut undo = focused("''", 0, 0);
    type_text(&mut undo, "*bold*");
    cmd(&mut undo, "z", M::empty());
    assert_eq!(hc(&undo, "c.value[0].content"), json!([{ "text": "*bold*" }]), "Cmd+Z undoes just the conversion");
}

#[test]
fn undo_merges_typing_until_a_jump_and_redo_reapplies() {
    let mut page = focused("''", 0, 0);
    type_text(&mut page, "abc");
    cmd(&mut page, "z", M::empty());
    assert_eq!(hc(&page, "c.text"), json!(""), "typing is one step");
    cmd(&mut page, "z", M::SHIFT);
    assert_eq!(hc(&page, "c.text"), json!("abc"), "redo");
    let mut jump = focused("''", 0, 0);
    type_text(&mut jump, "ab");
    named(&mut jump, K::ArrowLeft, M::empty());
    named(&mut jump, K::ArrowRight, M::empty());
    type_text(&mut jump, "c");
    cmd(&mut jump, "z", M::empty());
    assert_eq!(hc(&jump, "c.text"), json!("ab"), "a caret move starts a new step");
    jump.eval("undo", "c.undo();");
    assert_eq!(hc(&jump, "c.text"), json!(""));
    jump.eval("redo", "c.redo(); c.redo();");
    assert_eq!(hc(&jump, "c.text"), json!("abc"));
}

#[test]
fn formats_and_formatchange_follow_the_caret() {
    let mut page = focused("[{type:'paragraph',content:[{text:'a'},{text:'b',bold:true}]},{type:'bullet',indent:0,content:[{text:'c'}]}]", 0, 1);
    page.eval("listen", "window.changes = []; c.addEventListener('formatchange', () => changes.push(c.formats.bold + ' ' + c.formats.block));");
    named(&mut page, K::ArrowRight, M::empty());
    named(&mut page, K::ArrowRight, M::empty());
    assert_eq!(hc(&page, "changes"), json!(["true paragraph", "false bullet"]));
}

#[test]
fn commands_for_the_app_toolbar() {
    let mut page = focused("'abc'", 0, 0);
    select(&mut page, (0, 1), (0, 2));
    page.eval("link", "c.link('https://x.dev');");
    assert_eq!(hc(&page, "c.value[0].content[1]"), json!({ "text": "b", "link": "https://x.dev" }));
    page.eval("unlink", "c.link(null);");
    assert_eq!(hc(&page, "c.value[0].content"), json!([{ "text": "abc" }]));
    page.eval("cmds", "c.toggle('italic'); c.setBlock('bullet'); c.indent(); c.indent(); c.outdent();");
    assert_eq!(hc(&page, "c.value"), json!([{ "type": "bullet", "indent": 1, "content": [{ "text": "a" }, { "text": "b", "italic": true }, { "text": "c" }] }]));
    page.eval("insert", "c.__select({anchor:{b:0,o:3},focus:{b:0,o:3}}); c.insertText('!');");
    assert_eq!(hc(&page, "c.text"), json!("abc!"));
    page.eval("clear", "c.clear();");
    assert_eq!(hc(&page, "[c.isEmpty, c.value]"), json!([true, [p(json!([]))]]));
}

fn listen_triggers(page: &mut Page) {
    page.eval("listen", "window.triggers = []; c.addEventListener('trigger', (e) => triggers.push(e.detail.char === null ? 'end' : e.detail.char + e.detail.query + (e.detail.rect.height > 0 ? '' : ' no rect')));");
}

#[test]
fn triggers_report_the_query_and_end_on_a_space() {
    let mut page = focused("''", 0, 0);
    listen_triggers(&mut page);
    type_text(&mut page, "hi @an");
    assert_eq!(hc(&page, "triggers"), json!(["@", "@a", "@an"]));
    type_text(&mut page, " ");
    assert_eq!(hc(&page, "triggers.at(-1)"), json!("end"));
    type_text(&mut page, "a@b #ch :sm");
    assert_eq!(hc(&page, "triggers.slice(4)"), json!(["#", "#c", "#ch", "end", ":", ":s", ":sm"]), "mid-word @ starts nothing");
    let mut only = composer_page(r#"triggers="@""#);
    only.eval("focus", "c.focus();");
    listen_triggers(&mut only);
    type_text(&mut only, "#x @y");
    assert_eq!(hc(&only, "triggers"), json!(["@", "@y"]));
}

#[test]
fn complete_replaces_the_trigger_word_with_a_chip_or_text() {
    let mut page = focused("''", 0, 0);
    type_text(&mut page, "hi @an");
    page.eval("complete", "c.complete({kind:'user',id:'U1',label:'@ana'});");
    assert_eq!(hc(&page, "c.value[0].content"), json!([{ "text": "hi " }, { "chip": { "kind": "user", "id": "U1", "label": "@ana" } }, { "text": " " }]));
    assert_eq!(sel(&page), json!([[0, 5], [0, 5]]));
    type_text(&mut page, ":smi");
    page.eval("complete", "c.complete('😀');");
    assert_eq!(hc(&page, "c.text"), json!("hi @ana 😀"));
    page.eval("chip", "c.insertChip({kind:'channel',id:'C1',label:'#general'});");
    assert_eq!(hc(&page, "c.value[0].content.at(-1)"), json!({ "chip": { "kind": "channel", "id": "C1", "label": "#general" } }));
}

#[test]
fn the_app_can_take_enter_while_its_list_is_open() {
    let mut page = focused("''", 0, 0);
    page.eval("listen", "window.sent = 0; c.addEventListener('submit', () => sent++); c.addEventListener('keydown', (e) => { if (e.key === 'Enter' && c.text.includes('@')) { e.preventDefault(); c.complete({kind:'user',id:'U1',label:'@ana'}); } });");
    type_text(&mut page, "@an");
    named(&mut page, K::Enter, M::empty());
    assert_eq!(hc(&page, "[sent, c.value[0].content.length]"), json!([0, 2]), "the app's Enter picked the chip; nothing was sent");
}

#[test]
fn arrows_and_backspace_treat_a_chip_as_one_character() {
    let mut page = focused("[{type:'paragraph',content:[{text:'a'},{chip:{kind:'user',id:'U1',label:'@ana'}},{text:'b'}]}]", 0, 1);
    named(&mut page, K::ArrowRight, M::empty());
    assert_eq!(sel(&page), json!([[0, 2], [0, 2]]));
    named(&mut page, K::Backspace, M::empty());
    assert_eq!(hc(&page, "c.value"), json!([p(json!([{ "text": "ab" }]))]));
}

fn paste(page: &mut Page, text: &str, html: Option<&str>) {
    page.paste(text.into(), html.map(Into::into), vec![]);
    page.resolve();
}

#[test]
fn copy_puts_markdown_text_on_the_clipboard_and_pasting_it_keeps_formatting() {
    let mut page = focused("[{type:'paragraph',content:[{text:'word',bold:true}]},{type:'bullet',indent:0,content:[{text:'item'}]}]", 0, 0);
    select(&mut page, (0, 0), (1, 4));
    cmd(&mut page, "c", M::empty());
    let copied = page.shell.take_requests().0;
    assert_eq!(copied.as_deref(), Some("*word*\n- item"));
    page.eval("other", "document.body.append(Object.assign(document.createElement('hui-composer'), { id: 'd' })); window.d = document.getElementById('d'); d.focus();");
    page.resolve();
    paste(&mut page, "*word*\n- item", None);
    assert_eq!(hc(&page, "d.value"), json!([p(json!([{ "text": "word", "bold": true }])), { "type": "bullet", "indent": 0, "content": [{ "text": "item" }] }]));
    page.eval("back", "c.focus(); c.__select({anchor:{b:0,o:1},focus:{b:0,o:3}});");
    cmd(&mut page, "x", M::empty());
    assert_eq!(page.shell.take_requests().0.as_deref(), Some("*or*"));
    assert_eq!(hc(&page, "c.value[0].content"), json!([{ "text": "wd", "bold": true }]), "cut removes the selection");
}

#[test]
fn pasting_html_keeps_styles_links_lists_and_nesting() {
    let mut page = focused("''", 0, 0);
    paste(&mut page, "a b c d e", Some(r#"<p>a <b>b</b> <a href="https://x.dev">c</a></p><ul><li>d<ul><li>e</li></ul></li></ul><blockquote>q</blockquote><pre>let x;</pre><p><span style="font-weight:700">g</span><span style="font-style:italic">h</span></p>"#));
    assert_eq!(
        hc(&page, "c.value"),
        json!([
            p(json!([{ "text": "a " }, { "text": "b", "bold": true }, { "text": " " }, { "text": "c", "link": "https://x.dev" }])),
            { "type": "bullet", "indent": 0, "content": [{ "text": "d" }] },
            { "type": "bullet", "indent": 1, "content": [{ "text": "e" }] },
            { "type": "quote", "content": [{ "text": "q" }] },
            { "type": "code", "text": "let x;" },
            p(json!([{ "text": "g", "bold": true }, { "text": "h", "italic": true }])),
        ])
    );
}

#[test]
fn pasting_plain_text_and_urls() {
    let mut page = focused("'x'", 0, 1);
    paste(&mut page, "one\ntwo", None);
    assert_eq!(hc(&page, "c.value"), json!([p(json!([{ "text": "xone\ntwo" }]))]), "line breaks stay in a paragraph");
    let mut list = focused("[{type:'bullet',indent:0,content:[]}]", 0, 0);
    paste(&mut list, "one\ntwo", None);
    assert_eq!(hc(&list, "c.value.map((b) => b.type + ':' + (b.content[0]?.text ?? ''))"), json!(["bullet:one", "bullet:two"]), "each line an item in a list");
    let mut link = focused("'see docs'", 0, 4);
    select(&mut link, (0, 4), (0, 8));
    paste(&mut link, "https://x.dev", None);
    assert_eq!(hc(&link, "c.value[0].content"), json!([{ "text": "see " }, { "text": "docs", "link": "https://x.dev" }]));
}

#[test]
fn a_cancelled_paste_inserts_nothing_and_files_reach_the_app() {
    let mut page = focused("''", 0, 0);
    page.eval("listen", "window.files = 0; c.addEventListener('paste', (e) => { files += e.clipboardData.files.length; if (e.clipboardData.getData('text') === 'no') e.preventDefault(); });");
    paste(&mut page, "no", None);
    assert_eq!(hc(&page, "c.text"), json!(""));
    page.paste("yes".into(), None, vec![("image/png".into(), vec![1, 2, 3])]);
    assert_eq!(hc(&page, "[c.text, files]"), json!(["yes", 1]));
}

#[test]
fn pasting_hostile_html_runs_nothing() {
    let mut page = focused("''", 0, 0);
    paste(&mut page, "x", Some(r#"<script>window.ran = 1</script><img src="x" onerror="window.ran = 2"><style>* { color: rgb(255, 0, 0) !important }</style>x"#));
    page.settle(3);
    assert_eq!(hc(&page, "[typeof window.ran, c.text, getComputedStyle(document.body).color]"), json!(["undefined", "x", "rgb(0, 0, 0)"]));
}

#[cfg_attr(debug_assertions, ignore = "timing needs a release build")]
#[test]
fn pasting_huge_text_is_quick() {
    let mut page = focused("''", 0, 0);
    let text = (0..5000).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
    let start = std::time::Instant::now();
    paste(&mut page, &text, None);
    let took = start.elapsed();
    assert_eq!(hc(&page, "c.text.split('\\n').length"), json!(5000));
    assert!(took.as_millis() < 1000, "{took:?}");
}

fn ime(page: &mut Page, event: blitz_traits::events::BlitzImeEvent) {
    page.handle(UiEvent::Ime(event));
    page.resolve();
}

#[test]
fn input_method_text_is_shown_while_composing_and_inserted_on_commit() {
    use blitz_traits::events::BlitzImeEvent::{Commit, Preedit};
    let mut page = focused("'a'", 0, 1);
    page.eval("listen", "window.sent = 0; c.addEventListener('submit', () => sent++);");
    ime(&mut page, Preedit("n".into(), None));
    ime(&mut page, Preedit("ni".into(), None));
    assert_eq!(hc(&page, "[c.querySelector('.hc-preedit')?.textContent, c.text]"), json!(["ni", "a"]), "shown, not part of the value");
    ime(&mut page, Commit("你".into()));
    named(&mut page, K::Enter, M::empty());
    assert_eq!(hc(&page, "[c.text, c.querySelector('.hc-preedit'), sent]"), json!(["a你", null, 0]), "the Enter that confirms the word does not send");
    page.tick();
    cmd(&mut page, "z", M::empty());
    assert_eq!(hc(&page, "c.text"), json!("a"), "the commit is one undo step");
}

#[test]
fn ime_state_resets_when_value_is_set_mid_composition() {
    use blitz_traits::events::BlitzImeEvent::{Commit, Preedit};
    let mut page = focused("'a'", 0, 1);
    ime(&mut page, Preedit("ni".into(), None));
    page.eval("set", "c.value = 'fresh';");
    ime(&mut page, Commit("你".into()));
    assert_eq!(hc(&page, "[c.text, c.querySelector('.hc-preedit')]"), json!(["fresh", null]));
}

#[test]
fn text_services_read_and_replace_committed_text() {
    let mut page = focused("'hello'", 0, 1);
    assert_eq!(page.text_state(), Some(("hello".to_string(), 1, 1)));
    page.replace_text(1, 2, "é");
    page.resolve();
    assert_eq!(hc(&page, "c.text"), json!("héllo"));
    assert_eq!(sel(&page), json!([[0, 2], [0, 2]]));
    cmd(&mut page, "z", M::empty());
    assert_eq!(hc(&page, "c.text"), json!("hello"), "one undo step");
    let multi = focused("[{type:'paragraph',content:[{text:'ab'}]},{type:'paragraph',content:[{text:'cd'}]}]", 1, 1);
    assert_eq!(multi.text_state(), Some(("ab\ncd".to_string(), 4, 4)), "blocks joined by line breaks");
    for tag in ["input", "textarea"] {
        let mut field = Page::load(&format!("<{tag} id='f' value='hello'>{}", if tag == "textarea" { "hello</textarea>" } else { "" }), Files::Embedded(vec![]), "hui-test-services").unwrap();
        field.resolve();
        field.eval("focus", "const f = document.getElementById('f'); f.focus(); f.setSelectionRange(1, 1); window.inputs = 0; f.addEventListener('input', () => inputs++);");
        assert_eq!(field.text_state(), Some(("hello".to_string(), 1, 1)), "{tag}");
        field.replace_text(1, 2, "é");
        assert_eq!(js(&field, "[document.getElementById('f').value, document.getElementById('f').selectionStart, inputs].join()"), "héllo,2,1", "{tag}");
    }
}

#[test]
fn composer_works_from_react_through_a_ref() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/frameworks/react");
    let html = r#"<div id="root"></div>
        <script src="vendor/react.production.min.js"></script>
        <script src="vendor/react-dom.production.min.js"></script>
        <script>
            const { useRef, useEffect, useState, createElement: h } = React;
            function App() {
                const ref = useRef(null);
                const [sent, setSent] = useState([]);
                useEffect(() => {
                    const c = ref.current;
                    c.value = [{ type: "paragraph", content: [{ text: "from react" }] }];
                    const onSubmit = () => { setSent((s) => [...s, c.text]); c.clear(); };
                    c.addEventListener("submit", onSubmit);
                    return () => c.removeEventListener("submit", onSubmit);
                }, []);
                return h("div", null, h("hui-composer", { ref, id: "c", placeholder: "Say something" }), h("ul", { id: "sent" }, sent.map((t, i) => h("li", { key: i }, t))));
            }
            ReactDOM.createRoot(document.getElementById("root")).render(h(App));
        </script>"#;
    let mut page = Page::load(html, Files::Dir(dir), "hui-test-react-composer").unwrap();
    page.settle(10);
    assert!(page.errors.is_empty(), "{:?}", page.errors);
    page.eval("caret", "window.c = document.getElementById('c'); c.focus(); c.__select({anchor:{b:0,o:10},focus:{b:0,o:10}});");
    page.resolve();
    type_text(&mut page, " ok");
    named(&mut page, K::Enter, M::empty());
    page.tick();
    page.resolve();
    assert_eq!(hc(&page, "[[...document.querySelectorAll('#sent li')].map((li) => li.textContent), c.isEmpty, c.placeholder]"), json!([["from react ok"], true, "Say something"]));
}

#[cfg_attr(debug_assertions, ignore = "timing needs a release build")]
#[test]
fn composer_speed_keystroke_under_16ms() {
    let mut page = focused("Array.from({ length: 20 }, (_, i) => ({ type: 'paragraph', content: [{ text: ('word' + i + ' ').repeat(16).slice(0, 100) }] }))", 19, 100);
    let mut times = vec![];
    for _ in 0..50 {
        let start = std::time::Instant::now();
        press(&mut page, keyboard_types::Key::Character("a".into()), M::empty());
        times.push(start.elapsed());
    }
    let max = times.iter().max().unwrap();
    let avg = times.iter().sum::<std::time::Duration>() / times.len() as u32;
    println!("keystroke: avg {avg:?}, max {max:?}");
    assert!(max.as_millis() < 16, "avg {avg:?}, max {max:?}");
}

// Final review fixes.

#[test]
fn review_the_caret_rect_stays_valid_while_composing_and_blinking() {
    use blitz_traits::events::BlitzImeEvent::Preedit;
    let mut page = focused("'hello world'", 0, 11);
    let rect = |page: &Page| hc(page, "(() => { const k = c.querySelector('.hc-caret').getBoundingClientRect(); return [k.x, k.height]; })()");
    let before = rect(&page);
    ime(&mut page, Preedit("ni".into(), None));
    let during = rect(&page);
    assert!(during[1].as_f64().unwrap() > 10.0, "{during}");
    assert!(during[0].as_f64().unwrap() > before[0].as_f64().unwrap(), "after the preedit text: {during} vs {before}");
    page.eval("blink", "c.__caretOn = false; c.__draw();");
    assert!(rect(&page)[1].as_f64().unwrap() > 10.0, "a blink-off caret keeps its rectangle");
}

#[test]
fn review_a_disabled_composer_ignores_commits_and_text_services() {
    use blitz_traits::events::BlitzImeEvent::{Commit, Preedit};
    let mut page = focused("'x'", 0, 1);
    page.eval("disable", "c.disabled = true;");
    ime(&mut page, Preedit("a".into(), None));
    ime(&mut page, Commit("あ".into()));
    page.replace_text(0, 1, "y");
    assert_eq!(hc(&page, "c.text"), json!("x"));
    assert_eq!(page.text_state(), None);
}

#[test]
fn review_composing_on_after_value_is_set_still_commits() {
    use blitz_traits::events::BlitzImeEvent::{Commit, Preedit};
    let mut page = focused("'a'", 0, 1);
    ime(&mut page, Preedit("ni".into(), None));
    page.eval("set", "c.value = 'fresh';");
    ime(&mut page, Preedit("nihao".into(), None));
    ime(&mut page, Commit("你好".into()));
    assert_eq!(hc(&page, "c.text"), json!("fresh你好"));
}

#[cfg_attr(debug_assertions, ignore = "timing needs a release build")]
#[test]
fn review_keystrokes_stay_fast_after_a_huge_list_paste() {
    let mut page = focused("[{type:'bullet',indent:0,content:[]}]", 0, 0);
    let text = (0..5000).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
    paste(&mut page, &text, None);
    let mut worst = std::time::Duration::ZERO;
    for _ in 0..20 {
        let start = std::time::Instant::now();
        press(&mut page, keyboard_types::Key::Character("a".into()), M::empty());
        worst = worst.max(start.elapsed());
    }
    // Most of a keystroke here is Blitz laying out the list's 5,000 siblings again (about
    // 4 µs each, and several times that on CI's virtual Macs), so the gate is the
    // composer's own work: the edit and the render, which used to grow with the list.
    let own = hc(&page, "(() => { let worst = 0; for (let i = 0; i < 20; i++) { const t = performance.now(); const r = __hc.insertText(c.__doc, c.__sel, 'a'); c.__doc = r.doc; c.__render(); c.__sel = r.sel; worst = Math.max(worst, performance.now() - t); } return worst; })()");
    println!("keystroke after a 5,000-item paste: max {worst:?} in all, composer's own work max {own} ms");
    assert!(own.as_f64().unwrap() < 16.0, "{own} ms");
    let mut many = focused("Array.from({ length: 200 }, (_, i) => ({ type: 'paragraph', content: [{ text: 'item ' + i }] }))", 199, 8);
    let mut worst = std::time::Duration::ZERO;
    for _ in 0..20 {
        let start = std::time::Instant::now();
        press(&mut many, keyboard_types::Key::Character("a".into()), M::empty());
        worst = worst.max(start.elapsed());
    }
    println!("keystroke with 200 paragraphs (2,000 characters): max {worst:?}");
    assert!(worst.as_millis() < 16, "{worst:?}");
}

#[test]
fn review_pastes_from_google_docs_and_code_editors() {
    let mut docs = focused("''", 0, 0);
    paste(&mut docs, "Plain text from Docs", Some(r#"<meta charset="utf-8"><b style="font-weight:normal;" id="docs-internal-guid-1"><span style="font-weight:400;font-style:normal">Plain text </span><span style="font-weight:700">from Docs</span></b>"#));
    assert_eq!(hc(&docs, "c.value[0].content"), json!([{ "text": "Plain text " }, { "text": "from Docs", "bold": true }]));
    let mut code = focused("''", 0, 0);
    paste(&mut code, "function f() {\n    return 1;\n}", Some(r#"<div style="color: #d4d4d4;font-family: Menlo;white-space: pre;"><div><span>function f() {</span></div><div><span>    return 1;</span></div><div><span>}</span></div></div>"#));
    assert_eq!(hc(&code, "c.value"), json!([{ "type": "code", "text": "function f() {\n    return 1;\n}" }]));
}

#[test]
fn review_passwords_are_not_shown_to_text_services() {
    let mut page = Page::load("<input type='password' id='f' value='secret'>", Files::Embedded(vec![]), "hui-test-password").unwrap();
    page.resolve();
    page.eval("focus", "document.getElementById('f').focus();");
    assert_eq!(page.text_state(), None);
}

#[test]
fn review_placeholder_and_disabled_attributes_take_effect() {
    let mut page = composer_page(r#"placeholder="A""#);
    page.eval("attr", "c.setAttribute('placeholder', 'B');");
    assert_eq!(hc(&page, "c.querySelector('.hc-placeholder').textContent"), json!("B"));
}

#[test]
fn review_normalize_keeps_text_it_can_read() {
    let mut page = composer_page("");
    for (input, want) in [
        ("({type:'paragraph',content:[{text:'lone'}]})", "lone"),
        ("[{type:'paragraph',text:'flat'}]", "flat"),
        ("[{type:'quote',content:'str'}]", "str"),
        ("[{type:'paragraph',content:[{text:4}]}]", "4"),
    ] {
        page.eval("set", &format!("c.value = {input};"));
        assert_eq!(hc(&page, "c.text"), json!(want), "{input}");
    }
}

#[test]
fn review_rich_paste_into_a_code_block_stays_in_it() {
    let mut page = focused("[{type:'paragraph',content:[{text:'ab',bold:true}]},{type:'bullet',indent:0,content:[{text:'cd'}]}]", 0, 0);
    select(&mut page, (0, 0), (1, 2));
    cmd(&mut page, "c", M::empty());
    let copied = page.shell.take_requests().0.unwrap();
    page.eval("code", "c.value = [{type:'code',text:'XYZ'}]; c.__select({anchor:{b:0,o:1},focus:{b:0,o:1}});");
    paste(&mut page, &copied, None);
    assert_eq!(hc(&page, "c.value"), json!([{ "type": "code", "text": format!("X{copied}YZ") }]));
}

#[test]
fn review_setting_value_starts_a_new_undo_history() {
    let mut page = focused("''", 0, 0);
    type_text(&mut page, "draft");
    page.eval("load", "c.value = 'LOADED';");
    type_text(&mut page, "!");
    cmd(&mut page, "z", M::empty());
    assert_eq!(hc(&page, "c.text"), json!("LOADED"));
    cmd(&mut page, "z", M::empty());
    assert_eq!(hc(&page, "c.text"), json!("LOADED"), "nothing before the loaded value");
}

#[test]
fn review_geometry_matches_the_painter_at_retina_scale() {
    let mut page = Page::load(r#"<style>body{margin:0} p{margin:10px;padding:6px;font:16px/20px sans-serif;white-space:pre-wrap}</style><p id="p">hello</p>"#, Files::Embedded(vec![]), "hui-test-retina").unwrap();
    page.set_viewport(800, 600, 2.0);
    page.resolve();
    let r = hc(&page, "(() => { const t = document.getElementById('p').firstChild; const r = document.createRange(); r.setStart(t, 0); r.setEnd(t, 0); const q = r.getBoundingClientRect(); return [q.x, q.y, q.height]; })()");
    assert_eq!(r, json!([16, 16, 20]), "the caret at the start of the text, in CSS pixels");
}
