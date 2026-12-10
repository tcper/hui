use blitz_dom::node::{ImageData, ListItemLayoutPosition, Marker, RasterImageData, SvgImageData};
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
        Some(SingleFontFamily::Generic(GenericFontFamily::Monospace)) => crate::platform::MONOSPACE_FONT.into(),
        Some(SingleFontFamily::FamilyName(n)) => n.name.to_string().into(),
        _ => crate::platform::SYSTEM_UI_FONT.into(),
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

type Stops = Vec<(Hsla, f32)>;

/// CSS color stops as (color, position from 0 to 1 along a line of `len` px), with missing
/// positions filled in and positions made non-decreasing, as the spec says.
fn color_stops(
    items: &[GenericGradientItem<style::values::computed::Color, style::values::computed::LengthPercentage>],
    current: &AbsoluteColor,
    len: f32,
) -> Stops {
    let mut stops: Vec<(Hsla, Option<f32>)> = items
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
    let n = stops.len();
    if n == 0 {
        return vec![];
    }
    stops[0].1.get_or_insert(0.0);
    stops[n - 1].1.get_or_insert(1.0);
    let mut max = f32::MIN;
    for p in stops.iter_mut().filter_map(|s| s.1.as_mut()) {
        *p = p.max(max);
        max = *p;
    }
    let mut i = 1;
    while i < n {
        if stops[i].1.is_none() {
            let end = (i..n).find(|&j| stops[j].1.is_some()).unwrap();
            let (a, b) = (stops[i - 1].1.unwrap(), stops[end].1.unwrap());
            for (j, stop) in stops[i..end].iter_mut().enumerate() {
                stop.1 = Some(a + (b - a) * (j + 1) as f32 / (end - i + 1) as f32);
            }
            i = end;
        }
        i += 1;
    }
    stops.into_iter().map(|(c, p)| (c, p.unwrap())).collect()
}

fn color_at(stops: &[(Hsla, f32)], t: f32) -> Hsla {
    let Some(i) = stops.iter().position(|s| s.1 >= t) else { return stops[stops.len() - 1].0 };
    if i == 0 || stops[i].1 <= stops[i - 1].1 {
        return stops[i].0;
    }
    let ((a, pa), (b, pb)) = (stops[i - 1], stops[i]);
    let f = (t - pa) / (pb - pa);
    let (a, b) = (Rgba::from(a), Rgba::from(b));
    let alpha = a.a + (b.a - a.a) * f;
    let mix = |x: f32, y: f32| if alpha > 0.0 { (x * a.a + (y * b.a - x * a.a) * f) / alpha } else { 0.0 };
    Rgba { r: mix(a.r, b.r), g: mix(a.g, b.g), b: mix(a.b, b.b), a: alpha }.into()
}

type Band = ((f32, f32, f32, f32), Background);

/// A linear gradient as bands of two-stop GPUI gradients, each with its rect inside the box.
// ponytail: GPUI gradients have two stops, so a diagonal gradient keeps only its first and last stops
fn gradient(g: &Gradient, current: &AbsoluteColor, w: f32, h: f32) -> Vec<Band> {
    let Gradient::Linear { direction, items, .. } = g else { return vec![] };
    let angle = line_angle(direction).rem_euclid(360.0);
    let len = (w * angle.to_radians().sin()).abs() + (h * angle.to_radians().cos()).abs();
    let stops = color_stops(items, current, len);
    let n = stops.len();
    if n == 0 {
        return vec![];
    }
    let (first, last) = (stops[0], stops[n - 1]);
    if n <= 2 || ![0.0, 90.0, 180.0, 270.0].contains(&angle) {
        let fill = linear_gradient(angle, linear_color_stop(first.0, first.1), linear_color_stop(last.0, last.1));
        return vec![((0.0, 0.0, w, h), fill)];
    }
    let points: Stops =
        std::iter::once((first.0, 0.0)).chain(stops).chain(std::iter::once((last.0, 1.0))).map(|(c, p)| (c, p.clamp(0.0, 1.0))).collect();
    points
        .windows(2)
        .filter(|ab| ab[1].1 > ab[0].1)
        .map(|ab| {
            let ((ca, s), (cb, e)) = (ab[0], ab[1]);
            let rect = match angle as u32 {
                180 => (0.0, s * h, w, (e - s) * h),
                0 => (0.0, (1.0 - e) * h, w, (e - s) * h),
                90 => (s * w, 0.0, (e - s) * w, h),
                _ => ((1.0 - e) * w, 0.0, (e - s) * w, h),
            };
            (rect, linear_gradient(angle, linear_color_stop(ca, 0.0), linear_color_stop(cb, 1.0)))
        })
        .collect()
}

/// A radial gradient's centre, radii and stops, in the box's coordinates.
fn radial(g: &Gradient, current: &AbsoluteColor, w: f32, h: f32) -> Option<(f32, f32, f32, f32, Stops)> {
    use std::f32::consts::SQRT_2;
    use style::values::generics::image::{Circle, EndingShape, Ellipse, ShapeExtent};
    let Gradient::Radial { shape, position, items, .. } = g else { return None };
    let cx = position.horizontal.resolve(CSSPixelLength::new(w)).px();
    let cy = position.vertical.resolve(CSSPixelLength::new(h)).px();
    let (near_x, far_x) = (cx.min(w - cx).abs(), cx.max(w - cx).abs());
    let (near_y, far_y) = (cy.min(h - cy).abs(), cy.max(h - cy).abs());
    let (rx, ry) = match shape {
        EndingShape::Circle(Circle::Radius(r)) => (r.0.px(), r.0.px()),
        EndingShape::Circle(Circle::Extent(e)) => {
            let r = match e {
                ShapeExtent::ClosestSide | ShapeExtent::Contain => near_x.min(near_y),
                ShapeExtent::FarthestSide => far_x.max(far_y),
                ShapeExtent::ClosestCorner => near_x.hypot(near_y),
                ShapeExtent::FarthestCorner | ShapeExtent::Cover => far_x.hypot(far_y),
            };
            (r, r)
        }
        EndingShape::Ellipse(Ellipse::Radii(a, b)) => {
            (a.0.resolve(CSSPixelLength::new(w)).px(), b.0.resolve(CSSPixelLength::new(h)).px())
        }
        EndingShape::Ellipse(Ellipse::Extent(e)) => match e {
            ShapeExtent::ClosestSide | ShapeExtent::Contain => (near_x, near_y),
            ShapeExtent::FarthestSide => (far_x, far_y),
            ShapeExtent::ClosestCorner => (near_x * SQRT_2, near_y * SQRT_2),
            ShapeExtent::FarthestCorner | ShapeExtent::Cover => (far_x * SQRT_2, far_y * SQRT_2),
        },
    };
    let stops = color_stops(items, current, rx.max(1.0));
    (!stops.is_empty() && rx > 0.0 && ry > 0.0).then_some((cx, cy, rx, ry, stops))
}

/// The rounded-rect contour inside `inset` (top, right, bottom, left), as four corner arcs
/// clockwise from the top-left, each from its first side to its second.
fn corner_arcs(w: f32, h: f32, radii: [(f32, f32); 4], inset: [f32; 4]) -> [Vec<(f32, f32)>; 4] {
    use std::f32::consts::PI;
    let (x0, y0, x1, y1) = (inset[3], inset[0], w - inset[1], h - inset[2]);
    let shrink = |(rx, ry): (f32, f32), sx: f32, sy: f32| ((rx - sx).max(0.0), (ry - sy).max(0.0));
    let r = [
        shrink(radii[0], inset[3], inset[0]),
        shrink(radii[1], inset[1], inset[0]),
        shrink(radii[2], inset[1], inset[2]),
        shrink(radii[3], inset[3], inset[2]),
    ];
    let centers = [
        (x0 + r[0].0, y0 + r[0].1),
        (x1 - r[1].0, y0 + r[1].1),
        (x1 - r[2].0, y1 - r[2].1),
        (x0 + r[3].0, y1 - r[3].1),
    ];
    std::array::from_fn(|i| {
        let start = PI + i as f32 * PI / 2.0;
        (0..=8)
            .map(|j| {
                let a = start + j as f32 / 8.0 * PI / 2.0;
                (centers[i].0 + r[i].0 * a.cos(), centers[i].1 + r[i].1 * a.sin())
            })
            .collect()
    })
}

/// Draws a box's background color and borders as paths, so they can be rotated or scaled
/// about the box's centre by `linear` ([a, b, c, d] of an affine) and have elliptical corners
/// and a different color on each rounded side.
fn box_paths(w: f32, h: f32, radii: [(f32, f32); 4], borders: [f32; 4], bg: Hsla, colors: [Option<Hsla>; 4], linear: [f32; 4]) -> impl IntoElement {
    let outer = corner_arcs(w, h, radii, [0.0; 4]);
    let inner = corner_arcs(w, h, radii, borders);
    canvas(|_, _, _| (), move |bounds: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
        let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
        let [a, b, c, d] = linear;
        let map = |&(px_, py_): &(f32, f32)| {
            let (dx, dy) = (px_ - w / 2.0, py_ - h / 2.0);
            point(px(ox + w / 2.0 + a * dx + c * dy), px(oy + h / 2.0 + b * dx + d * dy))
        };
        let mut fill_polygon = |points: Vec<Point<Pixels>>, color: Hsla| {
            let mut path = PathBuilder::fill();
            path.add_polygon(&points, true);
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        };
        if bg.a > 0.0 {
            fill_polygon(outer.iter().flatten().map(map).collect(), bg);
        }
        for side in 0..4 {
            let Some(color) = colors[side].filter(|_| borders[side] > 0.0) else { continue };
            let next = (side + 1) % 4;
            let outer_edge = outer[side][4..].iter().chain(&outer[next][..=4]);
            let inner_edge = inner[side][4..].iter().chain(&inner[next][..=4]).collect::<Vec<_>>();
            fill_polygon(outer_edge.chain(inner_edge.into_iter().rev()).map(map).collect(), color);
        }
    })
    .size_full()
}

fn clips(st: &ComputedValues) -> bool {
    let b = st.get_box();
    b.overflow_x != Overflow::Visible || b.overflow_y != Overflow::Visible
}

/// An emoji drawn by Core Text and its `[left, top, width, height]` from the pen position.
type Emoji = (Arc<RenderImage>, [f32; 4]);

#[derive(Default)]
pub struct Caches {
    images: HashMap<u64, Arc<RenderImage>>,
    fonts: HashMap<(u64, u32), SharedString>,
    sprites: HashMap<String, String>,
    /// Each font's Core Text name if it is a colour (emoji) font.
    color_fonts: HashMap<(u64, u32), Option<String>>,
    /// Emoji drawn by Core Text, keyed by font, glyph and device pixel size: the image and
    /// its `[left, top, width, height]` from the pen position, in device pixels.
    emoji: HashMap<(String, u32, u32), Option<Emoji>>,
}

/// The value of attribute `name` in a start tag such as `<use href="a.svg#b">`.
fn tag_attr<'t>(tag: &'t str, name: &str) -> Option<&'t str> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    tag[start..].split('"').next()
}

fn rasterize(tree: &resvg::usvg::Tree, transform: resvg::tiny_skia::Transform, pw: u32, ph: u32) -> Option<Arc<RenderImage>> {
    let mut pixmap = resvg::tiny_skia::Pixmap::new(pw.max(1), ph.max(1))?;
    resvg::render(tree, transform, &mut pixmap.as_mut());
    let bgra: Vec<u8> = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.blue(), c.green(), c.red(), c.alpha()]
        })
        .collect();
    let buffer = image::RgbaImage::from_raw(pixmap.width(), pixmap.height(), bgra)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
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

/// How long the caret of a text input stays on, then off: the composer's rhythm.
const BLINK: std::time::Duration = std::time::Duration::from_millis(530);

/// Whether the caret shows `since` it last moved, and how long until that changes.
pub fn caret_on(since: std::time::Duration) -> (bool, std::time::Duration) {
    let n = (since.as_millis() / BLINK.as_millis()) as u32;
    (n.is_multiple_of(2), BLINK * (n + 1) - since)
}

/// What the focused text input's caret looks like: it changes when the caret moves or the
/// text changes, which restarts the blink.
pub fn caret_key(doc: &BaseDocument) -> Option<String> {
    let id = doc.get_focussed_node_id()?;
    let input = doc.get_node(id)?.element_data()?.text_input_data()?;
    Some(format!("{id:?} {:?} {}", input.editor.cursor_geometry(1.5), input.editor.raw_text().len()))
}

pub struct Painter<'a> {
    doc: &'a BaseDocument,
    caches: &'a mut Caches,
    files: &'a crate::files::Files,
    /// Where the current coordinate space sits in the window: elements inside a clipped or
    /// translucent group are positioned relative to that group.
    origin: (f32, f32),
    /// The visible part of the window, `[left, top, right, bottom]`, narrowed by each
    /// clipping ancestor. Nodes drawn wholly outside it are skipped.
    visible: [f32; 4],
    /// Whether a scrollbar drawn this frame is fading out, so another frame is needed.
    pub fading: bool,
    /// Whether a text input's caret is in the on half of its blink.
    pub caret_on: bool,
    /// The selected byte range of each text block's layout text.
    selection: HashMap<NodeId, (usize, usize)>,
}

impl<'a> Painter<'a> {
    pub fn new(doc: &'a BaseDocument, caches: &'a mut Caches, files: &'a crate::files::Files) -> Self {
        let scale = doc.viewport().hidpi_scale;
        let (w, h) = doc.viewport().window_size;
        let visible = [0.0, 0.0, w as f32 / scale, h as f32 / scale];
        let selection = doc.get_text_selection_ranges().into_iter().map(|(id, start, end)| (id, (start, end))).collect();
        Painter { doc, caches, files, origin: (0.0, 0.0), visible, fading: false, caret_on: true, selection }
    }

    /// Whether a node at `x, y` (in the current space) can draw anything visible: its box,
    /// or the content overflowing it in any direction. The slack covers shadows and outlines,
    /// which are drawn outside the box but are not overflow.
    fn can_show(&self, x: f32, y: f32, node: &blitz_dom::node::Node) -> bool {
        const SLACK: f32 = 64.0;
        let layout = node.final_layout();
        let over = layout.scrollable_overflow_rect.rect();
        let (x0, y0) = (self.origin.0 + x + over.left.min(0.0), self.origin.1 + y + over.top.min(0.0));
        let (x1, y1) = (self.origin.0 + x + over.right.max(layout.size.width), self.origin.1 + y + over.bottom.max(layout.size.height));
        let [left, top, right, bottom] = self.visible;
        x1 + SLACK >= left && x0 - SLACK <= right && y1 + SLACK >= top && y0 - SLACK <= bottom
    }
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

    /// An SVG rasterized for a `w` x `h` CSS px box at the screen's scale.
    fn svg(&mut self, svg: &SvgImageData, w: f32, h: f32) -> Option<Arc<RenderImage>> {
        let scale = 1.0 / self.k();
        let (pw, ph) = ((w * scale).ceil() as u32, (h * scale).ceil() as u32);
        let key = (Arc::as_ptr(&svg.tree) as u64) ^ ((pw as u64) << 32) ^ (ph as u64).rotate_left(48);
        if let Some(img) = self.caches.images.get(&key) {
            return Some(img.clone());
        }
        let transform = resvg::tiny_skia::Transform::from_scale(scale, scale).pre_concat(svg.viewport_transform(w, h));
        let img = rasterize(&svg.tree, transform, pw, ph)?;
        self.caches.images.insert(key, img.clone());
        Some(img)
    }

    /// The `<symbol id>` from an SVG file in the app, as a nested `<svg>` that fills its box.
    fn symbol(&mut self, file: &str, id: &str) -> Option<String> {
        if !self.caches.sprites.contains_key(file) {
            let text = self.files.read(file).unwrap_or_default();
            self.caches.sprites.insert(file.to_string(), text);
        }
        let text = &self.caches.sprites[file];
        let at = text.find(&format!("id=\"{id}\""))?;
        let start = text[..at].rfind("<symbol")?;
        let open_end = start + text[start..].find('>')? + 1;
        let end = open_end + text[open_end..].find("</symbol>")?;
        let view_box = tag_attr(&text[start..open_end], "viewBox").map(|v| format!(" viewBox=\"{v}\"")).unwrap_or_default();
        Some(format!("<svg{view_box} width=\"100%\" height=\"100%\">{}</svg>", &text[open_end..end]))
    }

    /// An inline `<svg>` that uses symbols from another file (`<use href="icons.svg#name">`),
    /// which the SVG parser cannot load, drawn with those symbols copied in.
    fn sprite(&mut self, node: &Node, color: Hsla, w: f32, h: f32) -> Option<Arc<RenderImage>> {
        use std::hash::{Hash, Hasher};
        let html = node.outer_html();
        if !html.contains("<use") {
            return None;
        }
        let scale = 1.0 / self.k();
        let (pw, ph) = ((w * scale).ceil() as u32, (h * scale).ceil() as u32);
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (&html, pw, ph, format!("{color:?}")).hash(&mut hasher);
        let key = hasher.finish();
        if let Some(img) = self.caches.images.get(&key) {
            return Some(img.clone());
        }
        let mut svg = String::new();
        let mut rest = html.as_str();
        let mut external = false;
        while let Some(i) = rest.find("<use") {
            svg.push_str(&rest[..i]);
            let end = i + rest[i..].find('>')? + 1;
            let tag = &rest[i..end];
            rest = rest[end..].strip_prefix("</use>").unwrap_or(&rest[end..]);
            let href = tag_attr(tag, "href").or_else(|| tag_attr(tag, "xlink:href"));
            match href.and_then(|h| h.split_once('#')).filter(|(file, _)| !file.is_empty()) {
                Some((file, id)) => {
                    external = true;
                    svg.push_str(&self.symbol(file, id).unwrap_or_default());
                }
                None => {
                    svg.push_str(tag);
                    if !tag.ends_with("/>") {
                        svg.push_str("</use>");
                    }
                }
            }
        }
        if !external {
            return None;
        }
        svg.push_str(rest);
        let c = Rgba::from(color);
        let hex = format!("#{:02x}{:02x}{:02x}", (c.r * 255.0) as u8, (c.g * 255.0) as u8, (c.b * 255.0) as u8);
        let mut root = format!("<svg color=\"{hex}\"");
        if !svg[..svg.find('>')?].contains("xmlns=") {
            root += " xmlns=\"http://www.w3.org/2000/svg\"";
        }
        if tag_attr(&svg[..svg.find('>')?], "viewBox").is_none() {
            root += &format!(" width=\"{w}\" height=\"{h}\"");
        }
        let svg = svg.replacen("<svg", &root, 1);
        let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).ok()?;
        let size = tree.size();
        let fit = (w / size.width()).min(h / size.height());
        let (dx, dy) = ((w - size.width() * fit) / 2.0, (h - size.height() * fit) / 2.0);
        let transform = resvg::tiny_skia::Transform::from_row(fit * scale, 0.0, 0.0, fit * scale, dx * scale, dy * scale);
        let img = rasterize(&tree, transform, pw, ph)?;
        self.caches.images.insert(key, img.clone());
        Some(img)
    }

    fn picture(&mut self, data: &ImageData, w: f32, h: f32) -> Option<Arc<RenderImage>> {
        match data {
            ImageData::Raster(raster) => self.image(raster),
            ImageData::Svg(svg) => self.svg(svg, w, h),
            _ => None,
        }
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
            crate::platform::SYSTEM_UI_FONT.into()
        } else {
            name.into()
        };
        self.caches.fonts.insert(key, name.clone());
        Some(name)
    }

    fn color_font(&mut self, font: &parley::FontData) -> Option<String> {
        let key = (font.data.id(), font.index);
        self.caches.color_fonts.entry(key).or_insert_with(|| crate::platform::color_font_name(font.data.data(), font.index)).clone()
    }

    fn emoji(&mut self, font: &str, glyph: u32, size: f32) -> Option<Emoji> {
        let key = (font.to_string(), glyph, size.to_bits());
        self.caches
            .emoji
            .entry(key)
            .or_insert_with(|| {
                let r = crate::platform::rasterize_emoji(font, glyph as u16, size)?;
                let buffer = image::RgbaImage::from_raw(r.width, r.height, r.bgra)?;
                let image = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
                Some((image, [r.left, r.top, r.width as f32, r.height as f32]))
            })
            .clone()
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
        let (x, y) = match node.transform().as_deref() {
            // ponytail: GPUI cannot rotate or scale a layer, so only where the box's centre moves is drawn
            Some(t) => {
                let [a, b, c, d, e, f] = t.as_coeffs();
                let (cx, cy) = (l.size.width as f64 / 2.0, l.size.height as f64 / 2.0);
                let k = self.k() as f64;
                (x + (a * cx + c * cy + e * k - cx) as f32, y + (b * cx + d * cy + f * k - cy) as f32)
            }
            None => (x, y),
        };
        if node.transform().is_none() && !self.can_show(x, y, node) {
            return;
        }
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
            let saved = (self.origin, self.visible);
            if group {
                self.origin = (self.origin.0 + gx, self.origin.1 + gy);
            }
            if clip {
                let (ax, ay) = self.origin;
                let [left, top, right, bottom] = self.visible;
                let (w, h) = (l.size.width - l.border.left - l.border.right, l.size.height - l.border.top - l.border.bottom);
                self.visible = [left.max(ax), top.max(ay), right.min(ax + w), bottom.min(ay + h)];
            }
            let target = if group { &mut inner } else { &mut *out };
            let (cx, cy) = (x - gx, y - gy);
            if visible {
                self.paint_content(node, styles.as_ref().map(|s| &***s), cx, cy, target);
            }
            self.paint_children(node, cx, cy, target);
            if clip {
                self.scrollbars(node, cx, cy, target);
            }
            (self.origin, self.visible) = saved;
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

    /// Overlay scrollbar thumbs over the edges of a scroll container whose box is at `x, y`.
    /// Blitz decides when they show and fade, and handles hovering and dragging them.
    fn scrollbars(&mut self, node: &Node, x: f32, y: f32, out: &mut Vec<AnyElement>) {
        use blitz_dom::node::ScrollbarRef;
        use taffy::AbsoluteAxis;
        let doc = self.doc;
        let opacity = doc.scrollbar_opacity(node.id);
        if opacity == 0.0 {
            return;
        }
        let dark = doc.viewport().color_scheme == blitz_traits::shell::ColorScheme::Dark;
        let [rest, hover, active, edge] = if dark {
            [(214, 0.70), (190, 0.87), (172, 1.0), (0, 0.4)]
        } else {
            [(128, 0.70), (152, 0.87), (170, 1.0), (255, 0.4)]
        };
        let gray = |(v, a): (u8, f32)| Hsla::from(Rgba { r: v as f32 / 255.0, g: v as f32 / 255.0, b: v as f32 / 255.0, a: a * opacity });
        for axis in [AbsoluteAxis::Vertical, AbsoluteAxis::Horizontal] {
            let Some(t) = node.scrollbar_thumb(axis).filter(|_| node.wants_scrollbar(axis)) else { continue };
            let this = Some(ScrollbarRef { node_id: node.id, axis });
            let color = if doc.scrollbar_drag_target() == this {
                active
            } else if doc.hovered_scrollbar() == this {
                hover
            } else {
                self.fading = true;
                rest
            };
            let (w, h) = (t.width() as f32, t.height() as f32);
            out.push(
                div()
                    .absolute()
                    .left(px(x + t.x0 as f32))
                    .top(px(y + t.y0 as f32))
                    .w(px(w))
                    .h(px(h))
                    .rounded(px(w.min(h) / 2.0))
                    .bg(gray(color))
                    .border_1()
                    .border_color(gray(edge))
                    .into_any_element(),
            );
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
        let ellipse = |c: &BorderCornerRadius| {
            (c.0.width.0.resolve(CSSPixelLength::new(w)).px(), c.0.height.0.resolve(CSSPixelLength::new(h)).px())
        };
        let mut corners = [
            ellipse(&b.border_top_left_radius),
            ellipse(&b.border_top_right_radius),
            ellipse(&b.border_bottom_right_radius),
            ellipse(&b.border_bottom_left_radius),
        ];
        let fit = [w / (corners[0].0 + corners[1].0), w / (corners[3].0 + corners[2].0), h / (corners[0].1 + corners[3].1), h / (corners[1].1 + corners[2].1)]
            .into_iter()
            .fold(1.0f32, f32::min);
        for c in &mut corners {
            *c = (c.0 * fit, c.1 * fit);
        }
        let linear = node.transform().as_deref().map(|t| {
            let [a, b, c, d, _, _] = t.as_coeffs();
            [a as f32, b as f32, c as f32, d as f32]
        });
        let linear = linear.filter(|m| *m != [1.0, 0.0, 0.0, 1.0]);
        let border_widths = [l.border.top, l.border.right, l.border.bottom, l.border.left];
        let side_colors = [&b.border_top_color, &b.border_right_color, &b.border_bottom_color, &b.border_left_color];
        let colors: [Option<Hsla>; 4] =
            std::array::from_fn(|i| (border_widths[i] > 0.0).then(|| hsla(side_colors[i].resolve_to_absolute(&current))));
        let used: Vec<Hsla> = colors.iter().flatten().copied().collect();
        let multicolor = used.iter().any(|c| *c != used[0]);
        let elliptical = corners.iter().any(|(a, b)| (a - b).abs() > 0.5);
        let has_images = st.get_background().background_image.0.iter().any(|i| !matches!(i, Image::None));
        let paths = linear.is_some() || multicolor || (elliptical && !has_images);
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
        if paths {
            if linear.is_none() && !shadows.is_empty() {
                out.push(shape(div()).shadow(shadows).into_any_element());
            }
            let boxed = box_paths(w, h, corners, border_widths, bg, colors, linear.unwrap_or([1.0, 0.0, 0.0, 1.0]));
            out.push(div().absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).opacity(opacity).child(boxed).into_any_element());
            if linear.is_some() {
                // ponytail: rotated or scaled boxes draw only their background color and borders
                return;
            }
        } else if bg.a > 0.0 || !shadows.is_empty() {
            out.push(shape(div()).bg(bg).shadow(shadows).into_any_element());
        }

        let element = node.element_data();
        let layers = &st.get_background().background_image.0;
        for (i, layer) in layers.iter().enumerate().rev() {
            match layer {
                Image::Gradient(g) if matches!(**g, Gradient::Radial { .. }) => {
                    let Some((cx, cy, rx, ry, stops)) = radial(g, &current, w, h) else { continue };
                    // ponytail: GPUI has no radial gradient; 48 nested ellipses stand in for a smooth ramp
                    let rings = 48;
                    let paint = move |bounds: Bounds<Pixels>, _: (), window: &mut Window, _: &mut App| {
                        let o = bounds.origin;
                        let ellipse = |t: f32| -> Vec<Point<Pixels>> {
                            (0..=64)
                                .map(|j| {
                                    let a = j as f32 / 64.0 * std::f32::consts::TAU;
                                    point(o.x + px(cx + rx * t * a.cos()), o.y + px(cy + ry * t * a.sin()))
                                })
                                .collect()
                        };
                        // Each ring is one polygon, its outer edge then its inner edge backwards,
                        // so rings never overlap and translucent stops do not add up.
                        let mut ring = |outer: Vec<Point<Pixels>>, inner: Vec<Point<Pixels>>, color: Hsla| {
                            let mut path = PathBuilder::fill();
                            let points: Vec<Point<Pixels>> = outer.into_iter().chain(inner.into_iter().rev()).collect();
                            path.add_polygon(&points, true);
                            if let Ok(path) = path.build() {
                                window.paint_path(path, color);
                            }
                        };
                        let beyond = 2.0 * (w + h) / rx.min(ry) + 1.0;
                        ring(ellipse(beyond), ellipse(1.0), stops[stops.len() - 1].0);
                        for i in 1..=rings {
                            let (t0, t1) = ((i - 1) as f32 / rings as f32, i as f32 / rings as f32);
                            let color = color_at(&stops, (t0 + t1) / 2.0);
                            let seam = if color.a >= 1.0 { 0.5 / rx.max(ry) } else { 0.0 };
                            ring(ellipse(t1), ellipse((t0 - seam).max(0.0)), color);
                        }
                    };
                    out.push(shape(div()).overflow_hidden().child(canvas(|_, _, _| (), paint).size_full()).into_any_element());
                }
                Image::Gradient(g) => {
                    for ((bx, by, bw, bh), fill) in gradient(g, &current, w, h) {
                        let near = |a: f32, b: f32| (a - b).abs() < 0.5;
                        let (left, top, right, bottom) = (near(bx, 0.0), near(by, 0.0), near(bx + bw, w), near(by + bh, h));
                        let r = |i: usize, touches: bool| px(if touches { radii[i] } else { 0.0 });
                        let band = div()
                            .absolute()
                            .left(px(x + bx))
                            .top(px(y + by))
                            .w(px(bw))
                            .h(px(bh))
                            .rounded_tl(r(0, top && left))
                            .rounded_tr(r(1, top && right))
                            .rounded_br(r(2, bottom && right))
                            .rounded_bl(r(3, bottom && left))
                            .opacity(opacity)
                            .bg(fill);
                        out.push(band.into_any_element());
                    }
                }
                Image::Url(_) => {
                    let Some(data) = element.and_then(|e| e.background_images.get(i)?.as_ref()).map(|r| &r.image) else {
                        continue;
                    };
                    let Some(src) = self.picture(data, w, h) else { continue };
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

        if let (false, Some(first)) = (paths, used.first()) {
            out.push(
                shape(div())
                    .border_color(*first)
                    .border_t(px(l.border.top))
                    .border_r(px(l.border.right))
                    .border_b(px(l.border.bottom))
                    .border_l(px(l.border.left))
                    .into_any_element(),
            );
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

}

/// Where an inline element paints its background and border on each line it spans,
/// `[left, top, right, bottom]` relative to its inline root's border box. Vertically that is
/// its text's font ascent to descent, widened by its padding and border, as browsers paint
/// it; Blitz's fragment boxes span the whole line box, which is right for `getClientRects`.
pub fn inline_paint_boxes(node: &Node) -> Vec<[f32; 4]> {
    let (Some(boxes), Some(root)) = (node.inline_fragment_boxes(), node.inline_root_ancestor()) else { return vec![] };
    let Some(data) = root.element_data().and_then(|e| e.inline_layout_data.as_ref()) else { return vec![] };
    let Some(st) = node.primary_styles() else { return vec![] };
    let scale = data.layout.scale();
    let inset = root.unrounded_layout().padding.top + root.unrounded_layout().border.top;
    let origin = inset + data.block_offset;
    let doc = node.tree();
    let inside = |mut id: NodeId| loop {
        if id == node.id {
            return true;
        }
        match doc.get(id).and_then(|n| n.parent) {
            Some(parent) if id != root.id => id = parent,
            _ => return false,
        }
    };
    let lines = data.layout.lines().filter_map(|line| {
        let mut extent: Option<(f32, f32)> = None;
        for item in line.items() {
            let (top, bottom) = match item {
                PositionedLayoutItem::GlyphRun(run) if inside(run.style().brush.id) => {
                    let m = run.run().font_metrics();
                    (run.baseline() - m.ascent, run.baseline() + m.descent)
                }
                PositionedLayoutItem::InlineBox(b) if inside(NodeId::from_u64(b.id)) => (b.y, b.y + b.height),
                _ => continue,
            };
            extent = Some(extent.map_or((top, bottom), |(t, b)| (t.min(top), b.max(bottom))));
        }
        extent
    });
    let (p, b) = (st.get_padding(), st.get_border());
    let pad = |v: &style::values::computed::NonNegativeLengthPercentage| v.0.resolve(CSSPixelLength::new(0.0)).px();
    let edge = |w: f32, none: bool| if none { 0.0 } else { w };
    let above = pad(&p.padding_top) + edge(b.border_top_width.0.to_f32_px(), b.border_top_style.none_or_hidden());
    let below = pad(&p.padding_bottom) + edge(b.border_bottom_width.0.to_f32_px(), b.border_bottom_style.none_or_hidden());
    boxes
        .zip(lines)
        .map(|(r, (top, bottom))| [r.left, origin + top / scale - above, r.right, origin + bottom / scale + below])
        .collect()
}

impl Painter<'_> {
    /// Backgrounds and borders of the inline elements (`<span>`, `<code>`, `<a>`) inside an
    /// inline root at `x, y`, one box per line they cover, drawn under the text.
    /// ponytail: each line's box gets every rounded corner and border side (CSS would slice
    /// them where the element wraps).
    fn inline_backgrounds(&mut self, root: &Node, x: f32, y: f32, out: &mut Vec<AnyElement>) {
        for &child in root.children.iter() {
            let Some(node) = self.doc.get_node(child) else { continue };
            if node.inline_fragment_boxes().is_none() {
                continue;
            }
            if let Some(st) = node.primary_styles() {
                let current = st.clone_color();
                let bg = hsla(st.get_background().background_color.resolve_to_absolute(&current));
                let b = st.get_border();
                // Stylo keeps the width of a border whose style is none
                let width = if b.border_top_style.none_or_hidden() { 0.0 } else { b.border_top_width.0.to_f32_px() };
                let border = hsla(b.border_top_color.resolve_to_absolute(&current));
                let radius = b.border_top_left_radius.0.width.0.resolve(CSSPixelLength::new(0.0)).px();
                if bg.a > 0.0 || (width > 0.0 && border.a > 0.0) {
                    for [left, top, right, bottom] in inline_paint_boxes(node) {
                        let mut d = div()
                            .absolute()
                            .left(px(x + left))
                            .top(px(y + top))
                            .w(px(right - left))
                            .h(px(bottom - top))
                            .rounded(px(radius))
                            .bg(bg);
                        if width > 0.0 {
                            d = d.border(px(width)).border_color(border);
                        }
                        out.push(d.into_any_element());
                    }
                }
            }
            self.inline_backgrounds(node, x, y, out);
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

        let sprite = element.filter(|e| &*e.name.local == "svg").and_then(|_| self.sprite(node, color, cw, ch));
        let src = match sprite {
            Some(src) => Some(src),
            None => element.and_then(|e| e.image_data()).and_then(|data| self.picture(data, cw, ch)),
        };
        if let Some(src) = src {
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

        // A one-line input centers its line in a taller box, as browsers do.
        let input_dy = element
            .and_then(|e| e.text_input_data())
            .filter(|_| tag == "input")
            .and_then(|t| t.editor.try_layout())
            .map_or(0.0, |layout| ((ch - layout.height() * k) / 2.0).max(0.0));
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
            let focused = doc.get_focussed_node_id() == Some(node.id);
            if focused {
                for (r, _) in input.editor.selection_geometry() {
                    out.push(
                        div()
                            .absolute()
                            .left(px(cx + r.x0 as f32 * k))
                            .top(px(cy + input_dy + r.y0 as f32 * k))
                            .w(px((r.x1 - r.x0) as f32 * k))
                            .h(px((r.y1 - r.y0) as f32 * k))
                            .bg(rgb(0xb4d5fe))
                            .into_any_element(),
                    );
                }
            }
            if self.caret_on
                && focused
                && input.editor.raw_selection().is_collapsed()
                && let Some(caret) = input.editor.cursor_geometry(1.5)
            {
                out.push(
                    div()
                        .absolute()
                        .left(px(cx + caret.x0 as f32 * k))
                        .top(px(cy + input_dy + caret.y0 as f32 * k))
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
        let cy = cy + input_dy;
        if element.is_some_and(|e| e.inline_layout_data.is_some()) {
            self.inline_backgrounds(node, x, y, out);
            if let Some(&(start, end)) = self.selection.get(&node.id) {
                use parley::{Affinity, Cursor, Selection};
                let range = Selection::new(Cursor::from_byte_index(layout, start, Affinity::Downstream), Cursor::from_byte_index(layout, end, Affinity::Downstream));
                range.geometry_with(layout, |r, _| {
                    out.push(
                        div()
                            .absolute()
                            .left(px(cx + r.x0 as f32 * k))
                            .top(px(cy + r.y0 as f32 * k))
                            .w(px((r.x1 - r.x0) as f32 * k))
                            .h(px((r.y1 - r.y0) as f32 * k))
                            .bg(rgb(0xb4d5fe))
                            .into_any_element(),
                    )
                });
            }
        }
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
                let mut pieces = vec![];
                while let Some(c) = list.get(*pos).filter(|c| c.style_index() == gr.style_index()) {
                    lo = lo.min(c.text_range().start);
                    hi = hi.max(c.text_range().end);
                    pieces.push((c.text_range(), advances.iter().sum::<f32>()));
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
                if let Some(font) = self.color_font(run.font()) {
                    for g in gr.positioned_glyphs() {
                        let Some((image, [left, top, w, h])) = self.emoji(&font, g.id, run.font_size()) else { continue };
                        out.push(
                            img(image)
                                .absolute()
                                .left(px(cx + (g.x + left) * k))
                                .top(px(cy + (g.y + top) * k))
                                .w(px(w * k))
                                .h(px(h * k))
                                .into_any_element(),
                        );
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
                let spaced = span.get_inherited_text().letter_spacing.0.resolve(CSSPixelLength::new(font.font_size.computed_size().px())).px() != 0.0;
                // GPUI has no letter-spacing, so spaced text is drawn a cluster at a time where parley put it.
                let pieces: Vec<(String, f32)> = if spaced {
                    pieces.into_iter().filter_map(|(r, x)| Some((text.get(r)?.to_string(), x * k))).collect()
                } else {
                    vec![(s.to_string(), 0.0)]
                };
                let glyphs = |color: Hsla, dx: f32, dy: f32, piece: &(String, f32)| {
                    let (piece, dx) = (piece.0.clone(), dx + piece.1);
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
                        .child(piece)
                        .into_any_element()
                };
                for piece in &pieces {
                    if let Some((c, dx, dy)) = shadow {
                        out.push(glyphs(c, dx, dy, piece));
                    }
                    out.push(glyphs(hsla(span.clone_color()), 0.0, 0.0, piece));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::caret_on;
    use std::time::Duration;

    #[test]
    fn the_caret_blinks_from_on_and_says_when_it_next_changes() {
        let ms = Duration::from_millis;
        assert_eq!(caret_on(ms(0)), (true, ms(530)));
        assert_eq!(caret_on(ms(600)), (false, ms(460)));
        assert_eq!(caret_on(ms(1100)), (true, ms(490)));
    }
}
