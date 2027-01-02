//! TrueType text is sized by the top of the font's `A`.
#![cfg(feature = "render")]

use acadrust::entities::{AttachmentPoint, EntityType, MText};
use acadrust::render::{compile, CompileOptions};
use acadrust::CadDocument;

/// Where an MTEXT 10 high at 0,0, attached by its top right, starts.
fn start(file: &str, font: Vec<u8>, value: &str) -> f64 {
    let mut doc = CadDocument::new();
    doc.text_styles.get_mut("Standard").unwrap().font_file = file.to_string();
    let mut text = MText::new();
    text.value = value.to_string();
    text.height = 10.0;
    text.attachment_point = AttachmentPoint::TopRight;
    doc.add_entity(EntityType::MText(Box::new(text))).unwrap();
    let options = CompileOptions { font_files: vec![(file.to_string(), font.into())], ..CompileOptions::default() };
    let scene = compile(&doc, &options);
    assert_eq!(scene.glyphs.len(), 1, "{:?}", scene.skipped);
    scene.glyphs[0].anchor.x
}

/// How wide a text 10 high is, measured in BricsCAD V27 (Windows alone has the fonts). In Times New Roman the `A` stands
/// higher than the `H`: TrueView prints ten `H` there as wide as BricsCAD does, each 9.78 high.
#[test]
fn words_are_as_wide_as_they_are_drawn() {
    for (file, width) in [("times.ttf", 106.633), ("arial.ttf", 100.887)] {
        let Ok(font) = std::fs::read(std::path::Path::new("C:/Windows/Fonts").join(file)) else {
            continue;
        };
        let ours = -start(file, font, "HHHHHHHHHH");
        assert!((ours - width).abs() < 0.01, "{file}: {ours} for {width}");
    }
}

/// The test font with an em of 800 units in place of 1000: its `A`, 600 wide and 700 high, is then
/// 0.875 em high. It has no `H`.
#[test]
fn a_font_without_an_h_is_sized_by_its_a() {
    let mut font = include_bytes!("data/acadrust-test.ttf").to_vec();
    let record = font[12..].chunks(16).find(|record| &record[..4] == b"head").unwrap();
    let head = u32::from_be_bytes(record[8..12].try_into().unwrap()) as usize;
    font[head + 18..head + 20].copy_from_slice(&800u16.to_be_bytes());
    let ours = -start("acadrust-test.ttf", font, "A");
    assert!((ours - 10.0 * 600.0 / 700.0).abs() < 0.01, "{ours}");
}

/// The test font again, now with an `A` 800 high beside an `H` 700 high, both 600 wide.
#[test]
fn a_font_whose_a_is_higher_than_its_h_is_sized_by_its_a() {
    let mut font = include_bytes!("data/acadrust-test.ttf").to_vec();
    let table = |font: &[u8], tag: &[u8]| {
        let record = font[12..].chunks(16).find(|record| &record[..4] == tag).unwrap();
        u32::from_be_bytes(record[8..12].try_into().unwrap()) as usize
    };
    let (cmap, glyf) = (table(&font, b"cmap"), table(&font, b"glyf"));
    let mut put = |at: usize, value: u16| font[at..at + 2].copy_from_slice(&value.to_be_bytes());
    // The letter table's two runs: where each ends and starts, and its shift to the glyphs.
    for (run, first, last, glyph) in [(0, b'A', b'A', 3u16), (1, b'H', b'I', 2)] {
        put(cmap + 2 * (17 + run), u16::from(last));
        put(cmap + 2 * (21 + run), u16::from(first));
        put(cmap + 2 * (24 + run), glyph.wrapping_sub(u16::from(first)));
    }
    // Glyph 3 is a box: its top, and the steps up and down its sides.
    let outline = glyf + 52;
    put(outline + 8, 800);
    put(outline + 21, 800);
    put(outline + 23, 800u16.wrapping_neg());
    let ours = -start("letters.ttf", font, "H");
    assert!((ours - 10.0 * 600.0 / 800.0).abs() < 0.01, "{ours}");
}
