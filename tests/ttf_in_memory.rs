//! wasm32 targets have no filesystem, so TrueType fonts must be passable as
//! bytes through `CompileOptions::font_files`, and a glyph run must name its
//! font instead of pointing at a path.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, Text};
use acadrust::render::{compile, glyph_run_strokes, CompileOptions};
use acadrust::types::Vector3;
use acadrust::CadDocument;

const FONT: &[u8] = include_bytes!("data/acadrust-test.ttf");

fn doc_with_arial_text() -> CadDocument {
    let mut doc = CadDocument::new();
    doc.text_styles.get_mut("Standard").unwrap().font_file = "arial.ttf".to_string();
    let text = Text::with_value("AB", Vector3::new(5.0, 3.0, 0.0)).with_height(10.0);
    doc.add_entity(EntityType::Text(Box::new(text))).unwrap();
    doc
}

#[test]
fn ttf_bytes_in_font_files_produce_a_named_glyph_run() {
    let options = CompileOptions {
        font_files: vec![("Arial.TTF".to_string(), FONT.to_vec())],
        ..CompileOptions::default()
    };
    let scene = compile(&doc_with_arial_text(), &options);
    assert_eq!(scene.glyphs.len(), 1, "{:?}", scene.skipped);
    assert_eq!(scene.glyphs[0].font, "arial.ttf");
    assert!(scene.glyphs[0].font_path.as_os_str().is_empty());
    assert!(scene.strokes.is_empty());
    let (name, bytes) = &scene.fonts[0];
    assert_eq!(name, "arial.ttf");
    assert_eq!(&bytes[..], FONT);
}

#[test]
fn a_font_found_nowhere_falls_back_to_strokes_and_is_reported() {
    let scene = compile(&doc_with_arial_text(), &CompileOptions::default());
    assert!(scene.glyphs.is_empty());
    assert!(!scene.strokes.is_empty());
    assert_eq!(scene.missing_fonts, vec!["arial.ttf".to_string()]);
}

#[test]
fn glyph_run_strokes_draw_the_run_around_its_anchor() {
    let options = CompileOptions {
        font_files: vec![("arial.ttf".to_string(), FONT.to_vec())],
        ..CompileOptions::default()
    };
    let scene = compile(&doc_with_arial_text(), &options);
    let run = &scene.glyphs[0];
    let strokes = glyph_run_strokes(run);
    assert!(strokes.len() >= 2, "{} strokes", strokes.len());
    let reach = run.height * 2.0;
    for point in strokes.iter().flat_map(|stroke| &stroke.points) {
        assert!((point.x - run.anchor.x).abs() <= reach, "{point:?}");
        assert!((point.y - run.anchor.y).abs() <= reach, "{point:?}");
    }
    assert!(strokes
        .iter()
        .flat_map(|stroke| &stroke.points)
        .any(|point| point.y > run.anchor.y + run.height * 0.5));
}
