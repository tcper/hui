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
