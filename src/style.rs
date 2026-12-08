use gpui::*;

const INLINE: &[&str] = &["span", "a", "b", "strong", "i", "em", "code", "label", "small", "button"];

pub fn is_inline(tag: &str) -> bool {
    INLINE.contains(&tag)
}

fn spacing(v: &str) -> Option<Rems> {
    if v == "px" {
        return Some(rems(1. / 16.));
    }
    v.parse::<f32>().ok().map(|n| rems(n * 0.25))
}

// ponytail: small named palette plus arbitrary [#hex]; add the full Tailwind palette if pages need it
fn color(v: &str) -> Option<Hsla> {
    if let Some(hex) = v.strip_prefix("[#").and_then(|s| s.strip_suffix(']')) {
        return u32::from_str_radix(hex, 16).ok().map(|c| rgb(c).into());
    }
    let c = match v {
        "white" => 0xffffff,
        "black" => 0x000000,
        "gray" => 0x6b7280,
        "red" => 0xef4444,
        "green" => 0x22c55e,
        "blue" => 0x3b82f6,
        "yellow" => 0xeab308,
        "purple" => 0xa855f7,
        "transparent" => return Some(transparent_black()),
        _ => return None,
    };
    Some(rgb(c).into())
}

fn tag_defaults(d: Div, tag: &str) -> Div {
    match tag {
        "body" => d.size_full(),
        "h1" => d.text_3xl().font_weight(FontWeight::BOLD),
        "h2" => d.text_2xl().font_weight(FontWeight::BOLD),
        "h3" => d.text_xl().font_weight(FontWeight::BOLD),
        "b" | "strong" => d.font_weight(FontWeight::BOLD),
        "i" | "em" => d.italic(),
        "a" => d.underline().text_color(rgb(0x2563eb)),
        "button" => d
            .px_3()
            .py_1()
            .rounded_md()
            .bg(rgb(0x3355ff))
            .text_color(white())
            .cursor_pointer(),
        _ => d,
    }
}

fn class(d: Div, c: &str) -> Div {
    match c {
        "flex" => return d.flex(),
        "flex-col" => return d.flex_col(),
        "flex-row" => return d.flex_row(),
        "flex-wrap" => return d.flex_wrap(),
        "flex-1" => return d.flex_1(),
        "grow" => return d.flex_grow(1.),
        "shrink-0" => return d.flex_shrink_0(),
        "items-start" => return d.items_start(),
        "items-center" => return d.items_center(),
        "items-end" => return d.items_end(),
        "justify-start" => return d.justify_start(),
        "justify-center" => return d.justify_center(),
        "justify-end" => return d.justify_end(),
        "justify-between" => return d.justify_between(),
        "w-full" => return d.w_full(),
        "h-full" => return d.h_full(),
        "size-full" => return d.size_full(),
        "hidden" => return d.hidden(),
        "rounded" => return d.rounded_sm(),
        "rounded-md" => return d.rounded_md(),
        "rounded-lg" => return d.rounded_lg(),
        "rounded-xl" => return d.rounded_xl(),
        "rounded-full" => return d.rounded_full(),
        "border" => return d.border_1(),
        "border-2" => return d.border_2(),
        "text-xs" => return d.text_xs(),
        "text-sm" => return d.text_sm(),
        "text-base" => return d.text_base(),
        "text-lg" => return d.text_lg(),
        "text-xl" => return d.text_xl(),
        "text-2xl" => return d.text_2xl(),
        "text-3xl" => return d.text_3xl(),
        "text-left" => return d.text_left(),
        "text-center" => return d.text_center(),
        "text-right" => return d.text_right(),
        "font-medium" => return d.font_weight(FontWeight::MEDIUM),
        "font-semibold" => return d.font_weight(FontWeight::SEMIBOLD),
        "font-bold" => return d.font_weight(FontWeight::BOLD),
        "italic" => return d.italic(),
        "underline" => return d.underline(),
        "cursor-pointer" => return d.cursor_pointer(),
        "overflow-hidden" => return d.overflow_hidden(),
        _ => {}
    }
    let Some((prefix, v)) = c.rsplit_once('-').filter(|(p, _)| !p.is_empty()) else {
        return d;
    };
    if let Some(col) = color(v) {
        return match prefix {
            "bg" => d.bg(col),
            "text" => d.text_color(col),
            "border" => d.border_color(col),
            _ => d,
        };
    }
    let Some(n) = spacing(v) else { return d };
    match prefix {
        "p" => d.p(n),
        "px" => d.px(n),
        "py" => d.py(n),
        "pt" => d.pt(n),
        "pb" => d.pb(n),
        "pl" => d.pl(n),
        "pr" => d.pr(n),
        "m" => d.m(n),
        "mx" => d.mx(n),
        "my" => d.my(n),
        "mt" => d.mt(n),
        "mb" => d.mb(n),
        "ml" => d.ml(n),
        "mr" => d.mr(n),
        "gap" => d.gap(n),
        "gap-x" => d.gap_x(n),
        "gap-y" => d.gap_y(n),
        "w" => d.w(n),
        "h" => d.h(n),
        "size" => d.size(n),
        _ => d,
    }
}

pub fn apply(d: Div, tag: &str, classes: Option<&str>, inline_row: bool) -> Div {
    let d = tag_defaults(d, tag);
    let d = if inline_row { d.flex().flex_row().flex_wrap().items_center().gap_1() } else { d };
    classes.unwrap_or("").split_whitespace().fold(d, class)
}
