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

/// Widths of right-justified TEXT 10 high, measured in BricsCAD V27. In Times New Roman the `A` stands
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
