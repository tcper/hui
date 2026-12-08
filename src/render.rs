use blitz_dom::node::{ImageData, ListItemLayoutPosition, Marker, RasterImageData};
use blitz_dom::{BaseDocument, CopyStyleGetters, Node, NodeId};
use gpui::{prelude::FluentBuilder, *};
use parley::PositionedLayoutItem;
use std::collections::HashMap;
use std::sync::Arc;
use style::color::{AbsoluteColor, ColorSpace};
use style::computed_values::object_fit::T as CssObjectFit;
use style::computed_values::overflow_x::T as Overflow;
use style::computed_values::position::T as Position;
use style::computed_values::visibility::T as Visibility;
use style::properties::ComputedValues;
use style::values::computed::font::{FontStyle, GenericFontFamily, SingleFontFamily};
use style::values::computed::image::{Gradient, Image, LineDirection};
use style::values::computed::{BorderCornerRadius, CSSPixelLength};
use style::values::generics::image::GenericGradientItem;
use style::values::specified::TextDecorationLine;
use style::values::specified::position::{HorizontalPositionKeyword, VerticalPositionKeyword};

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

fn line_angle(d: &LineDirection) -> f32 {
    use HorizontalPositionKeyword as H;
    use VerticalPositionKeyword as V;
    match d {
        LineDirection::Angle(a) => a.degrees(),
        LineDirection::Vertical(V::Top) => 0.0,
        LineDirection::Vertical(V::Bottom) => 180.0,
        LineDirection::Horizontal(H::Right) => 90.0,
        LineDirection::Horizontal(H::Left) => 270.0,
        LineDirection::Corner(H::Right, V::Top) => 45.0,
        LineDirection::Corner(H::Right, V::Bottom) => 135.0,
        LineDirection::Corner(H::Left, V::Bottom) => 225.0,
        LineDirection::Corner(H::Left, V::Top) => 315.0,
    }
}

// ponytail: GPUI gradients have two stops; the first and last CSS stops are used, middle stops dropped
fn gradient(g: &Gradient, current: &AbsoluteColor, len: f32) -> Option<Background> {
    let Gradient::Linear { direction, items, .. } = g else { return None };
    let stops: Vec<(Hsla, Option<f32>)> = items
        .iter()
        .filter_map(|item| match item {
            GenericGradientItem::SimpleColorStop(c) => Some((hsla(c.resolve_to_absolute(current)), None)),
            GenericGradientItem::ComplexColorStop { color, position } => Some((
                hsla(color.resolve_to_absolute(current)),
                Some(position.resolve(CSSPixelLength::new(len)).px() / len.max(1.0)),
            )),
            GenericGradientItem::InterpolationHint(_) => None,
        })
        .collect();
    let (first, last) = (stops.first()?, stops.last()?);
    Some(linear_gradient(
        line_angle(direction),
        linear_color_stop(first.0, first.1.unwrap_or(0.0)),
        linear_color_stop(last.0, last.1.unwrap_or(1.0)),
    ))
}

fn clips(st: &ComputedValues) -> bool {
    let b = st.get_box();
    b.overflow_x != Overflow::Visible || b.overflow_y != Overflow::Visible
}

#[derive(Default)]
pub struct Caches {
    images: HashMap<u64, Arc<RenderImage>>,
    fonts: HashMap<(u64, u32), SharedString>,
}

/// The options of a `<select>`: (index, label, selected), in document order.
pub fn select_options(doc: &BaseDocument, select: NodeId) -> Vec<(usize, String, bool)> {
    let mut out = vec![];
    let mut stack = vec![select];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get_node(id) else { continue };
        if let Some(e) = node.element_data()
            && &*e.name.local == "option"
        {
            let selected = e.attr(blitz_dom::LocalName::from("selected")).is_some();
            out.push((out.len(), node.text_content().trim().to_string(), selected));
            continue;
        }
        stack.extend(node.children.iter().rev());
    }
    out
}

pub struct Painter<'a> {
    pub doc: &'a BaseDocument,
    pub caches: &'a mut Caches,
}

impl Painter<'_> {
    fn k(&self) -> f32 {
        1.0 / self.doc.viewport().hidpi_scale
    }

    fn image(&mut self, data: &RasterImageData) -> Option<Arc<RenderImage>> {
        let key = data.data.id();
        if let Some(img) = self.caches.images.get(&key) {
            return Some(img.clone());
        }
        let mut bgra = data.data.data().to_vec();
        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        let buffer = image::RgbaImage::from_raw(data.width, data.height, bgra)?;
        let img = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
        self.caches.images.insert(key, img.clone());
        Some(img)
    }

    fn font_family(&mut self, font: &parley::FontData) -> Option<SharedString> {
        use skrifa::{MetadataProvider, string::StringId};
        let key = (font.data.id(), font.index);
        if let Some(name) = self.caches.fonts.get(&key) {
            return Some(name.clone());
        }
        let f = skrifa::FontRef::from_index(font.data.data(), font.index).ok()?;
        let read = |id| f.localized_strings(id).english_or_first().map(|s| s.to_string());
        let name = read(StringId::TYPOGRAPHIC_FAMILY_NAME).or_else(|| read(StringId::FAMILY_NAME))?;
        let name: SharedString = if name.starts_with('.') || name.starts_with("SF Pro") || name == "System Font" {
            ".SystemUIFont".into()
        } else {
            name.into()
        };
        self.caches.fonts.insert(key, name.clone());
        Some(name)
    }

    pub fn paint(&mut self, id: NodeId, ox: f32, oy: f32, out: &mut Vec<AnyElement>) {
        let doc = self.doc;
        let Some(node) = doc.get_node(id) else { return };
        let styles = node.primary_styles();
        if let Some(st) = &styles
            && (st.get_box().display.is_none() || st.get_effects().opacity == 0.0)
        {
            return;
        }
        let l = *node.final_layout();
        let (x, y) = (ox + l.location.x, oy + l.location.y);
        let visible = styles.as_ref().is_none_or(|st| st.get_inherited_box().visibility == Visibility::Visible);
        let opacity = styles.as_ref().map_or(1.0, |st| st.get_effects().opacity);

        let clip = styles.as_ref().is_some_and(|st| clips(st)) && node.id != doc.root_element().id;
        let group = clip || opacity < 1.0;
        let (gx, gy) = match (group, clip) {
            (false, _) => (0.0, 0.0),
            (true, true) => (x + l.border.left, y + l.border.top),
            (true, false) => (x, y),
        };
        let mut inner = vec![];
        if let (Some(st), true) = (&styles, visible) {
            if group && !clip {
                self.paint_box(node, st, 0.0, 0.0, 1.0, &mut inner);
            } else {
                self.paint_box(node, st, x, y, opacity, out);
            }
        }
        {
            let target = if group { &mut inner } else { &mut *out };
            let (cx, cy) = (x - gx, y - gy);
            if visible {
                self.paint_content(node, styles.as_ref().map(|s| &***s), cx, cy, target);
            }
            self.paint_children(node, cx, cy, target);
        }
        if group {
            out.push(
                div()
                    .absolute()
                    .left(px(gx))
                    .top(px(gy))
                    .when(clip, |d| {
                        d.w(px(l.size.width - l.border.left - l.border.right))
                            .h(px(l.size.height - l.border.top - l.border.bottom))
                            .overflow_hidden()
                    })
                    .opacity(opacity)
                    .children(inner)
                    .into_any_element(),
            );
        }
    }

    fn paint_children(&mut self, node: &Node, x: f32, y: f32, out: &mut Vec<AnyElement>) {
        let doc = self.doc;
        let scroll = *node.scroll_offset();
        let (sx, sy) = (x - scroll.x as f32, y - scroll.y as f32);
        let is_root = node.id == doc.root_element().id;
        let viewport = doc.viewport_scroll();
        if let Some(sc) = &node.stacking_context {
            for child in sc.neg_z_hoisted_children() {
                let p = child.position(doc.tree(), node.id);
                self.paint(child.node_id, x + p.x, y + p.y, out);
            }
        }
        let children = node.paint_children.borrow().clone().unwrap_or_default();
        for c in children {
            let Some(child) = doc.get_node(c) else { continue };
            let fixed = is_root && child.primary_styles().is_some_and(|st| st.get_box().position == Position::Fixed);
            let (dx, dy) = if fixed {
                (viewport.x as f32, viewport.y as f32)
            } else {
                child.lifted_paint_offset(node.id).map_or((0.0, 0.0), |p| (p.x, p.y))
            };
            self.paint(c, sx + dx, sy + dy, out);
        }
        if let Some(sc) = &node.stacking_context {
            for child in sc.pos_z_hoisted_children() {
                let p = child.position(doc.tree(), node.id);
                self.paint(child.node_id, x + p.x, y + p.y, out);
            }
        }
    }

    fn paint_box(&mut self, node: &Node, st: &ComputedValues, x: f32, y: f32, opacity: f32, out: &mut Vec<AnyElement>) {
        let l = *node.final_layout();
        let (w, h) = (l.size.width, l.size.height);
        let current = st.clone_color();
        let max_r = (w / 2.0).min(h / 2.0);
        let b = st.get_border();
        let r = |c: &BorderCornerRadius| c.0.width.0.resolve(CSSPixelLength::new(w)).px().min(max_r);
        let radii = [
            r(&b.border_top_left_radius),
            r(&b.border_top_right_radius),
            r(&b.border_bottom_right_radius),
            r(&b.border_bottom_left_radius),
        ];
        let shape = |d: Div| {
            d.absolute()
                .left(px(x))
                .top(px(y))
                .w(px(w))
                .h(px(h))
                .rounded_tl(px(radii[0]))
                .rounded_tr(px(radii[1]))
                .rounded_br(px(radii[2]))
                .rounded_bl(px(radii[3]))
                .opacity(opacity)
        };

        let shadows: Vec<BoxShadow> = st
            .get_effects()
            .box_shadow
            .0
            .iter()
            .map(|s| BoxShadow {
                color: hsla(s.base.color.resolve_to_absolute(&current)),
                offset: point(px(s.base.horizontal.px()), px(s.base.vertical.px())),
                blur_radius: px(s.base.blur.px() / 2.0),
                spread_radius: px(s.spread.px()),
                inset: s.inset,
            })
            .collect();
        let bg = hsla(st.get_background().background_color.resolve_to_absolute(&current));
        if bg.a > 0.0 || !shadows.is_empty() {
            out.push(shape(div()).bg(bg).shadow(shadows).into_any_element());
        }

        let angle_len = (w * w + h * h).sqrt();
        let element = node.element_data();
        let layers = &st.get_background().background_image.0;
        for (i, layer) in layers.iter().enumerate().rev() {
            match layer {
                Image::Gradient(g) => {
                    if let Some(fill) = gradient(g, &current, angle_len) {
                        out.push(shape(div()).bg(fill).into_any_element());
                    }
                }
                Image::Url(_) => {
                    let Some(ImageData::Raster(data)) =
                        element.and_then(|e| e.background_images.get(i)?.as_ref()).map(|r| &r.image)
                    else {
                        continue;
                    };
                    let Some(src) = self.image(data) else { continue };
                    let fit = match st.get_background().background_size.0.get(i).map(|s| format!("{s:?}")) {
                        Some(s) if s.contains("Cover") => ObjectFit::Cover,
                        Some(s) if s.contains("Contain") => ObjectFit::Contain,
                        _ => ObjectFit::None,
                    };
                    let picture = img(src)
                        .size_full()
                        .object_fit(fit)
                        .rounded_tl(px(radii[0]))
                        .rounded_tr(px(radii[1]))
                        .rounded_br(px(radii[2]))
                        .rounded_bl(px(radii[3]));
                    out.push(shape(div()).overflow_hidden().child(picture).into_any_element());
                }
                _ => {}
            }
        }

        let sides = [
            (l.border.top, &b.border_top_color),
            (l.border.right, &b.border_right_color),
            (l.border.bottom, &b.border_bottom_color),
            (l.border.left, &b.border_left_color),
        ];
        let colors: Vec<Option<Hsla>> = sides
            .iter()
            .map(|(width, c)| (*width > 0.0).then(|| hsla(c.resolve_to_absolute(&current))))
            .collect();
        let used: Vec<Hsla> = colors.iter().flatten().copied().collect();
        if let Some(first) = used.first() {
            if used.iter().all(|c| c == first) || radii.iter().any(|r| *r > 0.0) {
                out.push(
                    shape(div())
                        .border_color(*first)
                        .border_t(px(l.border.top))
                        .border_r(px(l.border.right))
                        .border_b(px(l.border.bottom))
                        .border_l(px(l.border.left))
                        .into_any_element(),
                );
            } else {
                let rects = [
                    (x, y, w, l.border.top),
                    (x + w - l.border.right, y, l.border.right, h),
                    (x, y + h - l.border.bottom, w, l.border.bottom),
                    (x, y, l.border.left, h),
                ];
                for ((rx, ry, rw, rh), color) in rects.into_iter().zip(&colors) {
                    if let Some(color) = color {
                        let rect = div().absolute().left(px(rx)).top(px(ry)).w(px(rw)).h(px(rh));
                        out.push(rect.bg(*color).opacity(opacity).into_any_element());
                    }
                }
            }
        }

        let o = st.get_outline();
        let ow = o.outline_width.0.to_f32_px();
        if ow > 0.0 && !format!("{:?}", o.outline_style).contains("None") {
            let off = o.outline_offset.to_f32_px() + ow;
            out.push(
                div()
                    .absolute()
                    .left(px(x - off))
                    .top(px(y - off))
                    .w(px(w + 2.0 * off))
                    .h(px(h + 2.0 * off))
                    .border(px(ow))
                    .border_color(hsla(o.outline_color.resolve_to_absolute(&current)))
                    .when(radii[0] > 0.0, |d| d.rounded(px(radii[0] + off)))
                    .into_any_element(),
            );
        }
    }

    fn paint_content(&mut self, node: &Node, styles: Option<&ComputedValues>, x: f32, y: f32, out: &mut Vec<AnyElement>) {
        let doc = self.doc;
        let k = self.k();
        let l = *node.final_layout();
        let element = node.element_data();
        let (cx, cy) = (x + l.padding.left + l.border.left, y + l.padding.top + l.border.top);
        let (cw, ch) = (l.content_box_width(), l.content_box_height());
        let color = styles.map_or(black(), |st| hsla(st.clone_color()));

        if let Some(ImageData::Raster(data)) = element.and_then(|e| e.image_data())
            && let Some(src) = self.image(data)
        {
            let fit = match styles.map(|st| st.get_position().object_fit) {
                Some(CssObjectFit::Contain) => ObjectFit::Contain,
                Some(CssObjectFit::Cover) => ObjectFit::Cover,
                Some(CssObjectFit::None) => ObjectFit::None,
                Some(CssObjectFit::ScaleDown) => ObjectFit::ScaleDown,
                _ => ObjectFit::Fill,
            };
            let r = styles.map_or(0.0, |st| {
                st.get_border().border_top_left_radius.0.width.0.resolve(CSSPixelLength::new(cw)).px().min(cw.min(ch) / 2.0)
            });
            out.push(
                img(src)
                    .absolute()
                    .left(px(cx))
                    .top(px(cy))
                    .w(px(cw))
                    .h(px(ch))
                    .object_fit(fit)
                    .rounded(px(r))
                    .into_any_element(),
            );
        }

        let tag = element.map(|e| e.name.local.to_string()).unwrap_or_default();
        let input_type = element
            .and_then(|e| e.attr(blitz_dom::LocalName::from("type")))
            .unwrap_or("")
            .to_ascii_lowercase();
        let font_size = styles.map_or(16.0, |st| st.get_font().font_size.computed_size().px());
        let accent = rgb(0x3355ff);

        if input_type == "radio" && element.and_then(|e| e.checkbox_input_checked()) == Some(false) {
            let side = l.size.width.min(l.size.height);
            out.push(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(y))
                    .size(px(side))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(0x8a909c))
                    .bg(white())
                    .into_any_element(),
            );
        }

        if element.and_then(|e| e.checkbox_input_checked()) == Some(true) {
            let side = l.size.width.min(l.size.height);
            let mark = div().absolute().left(px(x)).top(px(y)).size(px(side));
            out.push(if input_type == "radio" {
                let dot = side * 0.45;
                mark.rounded_full()
                    .border_1()
                    .border_color(accent)
                    .bg(white())
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(div().size(px(dot)).rounded_full().bg(accent))
                    .into_any_element()
            } else {
                mark.rounded(px(side / 5.0))
                    .bg(accent)
                    .text_color(white())
                    .text_size(px(side * 0.8))
                    .line_height(px(side))
                    .text_center()
                    .child("✓")
                    .into_any_element()
            });
        }

        if tag == "select" {
            let options = select_options(doc, node.id);
            let chosen = options.iter().find(|o| o.2).or(options.first());
            if let Some((_, text, _)) = chosen {
                out.push(
                    div()
                        .absolute()
                        .left(px(cx))
                        .top(px(cy))
                        .w(px(cw))
                        .h(px(ch))
                        .flex()
                        .items_center()
                        .text_size(px(font_size))
                        .text_color(color)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(text.clone())
                        .into_any_element(),
                );
            }
            out.push(
                div()
                    .absolute()
                    .left(px(x + l.size.width - l.border.right - 20.0))
                    .top(px(y))
                    .w(px(14.0))
                    .h(px(l.size.height))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(font_size))
                    .text_color(color.opacity(0.7))
                    .child("▾")
                    .into_any_element(),
            );
        }

        if tag == "input" && input_type == "range" {
            let attr = |n: &str| element.and_then(|e| e.attr(blitz_dom::LocalName::from(n))).and_then(|v| v.parse::<f32>().ok());
            let (min, max) = (attr("min").unwrap_or(0.0), attr("max").unwrap_or(100.0));
            let value = attr("value").unwrap_or((min + max) / 2.0);
            let t = if max > min { ((value - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
            let (track_y, thumb) = (y + l.size.height / 2.0, 14.0);
            let rail = |from: f32, to: f32, fill: Hsla| {
                div().absolute().left(px(from)).top(px(track_y - 2.0)).w(px((to - from).max(0.0))).h(px(4.0)).rounded_full().bg(fill).into_any_element()
            };
            out.push(rail(x, x + l.size.width, rgb(0xd1d5db).into()));
            out.push(rail(x, x + t * l.size.width, accent.into()));
            out.push(
                div()
                    .absolute()
                    .left(px(x + t * (l.size.width - thumb)))
                    .top(px(track_y - thumb / 2.0))
                    .size(px(thumb))
                    .rounded_full()
                    .bg(accent)
                    .border_2()
                    .border_color(white())
                    .into_any_element(),
            );
        }

        if let Some(input) = element.and_then(|e| e.text_input_data()) {
            let placeholder = element.and_then(|e| e.attr(blitz_dom::LocalName::from("placeholder")));
            if let (true, Some(placeholder)) = (input.editor.raw_text().is_empty(), placeholder) {
                out.push(
                    div()
                        .absolute()
                        .left(px(cx))
                        .top(px(cy))
                        .h(px(ch))
                        .flex()
                        .items_center()
                        .text_size(px(styles.map_or(16.0, |st| st.get_font().font_size.computed_size().px())))
                        .text_color(color.opacity(0.45))
                        .whitespace_nowrap()
                        .child(placeholder.to_string())
                        .into_any_element(),
                );
            }
            if doc.get_focussed_node_id() == Some(node.id)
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

        if let Some(li) = element.and_then(|e| e.list_item_data.as_deref())
            && let ListItemLayoutPosition::Outside(marker) = &li.position
        {
            let font_size = styles.map_or(16.0, |st| st.get_font().font_size.computed_size().px());
            let mk = 1.0 / marker.scale();
            let first_line = element.and_then(|e| e.inline_layout_data.as_ref()).and_then(|t| t.layout.lines().next());
            let marker_line = marker.lines().next();
            let baseline = first_line
                .or(marker_line)
                .map_or(font_size, |line| line.metrics().baseline * if first_line.is_some() { k } else { mk });
            let right = cx - l.padding.left - l.border.left;
            let shape = match &li.marker {
                Marker::Char('•') => Some((false, true)),
                Marker::Char('◦') => Some((false, false)),
                Marker::Char('▪') => Some((true, true)),
                _ => None,
            };
            if let Some((square, filled)) = shape {
                let d = (font_size * 0.36).round().max(4.0);
                out.push(
                    div()
                        .absolute()
                        .left(px(right - 8.0 - d))
                        .top(px(cy + baseline - font_size * 0.32 - d / 2.0))
                        .size(px(d))
                        .when(!square, |s| s.rounded_full())
                        .when(filled, |s| s.bg(color))
                        .when(!filled, |s| s.border_1().border_color(color))
                        .into_any_element(),
                );
            } else {
                let text = match &li.marker {
                    Marker::Char(c) => c.to_string(),
                    Marker::String(s) => s.clone(),
                };
                let (m_baseline, m_height) = marker_line.map_or((0.0, 0.0), |m| (m.metrics().baseline, m.metrics().line_height));
                out.push(
                    div()
                        .absolute()
                        .left(px(right - marker.full_width() * mk))
                        .top(px(cy + baseline - m_baseline * mk))
                        .text_size(px(font_size))
                        .line_height(px(m_height * mk))
                        .text_color(color)
                        .whitespace_nowrap()
                        .child(text)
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
        let Some((layout, text)) = text else { return };
        let masked = tag == "input" && input_type == "password";
        for line in layout.lines() {
            let mut clusters: Option<(std::ops::Range<usize>, Vec<parley::Cluster<'_, _>>, usize)> = None;
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(gr) = item else { continue };
                let run = gr.run();
                if clusters.as_ref().is_none_or(|(key, _, _)| *key != run.text_range()) {
                    clusters = Some((run.text_range(), run.visual_clusters().collect(), 0));
                }
                let (_, list, pos) = clusters.as_mut().unwrap();
                let (mut lo, mut hi) = (usize::MAX, 0);
                let mut advances = vec![];
                while let Some(c) = list.get(*pos).filter(|c| c.style_index() == gr.style_index()) {
                    lo = lo.min(c.text_range().start);
                    hi = hi.max(c.text_range().end);
                    advances.push(c.advance());
                    *pos += 1;
                }
                if masked {
                    let mut at = cx + gr.offset() * k;
                    for advance in advances {
                        let w = advance * k;
                        out.push(
                            div()
                                .absolute()
                                .left(px(at))
                                .top(px(cy + (gr.baseline() - run.font_metrics().ascent) * k))
                                .w(px(w.max(1.0)))
                                .h(px((run.font_metrics().ascent + run.font_metrics().descent) * k))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(run.font_size() * k))
                                .text_color(color)
                                .child("•")
                                .into_any_element(),
                        );
                        at += w;
                    }
                    continue;
                }
                let Some(s) = text.get(lo..hi) else { continue };
                let m = run.font_metrics();
                let Some(span) = doc.get_node(gr.style().brush.id).and_then(|n| n.primary_styles()) else {
                    continue;
                };
                let font = span.get_font();
                let deco = span.get_text().text_decoration_line;
                let shadow = span.get_inherited_text().text_shadow.0.first().map(|s| {
                    let c = hsla(s.color.resolve_to_absolute(&span.clone_color()));
                    (c, s.horizontal.px(), s.vertical.px())
                });
                let family = self.font_family(run.font()).unwrap_or_else(|| family(&span));
                let glyphs = |color: Hsla, dx: f32, dy: f32| {
                    div()
                        .absolute()
                        .left(px(cx + gr.offset() * k + dx))
                        .top(px(cy + (gr.baseline() - m.ascent) * k + dy))
                        .text_size(px(run.font_size() * k))
                        .line_height(px((m.ascent + m.descent) * k))
                        .text_color(color)
                        .font_family(family.clone())
                        .font_weight(FontWeight(font.font_weight.value()))
                        .when(font.font_style != FontStyle::NORMAL, |d| d.italic())
                        .when(deco.contains(TextDecorationLine::UNDERLINE), |d| d.underline())
                        .when(deco.contains(TextDecorationLine::LINE_THROUGH), |d| d.line_through())
                        .whitespace_nowrap()
                        .child(s.to_string())
                        .into_any_element()
                };
                if let Some((c, dx, dy)) = shadow {
                    out.push(glyphs(c, dx, dy));
                }
                out.push(glyphs(hsla(span.clone_color()), 0.0, 0.0));
            }
        }
    }
}
