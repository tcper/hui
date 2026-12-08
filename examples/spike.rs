use blitz_dom::{CopyStyleGetters, DocumentConfig, NodeId};
use blitz_html::HtmlDocument;
use blitz_traits::shell::{ColorScheme, Viewport};
use gpui::*;
use parley::PositionedLayoutItem;
use style::color::{AbsoluteColor, ColorSpace};
use style::values::computed::font::{GenericFontFamily, SingleFontFamily};
use style::values::computed::CSSPixelLength;

fn family(st: &style::properties::ComputedValues) -> SharedString {
    for f in st.get_font().font_family.families.iter() {
        return match f {
            SingleFontFamily::Generic(GenericFontFamily::Monospace) => "Menlo".into(),
            SingleFontFamily::Generic(_) => ".SystemUIFont".into(),
            SingleFontFamily::FamilyName(n) => n.name.to_string().into(),
        };
    }
    ".SystemUIFont".into()
}

fn hsla(c: AbsoluteColor) -> Hsla {
    let c = c.to_color_space(ColorSpace::Srgb);
    let [r, g, b, _] = *c.raw_components();
    Rgba { r, g, b, a: c.alpha }.into()
}

struct Spike {
    doc: HtmlDocument,
    size: (u32, u32),
}

fn paint(doc: &HtmlDocument, id: NodeId, ox: f32, oy: f32, out: &mut Vec<AnyElement>) {
    let node = &doc.tree()[id];
    if node.primary_styles().is_some_and(|st| st.get_box().display.is_none()) {
        return;
    }
    let l = *node.final_layout();
    let (x, y) = (ox + l.location.x, oy + l.location.y);

    if let Some(st) = node.primary_styles() {
        if st.get_effects().opacity == 0.0 {
            return;
        }
        let current = st.clone_color();
        let bg = hsla(st.get_background().background_color.resolve_to_absolute(&current));
        let b = st.get_border();
        let radius = b
            .border_top_left_radius
            .0
            .width
            .0
            .resolve(CSSPixelLength::new(l.size.width))
            .px()
            .min(l.size.width / 2.0)
            .min(l.size.height / 2.0);
        let border_color = hsla(b.border_top_color.resolve_to_absolute(&current));
        if bg.a > 0.0 || l.border.top > 0.0 || l.border.left > 0.0 {
            out.push(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .w(px(l.size.width))
                    .h(px(l.size.height))
                    .bg(bg)
                    .border_color(border_color)
                    .border_t(px(l.border.top))
                    .border_r(px(l.border.right))
                    .border_b(px(l.border.bottom))
                    .border_l(px(l.border.left))
                    .rounded(px(radius))
                    .into_any_element(),
            );
        }
    }

    if let Some(text) = node.element_data().and_then(|e| e.inline_layout_data.as_ref()) {
        let (cx, cy) = (x + l.padding.left + l.border.left, y + l.padding.top + l.border.top);
        for line in text.layout.lines() {
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(gr) = item else { continue };
                let run = gr.run();
                let s = &text.text[run.text_range()];
                let m = run.font_metrics();
                let span = &doc.tree()[gr.style().brush.id];
                let (color, weight, font) = span
                    .primary_styles()
                    .map(|st| (hsla(st.clone_color()), st.get_font().font_weight.value(), family(&st)))
                    .unwrap_or((black(), 400.0, ".SystemUIFont".into()));
                out.push(
                    div()
                        .absolute()
                        .left(px(cx + gr.offset()))
                        .top(px(cy + gr.baseline() - m.ascent))
                        .text_size(px(run.font_size()))
                        .line_height(px(m.ascent + m.descent))
                        .text_color(color)
                        .font_family(font)
                        .font_weight(FontWeight(weight))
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
        let lift = doc.tree()[c].lifted_paint_offset(id).map_or((0.0, 0.0), |p| (p.x, p.y));
        paint(doc, c, x - scroll.x as f32 + lift.0, y - scroll.y as f32 + lift.1, out);
    }
}

impl Render for Spike {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let vs = window.viewport_size();
        let size = (f32::from(vs.width) as u32, f32::from(vs.height) as u32);
        if size != self.size {
            self.size = size;
            self.doc.set_viewport(Viewport::new(size.0, size.1, 1.0, ColorScheme::Light));
        }
        self.doc.resolve(0.0);
        let mut out = vec![];
        let root = self.doc.root_element();
        let canvas = std::iter::once(root.id)
            .chain(root.children.iter().copied())
            .filter_map(|id| self.doc.tree()[id].primary_styles())
            .map(|st| hsla(st.get_background().background_color.resolve_to_absolute(&st.clone_color())))
            .find(|c| c.a > 0.0)
            .unwrap_or(white());
        paint(&self.doc, root.id, 0.0, 0.0, &mut out);
        div().size_full().relative().bg(canvas).children(out)
    }
}

fn main() {
    let html = include_str!("spike.html");
    let t = std::time::Instant::now();
    let mut doc = HtmlDocument::from_html(html, DocumentConfig::default());
    doc.set_viewport(Viewport::new(1000, 700, 1.0, ColorScheme::Light));
    doc.resolve(0.0);
    eprintln!("parse+style+layout: {:?}", t.elapsed());
    gpui_platform::application().run(|cx: &mut App| {
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1000.), px(700.)), cx))),
            titlebar: Some(TitlebarOptions { title: Some("blitz spike".into()), ..Default::default() }),
            ..Default::default()
        };
        let window = cx.open_window(options, |_, cx| cx.new(|_| Spike { doc, size: (1000, 700) }));
        window.detach_and_log_err(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}
