//! Where text sits on screen: rectangles for a range of text and the text position under a
//! point, from Blitz's text layout. They back `Range.getClientRects()` and
//! `document.caretPositionFromPoint()`.
//!
//! A block's layout text is its descendants' text in tree order, as Blitz builds it (`<br>`
//! adds `\n`; inline-block boxes add nothing). That mapping is exact where whitespace is
//! kept (`pre`, `pre-wrap`, as the composer uses); where collapsing changed the length, the
//! functions give nothing rather than a wrong place.

use blitz_dom::node::{Node, NodeData};
use blitz_dom::{BaseDocument, NodeId};
use parley::{Affinity, Cursor, Selection};
use style::values::computed::Display;

/// The node and its text pieces in layout order: (text node, byte start in the layout text).
struct Pieces {
    root: NodeId,
    texts: Vec<(NodeId, usize, usize)>,
}

fn inline_root(doc: &BaseDocument, mut id: NodeId) -> Option<NodeId> {
    loop {
        let node = doc.get_node(id)?;
        if node.flags.is_inline_root() && node.element_data().is_some_and(|e| e.inline_layout_data.is_some()) {
            return Some(id);
        }
        id = node.parent?;
    }
}

fn collect(doc: &BaseDocument, node: &Node, at: &mut usize, out: &mut Vec<(NodeId, usize, usize)>) {
    match &node.data {
        NodeData::Text(t) => {
            out.push((node.id, *at, *at + t.content.len()));
            *at += t.content.len();
        }
        NodeData::Element(el) => {
            let display = node.primary_styles().map(|s| s.get_box().display);
            if display.is_some_and(|d| d == Display::None) {
                return;
            }
            if &*el.name.local == "br" {
                *at += 1;
                return;
            }
            let inline = display.is_none_or(|d| d.is_contents() || d == Display::Inline);
            if !inline {
                return;
            }
            children(doc, node, at, out);
        }
        _ => {}
    }
}

fn children(doc: &BaseDocument, node: &Node, at: &mut usize, out: &mut Vec<(NodeId, usize, usize)>) {
    let ids = node.before().into_iter().chain(node.children.iter().copied()).chain(node.after());
    for id in ids {
        if let Some(child) = doc.get_node(id) {
            collect(doc, child, at, out);
        }
    }
}

fn pieces(doc: &BaseDocument, root: NodeId) -> Option<Pieces> {
    let node = doc.get_node(root)?;
    let layout_text = &node.element_data()?.inline_layout_data.as_ref()?.text;
    let mut at = 0;
    let mut texts = vec![];
    children(doc, node, &mut at, &mut texts);
    (at == layout_text.len()).then_some(Pieces { root, texts })
}

fn utf16_to_byte(text: &str, units: usize) -> usize {
    let mut count = 0;
    for (i, c) in text.char_indices() {
        if count >= units {
            return i;
        }
        count += c.len_utf16();
    }
    text.len()
}

fn text_of(doc: &BaseDocument, id: NodeId) -> Option<&str> {
    match &doc.get_node(id)?.data {
        NodeData::Text(t) => Some(t.content.as_str()),
        _ => None,
    }
}

/// The inline root of a text node and the byte index of a UTF-16 offset in its layout text.
fn locate(doc: &BaseDocument, text: NodeId, offset: usize) -> Option<(Pieces, usize)> {
    let pieces = pieces(doc, inline_root(doc, text)?)?;
    let &(_, start, _) = pieces.texts.iter().find(|(id, _, _)| *id == text)?;
    let byte = start + utf16_to_byte(text_of(doc, text)?, offset);
    Some((pieces, byte))
}

/// Client coordinates of the root's content box and the layout-to-CSS-pixel factor.
fn origin(doc: &BaseDocument, root: NodeId) -> Option<(f64, f64, f64)> {
    let node = doc.get_node(root)?;
    let rect = doc.get_client_bounding_rect(root)?;
    let l = node.final_layout();
    let own = node.scroll_offset();
    let k = 1.0 / doc.viewport().hidpi_scale as f64;
    Some((rect.x + own.x + (l.padding.left + l.border.left) as f64, rect.y + own.y + (l.padding.top + l.border.top) as f64, k))
}

/// The rectangles of the text between two positions, `[x, y, width, height, ...]` in client
/// coordinates; a collapsed range gives the caret, one rectangle of width 0. `upstream` puts
/// a caret at a line wrap at the end of the first line instead of the start of the next.
pub fn range_rects(doc: &BaseDocument, start: (NodeId, usize), end: (NodeId, usize), upstream: bool) -> Vec<f64> {
    let (Some((a, from)), Some((b, to))) = (locate(doc, start.0, start.1), locate(doc, end.0, end.1)) else { return vec![] };
    if a.root != b.root {
        return vec![];
    }
    let Some(layout) = doc.get_node(a.root).and_then(|n| n.element_data()).and_then(|e| e.inline_layout_data.as_ref()) else { return vec![] };
    let Some((ox, oy, k)) = origin(doc, a.root) else { return vec![] };
    let layout = &layout.layout;
    let boxes = if from == to {
        let affinity = if upstream { Affinity::Upstream } else { Affinity::Downstream };
        vec![Cursor::from_byte_index(layout, from, affinity).geometry(layout, 0.0)]
    } else {
        let selection = Selection::new(Cursor::from_byte_index(layout, from, Affinity::Downstream), Cursor::from_byte_index(layout, to, Affinity::Upstream));
        selection.geometry(layout).into_iter().map(|(b, _)| b).collect()
    };
    boxes.iter().flat_map(|b| [ox + b.x0 * k, oy + b.y0 * k, (b.x1 - b.x0) * k, (b.y1 - b.y0) * k]).collect()
}

/// The text node and UTF-16 offset nearest a point in client coordinates, and whether the
/// point is at the end of a line that wraps there (the caret belongs to that line).
pub fn caret_at(doc: &BaseDocument, x: f32, y: f32) -> Option<(NodeId, usize, bool)> {
    let hit = doc.hit(x, y)?;
    let root = inline_root(doc, hit.node_id)?;
    let pieces = pieces(doc, root)?;
    let layout = &doc.get_node(root)?.element_data()?.inline_layout_data.as_ref()?.layout;
    let (ox, oy, k) = origin(doc, root)?;
    let cursor = Cursor::from_point(layout, ((x as f64 - ox) / k) as f32, ((y as f64 - oy) / k) as f32);
    let byte = cursor.index();
    // The text node holding the byte; at a boundary, the one that ends there wins only if
    // nothing starts there.
    let &(id, start, _) = pieces
        .texts
        .iter()
        .find(|(_, s, e)| *s <= byte && byte < *e)
        .or_else(|| pieces.texts.iter().rev().find(|(_, s, e)| *s <= byte && byte <= *e))?;
    let text = text_of(doc, id)?;
    let within = (byte - start).min(text.len());
    Some((id, text.get(..within).map_or(0, |s| s.encode_utf16().count()), cursor.affinity() == Affinity::Upstream))
}
