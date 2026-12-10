//! Colour emoji drawn at the screen's pixel size.
//!
//! GPUI asks Core Text for an emoji at its point size inside a 2x-scaled bitmap. Apple
//! Color Emoji then picks a bitmap for the point size, which at text sizes is about a
//! quarter larger than the space the layout gives the emoji, so it overlaps its
//! neighbours and the caret. Browsers ask for the device pixel size instead. This does
//! the same and hands back an image to place at the glyph's pen position.

use objc2_core_foundation::{CFString, CGPoint};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGImageAlphaInfo};
use objc2_core_text::{CTFont, CTFontOrientation};
use std::ptr::NonNull;

/// The PostScript name Core Text knows a colour font by; `None` for a font without colour
/// bitmaps or layers.
pub fn color_font_name(data: &[u8], index: u32) -> Option<String> {
    use skrifa::{MetadataProvider, string::StringId};
    let f = skrifa::FontRef::from_index(data, index).ok()?;
    let color = [b"sbix", b"COLR", b"CBDT"].iter().any(|t| f.table_data(skrifa::Tag::new(t)).is_some());
    color.then(|| f.localized_strings(StringId::POSTSCRIPT_NAME).english_or_first().map(|s| s.to_string()))?
}

/// One glyph drawn by Core Text: BGRA pixels with straight alpha, and where its top-left
/// corner sits relative to the pen position on the baseline, all in device pixels.
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub left: f32,
    pub top: f32,
}

pub fn rasterize(font: &str, glyph: u16, size: f32) -> Option<Raster> {
    // SAFETY: the name is a valid CFString and a null matrix means identity.
    let font = unsafe { CTFont::with_name(&CFString::from_str(font), size as f64, std::ptr::null()) };
    let mut g = glyph;
    // SAFETY: one glyph in, no per-glyph rects out.
    let bounds = unsafe { font.bounding_rects_for_glyphs(CTFontOrientation::Default, NonNull::from(&mut g), std::ptr::null_mut(), 1) };
    if bounds.size.width <= 0.0 || bounds.size.height <= 0.0 {
        return None;
    }
    let (left, bottom) = (bounds.origin.x.floor() - 1.0, bounds.origin.y.floor() - 1.0);
    let width = ((bounds.origin.x + bounds.size.width).ceil() + 1.0 - left) as usize;
    let height = ((bounds.origin.y + bounds.size.height).ceil() + 1.0 - bottom) as usize;
    let mut rgba = vec![0u8; width * height * 4];
    let space = CGColorSpace::new_device_rgb()?;
    // SAFETY: `rgba` outlives the context and holds width * height RGBA pixels.
    let cx = unsafe { CGBitmapContextCreate(rgba.as_mut_ptr().cast(), width, height, 8, width * 4, Some(&space), CGImageAlphaInfo::PremultipliedLast.0) }?;
    let mut at = CGPoint { x: -left, y: -bottom };
    // SAFETY: one glyph at one position, drawn into a live context.
    unsafe { font.draw_glyphs(NonNull::from(&mut g), NonNull::from(&mut at), 1, &cx) };
    drop(cx);
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut px[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
        px.swap(0, 2);
    }
    Some(Raster { width: width as u32, height: height as u32, bgra: rgba, left: left as f32, top: -(bottom as f32 + height as f32) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_emoji_is_drawn_at_the_pixel_size_asked_for() {
        let name = std::fs::read("/System/Library/Fonts/Apple Color Emoji.ttc")
            .ok()
            .and_then(|data| color_font_name(&data, 0))
            .expect("Apple Color Emoji is a colour font");
        let font = unsafe { CTFont::with_name(&CFString::from_str(&name), 28.0, std::ptr::null()) };
        let mut chars: Vec<u16> = "🙂".encode_utf16().collect();
        let mut glyphs = [0u16; 2];
        assert!(unsafe { font.glyphs_for_characters(NonNull::from(&mut chars[0]), NonNull::from(&mut glyphs[0]), 2) });
        let r = rasterize(&name, glyphs[0], 28.0).unwrap();
        let ink = |r: &Raster| (0..r.width).filter(|&x| (0..r.height).any(|y| r.bgra[((y * r.width + x) * 4 + 3) as usize] > 40)).count();
        assert_eq!(ink(&r), 26, "28 device pixels draw a 26px face, as Chrome does on a 2x screen");
        assert!(color_font_name(&std::fs::read("/System/Library/Fonts/Helvetica.ttc").unwrap(), 0).is_none());
    }
}
