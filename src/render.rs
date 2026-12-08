use blitz_dom::{BaseDocument, CopyStyleGetters, NodeId};
use gpui::{prelude::FluentBuilder, *};
use parley::PositionedLayoutItem;
use style::color::{AbsoluteColor, ColorSpace};
use style::properties::ComputedValues;
use style::values::computed::CSSPixelLength;
use style::values::computed::font::{FontStyle, GenericFontFamily, SingleFontFamily};
use style::values::specified::TextDecorationLine;

pub fn hsla(c: AbsoluteColor) -> Hsla {
    let c = c.to_color_space(ColorSpace::Srgb);
    let [r, g, b, _] = *c.raw_components();
    Rgba { r, g, b, a: c.alpha }.into()
}

fn family(st: &ComputedValues) -> SharedString {
    match st.get_font().font_family.families.iter().next() {
        Some(SingleFontFamily::Generic(GenericFontFamily::Monospace)) => "Menlo".into(),
        Some(SingleFontFamily::FamilyName(n)) => n.name.to_string().into(),
        _ => ".SystemUIFont".into(),
    }
}

pub fn canvas_color(doc: &BaseDocument) -> Hsla {
    let root = doc.root_element();
    std::iter::once(root.id)
        .chain(root.children.iter().copied())
        .filter_map(|id| doc.get_node(id)?.primary_styles())
        .map(|st| hsla(st.get_background().background_color.resolve_to_absolute(&st.clone_color())))
        .find(|c| c.a > 0.0)
        .unwrap_or(white())
}

pub fn paint(doc: &BaseDocument, id: NodeId, ox: f32, oy: f32, out: &mut Vec<AnyElement>) {
    let Some(node) = doc.get_node(id) else { return };
    let styles = node.primary_styles();
    if let Some(st) = &styles
        && (st.get_box().display.is_none() || st.get_effects().opacity == 0.0)
    {
        return;
    }
    let l = *node.final_layout();
    let (x, y) = (ox + l.location.x, oy + l.location.y);

    if let Some(st) = &styles {
        let current = st.clone_color();
        let bg = hsla(st.get_background().background_color.resolve_to_absolute(&current));
        let b = st.get_border();
        let side_colors = [
            (l.border.top, &b.border_top_color),
            (l.border.right, &b.border_right_color),
            (l.border.bottom, &b.border_bottom_color),
            (l.border.left, &b.border_left_color),
        ];
        let border_color = side_colors
            .iter()
            .find(|(w, _)| *w > 0.0)
            .map(|(_, c)| hsla(c.resolve_to_absolute(&current)));
        if bg.a > 0.0 || border_color.is_some() {
            let max_r = (l.size.width / 2.0).min(l.size.height / 2.0);
            let r = |c: &style::values::computed::BorderCornerRadius| {
                c.0.width.0.resolve(CSSPixelLength::new(l.size.width)).px().min(max_r)
            };
            out.push(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(l.size.width))
                    .h(px(l.size.height))
                    .bg(bg)
                    .border_color(border_color.unwrap_or(bg))
                    .border_t(px(l.border.top))
                    .border_r(px(l.border.right))
                    .border_b(px(l.border.bottom))
                    .border_l(px(l.border.left))
                    .rounded_tl(px(r(&b.border_top_left_radius)))
                    .rounded_tr(px(r(&b.border_top_right_radius)))
                    .rounded_br(px(r(&b.border_bottom_right_radius)))
                    .rounded_bl(px(r(&b.border_bottom_left_radius)))
                    .opacity(st.get_effects().opacity)
                    .into_any_element(),
            );
        }
    }

    let element = node.element_data();
    let k = 1.0 / doc.viewport().hidpi_scale;
    let (cx, cy) = (x + l.padding.left + l.border.left, y + l.padding.top + l.border.top);
    let color = styles.as_ref().map_or(black(), |st| hsla(st.clone_color()));

    if element.and_then(|e| e.checkbox_input_checked()) == Some(true) {
        let side = l.size.width.min(l.size.height);
        out.push(
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .size(px(side))
                .rounded(px(side / 5.0))
                .bg(rgb(0x3355ff))
                .text_color(white())
                .text_size(px(side * 0.8))
                .line_height(px(side))
                .text_center()
                .child("✓")
                .into_any_element(),
        );
    }

    if let Some(input) = element.and_then(|e| e.text_input_data()) {
        let empty = input.editor.raw_text().is_empty();
        if let (true, Some(placeholder)) = (empty, element.and_then(|e| e.attr(blitz_dom::LocalName::from("placeholder")))) {
            out.push(
                div()
                    .absolute()
                    .left(px(cx))
                    .top(px(cy))
                    .h(px(l.content_box_height()))
                    .flex()
                    .items_center()
                    .text_size(px(styles.as_ref().map_or(16.0, |st| st.get_font().font_size.computed_size().px())))
                    .text_color(color.opacity(0.45))
                    .whitespace_nowrap()
                    .child(placeholder.to_string())
                    .into_any_element(),
            );
        }
        if doc.get_focussed_node_id() == Some(id)
            && let Some(caret) = input.editor.cursor_geometry(1.5)
        {
            out.push(
                div()
                    .absolute()
                    .left(px(cx + caret.x0 as f32 * k))
                    .top(px(cy + caret.y0 as f32 * k))
                    .w(px(1.5))
                    .h(px(((caret.y1 - caret.y0) as f32 * k).max(1.0)))
                    .bg(color)
                    .into_any_element(),
            );
        }
    }

    let text = element.and_then(|e| {
        e.inline_layout_data
            .as_ref()
            .map(|t| (&t.layout, t.text.as_str()))
            .or_else(|| e.text_input_data().and_then(|t| Some((t.editor.try_layout()?, t.editor.raw_text()))))
    });
    if let Some((layout, text)) = text {
        for line in layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(gr) = item else { continue };
                let run = gr.run();
                let s = &text[run.text_range()];
                let m = run.font_metrics();
                let Some(span) = doc.get_node(gr.style().brush.id).and_then(|n| n.primary_styles()) else {
                    continue;
                };
                let font = span.get_font();
                let italic = font.font_style != FontStyle::NORMAL;
                let line_deco = span.get_text().text_decoration_line;
                out.push(
                    div()
                        .absolute()
                        .left(px(cx + gr.offset() * k))
                        .top(px(cy + (gr.baseline() - m.ascent) * k))
                        .text_size(px(run.font_size() * k))
                        .line_height(px((m.ascent + m.descent) * k))
                        .text_color(hsla(span.clone_color()))
                        .font_family(family(&span))
                        .font_weight(FontWeight(font.font_weight.value()))
                        .when(italic, |d| d.italic())
                        .when(line_deco.contains(TextDecorationLine::UNDERLINE), |d| d.underline())
                        .when(line_deco.contains(TextDecorationLine::LINE_THROUGH), |d| d.line_through())
                        .whitespace_nowrap()
                        .child(s.to_string())
                        .into_any_element(),
                );
            }
        }
    }

    let scroll = *node.scroll_offset();
    let children = node.paint_children.borrow().clone().unwrap_or_default();
    for c in children {
        let lift = doc.get_node(c).and_then(|n| n.lifted_paint_offset(id)).map_or((0.0, 0.0), |p| (p.x, p.y));
        paint(doc, c, x - scroll.x as f32 + lift.0, y - scroll.y as f32 + lift.1, out);
    }
}
