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
