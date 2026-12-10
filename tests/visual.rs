use image::{Rgba, RgbaImage, imageops};
use std::path::PathBuf;

// Known gap that keeps "boxes" above zero: GPUI has no group opacity layers.
const PAGES: &[(&str, f64)] = &[
    ("boxes", 0.015),
    ("gradients", 0.005),
    ("text", 0.005),
    ("lists", 0.005),
    ("overflow", 0.005),
    ("positioning", 0.005),
    ("images", 0.005),
    ("layout", 0.005),
    ("transforms", 0.005),
    ("emoji", 0.005),
];

fn mismatch(a: &RgbaImage, b: &RgbaImage) -> (f64, RgbaImage) {
    let (a, b) = (imageops::blur(a, 1.0), imageops::blur(b, 1.0));
    let mut diff = RgbaImage::new(a.width(), a.height());
    let mut bad = 0u64;
    for (x, y, pa) in a.enumerate_pixels() {
        let pb = b.get_pixel(x, y);
        let d = (0..3).map(|i| (pa[i] as i32 - pb[i] as i32).abs()).max().unwrap();
        let gray = (pb[0] as u32 + pb[1] as u32 + pb[2] as u32) / 3;
        let g = (128 + gray / 2) as u8;
        diff.put_pixel(x, y, if d > 48 { bad += 1; Rgba([255, 0, 0, 255]) } else { Rgba([g, g, g, 255]) });
    }
    (bad as f64 / (a.width() * a.height()) as f64, diff)
}

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let out = root.join("target/visual");
    std::fs::create_dir_all(&out).unwrap();
    let mut failures = vec![];
    for (name, limit) in PAGES {
        let page = root.join(format!("tests/visual/{name}.html"));
        let shot = hui::screenshot(&page, 800.0, 600.0).unwrap();
        let shot = imageops::resize(&shot, 800, 600, imageops::FilterType::Triangle);
        let chrome = image::open(root.join(format!("tests/visual/chrome/{name}.png"))).unwrap().to_rgba8();
        let (ratio, diff) = mismatch(&shot, &chrome);
        shot.save(out.join(format!("{name}-hui.png"))).unwrap();
        diff.save(out.join(format!("{name}-diff.png"))).unwrap();
        println!("{name:<12} {:>6.2}% differs (limit {:.1}%)", ratio * 100.0, limit * 100.0);
        if ratio > *limit {
            failures.push(format!("{name}: {:.2}%", ratio * 100.0));
        }
    }
    if !failures.is_empty() {
        eprintln!("pages differ from Chrome: {failures:?}; see target/visual/");
        std::process::exit(1);
    }
}
